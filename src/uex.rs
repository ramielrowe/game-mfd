//! UEX Corp API client — the Rust port of `extdata/uex.py`.
//!
//! [uexcorp.space](https://uexcorp.space) publishes Star Citizen trade data:
//! terminals, commodities, planets, and a flat list of every terminal's buy/
//! sell prices. The commodity pages (todo-10) show a filtered, aggregated view
//! of that data, so this module owns three things:
//!
//! 1. the serde data model ([`Terminal`], [`Commodity`], [`Planet`],
//!    [`CommodityPricesAll`]) and the joined [`TerminalCommodity`];
//! 2. [`UexClient`] — blocking HTTP against `api.uexcorp.space/2.0`, with an
//!    offline mode so the app runs with no API key and no network;
//! 3. [`UexPlugin`] — a 30-minute background refresh whose results land in the
//!    [`UexData`] resource, plus [`UexData::filter_terminal_commodities`], the
//!    filter/group/reduce pipeline the pages query.
//!
//! The refresh is driven from the Bevy `Update` schedule (the per-frame tick
//! established by todo-02); the actual HTTP runs on a one-shot background
//! thread so a slow request never stalls a frame, mirroring the WinWing HID
//! read threads in [`crate::winwing`].
//!
//! Online mode is selected purely by the presence of `uexkeys.txt` (repo root
//! or crate dir, first line = bearer token). With no key file the client is
//! offline and every endpoint returns an empty list — the Rust equivalent of
//! the Python `NoOpUEXClient`, which is what `main.py` runs by default.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use bevy::prelude::*;
use crossbeam_channel::{Receiver, Sender, unbounded};
use serde::Deserialize;
use tracing::{info, warn};

/// API base; every endpoint is `{API_BASE}/{name}/`.
const API_BASE: &str = "https://api.uexcorp.space/2.0";

/// How often the background refresh re-pulls the API. Matches the
/// `timedelta(minutes=30)` passed to `PriceMonitor` in the Python `main.py`.
const REFRESH_INTERVAL: Duration = Duration::from_secs(30 * 60);

/// Per-request timeout so a hung connection cannot leak a refresh thread.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// `api.uexcorp.space` sits behind Cloudflare, which 403s requests that look
/// like bots. reqwest sends *no* `User-Agent` at all unless one is set, and an
/// absent UA trips Cloudflare's Browser Integrity Check — so we send a normal
/// browser string. (The Python client got through only because `requests`
/// sends `python-requests/x.y` by default.)
const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Candidate locations for the bearer-token file, tried in order. The crate
/// runs from `game-mfd/`, so the repo root (`../`) is checked too — that is
/// where the Python `main.py` reads `uexkeys.txt` from.
const KEY_FILE_CANDIDATES: &[&str] = &["uexkeys.txt", "../uexkeys.txt"];

// ---------------------------------------------------------------------------
// Data model — serde ports of the TypedDicts in `extdata/uex.py`.
// ---------------------------------------------------------------------------
//
// Every struct is `#[serde(default)]`: the UEX payloads are wide and evolve,
// and we only need a slice of each row, so unknown fields are ignored and
// missing ones fall back to defaults rather than failing the whole parse.

/// One trading terminal (a shop, station, or outpost that buys/sells cargo).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Terminal {
    pub id: i64,
    pub id_star_system: i64,
    pub id_planet: i64,
    pub id_orbit: i64,
    pub id_moon: i64,
    pub name: String,
    pub nickname: String,
    pub code: String,
    pub r#type: String,
    /// Largest container the terminal handles, in SCU. 0 when not known.
    pub max_container_size: i64,
    /// 0 for a terminal that has closed.
    #[serde(default = "yes")]
    pub is_available: i64,
    pub is_visible: i64,
    pub star_system_name: String,
    pub planet_name: Option<String>,
    pub orbit_name: Option<String>,
    pub moon_name: Option<String>,
    pub space_station_name: Option<String>,
    pub outpost_name: Option<String>,
    pub city_name: Option<String>,
}

/// A buy/sell price row for one commodity at one terminal.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CommodityPricesAll {
    pub id: i64,
    pub id_commodity: i64,
    pub id_terminal: i64,
    /// Prices and SCU figures arrive as quoted strings (occasionally numbers);
    /// [`de_flex_string`] normalises both to `String`, parsed on demand by
    /// [`parse_price`].
    #[serde(deserialize_with = "de_flex_string")]
    pub price_buy: String,
    #[serde(deserialize_with = "de_flex_string")]
    pub price_sell: String,
    #[serde(deserialize_with = "de_flex_string")]
    pub scu_buy: String,
    #[serde(deserialize_with = "de_flex_string")]
    pub scu_sell: String,
    /// How full the terminal's stock is, from 1 (empty) to 7 (full), on the side
    /// where players buy and where they sell. 0 = not traded there. See
    /// [`TerminalCommodity::can_buy`] and [`TerminalCommodity::can_sell`]; the
    /// API lists the levels under `commodities_status`.
    pub status_buy: i64,
    pub status_sell: i64,
    /// The box sizes this commodity is traded in here, in SCU: `1,2,4,8`.
    pub container_sizes: String,
    pub commodity_name: String,
    pub terminal_name: String,
}

/// For flags that a missing field must not turn off.
fn yes() -> i64 {
    1
}

/// A tradeable commodity (ore, gas, manufactured good, …).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Commodity {
    pub id: i64,
    pub id_parent: i64,
    pub name: String,
    pub code: String,
    pub kind: String,
    pub weight_scu: f64,
    pub is_available: i64,
    pub is_visible: i64,
    pub is_raw: i64,
    pub is_refined: i64,
    pub is_refinable: i64,
    pub is_mineral: i64,
    pub is_harvestable: i64,
    pub is_buyable: i64,
    pub is_sellable: i64,
    pub is_illegal: i64,
    pub is_fuel: i64,
    /// What an ore is refined into. Worked out from the links between
    /// commodities, see [`mark_ores`].
    #[serde(skip)]
    pub is_refined_ore: bool,
}

/// A planet — used only to attribute a terminal to a place for the planet
/// filter on the commodity config page.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Planet {
    pub id: i64,
    pub id_star_system: i64,
    pub name: String,
    pub code: String,
    pub is_available: i64,
    pub is_visible: i64,
    pub star_system_name: String,
}

/// A price row joined with its commodity and (when known) terminal + planet —
/// the unit the filter pipeline and the commodity table operate on.
#[derive(Debug, Clone)]
pub struct TerminalCommodity {
    pub prices: CommodityPricesAll,
    pub commodity: Commodity,
    pub terminal: Option<Terminal>,
    pub planet: Option<Planet>,
}

impl TerminalCommodity {
    /// Sell price in aUEC, parsed from the (string) UEX field; 0 when the
    /// terminal reports no price. See [`parse_price`].
    pub fn sell_price(&self) -> i64 {
        parse_price(&self.prices.price_sell)
    }

    /// Buy price in aUEC, parsed from the (string) UEX field; 0 when the
    /// terminal reports no price. See [`parse_price`].
    pub fn buy_price(&self) -> i64 {
        parse_price(&self.prices.price_buy)
    }

    /// Whether this is traded here in boxes of `scu`.
    fn trades_boxes_of(&self, scu: i64) -> bool {
        let sizes = self.prices.container_sizes.trim();
        if sizes.is_empty() {
            return self.terminal.as_ref().is_some_and(|t| t.max_container_size >= scu);
        }
        sizes.split(',').any(|size| size.trim().parse() == Ok(scu))
    }

    /// Whether a player can buy this here now: priced, and not out of stock (1).
    pub fn can_buy(&self) -> bool {
        self.commodity.is_buyable != 0
            && matches!(self.prices.status_buy, 2..=7)
            && self.buy_price() > 0
    }

    /// Whether a player can sell this here now: priced, and the terminal isn't
    /// full, which UEX calls "no demand" (7).
    pub fn can_sell(&self) -> bool {
        self.commodity.is_sellable != 0
            && matches!(self.prices.status_sell, 1..=6)
            && self.sell_price() > 0
    }
}

/// Deserialize a value that may be a JSON string, number, or null into an
/// owned `String`. UEX is inconsistent about quoting its numeric columns;
/// normalising here keeps every downstream price parse uniform.
fn de_flex_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    use serde::de::Error;
    match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => Ok(s),
        serde_json::Value::Number(n) => Ok(n.to_string()),
        serde_json::Value::Null => Ok(String::new()),
        other => Err(D::Error::custom(format!("expected string or number, got {other}"))),
    }
}

/// Parse a UEX price/SCU string to an integer. Empty or malformed values
/// (an idle terminal often reports `""`) collapse to 0, matching how the
/// reducers below treat a missing price.
fn parse_price(s: &str) -> i64 {
    s.trim().parse::<f64>().map(|v| v as i64).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// HTTP client.
// ---------------------------------------------------------------------------

/// The `{ "data": [ ... ] }` envelope every UEX endpoint wraps its rows in.
#[derive(Deserialize)]
struct ApiEnvelope<T> {
    data: Vec<T>,
}

/// UEX HTTP client. In offline mode every endpoint returns an empty `Vec` so
/// the rest of the app — refresh thread, filter pipeline, pages — runs an
/// identical code path with no API key and no network access.
pub struct UexClient {
    /// Bearer token; `None` puts the client in offline mode.
    api_key: Option<String>,
    http: reqwest::blocking::Client,
}

impl UexClient {
    /// Builds a client, choosing online vs offline by whether a `uexkeys.txt`
    /// is found (see [`KEY_FILE_CANDIDATES`]). The token is the file's first
    /// non-empty line, matching the Python `main.py` key load.
    pub fn from_key_file() -> Self {
        let api_key = KEY_FILE_CANDIDATES.iter().find_map(|path| {
            let contents = std::fs::read_to_string(path).ok()?;
            let key = contents.lines().next()?.trim().to_string();
            if key.is_empty() {
                return None;
            }
            info!("UEX: API key loaded from {path} — online mode.");
            Some(key)
        });
        if api_key.is_none() {
            info!("UEX: no uexkeys.txt found — offline mode (empty data).");
        }
        Self::with_key(api_key)
    }

    /// Builds a client with an explicit key (`Some` = online, `None` = offline).
    pub fn with_key(api_key: Option<String>) -> Self {
        // A browser-like `User-Agent` plus an explicit `Accept` keep Cloudflare
        // from 403-ing the request before it ever reaches the UEX API.
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::ACCEPT,
            reqwest::header::HeaderValue::from_static("application/json"),
        );
        let http = reqwest::blocking::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .user_agent(USER_AGENT)
            .default_headers(headers)
            .build()
            .unwrap_or_default();
        Self { api_key, http }
    }

    /// True when a key is set and requests will actually hit the network.
    pub fn is_online(&self) -> bool {
        self.api_key.is_some()
    }

    /// GETs `{API_BASE}/{endpoint}/` and returns its `data` array. Offline, or
    /// on any HTTP/parse error, returns `Err` — the caller keeps prior data.
    fn get<T: serde::de::DeserializeOwned>(&self, endpoint: &str) -> Result<Vec<T>, String> {
        let Some(key) = &self.api_key else {
            return Ok(Vec::new());
        };
        let url = format!("{API_BASE}/{endpoint}/");
        let resp = self
            .http
            .get(&url)
            .bearer_auth(key)
            .send()
            .map_err(|e| format!("GET {url}: {e}"))?
            .error_for_status()
            .map_err(|e| format!("GET {url}: {e}"))?;
        let envelope: ApiEnvelope<T> = resp
            .json()
            .map_err(|e| format!("decode {url}: {e}"))?;
        Ok(envelope.data)
    }

    pub fn commodities_prices_all(&self) -> Result<Vec<CommodityPricesAll>, String> {
        self.get("commodities_prices_all")
    }

    pub fn terminals(&self) -> Result<Vec<Terminal>, String> {
        self.get("terminals")
    }

    pub fn commodities(&self) -> Result<Vec<Commodity>, String> {
        self.get("commodities")
    }

    pub fn planets(&self) -> Result<Vec<Planet>, String> {
        self.get("planets")
    }
}

// ---------------------------------------------------------------------------
// Refresh — fetch all four endpoints and join them.
// ---------------------------------------------------------------------------

/// The product of one refresh: every price row joined to its commodity and
/// (when resolvable) terminal + planet, plus the best sell price per
/// commodity name. This is what gets handed to [`UexData`].
struct UexSnapshot {
    terminal_commodities: Vec<TerminalCommodity>,
    best_prices: HashMap<String, i64>,
}

/// Corrects the flags that say what is mined.
///
/// UEX sets `is_mineral` on only some of the ores, and `is_refined` not on all
/// that are refined: Stileron and Riccite are missing from the first, Ouratite
/// from both. What does hold is that an ore is raw, can be refined and is linked
/// to what it is refined into, though either of the two can carry the link.
fn mark_ores(commodities: &mut [Commodity]) {
    let scrap = |c: &Commodity| c.kind.eq_ignore_ascii_case("scrap");
    let ores: HashMap<i64, i64> = commodities
        .iter()
        .filter(|c| c.is_raw != 0 && c.is_refinable != 0 && !scrap(c))
        .map(|c| (c.id, c.id_parent))
        .collect();
    let refined: HashSet<i64> = commodities
        .iter()
        .filter(|c| c.is_raw == 0 && !scrap(c))
        .filter(|c| ores.contains_key(&c.id_parent) || ores.values().any(|p| *p == c.id))
        .map(|c| c.id)
        .collect();
    let mined: HashSet<i64> = commodities
        .iter()
        .filter(|c| refined.contains(&c.id))
        .map(|c| c.id_parent)
        .chain(ores.iter().filter(|(_, parent)| refined.contains(parent)).map(|(id, _)| *id))
        .chain(refined.iter().copied())
        .filter(|id| ores.contains_key(id) || refined.contains(id))
        .collect();
    for c in commodities {
        c.is_refined_ore = refined.contains(&c.id);
        if mined.contains(&c.id) {
            c.is_mineral = 1;
        }
    }
}

/// Pulls all four endpoints and performs the join — the Rust equivalent of
/// `PriceMonitor.update`. Runs on a background thread; never touches Bevy.
fn refresh(client: &UexClient) -> Result<UexSnapshot, String> {
    let prices = client.commodities_prices_all()?;
    let terminals = client.terminals()?;
    let mut commodities = client.commodities()?;
    mark_ores(&mut commodities);
    let planets = client.planets()?;

    // Index for the join: terminals/planets by id, commodities by name (the
    // price rows carry `commodity_name`, not `id_commodity`, as the join key).
    let terminals_by_id: HashMap<i64, &Terminal> =
        terminals.iter().map(|t| (t.id, t)).collect();
    let planets_by_id: HashMap<i64, &Planet> =
        planets.iter().map(|p| (p.id, p)).collect();
    let commodities_by_name: HashMap<&str, &Commodity> =
        commodities.iter().map(|c| (c.name.as_str(), c)).collect();

    let mut terminal_commodities = Vec::with_capacity(prices.len());
    let mut best_prices: HashMap<String, i64> = HashMap::new();
    for price in prices {
        // The Python join indexes `commodities[commodity_name]` directly and
        // would `KeyError` on an unknown commodity; we skip the row instead.
        let Some(commodity) = commodities_by_name.get(price.commodity_name.as_str()) else {
            continue;
        };
        let terminal = terminals_by_id.get(&price.id_terminal).map(|t| (*t).clone());
        if terminal.as_ref().is_some_and(|t| t.is_available == 0) {
            continue;
        }
        let planet = terminal
            .as_ref()
            .and_then(|t| planets_by_id.get(&t.id_planet))
            .map(|p| (*p).clone());

        let sell = parse_price(&price.price_sell);
        best_prices
            .entry(price.commodity_name.clone())
            .and_modify(|best| *best = (*best).max(sell))
            .or_insert(sell);

        terminal_commodities.push(TerminalCommodity {
            prices: price,
            commodity: (*commodity).clone(),
            terminal,
            planet,
        });
    }

    Ok(UexSnapshot { terminal_commodities, best_prices })
}

// ---------------------------------------------------------------------------
// Filter / group / reduce pipeline.
// ---------------------------------------------------------------------------

/// Which best-price aggregation to apply after filtering. Each variant pairs
/// the fixed "group by commodity name" grouper with one reducer — the two
/// `*PriceAgg` classes in `mfd_pages/star_citizen/config.py`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggMode {
    /// Per commodity, keep the terminal with the highest sell price.
    BestSellPrice,
    /// Per commodity, keep the terminal with the lowest buy price.
    BestBuyPrice,
}

/// Filter criteria for [`UexData::filter_terminal_commodities`] — the keyword
/// arguments of the Python `filter_terminal_commodities`. A `None` field means
/// "don't filter on this"; `Some(true/false)` requires the flag set/clear.
///
/// `PartialEq` lets the commodity page (todo-10) memo the last-applied filter
/// and skip rebuilding its table on frames where no filter button changed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommodityFilter {
    pub mineral: Option<bool>,
    pub harvestable: Option<bool>,
    pub raw: Option<bool>,
    pub refined: Option<bool>,
    pub illegal: Option<bool>,
    pub buyable: Option<bool>,
    pub sellable: Option<bool>,
    pub star_system_name: Option<String>,
    /// Per-planet include/exclude map. If any value is `true` the filter is in
    /// include mode (only listed-true planets pass); otherwise it is exclude
    /// mode (listed-false planets are dropped, everything else passes).
    pub planet_names: Option<HashMap<String, bool>>,
    /// Only what is traded in boxes of this many SCU.
    pub container_size: Option<i64>,
    /// Only what ores are refined into.
    pub refined_ore: bool,
    /// Optional post-filter aggregation; `None` returns every matching row.
    pub agg: Option<AggMode>,
}

/// `commodity.is_<flag> == (1 if want else 0)` — or pass when `want` is None.
fn commodity_flag_matches(value: i64, want: Option<bool>) -> bool {
    match want {
        None => true,
        Some(want) => value == i64::from(want),
    }
}

/// Mirrors the Python `terminal_str_filter`: a wanted string with no terminal
/// to test fails; no wanted string always passes.
fn terminal_str_matches(actual: Option<&str>, want: Option<&str>) -> bool {
    match (want, actual) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(want), Some(actual)) => actual == want,
    }
}

impl AggMode {
    /// Reduces one commodity group to its best row, or `None` if no row in the
    /// group is actually tradeable — the Python `reduce_tc_by_best_*_price`.
    fn reduce<'a>(&self, group: &[&'a TerminalCommodity]) -> Option<&'a TerminalCommodity> {
        match self {
            AggMode::BestSellPrice => group
                .iter()
                .filter(|tc| tc.can_sell())
                // Of equal prices, where stock is lowest and so demand highest.
                .min_by_key(|tc| {
                    let p = &tc.prices;
                    (Reverse(tc.sell_price()), p.status_sell, Reverse(parse_price(&p.scu_sell)), &p.terminal_name)
                })
                .copied(),
            AggMode::BestBuyPrice => group
                .iter()
                .filter(|tc| tc.can_buy())
                // Of equal prices, where most is in stock.
                .min_by_key(|tc| {
                    let p = &tc.prices;
                    let stock = (p.status_buy, parse_price(&p.scu_buy));
                    (tc.buy_price(), Reverse(stock), &p.terminal_name)
                })
                .copied(),
        }
    }
}

/// Bevy resource holding the latest joined UEX data. The commodity pages
/// (todo-10) read it; until then it is populated but unused. Empty until the
/// first refresh completes (and stays empty in offline mode).
#[derive(Resource, Default)]
pub struct UexData {
    pub terminal_commodities: Vec<TerminalCommodity>,
    /// Highest sell price seen per commodity name across all terminals.
    pub best_prices: HashMap<String, i64>,
    /// Seconds since app start at the last successful refresh; `None` until
    /// one completes.
    pub last_refreshed: Option<Duration>,
}

impl UexData {
    /// Highest known sell price for `commodity_name`, or 0 if unseen — the
    /// Python `PriceMonitor.get_best_price`.
    pub fn best_price(&self, commodity_name: &str) -> i64 {
        self.best_prices.get(commodity_name).copied().unwrap_or(0)
    }

    /// Filters (and optionally aggregates) the joined rows — the port of
    /// `PriceMonitor.filter_terminal_commodities`. Returns borrows into
    /// `self`; callers format them into table rows.
    pub fn filter_terminal_commodities(&self, filter: &CommodityFilter) -> Vec<&TerminalCommodity> {
        let matches = |tc: &TerminalCommodity| -> bool {
            commodity_flag_matches(tc.commodity.is_mineral, filter.mineral)
                && commodity_flag_matches(tc.commodity.is_harvestable, filter.harvestable)
                && commodity_flag_matches(tc.commodity.is_raw, filter.raw)
                && commodity_flag_matches(tc.commodity.is_refined, filter.refined)
                && commodity_flag_matches(tc.commodity.is_illegal, filter.illegal)
                && commodity_flag_matches(tc.commodity.is_buyable, filter.buyable)
                && commodity_flag_matches(tc.commodity.is_sellable, filter.sellable)
                && terminal_str_matches(
                    tc.terminal.as_ref().map(|t| t.star_system_name.as_str()),
                    filter.star_system_name.as_deref(),
                )
                && filter.container_size.is_none_or(|scu| tc.trades_boxes_of(scu))
                && (!filter.refined_ore || tc.commodity.is_refined_ore)
                && self.planet_matches(tc, filter.planet_names.as_ref())
        };

        let filtered: Vec<&TerminalCommodity> =
            self.terminal_commodities.iter().filter(|tc| matches(tc)).collect();

        match filter.agg {
            None => filtered,
            Some(agg) => {
                // Group by commodity name, then reduce each group to its best
                // row, dropping groups with no tradeable row.
                let mut groups: HashMap<&str, Vec<&TerminalCommodity>> = HashMap::new();
                for tc in filtered {
                    groups.entry(tc.commodity.name.as_str()).or_default().push(tc);
                }
                groups
                    .values()
                    .filter_map(|group| agg.reduce(group))
                    .collect()
            }
        }
    }

    /// Port of the Python `planet_filter` include/exclude logic.
    fn planet_matches(
        &self,
        tc: &TerminalCommodity,
        planet_names: Option<&HashMap<String, bool>>,
    ) -> bool {
        let Some(planet_names) = planet_names else { return true };
        let planet_name = tc.planet.as_ref().map(|p| p.name.as_str());
        if planet_names.values().any(|&v| v) {
            // Include mode: only planets explicitly set true pass.
            match planet_name {
                None => false,
                Some(name) => planet_names.get(name).copied().unwrap_or(false),
            }
        } else {
            // Exclude mode: planets explicitly set false are dropped.
            match planet_name {
                None => true,
                Some(name) => planet_names.get(name).copied().unwrap_or(true),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Bevy plugin — timer-driven background refresh.
// ---------------------------------------------------------------------------

/// One refresh outcome travelling from a worker thread back to the main one.
type RefreshResult = Result<UexSnapshot, String>;

/// Internal resource holding the refresh machinery: the shared client, the
/// 30-minute timer, and the channel a worker thread reports back through.
#[derive(Resource)]
struct UexRefresher {
    client: Arc<UexClient>,
    timer: Timer,
    /// False until the very first refresh has been kicked off — that one
    /// fires immediately rather than waiting a full interval.
    started: bool,
    /// True while a worker thread is running; prevents overlapping refreshes.
    in_flight: bool,
    tx: Sender<RefreshResult>,
    rx: Receiver<RefreshResult>,
}

/// Loads the UEX client and runs the periodic background refresh.
pub struct UexPlugin;

impl Plugin for UexPlugin {
    fn build(&self, app: &mut App) {
        let (tx, rx) = unbounded();
        app.init_resource::<UexData>()
            .insert_resource(UexRefresher {
                client: Arc::new(UexClient::from_key_file()),
                timer: Timer::new(REFRESH_INTERVAL, TimerMode::Repeating),
                started: false,
                in_flight: false,
                tx,
                rx,
            })
            .add_systems(Update, tick_uex_refresh);
    }
}

/// Per-frame: apply any finished refresh, then start a new one when due.
///
/// The refresh cadence is driven from this `Update` system — the per-frame
/// tick todo-02 set up — while the HTTP itself runs on a detached worker
/// thread so a slow API call never blocks rendering.
fn tick_uex_refresh(
    time: Res<Time>,
    mut refresher: ResMut<UexRefresher>,
    mut data: ResMut<UexData>,
) {
    // Drain any completed refresh into the shared data resource.
    while let Ok(result) = refresher.rx.try_recv() {
        refresher.in_flight = false;
        match result {
            Ok(snapshot) => {
                let rows = snapshot.terminal_commodities.len();
                data.terminal_commodities = snapshot.terminal_commodities;
                data.best_prices = snapshot.best_prices;
                data.last_refreshed = Some(time.elapsed());
                info!("UEX: refresh complete — {rows} terminal-commodity rows.");
            }
            Err(e) => warn!("UEX: refresh failed, keeping previous data — {e}"),
        }
    }

    // Kick off the first refresh immediately; later ones when the timer fires.
    let due = !refresher.started || refresher.timer.tick(time.delta()).just_finished();
    if due && !refresher.in_flight {
        refresher.started = true;
        refresher.in_flight = true;
        let client = Arc::clone(&refresher.client);
        let tx = refresher.tx.clone();
        thread::Builder::new()
            .name("uex-refresh".into())
            .spawn(move || {
                // The receiver lives for the whole app, so a send failure
                // here is impossible in practice; ignore it regardless.
                let _ = tx.send(refresh(&client));
            })
            .expect("spawn uex-refresh thread");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One terminal's row, in the shape the API sends.
    fn row(terminal: &str, buy: (i64, i64), sell: (i64, i64)) -> TerminalCommodity {
        let prices = serde_json::json!({
            "commodity_name": "Gold",
            "terminal_name": terminal,
            "price_buy": buy.0,
            "status_buy": buy.1,
            "price_sell": sell.0,
            "status_sell": sell.1,
        });
        TerminalCommodity {
            prices: serde_json::from_value(prices).unwrap(),
            commodity: Commodity {
                name: "Gold".into(),
                is_buyable: 1,
                is_sellable: 1,
                ..Default::default()
            },
            terminal: None,
            planet: None,
        }
    }

    fn best(rows: Vec<TerminalCommodity>, agg: AggMode) -> Option<String> {
        let data = UexData { terminal_commodities: rows, ..Default::default() };
        let filter = CommodityFilter { agg: Some(agg), ..Default::default() };
        data.filter_terminal_commodities(&filter).first().map(|tc| tc.prices.terminal_name.clone())
    }

    #[test]
    fn the_best_buy_is_the_cheapest_in_stock() {
        let none = (0, 0);
        let rows = vec![
            row("empty", (10, 1), none),
            row("unpriced", (0, 7), none),
            row("full", (30, 7), none),
            row("low", (20, 2), none),
            row("only buys", none, (5, 1)),
        ];
        assert_eq!(best(rows, AggMode::BestBuyPrice).as_deref(), Some("low"));
        assert_eq!(best(vec![row("empty", (10, 1), none)], AggMode::BestBuyPrice), None);
    }

    #[test]
    fn the_best_sale_is_the_dearest_with_demand() {
        let none = (0, 0);
        let rows = vec![
            row("no demand", none, (40, 7)),
            row("nearly full", none, (30, 6)),
            row("empty", none, (20, 1)),
        ];
        assert_eq!(best(rows, AggMode::BestSellPrice).as_deref(), Some("nearly full"));
        assert_eq!(best(vec![row("no demand", none, (40, 7))], AggMode::BestSellPrice), None);
    }

    /// Otherwise the table changes with every refresh for no reason.
    #[test]
    fn of_equal_prices_the_better_stocked_or_emptier_terminal_wins_in_any_order() {
        let none = (0, 0);
        let mut buy = vec![row("a", (9, 3), none), row("b", (9, 6), none), row("c", (9, 6), none)];
        let mut sell = vec![row("a", none, (9, 4)), row("c", none, (9, 1)), row("b", none, (9, 1))];
        for _ in 0..3 {
            assert_eq!(best(buy.clone(), AggMode::BestBuyPrice).as_deref(), Some("b"));
            assert_eq!(best(sell.clone(), AggMode::BestSellPrice).as_deref(), Some("b"));
            buy.rotate_left(1);
            sell.rotate_left(1);
        }
    }

    #[test]
    fn a_box_size_is_checked_for_the_commodity_not_the_terminal() {
        let terminal = Terminal { max_container_size: 32, ..Default::default() };
        let with = |sizes: &str| {
            let mut tc = row("x", (1, 7), (0, 0));
            tc.prices.container_sizes = sizes.into();
            TerminalCommodity { terminal: Some(terminal.clone()), ..tc }
        };
        assert!(with("1,2,4,8,16").trades_boxes_of(16));
        assert!(!with("1,2,4,8,16").trades_boxes_of(32));
        assert!(!with("8,16").trades_boxes_of(1), "1 isn't part of 16");
        assert!(with("").trades_boxes_of(32), "not listed: go by the terminal");
    }

    #[test]
    fn ores_are_known_by_their_links_whichever_end_has_them() {
        let commodity = |id, id_parent, raw: bool, kind: &str| Commodity {
            id,
            id_parent,
            is_raw: raw.into(),
            is_refinable: raw.into(),
            kind: kind.into(),
            ..Default::default()
        };
        let mut all = [
            commodity(1, 0, false, "Mineral"),
            commodity(2, 1, true, "Man-made"),
            commodity(3, 4, false, "Metal"),
            commodity(4, 0, true, "Metal"),
            commodity(5, 0, false, "Scrap"),
            commodity(6, 5, true, "Scrap"),
            commodity(7, 0, false, "Food"),
        ];
        mark_ores(&mut all);
        let ids = |test: fn(&Commodity) -> bool| -> Vec<i64> {
            all.iter().filter(|c| test(c)).map(|c| c.id).collect()
        };
        assert_eq!(ids(|c| c.is_refined_ore), [1, 3]);
        assert_eq!(ids(|c| c.is_mineral == 1), [1, 2, 3, 4]);
    }
}
