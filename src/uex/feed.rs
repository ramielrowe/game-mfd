//! Keeps the UEX data up to date, on a thread of its own.
//!
//! Each list is fetched again only once UEX's own cache time for it is over, and
//! a failure never throws away what was fetched before. After a failure the
//! next try comes soon, then ever later, so a UEX outage isn't made worse.

use std::error::Error;
use std::fmt;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crossbeam_channel::Sender;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tracing::{info, warn};

use super::{Commodity, CommodityPricesAll, Terminal, TerminalCommodity, join};

/// API base; every endpoint is `{API_BASE}/{name}/`.
pub const API_BASE: &str = "https://api.uexcorp.space/2.0";

/// How long each list stays good: the `max-age` that UEX sends with it.
const PRICES_KEEP: Duration = Duration::from_secs(30 * 60);
const COMMODITIES_KEEP: Duration = Duration::from_secs(60 * 60);
const TERMINALS_KEEP: Duration = Duration::from_secs(12 * 60 * 60);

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

/// How often to look for another key while there is none or it doesn't work.
const KEY_POLL: Duration = Duration::from_secs(10);

/// Per-request timeout, so a hung connection can't stop the updates.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// `api.uexcorp.space` sits behind Cloudflare, which answers clients that don't
/// look like a browser with a challenge page instead of data.
const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Where the bearer token is read from, in order. The crate can run from its own
/// directory or from the one below the repo root.
const KEY_FILE_CANDIDATES: &[&str] = &["uexkeys.txt", "../uexkeys.txt"];

/// The first non-empty line of the first key file that has one.
pub fn key_from_file() -> Option<String> {
    KEY_FILE_CANDIDATES
        .iter()
        .find_map(|path| parse_key(&std::fs::read_to_string(path).ok()?))
}

fn parse_key(contents: &str) -> Option<String> {
    // Some Windows editors start a file with a byte order mark.
    let contents = contents.trim_start_matches('\u{feff}');
    contents.lines().map(str::trim).find(|line| !line.is_empty()).map(str::to_string)
}

/// Whether the data is current and, if not, why.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UexStatus {
    /// There is no key file.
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
    /// The joined rows and when their prices were fetched, if any list is new.
    pub data: Option<(Vec<TerminalCommodity>, SystemTime)>,
    pub status: UexStatus,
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
    /// Failed attempts since the last good one.
    failures: usize,
    /// Whether fetched lists have yet to be passed on.
    pending: bool,
    /// The key of the last attempt.
    used: Option<String>,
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
            failures: 0,
            pending: false,
            used: None,
        }
    }

    /// Brings the data up to date. Returns the outcome and how long to wait
    /// before the next call.
    pub fn step(&mut self, now: SystemTime) -> (Update, Duration) {
        self.used = (self.key)();
        let Some(key) = self.used.clone() else {
            return (Update { data: None, status: UexStatus::NoKey }, KEY_POLL);
        };
        let result = self.fetch(&key, now);
        // New prices are worth having even if another list is an old one.
        let complete = !self.terminals.rows.is_empty() && !self.commodities.rows.is_empty();
        let data = (self.pending && complete).then(|| {
            self.pending = false;
            let rows = join(&self.prices.rows, &self.terminals.rows, &self.commodities.rows);
            info!("UEX: {} prices", rows.len());
            (rows, self.prices.fetched.unwrap_or(now))
        });
        match result {
            Ok(()) => {
                self.failures = 0;
                let next = [
                    self.prices.good_for(now),
                    self.terminals.good_for(now),
                    self.commodities.good_for(now),
                ];
                let wait = next.into_iter().min().unwrap_or_default().max(SLACK);
                (Update { data, status: UexStatus::Ready }, wait)
            }
            Err(e) => {
                let step = self.failures.min(RETRY_AFTER.len() - 1);
                self.failures += 1;
                // Asking again soon won't make a rejected key any better.
                let wait = match e.failure {
                    Failure::KeyRejected => RETRY_AFTER[RETRY_AFTER.len() - 1],
                    _ => RETRY_AFTER[step].max(e.retry_after.unwrap_or_default().min(MAX_RETRY_AFTER)),
                };
                warn!("UEX: update failed, next try in {} min. {e}", wait.as_secs() / 60);
                (Update { data, status: UexStatus::Failed(e.failure) }, wait)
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
            // Another key may be what it takes, so don't make the pilot wait.
            let fixable =
                matches!(update.status, UexStatus::NoKey | UexStatus::Failed(Failure::KeyRejected));
            if updates.send(update).is_err() {
                return;
            }
            sleep(wait, || fixable && self.has_new_key());
        }
    }

    fn has_new_key(&self) -> bool {
        let key = (self.key)();
        key.is_some() && key != self.used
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
    const COMMODITIES: &str = r#"{"status":"ok","data":[{"id":1,"name":"Gold","is_sellable":1}]}"#;

    fn minutes(n: u64) -> Duration {
        Duration::from_secs(n * 60)
    }

    #[test]
    fn each_list_is_fetched_again_only_when_its_time_is_over() {
        let (uex, mut feed) = FakeUex::start();
        let start = SystemTime::now();
        let (update, wait) = feed.step(start);
        assert_eq!((update.status, wait), (UexStatus::Ready, minutes(30)));
        let (rows, fetched) = update.data.unwrap();
        assert_eq!(fetched, start);
        let shops: Vec<_> = rows.iter().map(|r| r.prices.terminal_name.as_str()).collect();
        assert_eq!(shops, ["A"], "not the closed one");
        assert_eq!(uex.asked(), ["commodities_prices_all", "terminals", "commodities"]);

        feed.step(start + minutes(30));
        assert_eq!(uex.asked(), ["commodities_prices_all"]);
        feed.step(start + minutes(60));
        assert_eq!(uex.asked(), ["commodities_prices_all", "commodities"]);
        feed.step(start + minutes(12 * 60));
        assert_eq!(uex.asked().len(), 3);
    }

    #[test]
    fn after_a_failure_only_what_is_missing_is_retried_and_ever_later() {
        let (uex, mut feed) = FakeUex::start();
        uex.reply_with("terminals", 503, "", "down");
        let mut now = SystemTime::now();
        let mut waits = Vec::new();
        for _ in 0..6 {
            let (update, wait) = feed.step(now);
            assert_eq!(update.status, UexStatus::Failed(Failure::UexError));
            assert!(update.data.is_none());
            waits.push(wait.as_secs() / 60);
            now += Duration::from_secs(1);
        }
        assert_eq!(waits, [1, 2, 5, 10, 30, 30]);
        assert_eq!(uex.asked().iter().filter(|name| *name == "commodities_prices_all").count(), 1);

        uex.reply("terminals", TERMINALS);
        let (update, wait) = feed.step(now);
        // The prices were fetched on the first attempt, 6 seconds ago.
        assert_eq!((update.data.unwrap().0.len(), wait), (1, minutes(30) - Duration::from_secs(6)));
        assert_eq!(uex.asked(), ["terminals", "commodities"]);
    }

    #[test]
    fn new_prices_get_through_while_another_list_is_down() {
        let (uex, mut feed) = FakeUex::start();
        let start = SystemTime::now();
        feed.step(start);
        uex.reply_with("commodities", 503, "", "");
        let later = start + minutes(60);
        let (update, _) = feed.step(later);
        assert_eq!(update.status, UexStatus::Failed(Failure::UexError));
        assert_eq!(update.data.map(|(rows, at)| (rows.len(), at)), Some((1, later)));

        // Back again 18 minutes on: the prices are due 12 minutes after that.
        uex.reply("commodities", COMMODITIES);
        assert_eq!(feed.step(later + minutes(18)).1, minutes(12));
    }

    #[test]
    fn a_clock_set_back_only_means_fetching_again() {
        let (uex, mut feed) = FakeUex::start();
        let start = SystemTime::now();
        feed.step(start);
        uex.asked();
        let (update, wait) = feed.step(start - minutes(300));
        assert_eq!((update.status, wait), (UexStatus::Ready, minutes(30)));
        assert_eq!(uex.asked().len(), 3);
    }

    #[test]
    fn a_corrected_key_is_noticed() {
        let key = std::cell::RefCell::new(Some("wrong".to_string()));
        let mut feed = Feed::new("http://127.0.0.1:1", || key.borrow().clone());
        feed.step(SystemTime::now());
        assert!(!feed.has_new_key());
        *key.borrow_mut() = None;
        assert!(!feed.has_new_key(), "the file may be half saved");
        *key.borrow_mut() = Some("right".to_string());
        assert!(feed.has_new_key());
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
            feed.step(start);
            uex.reply("commodities_prices_all", body);
            let (update, wait) = feed.step(start + minutes(30));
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
            let (update, waited) = feed.step(SystemTime::now());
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
        let (update, wait) = feed.step(SystemTime::now());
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

    #[test]
    fn the_key_is_the_first_line_with_anything_on_it() {
        assert_eq!(parse_key("\u{feff}abc\r\n").as_deref(), Some("abc"));
        assert_eq!(parse_key("\n  \n abc \ndef\n").as_deref(), Some("abc"));
        assert_eq!(parse_key("\n"), None);
    }
}
