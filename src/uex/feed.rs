//! Keeps the UEX data up to date, on a thread of its own.
//!
//! Each list is fetched again only once UEX's own cache time for it is over, and
//! a failure never throws away what was fetched before. After a failure the
//! next try comes soon, then ever later, so a UEX outage isn't made worse.
//!
//! What the refineries make of the ores is an extra. If only that fails, the prices go on
//! as if nothing were wrong, and it has tries of its own. The exception is when UEX asks
//! for a pause so long that the prices have to wait too: then the page says why.

use std::error::Error;
use std::fmt;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crossbeam_channel::Sender;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tracing::{info, warn};

use super::{
    Commodity, CommodityPricesAll, Refineries, RefineryYield, Terminal, TerminalCommodity, join,
};

/// API base; every endpoint is `{API_BASE}/{name}/`.
pub const API_BASE: &str = "https://api.uexcorp.space/2.0";

/// How long each list stays good: the `max-age` that UEX sends with it.
const PRICES_KEEP: Duration = Duration::from_secs(30 * 60);
const COMMODITIES_KEEP: Duration = Duration::from_secs(60 * 60);
const TERMINALS_KEEP: Duration = Duration::from_secs(12 * 60 * 60);
const YIELDS_KEEP: Duration = Duration::from_secs(24 * 60 * 60);

/// Waits after one failure, two in a row, and so on; the last one repeats.
const RETRY_AFTER: [Duration; 5] = [
    Duration::from_secs(60),
    Duration::from_secs(2 * 60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(10 * 60),
    Duration::from_secs(30 * 60),
];

/// The longest to leave UEX alone for when it asks, in case it asks for ages.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(6 * 60 * 60);

/// A list this close to the end of its time is fetched along with the others.
const SLACK: Duration = Duration::from_secs(60);

/// How often to look for another key.
const KEY_POLL: Duration = Duration::from_secs(10);

/// Per-request timeout, so a hung connection can't stop the updates.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// `api.uexcorp.space` sits behind Cloudflare, which answers clients that don't
/// look like a browser with a challenge page instead of data.
const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Whether the data is current and, if not, why.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UexStatus {
    /// There is no key.
    NoKey,
    /// Nothing has been fetched yet.
    #[default]
    Loading,
    Ready,
    /// The last attempt failed. Data from before it is still shown.
    Failed(Failure),
}

/// Why UEX couldn't be read, as far as it matters to the pilot. The log has the
/// details.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    NoConnection,
    /// UEX turned the key down.
    KeyRejected,
    /// Cloudflare turned the request away before UEX saw it.
    Blocked,
    RateLimited,
    /// UEX answered with an error or with something unreadable.
    UexError,
}

/// What the thread sends after each attempt.
pub struct Update {
    /// Everything, if any list is new.
    pub data: Option<Fetched>,
    /// How the prices are. The refineries only matter to it if they keep the prices waiting.
    pub status: UexStatus,
}

/// The lists, put together.
pub struct Fetched {
    pub prices: Vec<TerminalCommodity>,
    /// `None` until their list has been fetched.
    pub refineries: Option<Arc<Refineries>>,
    /// When the prices were fetched.
    pub fetched: SystemTime,
}

struct FetchError {
    failure: Failure,
    /// For the log. Never holds the key.
    detail: String,
    /// How long UEX asked to be left alone.
    retry_after: Option<Duration>,
}

impl FetchError {
    fn new(failure: Failure, detail: impl Into<String>) -> Self {
        Self { failure, detail: detail.into(), retry_after: None }
    }

    /// How long to leave UEX alone because it asked.
    fn asked_for(&self) -> Duration {
        self.retry_after.unwrap_or_default().min(MAX_RETRY_AFTER)
    }
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.failure, self.detail)
    }
}

/// An error with what caused it: reqwest's own message leaves that out.
fn with_causes(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        text += &format!(": {error}");
        cause = error.source();
    }
    text
}

/// What every UEX endpoint wraps its rows in.
#[derive(Deserialize)]
struct Envelope {
    status: Option<String>,
    http_code: Option<u16>,
    message: Option<String>,
    data: Option<serde_json::Value>,
}

/// One list, as last fetched.
struct List<T> {
    endpoint: &'static str,
    keep: Duration,
    rows: Vec<T>,
    fetched: Option<SystemTime>,
}

impl<T: DeserializeOwned> List<T> {
    fn new(endpoint: &'static str, keep: Duration) -> Self {
        Self { endpoint, keep, rows: Vec::new(), fetched: None }
    }

    /// How much longer the list stays good. With the clock set back there is no
    /// telling, so then it doesn't.
    fn good_for(&self, now: SystemTime) -> Duration {
        let age = self.fetched.and_then(|at| now.duration_since(at).ok());
        age.map_or(Duration::ZERO, |age| self.keep.saturating_sub(age))
    }

    /// Fetches the list if it is out of date. Returns whether it did.
    fn update(&mut self, client: &Client, key: &str, now: SystemTime) -> Result<bool, FetchError> {
        if self.good_for(now) > SLACK {
            return Ok(false);
        }
        self.rows = client.get(self.endpoint, key)?;
        self.fetched = Some(now);
        Ok(true)
    }
}

/// The failed attempts in a row, and when to try again.
#[derive(Default)]
struct Retry {
    failures: usize,
    /// The last failure, and how long to wait after it.
    pause: Option<(SystemTime, Duration)>,
}

impl Retry {
    /// Notes a failure. Gives how long to wait.
    fn after(&mut self, error: &FetchError, now: SystemTime) -> Duration {
        let step = self.failures.min(RETRY_AFTER.len() - 1);
        self.failures += 1;
        // Asking again soon won't make a rejected key any better.
        let wait = match error.failure {
            Failure::KeyRejected => RETRY_AFTER[RETRY_AFTER.len() - 1],
            _ => RETRY_AFTER[step].max(error.asked_for()),
        };
        self.pause = Some((now, wait));
        wait
    }

    /// How much longer to wait. With the clock set back there is no telling, so then it is
    /// over.
    fn left(&self, now: SystemTime) -> Duration {
        let left = |(since, wait): (SystemTime, Duration)| {
            Some(wait.saturating_sub(now.duration_since(since).ok()?))
        };
        self.pause.and_then(left).unwrap_or_default()
    }
}

struct Client {
    base: String,
    http: reqwest::blocking::Client,
}

impl Client {
    fn new(base: String) -> Self {
        let http = reqwest::blocking::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .user_agent(USER_AGENT)
            .build()
            .unwrap_or_default();
        Self { base, http }
    }

    fn get<T: DeserializeOwned>(&self, endpoint: &str, key: &str) -> Result<Vec<T>, FetchError> {
        self.request(endpoint, key).map_err(|e| {
            let detail = format!("{endpoint}: {}", e.detail).replace(key, "***");
            FetchError { detail, ..e }
        })
    }

    fn request<T: DeserializeOwned>(&self, endpoint: &str, key: &str) -> Result<Vec<T>, FetchError> {
        let response = self
            .http
            .get(format!("{}/{endpoint}/", self.base))
            .header(reqwest::header::ACCEPT, "application/json")
            .bearer_auth(key)
            .send()
            .map_err(|e| {
                // The one part of the request that can be malformed is the key.
                let failure = if e.is_builder() { Failure::KeyRejected } else { Failure::NoConnection };
                FetchError::new(failure, with_causes(&e))
            })?;

        let status = response.status();
        let header = |name| response.headers().get(name).and_then(|v| v.to_str().ok());
        let challenged = header("cf-mitigated").is_some();
        let retry_after = header("retry-after").and_then(|s| s.parse().ok()).map(Duration::from_secs);
        let body = response
            .bytes()
            .map_err(|e| FetchError::new(Failure::NoConnection, with_causes(&e)))?;
        let envelope = serde_json::from_slice::<Envelope>(&body);

        let said = || match &envelope {
            Ok(Envelope { status: Some(status), message, .. }) => {
                format!("UEX says {status:?} {:?}", message.as_deref().unwrap_or_default())
            }
            _ => "no message".to_string(),
        };
        // An error can also come as a success, with the real code inside.
        let inner = envelope.as_ref().ok().filter(|e| e.status.as_ref().is_some_and(|s| s != "ok"));
        let code = match inner {
            Some(e) if status.is_success() => e.http_code.unwrap_or_default(),
            _ => status.as_u16(),
        };
        if inner.is_some() || !status.is_success() {
            let failure = match code {
                _ if challenged => Failure::Blocked,
                // Cloudflare's own refusals aren't in UEX's format.
                403 if envelope.is_err() => Failure::Blocked,
                401 | 403 => Failure::KeyRejected,
                429 => Failure::RateLimited,
                _ => Failure::UexError,
            };
            return Err(FetchError { failure, detail: format!("HTTP {status}, {}", said()), retry_after });
        }
        let failed = |detail: String| FetchError::new(Failure::UexError, detail);
        let said = said();
        let envelope = envelope.map_err(|e| failed(format!("unreadable: {e}")))?;
        let Some(serde_json::Value::Array(rows)) = envelope.data else {
            return Err(failed(format!("no list of rows, {said}")));
        };
        parse_rows(rows).map_err(failed)
    }
}

/// Reads the rows one by one, so that a bad one costs only itself.
fn parse_rows<T: DeserializeOwned>(rows: Vec<serde_json::Value>) -> Result<Vec<T>, String> {
    let total = rows.len();
    let mut first_error = None;
    let parsed: Vec<T> = rows
        .into_iter()
        .filter_map(|mut row| {
            // UEX leaves things blank with null; to us they are just missing.
            if let Some(fields) = row.as_object_mut() {
                fields.retain(|_, value| !value.is_null());
            }
            serde_json::from_value(row).map_err(|e| first_error.get_or_insert(e.to_string()).len()).ok()
        })
        .collect();
    let bad = total - parsed.len();
    if let Some(error) = first_error {
        // More than the odd one means that the format has changed.
        if bad * 10 > total {
            return Err(format!("{bad} of {total} rows unreadable, first: {error}"));
        }
        warn!("UEX: skipped {bad} of {total} unreadable rows, first: {error}");
    }
    if parsed.is_empty() { Err("an empty list".into()) } else { Ok(parsed) }
}

/// Everything the thread keeps between attempts.
pub struct Feed<K> {
    client: Client,
    key: K,
    prices: List<CommodityPricesAll>,
    terminals: List<Terminal>,
    commodities: List<Commodity>,
    yields: List<RefineryYield>,
    retry: Retry,
    yields_retry: Retry,
    /// Whether fetched lists have yet to be passed on.
    pending: bool,
    /// The key of the last attempt.
    used: Option<String>,
    /// How long UEX has asked to be left alone in the last attempt. Another key changes
    /// nothing about that.
    asked_for: Duration,
}

impl<K: Fn() -> Option<String>> Feed<K> {
    /// `key` is asked for the bearer token before each attempt.
    pub fn new(base: impl Into<String>, key: K) -> Self {
        Self {
            client: Client::new(base.into()),
            key,
            prices: List::new("commodities_prices_all", PRICES_KEEP),
            terminals: List::new("terminals", TERMINALS_KEEP),
            commodities: List::new("commodities", COMMODITIES_KEEP),
            yields: List::new("refineries_yields", YIELDS_KEEP),
            retry: Retry::default(),
            yields_retry: Retry::default(),
            pending: false,
            used: None,
            asked_for: Duration::ZERO,
        }
    }

    /// Brings the data up to date. Returns the outcome and how long to wait
    /// before the next call. That is no time at all if the refineries are still to come: new
    /// prices don't wait for them.
    pub fn step(&mut self, now: SystemTime) -> (Update, Duration) {
        self.used = (self.key)();
        self.asked_for = Duration::ZERO;
        let Some(key) = self.used.clone() else {
            return (Update { data: None, status: UexStatus::NoKey }, KEY_POLL);
        };
        let result = self.fetch(&key, now);
        let mut data = self.take_new(now);
        match result {
            Ok(()) => {
                self.retry = Retry::default();
                if data.is_some() && self.yields_due(now) {
                    return (Update { data, status: UexStatus::Ready }, Duration::ZERO);
                }
                // Only now: if the prices failed, the refineries most likely would as well.
                let refused = self.fetch_yields(&key, now).err();
                self.asked_for = refused.as_ref().map_or(Duration::ZERO, FetchError::asked_for);
                data = data.or_else(|| self.take_new(now));
                let next = [
                    self.prices.good_for(now),
                    self.terminals.good_for(now),
                    self.commodities.good_for(now),
                    self.yields.good_for(now).max(self.yields_retry.left(now)),
                ];
                let wait = next.into_iter().min().unwrap_or_default().max(SLACK);
                match refused {
                    // Whichever list it was, UEX is to be left alone. That makes the prices
                    // late, so say why.
                    Some(e) if e.asked_for() > wait => {
                        (Update { data, status: UexStatus::Failed(e.failure) }, e.asked_for())
                    }
                    _ => (Update { data, status: UexStatus::Ready }, wait),
                }
            }
            Err(e) => {
                let wait = self.retry.after(&e, now);
                self.asked_for = e.asked_for();
                warn!("UEX: update failed, next try in {} min. {e}", wait.as_secs() / 60);
                (Update { data, status: UexStatus::Failed(e.failure) }, wait)
            }
        }
    }

    /// Everything, if any list is new since the last time. New prices are worth having even
    /// if another list is an old one.
    fn take_new(&mut self, now: SystemTime) -> Option<Fetched> {
        let complete = !self.terminals.rows.is_empty() && !self.commodities.rows.is_empty();
        if !self.pending || !complete {
            return None;
        }
        self.pending = false;
        let prices = join(&self.prices.rows, &self.terminals.rows, &self.commodities.rows);
        info!("UEX: {} prices", prices.len());
        let fetched = self.prices.fetched.unwrap_or(now);
        Some(Fetched { prices, refineries: self.refineries(), fetched })
    }

    fn refineries(&self) -> Option<Arc<Refineries>> {
        self.yields.fetched?;
        let Self { yields, terminals, commodities, .. } = self;
        Some(Arc::new(Refineries::new(&yields.rows, &terminals.rows, &commodities.rows)))
    }

    /// Whether the refineries are out of date and not waiting for another try.
    fn yields_due(&self, now: SystemTime) -> bool {
        self.yields.good_for(now).max(self.yields_retry.left(now)) <= SLACK
    }

    /// Brings the refineries up to date if they are due.
    fn fetch_yields(&mut self, key: &str, now: SystemTime) -> Result<(), FetchError> {
        if !self.yields_due(now) {
            return Ok(());
        }
        match self.yields.update(&self.client, key, now) {
            Ok(new) => {
                self.pending |= new;
                self.yields_retry = Retry::default();
                Ok(())
            }
            Err(e) => {
                let wait = self.yields_retry.after(&e, now);
                warn!("UEX: no refineries, next try in {} min. {e}", wait.as_secs() / 60);
                Err(e)
            }
        }
    }

    /// Stops at the first failure: the rest would most likely fail as well.
    /// What did arrive is kept for the next attempt.
    fn fetch(&mut self, key: &str, now: SystemTime) -> Result<(), FetchError> {
        self.pending |= self.prices.update(&self.client, key, now)?;
        self.pending |= self.terminals.update(&self.client, key, now)?;
        self.pending |= self.commodities.update(&self.client, key, now)?;
        Ok(())
    }

    /// Runs until the receiver is gone.
    pub fn run(mut self, updates: &Sender<Update>) {
        loop {
            let (update, wait) = self.step(SystemTime::now());
            if updates.send(update).is_err() {
                return;
            }
            // Another key may be what it takes, so don't make the pilot wait. If it isn't, the
            // lists that are still good aren't fetched again.
            let start = Instant::now();
            sleep(wait, || self.may_try_again(start.elapsed()));
        }
    }

    /// Whether there is another key, or none any more, and UEX can be asked this long after
    /// the last attempt.
    fn may_try_again(&self, after: Duration) -> bool {
        after >= self.asked_for && (self.key)() != self.used
    }
}

/// Waits by whichever clock gets there first: one may stop while the computer
/// sleeps, the other can be set back. Ends early once `done` says so.
fn sleep(wait: Duration, done: impl Fn() -> bool) {
    let (start, wall) = (Instant::now(), SystemTime::now());
    while start.elapsed() < wait && wall.elapsed().unwrap_or_default() < wait && !done() {
        thread::sleep((wait - start.elapsed().min(wait)).min(KEY_POLL));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uex::Refinery;
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const KEY: &str = "test-key";

    /// A stand-in for UEX: the reply per endpoint, and what was asked for.
    #[derive(Clone, Default)]
    struct FakeUex {
        replies: Arc<Mutex<HashMap<&'static str, (u16, &'static str, String)>>>,
        asked: Arc<Mutex<Vec<String>>>,
    }

    impl FakeUex {
        fn start() -> (Self, Feed<impl Fn() -> Option<String>>) {
            let fake = Self::default();
            fake.reply("commodities_prices_all", PRICES);
            fake.reply("terminals", TERMINALS);
            fake.reply("commodities", COMMODITIES);
            fake.reply("refineries_yields", YIELDS);
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let server = fake.clone();
            thread::spawn(move || {
                for stream in listener.incoming() {
                    let mut stream = stream.unwrap();
                    let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                    let request = lines.next().unwrap().unwrap();
                    let headers: Vec<String> =
                        lines.map(Result::unwrap).take_while(|l| !l.is_empty()).collect();
                    let has = |wanted: &str| headers.iter().any(|h| h.eq_ignore_ascii_case(wanted));
                    assert!(has(&format!("authorization: Bearer {KEY}")));
                    assert!(headers.iter().any(|h| h.to_lowercase().contains("gzip")), "{headers:?}");
                    let name = request.split('/').nth(1).unwrap().to_string();
                    let (code, extra, body) = server.replies.lock().unwrap()[name.as_str()].clone();
                    server.asked.lock().unwrap().push(name);
                    write!(
                        stream,
                        "HTTP/1.1 {code} X\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .unwrap();
                }
            });
            (fake, Feed::new(base, || Some(KEY.to_string())))
        }

        fn reply(&self, endpoint: &'static str, body: &str) {
            self.reply_with(endpoint, 200, "", body);
        }

        fn reply_with(&self, endpoint: &'static str, code: u16, headers: &'static str, body: &str) {
            self.replies.lock().unwrap().insert(endpoint, (code, headers, body.to_string()));
        }

        /// The endpoints asked for since the last call.
        fn asked(&self) -> Vec<String> {
            std::mem::take(&mut *self.asked.lock().unwrap())
        }
    }

    const PRICES: &str = r#"{"status":"ok","data":[
        {"id_terminal":1,"commodity_name":"Gold","terminal_name":"A","price_sell":10,"status_sell":1},
        {"id_terminal":2,"commodity_name":"Gold","terminal_name":"Closed","price_sell":99,"status_sell":1}]}"#;
    const TERMINALS: &str = r#"{"status":"ok","data":[
        {"id":1,"nickname":null,"planet_name":null,"orbit_name":"Delamar"},{"id":2,"is_available":0}]}"#;
    const COMMODITIES: &str = r#"{"status":"ok","data":[{"id":1,"name":"Gold","is_sellable":1},
        {"id":34,"id_parent":1,"name":"Gold (Ore)","is_raw":1,"is_refinable":1}]}"#;
    /// Two of the rows that UEX really sent, with all of their fields.
    const YIELDS: &str = r#"{"status":"ok","http_code":200,"message":"","data":[
        {"id":58,"id_commodity":34,"id_star_system":68,"id_planet":190,"id_orbit":340,
        "id_moon":0,"id_space_station":18,"id_city":0,"id_outpost":0,"id_poi":0,
        "id_terminal":243,"id_report":1043891,"value":9,"value_week":9,"value_month":9,
        "date_added":1707151718,"date_modified":1792166429,"commodity_name":"Gold (Ore)",
        "star_system_name":"Stanton","planet_name":"MicroTech",
        "orbit_name":"microTech Lagrange Point 2","moon_name":null,
        "space_station_name":"MIC-L2 Long Forest Station","city_name":null,
        "outpost_name":null,"poi_name":null,
        "terminal_name":"Refinement Processing - MIC-L2"},
        {"id":181,"id_commodity":34,"id_star_system":55,"id_planet":0,"id_orbit":397,
        "id_moon":0,"id_space_station":56,"id_city":0,"id_outpost":0,"id_poi":0,
        "id_terminal":817,"id_report":1048756,"value":-3,"value_week":-3,"value_month":-3,
        "date_added":1763585763,"date_modified":1792501269,"commodity_name":"Gold (Ore)",
        "star_system_name":"Nyx","planet_name":null,
        "orbit_name":"Stanton Gateway (Nyx system)","moon_name":null,
        "space_station_name":"Stanton Gateway (Nyx)","city_name":null,"outpost_name":null,
        "poi_name":null,"terminal_name":"Refinement Center - Stanton Gateway (Nyx)"}]}"#;

    fn minutes(n: u64) -> Duration {
        Duration::from_secs(n * 60)
    }

    /// Steps until the feed wants to wait, as the thread does. Gives the latest of everything.
    fn settle<K: Fn() -> Option<String>>(feed: &mut Feed<K>, now: SystemTime) -> (Update, Duration) {
        let (first, wait) = feed.step(now);
        if !wait.is_zero() {
            return (first, wait);
        }
        let (Update { data, status }, wait) = feed.step(now);
        assert!(!wait.is_zero(), "asks UEX without a pause");
        (Update { data: data.or(first.data), status }, wait)
    }

    #[test]
    fn new_prices_dont_wait_for_the_refineries() {
        let (uex, mut feed) = FakeUex::start();
        let start = SystemTime::now();
        // At the start, and when both are due again a day later.
        for (now, known) in [(start, false), (start + minutes(24 * 60), true)] {
            let (update, wait) = feed.step(now);
            assert_eq!((update.status, wait), (UexStatus::Ready, Duration::ZERO));
            let data = update.data.unwrap();
            assert_eq!((data.prices.len(), data.refineries.is_some()), (1, known));
            assert!(!uex.asked().contains(&"refineries_yields".to_string()));

            let (update, wait) = feed.step(now);
            assert_eq!((update.status, wait), (UexStatus::Ready, minutes(30)));
            assert!(update.data.unwrap().refineries.is_some());
            assert_eq!(uex.asked(), ["refineries_yields"]);
        }
    }

    #[test]
    fn each_list_is_fetched_again_only_when_its_time_is_over() {
        let (uex, mut feed) = FakeUex::start();
        let start = SystemTime::now();
        let (update, wait) = settle(&mut feed, start);
        assert_eq!((update.status, wait), (UexStatus::Ready, minutes(30)));
        let Fetched { prices: rows, fetched, .. } = update.data.unwrap();
        assert_eq!(fetched, start);
        let shops: Vec<_> = rows.iter().map(|r| r.prices.terminal_name.as_str()).collect();
        assert_eq!(shops, ["A"], "not the closed one");
        let all = ["commodities_prices_all", "terminals", "commodities", "refineries_yields"];
        assert_eq!(uex.asked(), all);

        settle(&mut feed, start + minutes(30));
        assert_eq!(uex.asked(), ["commodities_prices_all"]);
        settle(&mut feed, start + minutes(60));
        assert_eq!(uex.asked(), ["commodities_prices_all", "commodities"]);
        settle(&mut feed, start + minutes(12 * 60));
        assert_eq!(uex.asked(), all[..3]);
        // The refineries are asked for once a day.
        settle(&mut feed, start + minutes(24 * 60 - 30));
        assert!(!uex.asked().contains(&all[3].to_string()));
        settle(&mut feed, start + minutes(24 * 60));
        assert_eq!(uex.asked(), ["commodities_prices_all", "terminals", "refineries_yields"]);
    }

    #[test]
    fn after_a_failure_only_what_is_missing_is_retried_and_ever_later() {
        let (uex, mut feed) = FakeUex::start();
        uex.reply_with("terminals", 503, "", "down");
        let mut now = SystemTime::now();
        let mut waits = Vec::new();
        for _ in 0..6 {
            let (update, wait) = settle(&mut feed, now);
            assert_eq!(update.status, UexStatus::Failed(Failure::UexError));
            assert!(update.data.is_none());
            waits.push(wait.as_secs() / 60);
            now += Duration::from_secs(1);
        }
        assert_eq!(waits, [1, 2, 5, 10, 30, 30]);
        assert_eq!(uex.asked().iter().filter(|name| *name == "commodities_prices_all").count(), 1);

        uex.reply("terminals", TERMINALS);
        let (update, wait) = settle(&mut feed, now);
        // The prices were fetched on the first attempt, 6 seconds ago.
        assert_eq!((update.data.unwrap().prices.len(), wait), (1, minutes(30) - Duration::from_secs(6)));
        assert_eq!(uex.asked(), ["terminals", "commodities", "refineries_yields"]);
    }

    #[test]
    fn new_prices_get_through_while_another_list_is_down() {
        let (uex, mut feed) = FakeUex::start();
        let start = SystemTime::now();
        settle(&mut feed, start);
        uex.reply_with("commodities", 503, "", "");
        let later = start + minutes(60);
        let (update, _) = settle(&mut feed, later);
        assert_eq!(update.status, UexStatus::Failed(Failure::UexError));
        assert_eq!(update.data.map(|new| (new.prices.len(), new.fetched)), Some((1, later)));

        // Back again 18 minutes on: the prices are due 12 minutes after that.
        uex.reply("commodities", COMMODITIES);
        assert_eq!(settle(&mut feed, later + minutes(18)).1, minutes(12));
    }

    /// What the refineries in `update` make of gold.
    fn gold(update: Update) -> Option<Vec<Refinery>> {
        Some(update.data?.refineries?.of("Gold").to_vec())
    }

    #[test]
    fn without_the_refineries_the_prices_are_as_good_as_ever() {
        let (uex, mut feed) = FakeUex::start();
        uex.reply_with("refineries_yields", 503, "", "down");
        let start = SystemTime::now();
        let (update, wait) = settle(&mut feed, start);
        assert_eq!((update.status, wait), (UexStatus::Ready, minutes(1)));
        assert_eq!(update.data.as_ref().unwrap().prices.len(), 1);
        assert_eq!(gold(update), None);
        assert_eq!(uex.asked().len(), 4);

        // They are tried again ever later, and nothing else is.
        let mut now = start;
        let mut waits = Vec::new();
        for wait in [1, 2, 5, 10] {
            now += minutes(wait);
            let (update, wait) = settle(&mut feed, now);
            assert_eq!(update.status, UexStatus::Ready);
            assert!(update.data.is_none(), "nothing is new");
            assert_eq!(uex.asked(), ["refineries_yields"]);
            waits.push(wait);
        }
        // The last is 30 minutes, but the prices are due 12 minutes from now.
        assert_eq!(waits, [2, 5, 10, 12].map(minutes));
        now += minutes(12);
        let (update, wait) = settle(&mut feed, now);
        assert_eq!(uex.asked(), ["commodities_prices_all"], "the refineries aren't due yet");
        assert_eq!((update.status, wait), (UexStatus::Ready, minutes(18)));
        assert_eq!(update.data.unwrap().prices.len(), 1);

        // Back again.
        uex.reply("refineries_yields", YIELDS);
        let update = settle(&mut feed, now + minutes(18)).0;
        let known = [("MIC-L2", "Stanton", 9), ("Stanton Gateway", "Nyx", -3)];
        let known = known.map(|(place, system, bonus)| {
            Refinery { place: place.into(), system: system.into(), bonus: Some(bonus) }
        });
        assert_eq!(gold(update), Some(known.to_vec()));

        // What was fetched stays when the next day brings nothing.
        uex.reply_with("refineries_yields", 503, "", "");
        let update = settle(&mut feed, now + minutes(25 * 60)).0;
        assert_eq!((update.status, gold(update)), (UexStatus::Ready, Some(known.to_vec())));
    }

    /// One request at a time, and none that will most likely fail.
    #[test]
    fn the_refineries_wait_for_the_prices() {
        let (uex, mut feed) = FakeUex::start();
        uex.reply_with("commodities_prices_all", 503, "", "");
        let update = settle(&mut feed, SystemTime::now()).0;
        assert_eq!(update.status, UexStatus::Failed(Failure::UexError));
        assert_eq!(uex.asked(), ["commodities_prices_all"]);
    }

    /// The limit is on all requests together.
    #[test]
    fn if_the_refineries_are_too_many_requests_everything_waits() {
        let (uex, mut feed) = FakeUex::start();
        uex.reply_with("refineries_yields", 429, "retry-after: 7200\r\n", "");
        let (update, wait) = settle(&mut feed, SystemTime::now());
        // The prices are held back as well, so the page has to say why.
        let limited = UexStatus::Failed(Failure::RateLimited);
        assert_eq!((update.status, wait), (limited, minutes(120)));
        assert_eq!(update.data.unwrap().prices.len(), 1);

        // A pause that ends before the prices are due harms nobody.
        let (uex, mut feed) = FakeUex::start();
        uex.reply_with("refineries_yields", 429, "retry-after: 600\r\n", "");
        let (update, wait) = settle(&mut feed, SystemTime::now());
        assert_eq!((update.status, wait), (UexStatus::Ready, minutes(10)));
    }

    #[test]
    fn a_clock_set_back_only_means_fetching_again() {
        let (uex, mut feed) = FakeUex::start();
        let start = SystemTime::now();
        settle(&mut feed, start);
        uex.asked();
        let (update, wait) = settle(&mut feed, start - minutes(300));
        assert_eq!((update.status, wait), (UexStatus::Ready, minutes(30)));
        assert_eq!(uex.asked().len(), 4);
    }

    #[test]
    fn a_corrected_key_is_noticed() {
        let key = std::cell::RefCell::new(Some("wrong".to_string()));
        let mut feed = Feed::new("http://127.0.0.1:1", || key.borrow().clone());
        settle(&mut feed, SystemTime::now());
        let soon = Duration::ZERO;
        assert!(!feed.may_try_again(soon));
        *key.borrow_mut() = Some("right".to_string());
        assert!(feed.may_try_again(soon));
        *key.borrow_mut() = None;
        assert!(feed.may_try_again(soon), "taken away, so the page has to say so");
        assert_eq!(settle(&mut feed, SystemTime::now()).0.status, UexStatus::NoKey);
        assert!(!feed.may_try_again(soon));
    }

    #[test]
    fn another_key_does_not_end_a_pause_that_uex_has_asked_for() {
        for list in ["commodities_prices_all", "refineries_yields"] {
            let (uex, feed) = FakeUex::start();
            let key = std::cell::RefCell::new(Some(KEY.to_string()));
            let mut feed = Feed::new(feed.client.base, || key.borrow().clone());
            uex.reply_with(list, 429, "retry-after: 600\r\n", "");
            settle(&mut feed, SystemTime::now());
            let known = key.take();
            assert!(!feed.may_try_again(minutes(9)), "{list}");
            assert!(feed.may_try_again(minutes(10)), "{list}");
            // The next attempt begins anew.
            uex.reply(list, if list == "refineries_yields" { YIELDS } else { PRICES });
            key.replace(known);
            settle(&mut feed, SystemTime::now() + minutes(600));
            key.take();
            assert!(feed.may_try_again(Duration::ZERO), "{list}");
        }
    }

    #[test]
    fn an_error_dressed_as_a_success_doesnt_replace_good_data() {
        for body in [
            r#"{"status":"error","http_code":500,"message":"oops","data":[]}"#,
            r#"{"status":"ok","data":[]}"#,
            r#"{"status":"ok","data":null}"#,
            r#"{"status":"ok","data":[{"id_terminal":"not a number"}]}"#,
            "<html>",
        ] {
            let (uex, mut feed) = FakeUex::start();
            let start = SystemTime::now();
            settle(&mut feed, start);
            uex.reply("commodities_prices_all", body);
            let (update, wait) = settle(&mut feed, start + minutes(30));
            assert_eq!(update.status, UexStatus::Failed(Failure::UexError), "{body}");
            assert!(update.data.is_none(), "{body}");
            assert_eq!((wait, feed.prices.rows.len()), (minutes(1), 2), "{body}");
        }
    }

    #[test]
    fn the_reason_for_a_failure_is_told_apart() {
        let cases = [
            (401, "", "", Failure::KeyRejected, 30),
            (403, "", r#"{"status":"forbidden"}"#, Failure::KeyRejected, 30),
            (200, "", r#"{"status":"error","http_code":401}"#, Failure::KeyRejected, 30),
            (403, "", "<html>", Failure::Blocked, 1),
            (403, "cf-mitigated: challenge\r\n", "", Failure::Blocked, 1),
            (429, "retry-after: 600\r\n", "", Failure::RateLimited, 10),
            (429, "retry-after: 604800\r\n", "", Failure::RateLimited, 6 * 60),
            (500, "", "", Failure::UexError, 1),
        ];
        for (code, headers, body, failure, wait) in cases {
            let (uex, mut feed) = FakeUex::start();
            uex.reply_with("commodities_prices_all", code, headers, body);
            let (update, waited) = settle(&mut feed, SystemTime::now());
            assert_eq!((update.status, waited), (UexStatus::Failed(failure), minutes(wait)));
            assert_eq!(uex.asked().len(), 1, "the rest isn't asked for");
        }
        let mut nobody = Feed::new("http://127.0.0.1:1", || Some(KEY.to_string()));
        let (update, _) = nobody.step(SystemTime::now());
        assert_eq!(update.status, UexStatus::Failed(Failure::NoConnection));
        let mut garbled = Feed::new("http://127.0.0.1:1", || Some("a\u{1}b".to_string()));
        let (update, _) = garbled.step(SystemTime::now());
        assert_eq!(update.status, UexStatus::Failed(Failure::KeyRejected));
    }

    #[test]
    fn an_error_message_never_shows_the_key() {
        let (uex, mut feed) = FakeUex::start();
        let body = r#"{"status":"test-key","message":"bad key test-key"}"#;
        uex.reply_with("commodities_prices_all", 401, "", body);
        let error = feed.fetch(KEY, SystemTime::now()).unwrap_err().to_string();
        assert!(error.contains("bad key ***") && !error.contains(KEY), "{error}");
    }

    #[test]
    fn without_a_key_nothing_is_asked_until_there_is_one() {
        let mut feed = Feed::new("http://127.0.0.1:1", || None);
        let (update, wait) = settle(&mut feed, SystemTime::now());
        assert_eq!((update.status, wait), (UexStatus::NoKey, KEY_POLL));
    }

    #[test]
    fn a_bad_row_costs_only_itself() {
        let rows = |bad: usize, good: usize| {
            let bad = std::iter::repeat_n(serde_json::json!({"id": "x"}), bad);
            let good = std::iter::repeat_n(serde_json::json!({"id": 1, "code": null}), good);
            parse_rows::<Terminal>(bad.chain(good).collect()).map(|rows| rows.len())
        };
        assert_eq!(rows(1, 20), Ok(20));
        assert!(rows(5, 20).unwrap_err().contains("5 of 25"));
    }
}
