//! The price tables and the filters behind them.
//!
//! The pages are shared between MFDs, but what is looked up isn't: one MFD can
//! show where to buy while the other shows where to sell. So each MFD window has
//! a [`Trade`] of its own, which SWAP hands over together with the page.

use std::cmp::Reverse;
use std::time::Duration;

use bevy::prelude::*;

use crate::settings::ColorClass;
use crate::table::{Cell, Table};
use crate::uex::{AggMode, CommodityFilter, Failure, TerminalCommodity, UexData, UexStatus};

/// Column widths in characters: commodity, terminal, star system, SCU, price.
const GOODS_COLUMNS: [usize; 5] = [16, 15, 1, 5, 7];
/// The same without the SCU.
const ORE_COLUMNS: [usize; 4] = [13, 15, 1, 7];
/// The most that fits between the button labels, with the text around the table.
const ROWS: usize = 16;
/// Sell price below which an ore renders in the secondary (rather than
/// highlight) colour.
const ORE_HIGHLIGHT_THRESHOLD: i64 = 8000;

/// The box sizes to choose from, in SCU, after "any".
const SIZES: [i64; 7] = [32, 24, 16, 8, 4, 2, 1];
/// The star systems to choose from, after "all", as UEX names them.
const SYSTEMS: [&str; 3] = ["Stanton", "Pyro", "Nyx"];

/// Which of the tables a page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableId {
    /// What refined ores sell for.
    Ore,
    /// What the filters select.
    Goods,
}

/// A button that works on the filters of the MFD it is pressed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterKey {
    Mineral,
    Refined,
    Raw,
    Harvest,
    Illegal,
    Buyable,
    /// A planet, or an orbit that counts as one, as UEX names it.
    Place(&'static str),
    Size,
    System,
    Price,
    Reset,
}

/// How a filter button looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterFace {
    pub label: String,
    pub setting: Setting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// Not filtered on, or a plain command.
    Unset,
    /// Only these are shown.
    Only,
    /// These are left out.
    Not,
    /// The label names the choice.
    Named,
}

/// The filters and tables of one MFD window.
#[derive(Component, Debug, Clone)]
pub struct Trade {
    filter: CommodityFilter,
    goods: Table,
    ore: Table,
    /// Whether the filters have changed since the tables were filled.
    stale: bool,
    /// What is wrong with the updates, if anything.
    alert: Option<&'static str>,
    /// How old the prices are. `None` if there are none yet.
    age: Option<String>,
}

/// A table with the text around it.
pub struct TableView<'a> {
    pub table: &'a Table,
    /// Above: what is looked up.
    pub title: String,
    /// Below: what is wrong, how old the prices are, and which page this is.
    pub alert: Option<&'static str>,
    pub age: Option<&'a str>,
    pub page: Option<String>,
    /// In the middle, if the table is empty: why.
    pub empty: Option<&'static str>,
}

impl Default for Trade {
    fn default() -> Self {
        Self {
            filter: CommodityFilter::default(),
            // The full width: this page has no buttons at the sides.
            goods: Table::new(10.0, GOODS_COLUMNS.into(), 1, Some(ROWS)).at(16.0, 86.0),
            // Clear of the buttons on the left.
            ore: Table::new(10.0, ORE_COLUMNS.into(), 1, Some(ROWS)).at(118.0, 86.0),
            stale: true,
            alert: None,
            age: None,
        }
    }
}

/// Unset, then only these, then all but these.
fn next(choice: Option<bool>) -> Option<bool> {
    match choice {
        None => Some(true),
        Some(true) => Some(false),
        Some(false) => None,
    }
}

/// The choice after `current`, going round by way of `None`.
fn next_of<T: Copy + PartialEq>(choices: &[T], current: Option<T>) -> Option<T> {
    match current {
        None => choices.first().copied(),
        Some(current) => choices.iter().copied().skip_while(|c| *c != current).nth(1),
    }
}

impl Trade {
    pub fn table(&self, id: TableId) -> &Table {
        match id {
            TableId::Ore => &self.ore,
            TableId::Goods => &self.goods,
        }
    }

    pub fn view(&self, id: TableId) -> TableView<'_> {
        let table = self.table(id);
        let pages = format!("PG {}/{}", table.current_page() + 1, table.page_count());
        let title = match id {
            TableId::Ore => "REFINED ORE  BEST SELL".into(),
            TableId::Goods => title(&self.filter),
        };
        TableView {
            table,
            title,
            alert: self.alert.filter(|_| self.age.is_some()),
            age: self.age.as_deref(),
            page: (!table.is_empty()).then_some(pages),
            empty: table.is_empty().then(|| match self.age {
                Some(_) => "NO MATCHES",
                None => self.alert.unwrap_or("LOADING"),
            }),
        }
    }

    pub(crate) fn table_mut(&mut self, id: TableId) -> &mut Table {
        match id {
            TableId::Ore => &mut self.ore,
            TableId::Goods => &mut self.goods,
        }
    }

    /// Turns `pages` pages on, or back if negative.
    pub fn scroll(&mut self, id: TableId, pages: i32) {
        self.table_mut(id).scroll(pages);
    }

    pub fn press(&mut self, key: FilterKey) {
        if self.face(key).is_none() {
            return;
        }
        let filter = &mut self.filter;
        match key {
            FilterKey::Mineral => filter.mineral = next(filter.mineral),
            FilterKey::Refined => filter.refined = next(filter.refined),
            FilterKey::Raw => filter.raw = next(filter.raw),
            FilterKey::Harvest => filter.harvestable = next(filter.harvestable),
            FilterKey::Illegal => filter.illegal = next(filter.illegal),
            FilterKey::Buyable => filter.buyable = next(filter.buyable),
            FilterKey::Place(place) => {
                match next(filter.places.remove(place)) {
                    Some(include) => filter.places.insert(place, include),
                    None => None,
                };
            }
            FilterKey::Size => filter.container_size = next_of(&SIZES, filter.container_size),
            FilterKey::System => filter.star_system = next_of(&SYSTEMS, filter.star_system),
            FilterKey::Price => {
                filter.agg = match filter.agg {
                    AggMode::BestSellPrice => AggMode::BestBuyPrice,
                    AggMode::BestBuyPrice => AggMode::BestSellPrice,
                };
            }
            FilterKey::Reset => *filter = CommodityFilter::default(),
        }
        // Another selection starts at its best.
        self.goods.rewind();
        self.stale = true;
    }

    /// How `key` looks. `None` leaves the button blank and dead.
    pub fn face(&self, key: FilterKey) -> Option<FilterFace> {
        let filter = &self.filter;
        let choice = |label: &str, choice| {
            let setting = match choice {
                None => Setting::Unset,
                Some(true) => Setting::Only,
                Some(false) => Setting::Not,
            };
            Some(FilterFace { label: label.to_uppercase(), setting })
        };
        let named = |label: String| Some(FilterFace { label, setting: Setting::Named });
        match key {
            FilterKey::Mineral => choice("MINERAL", filter.mineral),
            FilterKey::Refined => choice("REFINED", filter.refined),
            FilterKey::Raw => choice("RAW", filter.raw),
            FilterKey::Harvest => choice("HARVEST", filter.harvestable),
            FilterKey::Illegal => choice("ILLEGAL", filter.illegal),
            // Where to buy something is only ever about what can be bought.
            FilterKey::Buyable if filter.agg == AggMode::BestBuyPrice => None,
            FilterKey::Buyable => choice("BUYABLE", filter.buyable),
            FilterKey::Place(place) => choice(place, filter.places.get(place).copied()),
            FilterKey::Size => named(match filter.container_size {
                None => "ANY SCU".into(),
                Some(scu) => format!("{scu} SCU"),
            }),
            FilterKey::System => named(filter.star_system.unwrap_or("All systems").to_uppercase()),
            FilterKey::Price => named(match filter.agg {
                AggMode::BestSellPrice => "BEST SELL PRICE".into(),
                AggMode::BestBuyPrice => "BEST BUY PRICE".into(),
            }),
            FilterKey::Reset => choice("RESET", None),
        }
    }

    fn fill(&mut self, uex: &UexData) {
        let scu = match self.filter.agg {
            AggMode::BestSellPrice => "DMND",
            AggMode::BestBuyPrice => "STOCK",
        };
        self.goods.headers = vec!["COMMODITY".into(), "TERMINAL".into(), "".into()];
        self.goods.headers.extend([right(scu, GOODS_COLUMNS[3]), right("PRICE", GOODS_COLUMNS[4])]);
        self.goods.update_rows(goods_rows(uex, &self.filter));
        self.ore.headers = vec!["ORE".into(), "TERMINAL".into(), "".into()];
        self.ore.headers.push(right("PRICE", ORE_COLUMNS[3]));
        self.ore.update_rows(ore_rows(uex));
        self.stale = false;
    }
}

/// The settings behind the goods table that don't show on its own page: the
/// buttons along its top speak for themselves.
fn title(filter: &CommodityFilter) -> String {
    let mut parts = vec![match filter.agg {
        AggMode::BestSellPrice => "BEST SELL".to_string(),
        AggMode::BestBuyPrice => "BEST BUY".to_string(),
    }];
    parts.extend(filter.star_system.map(str::to_uppercase));
    parts.extend(filter.container_size.map(|scu| format!("{scu} SCU")));
    if filter.agg == AggMode::BestSellPrice {
        parts.extend(filter.buyable.map(|yes| if yes { "BUYABLE" } else { "UNBUYABLE" }.into()));
    }
    // If any place is included, the excluded ones make no difference.
    let only = filter.places.values().any(|include| *include);
    let places: Vec<_> = filter.places.iter().filter(|(_, include)| **include == only).collect();
    let sign = if only { "" } else { "-" };
    match places[..] {
        [] => {}
        [(place, _)] => parts.push(format!("{sign}{}", place.to_uppercase())),
        _ => parts.push(format!("{sign}{} PLANETS", places.len())),
    }
    parts.join("  ")
}

fn alert(status: UexStatus) -> Option<&'static str> {
    match status {
        UexStatus::Loading | UexStatus::Ready => None,
        UexStatus::NoKey => Some("NO UEX KEY"),
        UexStatus::Failed(failure) => Some(match failure {
            Failure::NoConnection => "NO CONNECTION",
            Failure::KeyRejected => "KEY REJECTED",
            Failure::Blocked => "UEX BLOCKED",
            Failure::RateLimited => "RATE LIMITED",
            Failure::UexError => "UEX ERROR",
        }),
    }
}

/// When the prices were fetched. Players report them to UEX, so the prices
/// themselves can be older.
fn age(since: Option<Duration>) -> String {
    // The clock has been set back since.
    let Some(since) = since else { return "AGE UNKNOWN".into() };
    let minutes = since.as_secs() / 60;
    if minutes < 60 { format!("FETCHED {minutes} MIN AGO") } else { format!("FETCHED {} H AGO", minutes / 60) }
}

/// Fills the tables of each MFD from the prices and its filters, when either has
/// changed. New prices keep the pilot's place.
pub fn fill_tables(uex: Res<UexData>, mut windows: Query<&mut Trade>) {
    let alert = alert(uex.status);
    let age = uex.fetched.map(|at| age(at.elapsed().ok()));
    for mut trade in &mut windows {
        if trade.stale || uex.is_changed() {
            trade.fill(&uex);
        }
        if trade.alert != alert || trade.age != age {
            trade.alert = alert;
            trade.age = age.clone();
        }
    }
}

/// Formats `n` with thousands separators (`12345` → `"12,345"`).
fn format_thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// What the filters select, dearest first, then by name, so that equal prices
/// keep their order.
fn best_prices<'a>(uex: &'a UexData, filter: &CommodityFilter) -> Vec<(&'a TerminalCommodity, i64)> {
    let mut rows: Vec<_> = uex
        .best_prices(filter)
        .into_iter()
        .map(|tc| match filter.agg {
            AggMode::BestSellPrice => (tc, tc.sell_price()),
            AggMode::BestBuyPrice => (tc, tc.buy_price()),
        })
        .collect();
    rows.sort_by_key(|(tc, price)| (Reverse(*price), &tc.commodity.name));
    rows
}

/// What each ore sells for at best, once refined.
fn ore_rows(uex: &UexData) -> Vec<Vec<Cell>> {
    let filter = CommodityFilter { refined_ore: true, ..Default::default() };
    best_prices(uex, &filter)
        .into_iter()
        .map(|(tc, price)| {
            // Below the threshold an ore is dim (secondary); at or above it is
            // worth flagging (highlight) — both cells in the row share it.
            let color = if price < ORE_HIGHLIGHT_THRESHOLD {
                ColorClass::Secondary
            } else {
                ColorClass::Highlight
            };
            let [name, shop, system] = names(tc);
            let price = right(&price_text(price), ORE_COLUMNS[3]);
            [name, shop, system, price].map(|text| Cell::new(text, color)).into()
        })
        .collect()
}

fn goods_rows(uex: &UexData, filter: &CommodityFilter) -> Vec<Vec<Cell>> {
    best_prices(uex, filter)
        .into_iter()
        .map(|(tc, price)| {
            // UEX's levels run from 1, empty, to 7, full.
            let (scu, scarce) = match filter.agg {
                AggMode::BestSellPrice => (tc.demand(), tc.prices.status_sell >= 6),
                AggMode::BestBuyPrice => (tc.stock(), tc.prices.status_buy <= 2),
            };
            let mut row: Vec<_> =
                names(tc).map(|text| Cell::new(text, ColorClass::Secondary)).into();
            let scu_color = if scarce { ColorClass::Negative } else { ColorClass::Secondary };
            row.push(Cell::new(right(&scu_text(scu), GOODS_COLUMNS[3]), scu_color));
            let price = right(&price_text(price), GOODS_COLUMNS[4]);
            row.push(Cell::new(price, ColorClass::Secondary));
            row
        })
        .collect()
}

/// The commodity, the terminal and its star system's first letter. The table
/// cuts off what doesn't fit; this makes sure that they still differ.
fn names(tc: &TerminalCommodity) -> [String; 3] {
    let commodity = tc.commodity.name.replace("Ammunition - Size ", "Ammo S");
    let system = tc.terminal.as_ref().map_or("", |t| t.star_system_name.as_str());
    // Gateways carry their own system in the name, which has its own column.
    let terminal = tc.prices.terminal_name.replace(&format!(" ({system})"), "");
    [commodity, terminal, system.chars().take(1).collect()]
}

fn right(text: &str, width: usize) -> String {
    format!("{text:>width$}")
}

/// At most 7 characters.
fn price_text(price: i64) -> String {
    match price {
        ..1_000_000 => format_thousands(price),
        ..100_000_000 => format!("{:.2}M", price as f64 / 1e6),
        _ => format!("{}M", price / 1_000_000),
    }
}

/// At most 5 characters. UEX doesn't always know the amount.
fn scu_text(scu: i64) -> String {
    match scu {
        ..=0 => "-".into(),
        1..100_000 => scu.to_string(),
        100_000..10_000_000 => format!("{}K", scu / 1000),
        _ => format!("{}M", scu / 1_000_000),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(trade: &Trade, key: FilterKey) -> Option<Setting> {
        trade.face(key).map(|face| face.setting)
    }

    #[test]
    fn a_choice_goes_round_and_reset_clears_every_one() {
        let mut trade = Trade::default();
        for key in [FilterKey::Raw, FilterKey::Place("Hurston")] {
            for expected in [Setting::Only, Setting::Not, Setting::Unset, Setting::Only] {
                trade.press(key);
                assert_eq!(setting(&trade, key), Some(expected));
            }
        }
        let label = |trade: &Trade, key| trade.face(key).unwrap().label;
        let mut seen = Vec::new();
        for _ in 0..5 {
            seen.push(label(&trade, FilterKey::System));
            trade.press(FilterKey::System);
        }
        assert_eq!(seen, ["ALL SYSTEMS", "STANTON", "PYRO", "NYX", "ALL SYSTEMS"]);
        trade.press(FilterKey::Size);
        assert_eq!(label(&trade, FilterKey::Size), "32 SCU");
        trade.press(FilterKey::Reset);
        assert_eq!(trade.filter, CommodityFilter::default());
    }

    #[test]
    fn buyable_goes_blank_and_dead_when_looking_for_where_to_buy() {
        let mut trade = Trade::default();
        trade.press(FilterKey::Price);
        trade.press(FilterKey::Buyable);
        assert_eq!((setting(&trade, FilterKey::Buyable), trade.filter.buyable), (None, None));
        trade.press(FilterKey::Price);
        assert_eq!(setting(&trade, FilterKey::Buyable), Some(Setting::Unset));
    }

    #[test]
    fn the_title_says_what_the_page_itself_doesnt_and_always_fits() {
        let mut trade = Trade::default();
        assert_eq!(title(&trade.filter), "BEST SELL");
        trade.press(FilterKey::Raw);
        trade.press(FilterKey::System);
        trade.press(FilterKey::Size);
        trade.press(FilterKey::Place("Hurston"));
        assert_eq!(title(&trade.filter), "BEST SELL  STANTON  32 SCU  HURSTON");
        trade.press(FilterKey::Place("Hurston"));
        trade.press(FilterKey::Buyable);
        trade.press(FilterKey::Buyable);
        for place in ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J"] {
            trade.press(FilterKey::Place(place));
            trade.press(FilterKey::Place(place));
        }
        let longest = title(&trade.filter);
        assert_eq!(longest, "BEST SELL  STANTON  32 SCU  UNBUYABLE  -11 PLANETS");
        assert!(longest.len() <= 50);
        // An included place overrules the excluded ones.
        trade.press(FilterKey::Place("Bloom"));
        assert!(title(&trade.filter).ends_with("UNBUYABLE  BLOOM"));
    }

    #[test]
    fn numbers_fit_their_columns() {
        for (price, text) in [(999_999, "999,999"), (34_000_000, "34.00M"), (250_000_000, "250M")] {
            assert_eq!(price_text(price), text);
        }
        for (scu, text) in [(0, "-"), (99_999, "99999"), (250_000, "250K"), (1_248_160_000, "1248M")] {
            assert_eq!(scu_text(scu), text);
        }
    }

    #[test]
    fn an_empty_table_says_why() {
        let mut trade = Trade::default();
        let mut why = |status, fetched: Option<u64>| {
            trade.alert = alert(status);
            trade.age = fetched.map(|minutes| age(Some(Duration::from_secs(minutes * 60))));
            let view = trade.view(TableId::Goods);
            (view.empty, view.alert, view.age.map(str::to_string))
        };
        let failed = UexStatus::Failed(Failure::NoConnection);
        assert_eq!(why(UexStatus::Loading, None), (Some("LOADING"), None, None));
        assert_eq!(why(UexStatus::NoKey, None), (Some("NO UEX KEY"), None, None));
        assert_eq!(why(failed, None), (Some("NO CONNECTION"), None, None));
        let old = Some("FETCHED 2 H AGO".to_string());
        assert_eq!(why(failed, Some(150)), (Some("NO MATCHES"), Some("NO CONNECTION"), old));
    }

    #[test]
    fn another_selection_starts_on_the_first_page() {
        let mut trade = Trade::default();
        let rows = (0..40).map(|_| vec![]).collect();
        trade.goods.update_rows(rows);
        trade.scroll(TableId::Goods, 1);
        assert_eq!(trade.goods.current_page(), 1);
        trade.press(FilterKey::Raw);
        assert_eq!(trade.goods.current_page(), 0);
    }
}
