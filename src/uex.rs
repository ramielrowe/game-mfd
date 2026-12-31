//! UEX Corp trade data.
//!
//! [uexcorp.space](https://uexcorp.space) publishes Star Citizen trade data:
//! terminals, commodities, and every terminal's buy and sell prices. This module
//! owns:
//!
//! 1. the serde data model ([`Terminal`], [`Commodity`], [`CommodityPricesAll`],
//!    [`RefineryYield`]), the joined [`TerminalCommodity`], and the [`Refineries`];
//! 2. [`feed`], which keeps the data up to date in the background;
//! 3. the [`UexData`] that the results land in, and
//!    [`UexData::best_prices`], which the tables in [`crate::trade`] are made from.
//!
//! It needs an API key in the [`settings`](crate::settings); without one there is no data and
//! [`UexStatus::NoKey`] says so.

use std::collections::{BTreeSet, HashMap, HashSet};
#[cfg(any(test, feature = "rehearsal"))]
use std::ffi::OsString;
use std::sync::Arc;
use std::thread;
use std::time::SystemTime;

use crossbeam_channel::{Receiver, Sender, TryRecvError, unbounded};
use serde::Deserialize;

pub mod feed;

pub use feed::{Failure, UexStatus};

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

/// What one refinery makes of one ore, compared with what is usual.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RefineryYield {
    /// The ore as it is mined, not what it is refined into.
    pub id_commodity: i64,
    pub id_terminal: i64,
    /// More than usual, or less if negative. UEX's documentation names no unit.
    #[serde(deserialize_with = "de_flex_string")]
    pub value: String,
    /// `Refinement Processing - Pyro Gateway (Stanton)`
    pub terminal_name: String,
    pub star_system_name: String,
}

impl RefineryYield {
    /// `None` if there is no number. A 0 is one.
    fn bonus(&self) -> Option<i64> {
        self.value.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v.round() as i64)
    }

    /// The place, without what is the same for all and without the star system.
    fn place(&self) -> &str {
        let name = self.terminal_name.trim();
        let place = match name.split_once(" - ") {
            Some((kind, place)) if kind.starts_with("Refinement") => place,
            _ => name,
        };
        place.strip_suffix(&format!(" ({})", self.star_system_name)).unwrap_or(place)
    }
}

/// For flags that a missing field must not turn off.
fn yes() -> i64 {
    1
}

/// A tradeable commodity (ore, gas, manufactured good, …).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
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

/// A price row joined with its commodity and (when known) terminal —
/// the unit the filter pipeline and the commodity table operate on.
#[derive(Debug, Clone)]
pub struct TerminalCommodity {
    pub prices: CommodityPricesAll,
    pub commodity: Commodity,
    pub terminal: Option<Terminal>,
}

impl TerminalCommodity {
    /// SCU for sale here, 0 if UEX doesn't know.
    pub fn stock(&self) -> i64 {
        parse_price(&self.prices.scu_buy)
    }

    /// SCU wanted here, 0 if UEX doesn't know.
    pub fn demand(&self) -> i64 {
        parse_price(&self.prices.scu_sell)
    }

    /// Sell price in aUEC, 0 when the terminal reports no price.
    pub fn sell_price(&self) -> i64 {
        parse_price(&self.prices.price_sell)
    }

    /// Buy price in aUEC, 0 when the terminal reports no price.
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
        matches!(self.prices.status_buy, 2..=7) && self.buy_price() > 0
    }

    /// Whether a player can sell this here now: priced, and the terminal isn't
    /// full, which UEX calls "no demand" (7).
    pub fn can_sell(&self) -> bool {
        matches!(self.prices.status_sell, 1..=6) && self.sell_price() > 0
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
/// rest of this module treats a missing price.
fn parse_price(s: &str) -> i64 {
    s.trim().parse::<f64>().map(|v| v as i64).unwrap_or(0)
}

/// Each ore that is linked to what it is refined into, by their ids.
///
/// An ore is raw, can be refined and is linked to what it is refined into, though
/// either of the two can carry the link.
fn ore_links(commodities: &[Commodity]) -> Vec<(i64, i64)> {
    let scrap = |c: &Commodity| c.kind.eq_ignore_ascii_case("scrap");
    let ores: HashMap<i64, i64> = commodities
        .iter()
        .filter(|c| c.is_raw != 0 && c.is_refinable != 0 && !scrap(c))
        .map(|c| (c.id, c.id_parent))
        .collect();
    let mut links = Vec::new();
    for refined in commodities.iter().filter(|c| c.is_raw == 0 && !scrap(c)) {
        let linked = |(ore, parent): (&i64, &i64)| {
            (refined.id_parent == *ore || *parent == refined.id).then_some((*ore, refined.id))
        };
        links.extend(ores.iter().filter_map(linked));
    }
    links
}

/// Corrects the flags that say what is mined, by the [`ore_links`].
///
/// UEX sets `is_mineral` on only some of the ores, and `is_refined` not on all
/// that are refined: Stileron and Riccite are missing from the first, Ouratite
/// from both.
fn mark_ores(commodities: &mut [Commodity]) {
    let links = ore_links(commodities);
    let refined: HashSet<i64> = links.iter().map(|(_, refined)| *refined).collect();
    let mined: HashSet<i64> = links.iter().flat_map(|(ore, refined)| [*ore, *refined]).collect();
    for c in commodities {
        c.is_refined_ore = refined.contains(&c.id);
        if c.is_refined_ore {
            c.is_refined = 1;
        }
        if mined.contains(&c.id) {
            c.is_mineral = 1;
        }
    }
}

/// Puts each price row together with its commodity and terminal. Rows for an
/// unknown commodity or a closed terminal are left out.
fn join(
    prices: &[CommodityPricesAll],
    terminals: &[Terminal],
    commodities: &[Commodity],
) -> Vec<TerminalCommodity> {
    let mut commodities = commodities.to_vec();
    mark_ores(&mut commodities);
    // UEX's own flag misses some that terminals have a current price for.
    let sold: HashSet<&str> = prices
        .iter()
        .filter(|price| parse_price(&price.price_buy) > 0)
        .map(|price| price.commodity_name.as_str())
        .collect();
    for commodity in &mut commodities {
        if sold.contains(commodity.name.as_str()) {
            commodity.is_buyable = 1;
        }
    }
    let terminals: HashMap<i64, &Terminal> = terminals.iter().map(|t| (t.id, t)).collect();
    let commodities: HashMap<&str, &Commodity> =
        commodities.iter().map(|c| (c.name.as_str(), c)).collect();
    prices
        .iter()
        .filter_map(|price| {
            let commodity = *commodities.get(price.commodity_name.as_str())?;
            let terminal = terminals.get(&price.id_terminal).copied();
            if terminal.is_some_and(|t| t.is_available == 0) {
                return None;
            }
            Some(TerminalCommodity {
                prices: price.clone(),
                commodity: commodity.clone(),
                terminal: terminal.cloned(),
            })
        })
        .collect()
}

/// A refinery, and what it makes of an ore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refinery {
    /// Without its star system, which some have in their name. There is a Pyro Gateway in
    /// Stanton and one in Nyx.
    pub place: String,
    pub system: String,
    /// How much more than usual, or less if negative. `None` if UEX doesn't know.
    pub bonus: Option<i64>,
}

impl Refinery {
    /// What tells it from the others.
    pub fn id(&self) -> String {
        format!("{}, {}", self.place, self.system)
    }

    /// The bonus with its sign, as it is more or less than usual. 0 is neither. A dash if
    /// it isn't known.
    pub fn signed(&self) -> String {
        match self.bonus {
            Some(bonus @ 1..) => format!("+{bonus}"),
            Some(bonus) => bonus.to_string(),
            None => "-".into(),
        }
    }

    /// Whether less than usual comes out there.
    pub fn is_poor(&self) -> bool {
        self.bonus.is_some_and(|bonus| bonus < 0)
    }

    /// Whether more than usual comes out there.
    pub fn is_good(&self) -> bool {
        self.bonus.is_some_and(|bonus| bonus > 0)
    }
}

/// What the refineries make of the ores, as far as UEX knows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Refineries {
    /// The place and star system of each, whatever is known about it.
    places: BTreeSet<(String, String)>,
    /// By the name of what the ore becomes.
    known: HashMap<String, Vec<Refinery>>,
}

impl Refineries {
    /// Puts the rows together. Those of a closed terminal are left out.
    fn new(yields: &[RefineryYield], terminals: &[Terminal], commodities: &[Commodity]) -> Self {
        let closed: HashSet<i64> =
            terminals.iter().filter(|t| t.is_available == 0).map(|t| t.id).collect();
        let names: HashMap<i64, &str> = commodities.iter().map(|c| (c.id, c.name.as_str())).collect();
        let links = ore_links(commodities);
        let mut refineries = Self::default();
        for row in yields.iter().filter(|row| !closed.contains(&row.id_terminal)) {
            refineries.add_place(row.place(), &row.star_system_name);
            let Some(bonus) = row.bonus() else { continue };
            for (_, refined) in links.iter().filter(|(ore, _)| *ore == row.id_commodity) {
                refineries.add(names[refined], row.place(), &row.star_system_name, bonus);
            }
        }
        refineries
    }

    fn add_place(&mut self, place: &str, system: &str) {
        self.places.insert((place.into(), system.into()));
    }

    /// Notes what a refinery makes of the ore that becomes `refined`. Should two ores
    /// become the same, the lower figure counts, so that it never promises too much.
    pub fn add(&mut self, refined: &str, place: &str, system: &str, bonus: i64) {
        self.add_place(place, system);
        let bonus = Some(bonus);
        let known = self.known.entry(refined.into()).or_default();
        match known.iter_mut().find(|it| (it.place.as_str(), it.system.as_str()) == (place, system)) {
            Some(it) => it.bonus = it.bonus.min(bonus),
            None => known.push(Refinery { place: place.into(), system: system.into(), bonus }),
        }
    }

    /// Every refinery that something is known about for what is `refined`, in no
    /// particular order.
    pub fn of(&self, refined: &str) -> &[Refinery] {
        self.known.get(refined).map_or(&[], Vec::as_slice)
    }

    /// The other refineries, about which nothing is known for what is `refined`.
    pub fn unknown_for(&self, refined: &str) -> impl Iterator<Item = Refinery> {
        let known = self.of(refined);
        let others = self.places.iter().filter(move |(place, system)| {
            !known.iter().any(|it| (&it.place, &it.system) == (place, system))
        });
        others.map(|(place, system)| Refinery {
            place: place.clone(),
            system: system.clone(),
            bonus: None,
        })
    }
}

// ---------------------------------------------------------------------------
// What to look for, and the best places for it.
// ---------------------------------------------------------------------------

/// Which terminal is the best one for a commodity.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggMode {
    /// Per commodity, keep the terminal with the highest sell price.
    #[default]
    BestSellPrice,
    /// Per commodity, keep the terminal with the lowest buy price.
    BestBuyPrice,
}

/// What to look for, for [`UexData::best_prices`]. A `None` field means "don't
/// filter on this"; `Some(true/false)` requires the flag set/clear.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommodityFilter {
    pub mineral: Option<bool>,
    pub harvestable: Option<bool>,
    pub raw: Option<bool>,
    pub refined: Option<bool>,
    pub illegal: Option<bool>,
    pub buyable: Option<bool>,
    pub star_system: Option<&'static str>,
    /// Planets to include or exclude. If any is included, only those pass;
    /// otherwise all but the excluded ones do.
    pub places: HashMap<&'static str, bool>,
    /// Only what is traded in boxes of this many SCU.
    pub container_size: Option<i64>,
    /// Only what ores are refined into.
    pub refined_ore: bool,
    /// Which terminal to pick for each commodity.
    pub agg: AggMode,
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
    /// Whether a player can sell, or buy, this here now.
    fn trades(self, tc: &TerminalCommodity) -> bool {
        match self {
            AggMode::BestSellPrice => tc.can_sell(),
            AggMode::BestBuyPrice => tc.can_buy(),
        }
    }

    /// The price that counts, in aUEC.
    pub fn price(self, tc: &TerminalCommodity) -> i64 {
        match self {
            AggMode::BestSellPrice => tc.sell_price(),
            AggMode::BestBuyPrice => tc.buy_price(),
        }
    }

    /// Sorts the best offer first. Of equal prices that is where stock is lowest,
    /// and so demand highest, when selling, and where most is in stock when
    /// buying. The name settles the rest, or the order would change with every
    /// refresh.
    fn rank(self, tc: &TerminalCommodity) -> (i64, i64, i64, &str) {
        let p = &tc.prices;
        let (price, level, scu) = match self {
            AggMode::BestSellPrice => (-tc.sell_price(), p.status_sell, -tc.demand()),
            AggMode::BestBuyPrice => (tc.buy_price(), -p.status_buy, -tc.stock()),
        };
        (price, level, scu, &p.terminal_name)
    }
}

impl CommodityFilter {
    /// Whether this kind of commodity is wanted.
    fn wants(&self, commodity: &Commodity) -> bool {
        // Where to buy is only ever about what can be bought.
        let buyable = self.buyable.filter(|_| self.agg == AggMode::BestSellPrice);
        commodity_flag_matches(commodity.is_mineral, self.mineral)
            && commodity_flag_matches(commodity.is_harvestable, self.harvestable)
            && commodity_flag_matches(commodity.is_raw, self.raw)
            && commodity_flag_matches(commodity.is_refined, self.refined)
            && commodity_flag_matches(commodity.is_illegal, self.illegal)
            && commodity_flag_matches(commodity.is_buyable, buyable)
            && (!self.refined_ore || commodity.is_refined_ore)
    }

    /// Whether the terminal is where the player wants to trade, in the boxes
    /// they want to trade in.
    fn covers(&self, tc: &TerminalCommodity) -> bool {
        terminal_str_matches(
            tc.terminal.as_ref().map(|t| t.star_system_name.as_str()),
            self.star_system,
        ) && self.container_size.is_none_or(|scu| tc.trades_boxes_of(scu))
            && in_places(tc, &self.places)
    }
}

/// The latest UEX data, joined. Empty until the first fetch is through.
#[derive(Default)]
pub struct UexData {
    pub terminal_commodities: Vec<TerminalCommodity>,
    /// `None` until they are fetched, which can fail while the prices are fine.
    pub refineries: Option<Arc<Refineries>>,
    /// When the prices were fetched.
    pub fetched: Option<SystemTime>,
    pub status: UexStatus,
}

impl UexData {
    /// The best terminal for each commodity among the rows that `filter` lets
    /// through, in no particular order.
    pub fn best_prices(&self, filter: &CommodityFilter) -> Vec<&TerminalCommodity> {
        let mut best: HashMap<&str, &TerminalCommodity> = HashMap::new();
        for tc in &self.terminal_commodities {
            // Leaves out what nobody trades right now.
            if !(filter.agg.trades(tc) && filter.wants(&tc.commodity) && filter.covers(tc)) {
                continue;
            }
            best.entry(&tc.commodity.name)
                .and_modify(|best| {
                    if filter.agg.rank(tc) < filter.agg.rank(best) {
                        *best = tc;
                    }
                })
                .or_insert(tc);
        }
        best.into_values().collect()
    }

    /// Everywhere that `filter` covers and that buys or sells `commodity`, as
    /// `agg` says, best offer first. What kind it is makes no difference.
    pub fn offers(
        &self,
        commodity: &str,
        filter: &CommodityFilter,
        agg: AggMode,
    ) -> Vec<&TerminalCommodity> {
        let mut offers: Vec<_> = self
            .terminal_commodities
            .iter()
            .filter(|tc| tc.commodity.name == commodity && agg.trades(tc) && filter.covers(tc))
            .collect();
        offers.sort_by_key(|tc| agg.rank(tc));
        offers
    }
}

/// Whether `places` lets the terminal's planet through. Levski's Delamar isn't a
/// planet to UEX, so without one the orbit counts. Only then: Pyro IV's orbit is
/// Pyro V.
fn in_places(tc: &TerminalCommodity, places: &HashMap<&'static str, bool>) -> bool {
    let at = tc.terminal.as_ref().and_then(|t| t.planet_name.as_ref().or(t.orbit_name.as_ref()));
    // Without a choice of its own, a place passes unless others are included.
    let chosen = at.and_then(|place| places.get(place.as_str())).copied();
    chosen.unwrap_or_else(|| !places.values().any(|&include| include))
}

// ---------------------------------------------------------------------------
// The way from the feed.
// ---------------------------------------------------------------------------

/// Starts the thread that fetches the prices. `key` is asked for the one that counts now.
///
/// A rehearsal never looks for the key, and never asks UEX. With `GAME_MFD_PRICES=<address>`
/// it gets the prices from there. Without that it is as if there were no key.
pub(crate) fn start(
    key: impl Fn() -> Option<String> + Send + 'static,
) -> Receiver<feed::Update> {
    let (tx, rx) = unbounded();
    #[cfg(feature = "rehearsal")]
    if let Some((base, key)) = rehearsed(|name| std::env::var_os(name)) {
        run(feed::Feed::new(base, move || key.clone()), tx);
        return rx;
    }
    run(feed::Feed::new(feed::API_BASE, key), tx);
    rx
}

/// Where a rehearsal gets the prices from, and with which key. `None` if this is no rehearsal.
#[cfg(any(test, feature = "rehearsal"))]
fn rehearsed(variable: impl Fn(&str) -> Option<OsString>) -> Option<(String, Option<String>)> {
    if let Some(base) = variable("GAME_MFD_PRICES") {
        let base = base.into_string().expect("GAME_MFD_PRICES is an address");
        return Some((base, Some("rehearsal".into())));
    }
    let is_one = |name: &&str| variable(name).is_some();
    let names = ["GAME_MFD_PANELS", "GAME_MFD_SCREENS"];
    names.iter().any(is_one).then(|| (String::new(), None))
}

fn run<K: Fn() -> Option<String> + Send + 'static>(feed: feed::Feed<K>, tx: Sender<feed::Update>) {
    let thread = thread::Builder::new().name("uex".into());
    thread.spawn(move || feed.run(&tx)).expect("spawn uex thread");
}

impl UexData {
    /// Takes in what the UEX thread has sent. Whether anything is new, which can be the
    /// status alone.
    pub(crate) fn receive(&mut self, updates: &Receiver<feed::Update>) -> bool {
        let mut new = false;
        loop {
            let status = match updates.try_recv() {
                Ok(update) => {
                    if let Some(fetched) = update.data {
                        self.terminal_commodities = fetched.prices;
                        self.refineries = fetched.refineries;
                        self.fetched = Some(fetched.fetched);
                        new = true;
                    }
                    update.status
                }
                Err(TryRecvError::Empty) => return new,
                // The thread only ends by a panic, which has been logged.
                Err(TryRecvError::Disconnected) => UexStatus::Failed(Failure::UexError),
            };
            if self.status != status {
                self.status = status;
                new = true;
            } else if updates.is_empty() {
                return new;
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::bench::{Bench, MfdId, Part};
    use crate::f16::formats::Formats;
    use crate::f16::{CurrentPage, Page, PageId, PageRegistry};
    use crate::trade::{Age, Panel};
    pub(crate) use feed::Update as NewPrices;

    /// All of `uex`, as the thread sends it after a fetch.
    pub(crate) fn news(uex: UexData) -> NewPrices {
        let UexData { terminal_commodities: prices, refineries, fetched, status } = uex;
        let fetched = fetched.unwrap();
        NewPrices { data: Some(feed::Fetched { prices, refineries, fetched }), status }
    }

    /// It could begin in the project folder, where the real key is.
    #[test]
    fn a_rehearsal_has_neither_the_key_nor_the_address_of_uex() {
        let with = |set: &[&str]| rehearsed(|name| set.contains(&name).then(|| "there".into()));
        assert_eq!(with(&[]), None);
        for name in ["GAME_MFD_PANELS", "GAME_MFD_SCREENS"] {
            let (base, key) = with(&[name]).unwrap();
            assert_eq!((base.as_str(), &key), ("", &None));
            // Without a key the feed asks nobody.
            let (update, _) = feed::Feed::new(base, move || key.clone()).step(SystemTime::now());
            assert_eq!(update.status, UexStatus::NoKey);
            let prices = Some(("there".to_string(), Some("rehearsal".to_string())));
            assert_eq!(with(&[name, "GAME_MFD_PRICES"]), prices);
        }
    }

    /// Two MFDs with the prices, and the parts that bring them there.
    fn two_with_prices() -> (Bench, [MfdId; 2]) {
        let mut app = Bench::new(PageRegistry::default(), &[Part::Prices, Part::Lists]);
        let page = CurrentPage::Registered(PageId::ROOT);
        let mfds =
            [1, 2].map(|i| app.add_mfd(i, page, Page::new(), Formats::default(), None));
        // The lists are new themselves in the first frame.
        app.update().feed(news(crate::samples::prices())).update();
        (app, mfds)
    }

    #[test]
    fn what_the_feed_sends_reaches_the_lists_of_every_mfd_at_once() {
        let (mut app, mfds) = two_with_prices();
        let names = |app: &Bench| {
            mfds.map(|mfd| {
                let goods = app.trade(mfd).list(Panel::Goods).unwrap();
                goods.offers().iter().map(|offer| offer.name.clone()).collect::<Vec<_>>()
            })
        };
        let [first, second] = names(&app);
        assert!(first.len() > 9 && first == second);
        let mut fewer = crate::samples::prices();
        fewer.terminal_commodities.retain(|tc| tc.commodity.name == first[0]);
        app.feed(news(fewer)).update();
        assert_eq!(names(&app), [&first[..1]; 2]);
        // The status alone, too.
        let limited = UexStatus::Failed(Failure::RateLimited);
        app.feed(NewPrices { data: None, status: limited }).update();
        assert_eq!(mfds.map(|mfd| app.trade(mfd).status), [limited; 2]);
    }

    /// FETCHED 3 MIN AGO may not stand still until the next prices.
    #[test]
    fn the_age_of_the_prices_goes_on_without_new_ones() {
        let (mut app, mfds) = two_with_prices();
        let now = Some(Age::Minutes(3));
        assert_eq!(mfds.map(|mfd| app.trade(mfd).age), [now; 2]);
        // As if it had been filled in some time ago.
        for mfd in mfds {
            app.trade_mut(mfd).age = Some(Age::Minutes(2));
        }
        app.update();
        assert_eq!(mfds.map(|mfd| app.trade(mfd).age), [now; 2]);
    }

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
            commodity: Commodity { name: "Gold".into(), ..Default::default() },
            terminal: None,
        }
    }

    fn best(rows: Vec<TerminalCommodity>, agg: AggMode) -> Option<String> {
        let data = UexData { terminal_commodities: rows, ..Default::default() };
        let filter = CommodityFilter { agg, ..Default::default() };
        data.best_prices(&filter).first().map(|tc| tc.prices.terminal_name.clone())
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
    fn offers_are_one_commoditys_open_ones_best_first_whatever_its_kind() {
        let mut other = row("other", (1, 7), (99, 1));
        other.commodity.name = "Silver".into();
        let rows = vec![
            row("dear", (30, 7), (10, 1)),
            row("sold out", (10, 1), (30, 7)),
            other,
            row("cheap", (20, 7), (20, 1)),
        ];
        let data = UexData { terminal_commodities: rows, ..Default::default() };
        let names = |filter: &CommodityFilter, agg| -> Vec<_> {
            let offers = data.offers("Gold", filter, agg);
            offers.iter().map(|tc| tc.prices.terminal_name.clone()).collect()
        };
        let filter = CommodityFilter { illegal: Some(true), ..Default::default() };
        assert_eq!(names(&filter, AggMode::BestBuyPrice), ["cheap", "dear"]);
        assert_eq!(names(&filter, AggMode::BestSellPrice), ["cheap", "dear"]);
        let boxes = CommodityFilter { container_size: Some(8), ..Default::default() };
        assert!(names(&boxes, AggMode::BestBuyPrice).is_empty());
    }

    #[test]
    fn a_current_price_counts_for_more_than_the_buyable_flag() {
        let gold = Commodity { name: "Gold".into(), ..Default::default() };
        let rows = join(&[row("x", (5, 7), (0, 0)).prices], &[], &[gold]);
        assert_eq!((rows[0].commodity.is_buyable, rows[0].can_buy()), (1, true));
    }

    #[test]
    fn updates_replace_only_what_they_bring_and_a_dead_thread_shows() {
        let mut app = Bench::new(PageRegistry::default(), &[Part::Prices]);
        let now = SystemTime::now();
        let failed = UexStatus::Failed(Failure::NoConnection);
        let tx = app.prices.take().unwrap();
        let send = |data, status| tx.send(NewPrices { data, status }).unwrap();
        let prices = vec![row("x", (0, 0), (0, 0))];
        let refineries = Some(Arc::default());
        send(Some(feed::Fetched { prices, refineries, fetched: now }), UexStatus::Ready);
        send(None, failed);
        let state = |app: &mut Bench| {
            let data = app.update().uex();
            (data.terminal_commodities.len(), data.fetched, data.status)
        };
        assert_eq!(state(&mut app), (1, Some(now), failed));
        assert!(app.uex().refineries.is_some());
        drop(tx);
        assert_eq!(state(&mut app), (1, Some(now), UexStatus::Failed(Failure::UexError)));
        assert_eq!(state(&mut app).0, 1);
    }

    #[test]
    fn places_are_planets_or_orbits_and_included_ones_rule() {
        let at = |planet: Option<&str>, orbit: &str| {
            let (planet_name, orbit_name) = (planet.map(Into::into), Some(orbit.into()));
            let terminal = Some(Terminal { planet_name, orbit_name, ..Default::default() });
            TerminalCommodity { terminal, ..row("x", (0, 0), (0, 0)) }
        };
        let (hurston, delamar) = (at(Some("Hurston"), "Hurston"), at(None, "Delamar"));
        let through = |places: &[(&'static str, bool)]| {
            let places = places.iter().copied().collect();
            [&hurston, &delamar].map(|tc| in_places(tc, &places))
        };
        assert_eq!(through(&[]), [true, true]);
        assert_eq!(through(&[("Delamar", true)]), [false, true]);
        assert_eq!(through(&[("Delamar", false)]), [true, false]);
        assert_eq!(through(&[("Hurston", false), ("Delamar", true)]), [false, true]);
        assert_eq!(through(&[("Hurston", false), ("Bloom", true)]), [false, false]);
        let pyro_iv = at(Some("Pyro IV"), "Pyro V");
        assert!(!in_places(&pyro_iv, &[("Pyro V", true)].into()));
        assert!(in_places(&pyro_iv, &[("Pyro V", false)].into()));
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
        assert_eq!(ids(|c| c.is_refined == 1), [1, 3]);
        assert_eq!(ids(|c| c.is_mineral == 1), [1, 2, 3, 4]);
    }

    /// Rows as UEX sent them, without the fields that nothing here reads.
    const YIELDS: &str = r#"[
        {"id_commodity":14,"id_terminal":244,"value":12,
        "terminal_name":"Refinement Processing - MIC-L5","star_system_name":"Stanton"},
        {"id_commodity":14,"id_terminal":788,"value":8,
        "terminal_name":"Refinement Center - Levski","star_system_name":"Nyx"},
        {"id_commodity":34,"id_terminal":254,"value":-6,
        "terminal_name":"Refinement Processing - Pyro Gateway (Stanton)","star_system_name":"Stanton"},
        {"id_commodity":34,"id_terminal":775,"value":-3,
        "terminal_name":"Refinement Center - Pyro Gateway (Nyx)","star_system_name":"Nyx"},
        {"id_commodity":125,"id_terminal":788,"value":10,
        "terminal_name":"Refinement Center - Levski","star_system_name":"Nyx"}]"#;

    fn yields() -> Vec<RefineryYield> {
        serde_json::from_str(YIELDS).unwrap()
    }

    /// Bexalite's raw form names what it becomes. Gold names its ore.
    fn ores() -> [Commodity; 4] {
        let ore = |id, id_parent, name: &str| Commodity {
            id,
            id_parent,
            name: name.into(),
            is_raw: 1,
            is_refinable: 1,
            ..Default::default()
        };
        let refined = |ore| Commodity { is_raw: 0, is_refinable: 0, ..ore };
        [
            ore(14, 15, "Bexalite (Raw)"),
            refined(ore(15, 0, "Bexalite")),
            ore(34, 0, "Gold (Ore)"),
            refined(ore(33, 34, "Gold")),
        ]
    }

    /// Place, star system and bonus of each refinery for what is `refined`.
    fn known<'a>(all: &'a Refineries, refined: &str) -> Vec<(&'a str, &'a str, i64)> {
        let it = all.of(refined).iter();
        it.map(|r| (r.place.as_str(), r.system.as_str(), r.bonus.unwrap())).collect()
    }

    #[test]
    fn refineries_are_linked_to_what_the_ore_becomes() {
        let all = Refineries::new(&yields(), &[], &ores());
        assert_eq!(known(&all, "Bexalite"), [("MIC-L5", "Stanton", 12), ("Levski", "Nyx", 8)]);
        let gold = [("Pyro Gateway", "Stanton", -6), ("Pyro Gateway", "Nyx", -3)];
        assert_eq!(known(&all, "Gold"), gold);
        // Nothing is noted for the ore itself, nor for ice, which isn't in the list.
        assert!(all.of("Gold (Ore)").is_empty());
        assert_eq!(all.known.len(), 2);
    }

    #[test]
    fn a_closed_refinery_is_left_out() {
        let closed = Terminal { id: 788, is_available: 0, ..Default::default() };
        let open = Terminal { id: 244, is_available: 1, ..Default::default() };
        let all = Refineries::new(&yields(), &[closed, open], &ores());
        assert_eq!(known(&all, "Bexalite"), [("MIC-L5", "Stanton", 12)]);
    }

    /// A 0 says that the refinery is as good as usual. Nothing says nothing.
    #[test]
    fn a_zero_is_known_and_a_gap_is_not() {
        let bonus = |value: serde_json::Value| {
            let row = serde_json::json!({"id_commodity": 34, "value": value, "terminal_name": "X"});
            let row: RefineryYield = serde_json::from_value(row).unwrap();
            Refineries::new(&[row], &[], &ores()).of("Gold").first().and_then(|it| it.bonus)
        };
        assert_eq!(bonus(0.into()), Some(0));
        assert_eq!(bonus("-5".into()), Some(-5));
        assert_eq!(bonus(2.6.into()), Some(3));
        assert_eq!([serde_json::Value::Null, "".into(), "?".into()].map(bonus), [None; 3]);
        let none: RefineryYield = serde_json::from_str("{}").unwrap();
        assert_eq!(none.bonus(), None);
    }

    #[test]
    fn a_refinery_is_named_by_its_place_alone() {
        let place = |name: &str, system: &str| {
            let (terminal_name, star_system_name) = (name.into(), system.into());
            RefineryYield { terminal_name, star_system_name, ..Default::default() }.place().to_string()
        };
        assert_eq!(place("Refinement Center - Checkmate", "Pyro"), "Checkmate");
        assert_eq!(place("Refinement Processing - Nyx Gateway (Pyro)", "Pyro"), "Nyx Gateway");
        // Whatever else UEX may call one stays whole.
        assert_eq!(place("Refinery - Shubin (Deep)", "Stanton"), "Refinery - Shubin (Deep)");
    }

    #[test]
    fn of_two_ores_that_become_the_same_the_lower_figure_counts() {
        let mut all = Refineries::default();
        for bonus in [4, -2, 7] {
            all.add("Gold", "Levski", "Nyx", bonus);
        }
        assert_eq!(known(&all, "Gold"), [("Levski", "Nyx", -2)]);
    }
}
