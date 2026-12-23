//! The price tables and the filters behind them.
//!
//! The pages are shared between MFDs, but what is looked up isn't: one MFD can
//! show where to buy while the other shows where to sell. So each MFD window has
//! a [`Trade`] of its own, which SWAP hands over together with the page.

use std::cmp::Reverse;

use bevy::prelude::*;

use crate::settings::ColorClass;
use crate::table::{Cell, Table};
use crate::uex::{AggMode, CommodityFilter, TerminalCommodity, UexData};

/// Commodity-name column width, in characters.
const COMM_NAME_MAX: usize = 13;
/// Terminal-name column width, in characters.
const COMM_TERMINAL_MAX: usize = 12;
/// Price column width, in characters.
const COMM_PRICE_MAX: usize = 10;

/// Ore name column width, in characters.
const ORE_NAME_MAX: usize = 10;
/// Ore price column width, in characters.
const ORE_PRICE_MAX: usize = 6;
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
}

impl Default for Trade {
    fn default() -> Self {
        // 3 columns + 3-char gaps → ~606px wide; centred in the 728px content
        // frame. 17 rows per page is the most that fits its height.
        let goods =
            Table::new(15.0, vec![COMM_NAME_MAX, COMM_TERMINAL_MAX, COMM_PRICE_MAX], 3, Some(17));
        let ore = Table::new(15.0, vec![ORE_NAME_MAX, ORE_PRICE_MAX], 2, Some(10));
        Self {
            filter: CommodityFilter::default(),
            goods: goods.at(61.0, 60.0),
            ore: ore.at(170.0, 130.0),
            stale: true,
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
        self.goods.update_rows(commodity_rows(uex, &self.filter));
        self.ore.update_rows(ore_rows(uex));
        self.stale = false;
    }
}

/// Fills the tables of each MFD from the prices and its filters, when either has
/// changed. New prices keep the pilot's place.
pub fn fill_tables(uex: Res<UexData>, mut windows: Query<&mut Trade>) {
    for mut trade in &mut windows {
        if trade.stale || uex.is_changed() {
            trade.fill(&uex);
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
            let name: String = tc.commodity.name.chars().take(ORE_NAME_MAX).collect();
            let price = format!("{:>ORE_PRICE_MAX$}", format_thousands(price));
            vec![Cell::new(name, color), Cell::new(price, color)]
        })
        .collect()
}

fn commodity_rows(uex: &UexData, filter: &CommodityFilter) -> Vec<Vec<Cell>> {
    best_prices(uex, filter)
        .into_iter()
        .map(|(tc, price)| {
            let name: String = tc.commodity.name.chars().take(COMM_NAME_MAX).collect();
            let terminal: String = tc.prices.terminal_name.chars().take(COMM_TERMINAL_MAX).collect();
            let price = format!("{:>COMM_PRICE_MAX$}", format_thousands(price));
            [name, terminal, price].map(|text| Cell::new(text, ColorClass::Secondary)).into()
        })
        .collect()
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
