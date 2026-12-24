//! The price lists and the filters behind them, without words or looks.
//!
//! The pages are shared between MFDs, but what is looked up isn't: one MFD can
//! show where to buy while the other shows where to sell. So each MFD window has
//! a [`Trade`] of its own, which SWAP hands over together with the page.

use std::cmp::Reverse;
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;

use crate::uex::{
    AggMode, Commodity, CommodityFilter, Refineries, Refinery, TerminalCommodity, UexData, UexStatus,
};

/// The box sizes to choose from, in SCU, after "any".
pub const SIZES: [i64; 7] = [32, 24, 16, 8, 4, 2, 1];
/// The star systems to choose from, after "all", and the planets in them that
/// have terminals. The names are UEX's own, to the letter. Nyx's other terminals
/// are stations and gateways, which UEX puts at no planet.
pub const SYSTEMS: [(&str, &[&str]); 3] = [
    ("Stanton", &["ArcCorp", "Crusader", "Hurston", "MicroTech"]),
    ("Pyro", &["Pyro I", "Monox", "Bloom", "Pyro IV", "Pyro V", "Terminus"]),
    ("Nyx", &["Delamar"]),
];
/// What the beams of a salvage ship bring in, as UEX names it.
pub const SALVAGED: [&str; 2] = ["Recycled Material Composite", "Construction Materials"];

/// What a page shows of the prices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// The commodities that the filters select, or one of them expanded.
    Goods,
    /// What refined ores sell for.
    Ore,
    /// How many commodities the filters select, and the first few of them.
    Summary,
    /// The same, once there is a star system to choose planets in.
    Planets,
}

/// A button that works on the prices of the MFD it is pressed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeKey {
    Mineral,
    Refined,
    Raw,
    Harvest,
    Illegal,
    Buyable,
    /// A planet of the chosen star system, by its place in the list of them.
    Place(usize),
    /// Opens the planets, or goes back if they are `open`. Which pages these are is
    /// up to the design, so [`Trade::press`] does nothing.
    Planets { open: bool },
    Size,
    System,
    Price,
    Reset,
    /// Moves the selected line of the goods or the ores up or down.
    Up(Panel),
    Down(Panel),
    /// Expands the selected line, or goes back to the list.
    Expand,
    /// Hides the ore prices, or shows them again.
    Ores,
}

/// One commodity at one terminal, with the names as UEX writes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// The commodity, which tells the lines apart.
    pub name: String,
    /// A gateway carries its own system in the name: `Pyro Gateway (Stanton)`.
    pub terminal: String,
    pub system: String,
    /// What is in stock, or wanted, in SCU. UEX doesn't always know.
    pub amount: Option<i64>,
    /// Whether that is nearly nothing.
    pub scarce: bool,
    pub price: i64,
}

/// A list with a selected line, shown a page at a time. How many lines fit on a
/// page is up to the design.
#[derive(Debug, Clone, Default)]
pub struct List {
    offers: Vec<Offer>,
    line: usize,
    /// What the pilot has selected, so that it stays selected when the prices
    /// change. `None` at first: whatever is best.
    chosen: Option<String>,
}

impl List {
    pub fn offers(&self) -> &[Offer] {
        &self.offers
    }

    pub fn is_empty(&self) -> bool {
        self.offers.is_empty()
    }

    pub fn line(&self) -> usize {
        self.line
    }

    pub fn chosen(&self) -> Option<&str> {
        self.chosen.as_deref()
    }

    /// Whether the chosen commodity is in the list, or none is chosen.
    pub fn lists_chosen(&self) -> bool {
        self.chosen.is_none() || self.chosen == self.offers.get(self.line).map(|o| o.name.clone())
    }

    /// Replaces the offers. The line stays on what is chosen, wherever that has
    /// moved to. If it is gone, the line stays where it was, and forgets what was
    /// chosen unless told to `hold` on to it.
    pub fn refill(&mut self, offers: Vec<Offer>, hold: bool) {
        self.offers = offers;
        let chosen = self.chosen.as_deref();
        match self.offers.iter().position(|offer| Some(offer.name.as_str()) == chosen) {
            Some(line) => self.line = line,
            None => {
                self.line = self.line.min(self.offers.len().saturating_sub(1));
                if !hold {
                    self.chosen = None;
                }
            }
        }
    }

    /// Goes back to the best offer, whatever that is.
    pub fn rewind(&mut self) {
        self.line = 0;
        self.chosen = None;
    }

    /// Chooses what is on the selected line.
    pub fn choose(&mut self) {
        self.go(self.line);
    }

    fn go(&mut self, line: usize) {
        self.line = line.min(self.offers.len().saturating_sub(1));
        // An empty list has nothing else to choose.
        if let Some(offer) = self.offers.get(self.line) {
            self.chosen = Some(offer.name.clone());
        }
    }

    /// Moves the line by `by`, or onto the list if what is chosen isn't on it.
    pub fn step(&mut self, by: i32) {
        let by = if self.lists_chosen() { by } else { 0 };
        self.go(self.line.saturating_add_signed(by as isize));
    }

    /// Goes to the top of the page `by` pages on. The first and last page are
    /// the ends.
    pub fn turn(&mut self, by: i32, lines: usize) {
        let page = self.page(lines).saturating_add_signed(by as isize);
        let page = page.min(self.pages(lines) - 1);
        if page != self.page(lines) {
            self.go(page * lines);
        }
    }

    /// The page the selected line is on, from 0.
    pub fn page(&self, lines: usize) -> usize {
        self.line / lines
    }

    /// At least 1.
    pub fn pages(&self, lines: usize) -> usize {
        self.offers.len().div_ceil(lines).max(1)
    }

    /// The offers on this page, each with whether it is selected.
    pub fn visible(&self, lines: usize) -> impl Iterator<Item = (&Offer, bool)> {
        let page = self.offers.iter().enumerate().skip(self.page(lines) * lines).take(lines);
        page.map(|(line, offer)| (offer, line == self.line))
    }
}

/// The filters and lists of one MFD window. A design reads what it shows from here.
/// Only [`press`](Self::press), [`turn`](Self::turn) and [`fill_lists`] change it.
/// Its words belong to the design, so they aren't methods here.
#[derive(Component, Debug, Clone)]
pub struct Trade {
    /// Keeps the planets chosen in every star system; [`effective`] goes by the
    /// current one.
    ///
    /// [`effective`]: Trade::effective
    pub(crate) filter: CommodityFilter,
    pub(crate) goods: List,
    pub(crate) ore: List,
    /// What the refineries make of the ores. `None` if that isn't loaded.
    pub(crate) refineries: Option<Arc<Refineries>>,
    /// Where each of [`SALVAGED`] can be sold, best first, whatever the filters.
    pub(crate) salvaged: [Vec<Offer>; 2],
    /// Whether the pilot has put the ore prices away.
    pub(crate) ores_hidden: bool,
    /// Whether what is chosen in `goods` is shown expanded.
    pub(crate) expanded: bool,
    pub(crate) market: Market,
    /// Whether anything has changed since the lists were filled.
    stale: bool,
    /// How the updates are going.
    pub(crate) status: UexStatus,
    /// How old the prices are. `None` if there are none yet.
    pub(crate) age: Option<Age>,
}

/// How long ago the prices were fetched. Players report them to UEX, so the prices
/// themselves can be older.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    /// Up to 59.
    Minutes(u64),
    Hours(u64),
    /// The clock has been set back since.
    Unknown,
}

/// Everything about one commodity, for the expanded view.
#[derive(Debug, Clone, Default)]
pub struct Market {
    /// As UEX names it.
    pub name: String,
    /// `None` if UEX no longer has it.
    pub commodity: Option<Commodity>,
    pub sell: Vec<Offer>,
    pub buy: Vec<Offer>,
}

/// Where to refine an ore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refining<'a> {
    /// The app has no figures of the refineries, for any ore.
    NotLoaded,
    /// UEX has none for this ore.
    NotKnown,
    /// In the best one. So many are as good, with this one.
    Best(&'a Refinery, usize),
}

/// What matters most about a [`Market`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deal<'a> {
    /// What one earns on each SCU, from the best place to buy it to the best place to
    /// sell it. Below 0 it is a loss.
    Margin(i64),
    /// Nobody sells it, so this is the best place to sell it.
    Sell(&'a Offer),
    /// Nobody buys it, so this is the best place to buy it.
    Buy(&'a Offer),
    /// Nobody does either.
    None,
}

impl Market {
    pub fn deal(&self) -> Deal<'_> {
        match (self.sell.first(), self.buy.first()) {
            (Some(sell), Some(buy)) => Deal::Margin(sell.price - buy.price),
            (Some(sell), None) => Deal::Sell(sell),
            (None, Some(buy)) => Deal::Buy(buy),
            (None, None) => Deal::None,
        }
    }
}

impl Default for Trade {
    fn default() -> Self {
        Self {
            filter: CommodityFilter::default(),
            goods: List::default(),
            ore: List::default(),
            refineries: None,
            salvaged: Default::default(),
            ores_hidden: false,
            expanded: false,
            market: Market::default(),
            stale: true,
            status: UexStatus::default(),
            age: None,
        }
    }
}

/// Any, then only these, then all but these.
fn next(choice: Option<bool>) -> Option<bool> {
    match choice {
        None => Some(true),
        Some(true) => Some(false),
        Some(false) => None,
    }
}

/// The choice after `current`, going round by way of `None`.
fn next_of<T: Copy + PartialEq>(
    choices: impl IntoIterator<Item = T>,
    current: Option<T>,
) -> Option<T> {
    let mut choices = choices.into_iter();
    match current {
        None => choices.next(),
        Some(current) => choices.skip_while(|c| *c != current).nth(1),
    }
}

impl Trade {
    /// The planets of the chosen star system. None without one.
    pub fn planets(&self) -> &'static [&'static str] {
        let chosen = SYSTEMS.iter().find(|(name, _)| Some(*name) == self.filter.star_system);
        chosen.map_or(&[], |(_, planets)| planets)
    }

    /// The filters that apply. What was chosen in another star system is kept for
    /// when the pilot goes back there.
    pub fn effective(&self) -> CommodityFilter {
        let mut filter = self.filter.clone();
        let planets = self.planets();
        filter.places.retain(|place, _| planets.contains(place));
        filter
    }

    /// The list on `panel`, if it has one with a line to select.
    pub fn list(&self, panel: Panel) -> Option<&List> {
        match panel {
            Panel::Goods => Some(&self.goods),
            Panel::Ore => Some(&self.ore),
            Panel::Summary | Panel::Planets => None,
        }
    }

    pub(crate) fn list_mut(&mut self, panel: Panel) -> Option<&mut List> {
        match panel {
            Panel::Goods => Some(&mut self.goods),
            Panel::Ore => Some(&mut self.ore),
            Panel::Summary | Panel::Planets => None,
        }
    }

    /// Whether the pilot has put `panel` away.
    pub fn hides(&self, panel: Panel) -> bool {
        panel == Panel::Ore && self.ores_hidden
    }

    /// The best refinery for the ore that `offer` is about. Of equal ones it is one in the
    /// star system where the ore sells best, as the way from there is short. Then the names
    /// settle it.
    pub fn refining(&self, offer: &Offer) -> Refining<'_> {
        let Some(refineries) = &self.refineries else { return Refining::NotLoaded };
        let known = refineries.of(&offer.name);
        let rank = |it: &Refinery| {
            (Reverse(it.bonus), it.system != offer.system, it.system.clone(), it.place.clone())
        };
        known.iter().min_by_key(|it| rank(it)).map_or(Refining::NotKnown, |best| {
            Refining::Best(best, known.iter().filter(|it| it.bonus == best.bonus).count())
        })
    }

    /// Turns the list on `panel` `pages` pages of `lines` on, or back if negative.
    /// In the expanded view, goes to the next commodity instead. A hidden list
    /// stays where it is.
    pub fn turn(&mut self, panel: Panel, pages: i32, lines: usize) {
        if self.hides(panel) {
            return;
        }
        let expanded = self.expanded && panel == Panel::Goods;
        let Some(list) = self.list_mut(panel) else { return };
        if expanded {
            list.step(pages);
            self.stale = true;
        } else {
            list.turn(pages, lines);
        }
    }

    fn step(&mut self, panel: Panel, by: i32) {
        if let Some(list) = self.list_mut(panel) {
            list.step(by);
        }
        self.stale |= self.expanded && panel == Panel::Goods;
    }

    /// Does what `key` stands for.
    pub fn press(&mut self, key: TradeKey) {
        if !self.works(key) {
            return;
        }
        let planets = self.planets();
        let filter = &mut self.filter;
        match key {
            TradeKey::Planets { .. } => return,
            TradeKey::Up(panel) => {
                self.step(panel, -1);
                return;
            }
            TradeKey::Down(panel) => {
                self.step(panel, 1);
                return;
            }
            TradeKey::Ores => {
                self.ores_hidden = !self.ores_hidden;
                return;
            }
            TradeKey::Expand => {
                // Expanding, the commodity is chosen once the list is up to date.
                if self.expanded && !self.goods.lists_chosen() {
                    self.goods.rewind();
                }
                self.expanded = !self.expanded;
                self.stale = true;
                return;
            }
            TradeKey::Mineral => filter.mineral = next(filter.mineral),
            TradeKey::Refined => filter.refined = next(filter.refined),
            TradeKey::Raw => filter.raw = next(filter.raw),
            TradeKey::Harvest => filter.harvestable = next(filter.harvestable),
            TradeKey::Illegal => filter.illegal = next(filter.illegal),
            TradeKey::Buyable => filter.buyable = next(filter.buyable),
            TradeKey::Place(index) => {
                let place = planets[index];
                match next(filter.places.remove(place)) {
                    Some(include) => filter.places.insert(place, include),
                    None => None,
                };
            }
            TradeKey::Size => filter.container_size = next_of(SIZES, filter.container_size),
            TradeKey::System => {
                filter.star_system = next_of(SYSTEMS.map(|(name, _)| name), filter.star_system);
            }
            TradeKey::Price => {
                filter.agg = match filter.agg {
                    AggMode::BestSellPrice => AggMode::BestBuyPrice,
                    AggMode::BestBuyPrice => AggMode::BestSellPrice,
                };
            }
            TradeKey::Reset => {
                *filter = CommodityFilter::default();
                self.expanded = false;
            }
        }
        // Another selection starts at its best, but one commodity can be looked at
        // through different filters.
        if !self.expanded {
            self.goods.rewind();
        }
        self.stale = true;
    }

    /// Whether `key` does anything now. A button for one that doesn't is blank and
    /// dead.
    pub fn works(&self, key: TradeKey) -> bool {
        match key {
            // Where to buy something is only ever about what can be bought.
            TradeKey::Buyable => self.filter.agg == AggMode::BestSellPrice,
            TradeKey::Place(index) => index < self.planets().len(),
            TradeKey::Up(panel) | TradeKey::Down(panel) => {
                !self.hides(panel) && self.list(panel).is_some_and(|list| !list.is_empty())
            }
            TradeKey::Expand => self.expanded || !self.goods.is_empty(),
            _ => true,
        }
    }

    /// Brings everything up to date with `uex`, as [`fill_lists`] does when
    /// something has changed. For showing prices without running the app.
    pub fn catch_up(&mut self, uex: &UexData) {
        self.fill(uex);
        self.status = uex.status;
        self.age = uex.fetched.map(|at| age(at.elapsed().ok()));
    }

    pub(crate) fn fill(&mut self, uex: &UexData) {
        let filter = self.effective();
        self.goods.refill(best_offers(uex, &filter), self.expanded);
        let ores = CommodityFilter { refined_ore: true, ..Default::default() };
        self.ore.refill(best_offers(uex, &ores), false);
        self.refineries = uex.refineries.clone();
        self.salvaged = SALVAGED.map(|commodity| {
            offers(uex, commodity, &CommodityFilter::default(), AggMode::BestSellPrice)
        });
        if self.expanded {
            if self.goods.chosen().is_none() {
                self.goods.choose();
            }
            match self.goods.chosen() {
                Some(chosen) => self.market = Market::of(chosen, uex, &filter),
                None => self.expanded = false,
            }
        }
        self.stale = false;
    }
}

impl Market {
    fn of(commodity: &str, uex: &UexData, filter: &CommodityFilter) -> Self {
        let known = uex.terminal_commodities.iter().find(|tc| tc.commodity.name == commodity);
        Self {
            name: commodity.to_string(),
            commodity: known.map(|tc| tc.commodity.clone()),
            sell: offers(uex, commodity, filter, AggMode::BestSellPrice),
            buy: offers(uex, commodity, filter, AggMode::BestBuyPrice),
        }
    }
}

pub(crate) fn age(since: Option<Duration>) -> Age {
    match since.map(|since| since.as_secs() / 60) {
        None => Age::Unknown,
        Some(minutes @ ..60) => Age::Minutes(minutes),
        Some(minutes) => Age::Hours(minutes / 60),
    }
}

/// Fills the lists of each MFD from the prices and its filters, when either has
/// changed. New prices keep the pilot's place.
pub fn fill_lists(uex: Res<UexData>, mut windows: Query<&mut Trade>) {
    let age = uex.fetched.map(|at| age(at.elapsed().ok()));
    for mut trade in &mut windows {
        if trade.stale || uex.is_changed() {
            trade.fill(&uex);
        }
        if trade.status != uex.status || trade.age != age {
            trade.status = uex.status;
            trade.age = age;
        }
    }
}

/// What the filters select, dearest first, then by name, so that equal prices
/// keep their order.
fn best_offers(uex: &UexData, filter: &CommodityFilter) -> Vec<Offer> {
    let mut best = uex.best_prices(filter);
    best.sort_by_key(|tc| (Reverse(filter.agg.price(tc)), &tc.commodity.name));
    best.into_iter().map(|tc| offer(tc, filter.agg)).collect()
}

/// Everywhere that `filter` covers and that trades `commodity`, best first.
fn offers(
    uex: &UexData,
    commodity: &str,
    filter: &CommodityFilter,
    agg: AggMode,
) -> Vec<Offer> {
    uex.offers(commodity, filter, agg).into_iter().map(|tc| offer(tc, agg)).collect()
}

fn offer(tc: &TerminalCommodity, agg: AggMode) -> Offer {
    // UEX's levels run from 1, empty, to 7, full.
    let (scu, scarce) = match agg {
        AggMode::BestSellPrice => (tc.demand(), tc.prices.status_sell >= 6),
        AggMode::BestBuyPrice => (tc.stock(), tc.prices.status_buy <= 2),
    };
    let system = tc.terminal.as_ref().map_or("", |t| t.star_system_name.as_str());
    Offer {
        name: tc.commodity.name.clone(),
        terminal: tc.prices.terminal_name.clone(),
        system: system.to_string(),
        amount: Some(scu).filter(|scu| *scu > 0),
        scarce,
        price: agg.price(tc),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::uex::Terminal;

    pub(crate) fn offers(ids: impl IntoIterator<Item = usize>) -> Vec<Offer> {
        let offer = |id: usize| Offer {
            name: id.to_string(),
            terminal: "SHOP".into(),
            system: "STANTON".into(),
            amount: Some(1),
            scarce: false,
            price: 1,
        };
        ids.into_iter().map(offer).collect()
    }

    fn list(count: usize) -> List {
        let mut list = List::default();
        list.refill(offers(0..count), false);
        list
    }

    #[test]
    fn the_line_stops_at_the_ends_and_takes_the_page_along() {
        let mut list = list(40);
        list.step(-1);
        assert_eq!((list.line(), list.page(16), list.pages(16)), (0, 0, 3));
        (0..16).for_each(|_| list.step(1));
        assert_eq!((list.line(), list.page(16)), (16, 1));
        list.turn(1, 16);
        assert_eq!(list.line(), 32);
        list.step(7);
        list.turn(1, 16);
        assert_eq!(list.line(), 39, "there is no page after the last");
        list.step(1);
        assert_eq!(list.line(), 39);
        assert_eq!(list.visible(16).map(|(_, on)| on).filter(|on| *on).count(), 1);
        list.turn(-9, 16);
        assert_eq!(list.line(), 0);
    }

    #[test]
    fn an_empty_list_can_be_worked_without_harm() {
        let mut list = list(0);
        list.step(1);
        list.turn(1, 16);
        list.choose();
        assert_eq!((list.line(), list.page(16), list.pages(16), list.chosen()), (0, 0, 1, None));
    }

    #[test]
    fn the_line_follows_what_was_chosen_but_not_the_best_offer() {
        let mut list = list(5);
        list.refill(offers([3, 1, 0]), false);
        assert_eq!(list.line(), 0, "nothing chosen: still the best");
        list.step(1);
        list.refill(offers([4, 3, 0, 1]), false);
        assert_eq!((list.line(), list.chosen()), (3, Some("1")));
        // Gone: the line stays, and what comes back later doesn't pull it away.
        list.refill(offers([4, 3]), false);
        assert_eq!((list.line(), list.chosen()), (1, None));
        list.refill(offers([1, 4, 3]), false);
        assert_eq!(list.line(), 1);
    }

    #[test]
    fn what_is_held_on_to_can_be_off_the_list_and_stepping_goes_back_on() {
        let mut list = list(5);
        list.step(2);
        list.refill(offers([0, 1, 3]), true);
        assert_eq!((list.chosen(), list.lists_chosen()), (Some("2"), false));
        list.step(1);
        assert_eq!((list.chosen(), list.lists_chosen()), (Some("3"), true));
        list.refill(vec![], true);
        list.step(1);
        assert_eq!((list.chosen(), list.lists_chosen()), (Some("3"), false));
    }

    /// UEX's row for `price` at a terminal in `system`, sold and bought alike.
    pub(crate) fn row(commodity: &str, system: &str, planet: &str, price: i64) -> TerminalCommodity {
        let prices = serde_json::json!({
            "terminal_name": format!("{planet} shop"),
            "price_sell": price + 100, "status_sell": 1, "scu_sell": 40,
            "price_buy": price, "status_buy": 2, "scu_buy": 30,
        });
        TerminalCommodity {
            prices: serde_json::from_value(prices).unwrap(),
            commodity: Commodity { name: commodity.into(), is_mineral: 1, ..Default::default() },
            terminal: Some(Terminal {
                star_system_name: system.into(),
                planet_name: Some(planet.into()),
                ..Default::default()
            }),
        }
    }

    pub(crate) fn data() -> UexData {
        UexData {
            terminal_commodities: vec![
                row("Gold", "Stanton", "Hurston", 900),
                row("Gold", "Pyro", "Bloom", 500),
                row("Tin", "Stanton", "ArcCorp", 200),
                row("Tin", "Stanton", "Hurston", 100),
                row("Wax", "Pyro", "Bloom", 50),
            ],
            refineries: None,
            fetched: Some(std::time::SystemTime::now()),
            status: UexStatus::Ready,
        }
    }

    /// Presses the keys one after another, with the lists filled in between.
    pub(crate) fn press(trade: &mut Trade, uex: &UexData, keys: &[TradeKey]) {
        trade.fill(uex);
        trade.age = Some(Age::Minutes(1));
        for key in keys {
            trade.press(*key);
            if trade.stale {
                trade.fill(uex);
            }
        }
    }

    #[test]
    fn a_deal_is_the_margin_or_the_only_price_there_is() {
        let at = |price| Offer { price, ..offers(0..1).remove(0) };
        let market = |sell: &[i64], buy: &[i64]| Market {
            sell: sell.iter().copied().map(at).collect(),
            buy: buy.iter().copied().map(at).collect(),
            ..Default::default()
        };
        assert_eq!(market(&[90, 80], &[50, 60]).deal(), Deal::Margin(40));
        assert_eq!(market(&[50], &[90]).deal(), Deal::Margin(-40));
        assert_eq!(market(&[90, 80], &[]).deal(), Deal::Sell(&at(90)));
        assert_eq!(market(&[], &[50, 60]).deal(), Deal::Buy(&at(50)));
        assert_eq!(market(&[], &[]).deal(), Deal::None);
    }

    /// UEX's levels: 1 is empty and 7 is full, so little is left to buy at 2, and
    /// little more is wanted at 6.
    #[test]
    fn scarce_is_nearly_empty_or_nearly_full() {
        let scarce = |level: i64, agg| {
            let mut tc = row("Gold", "Stanton", "Hurston", 1);
            tc.prices.status_buy = level;
            tc.prices.status_sell = level;
            offer(&tc, agg).scarce
        };
        assert_eq!([2, 3].map(|level| scarce(level, AggMode::BestBuyPrice)), [true, false]);
        assert_eq!([5, 6].map(|level| scarce(level, AggMode::BestSellPrice)), [false, true]);
    }

    /// The names are left as they are, and what isn't known isn't a number.
    #[test]
    fn an_offer_is_what_uex_says() {
        let mut tc = row("Gold", "Pyro", "Bloom", 500);
        tc.prices.terminal_name = "Stanton Gateway (Pyro)".into();
        let wanted = Offer {
            name: "Gold".into(),
            terminal: "Stanton Gateway (Pyro)".into(),
            system: "Pyro".into(),
            amount: Some(40),
            scarce: false,
            price: 600,
        };
        assert_eq!(offer(&tc, AggMode::BestSellPrice), wanted);
        tc.prices.scu_sell = "0".into();
        assert_eq!(offer(&tc, AggMode::BestSellPrice), Offer { amount: None, ..wanted });
    }

    #[test]
    fn salvage_is_listed_whatever_the_filters() {
        let (mut trade, mut uex) = (Trade::default(), data());
        let [composite, materials] = SALVAGED;
        uex.terminal_commodities.extend([
            row(composite, "Stanton", "Hurston", 700),
            row(composite, "Pyro", "Bloom", 800),
            row(materials, "Stanton", "ArcCorp", 200),
        ]);
        // Only what is raw, in Nyx: nothing at all.
        let keys = [TradeKey::Raw, TradeKey::System, TradeKey::System, TradeKey::System];
        press(&mut trade, &uex, &keys);
        assert!(trade.goods.is_empty());
        let prices = |offers: &[Offer]| offers.iter().map(|o| o.price).collect::<Vec<_>>();
        assert_eq!(prices(&trade.salvaged[0]), [900, 800], "best first");
        assert_eq!(prices(&trade.salvaged[1]), [300]);
    }

    #[test]
    fn the_best_refinery_is_one_near_the_shop_if_several_are_as_good() {
        let mut refineries = Refineries::default();
        for (place, system, bonus) in [
            ("Pyro Gateway", "Nyx", 5),
            ("Checkmate", "Pyro", -2),
            ("Terra Gateway", "Stanton", 5),
            ("Levski", "Nyx", 5),
            ("MIC-L5", "Stanton", 5),
        ] {
            refineries.add("Gold", place, system, bonus);
        }
        refineries.add("Tin", "Orbituary", "Pyro", -8);
        refineries.add("Wax", "ARC-L1", "Stanton", 0);
        let uex = UexData { refineries: Some(Arc::new(refineries)), ..data() };
        let mut trade = Trade::default();
        let best = |trade: &Trade, name: &str, system: &str| {
            let it = Offer { name: name.into(), system: system.into(), ..offers(0..1).remove(0) };
            match trade.refining(&it) {
                Refining::Best(it, equal) => Ok((it.place.clone(), it.bonus, equal)),
                Refining::NotKnown => Err("not known"),
                Refining::NotLoaded => Err("not loaded"),
            }
        };
        assert_eq!(best(&trade, "Gold", "Stanton"), Err("not loaded"));
        trade.fill(&uex);
        assert_eq!(best(&trade, "Gold", "Stanton"), Ok(("MIC-L5".into(), 5, 4)));
        // There are none as good in Pyro, so the names decide.
        for system in ["Nyx", "Pyro"] {
            assert_eq!(best(&trade, "Gold", system), Ok(("Levski".into(), 5, 4)));
        }
        // The best can be bad, and a 0 is known.
        assert_eq!(best(&trade, "Tin", "Stanton"), Ok(("Orbituary".into(), -8, 1)));
        assert_eq!(best(&trade, "Wax", "Stanton"), Ok(("ARC-L1".into(), 0, 1)));
        assert_eq!(best(&trade, "Iron", "Stanton"), Err("not known"));
    }

    #[test]
    fn a_page_is_as_long_as_the_design_has_room_for() {
        let mut list = list(20);
        assert_eq!([16, 14, 9].map(|lines| list.pages(lines)), [2, 2, 3]);
        list.turn(1, 9);
        assert_eq!((list.line(), list.page(9), list.page(16)), (9, 1, 0));
        assert_eq!(list.visible(9).count(), 9);
        list.turn(1, 9);
        assert_eq!(list.visible(9).count(), 2);
    }
}
