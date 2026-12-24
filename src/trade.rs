//! The price lists and the filters behind them.
//!
//! The pages are shared between MFDs, but what is looked up isn't: one MFD can
//! show where to buy while the other shows where to sell. So each MFD window has
//! a [`Trade`] of its own, which SWAP hands over together with the page.

use std::cmp::Reverse;
use std::time::Duration;

use bevy::prelude::*;

use crate::pages::PageId;
use crate::pages::star_citizen::{PG_COMMODITY, PG_COMMODITY_PLANETS};
use crate::readout::Line;
use crate::table::{Cell, LINES, List, Offer, Row, Sheet};
use crate::uex::{AggMode, CommodityFilter, Failure, TerminalCommodity, UexData, UexStatus};

/// Characters on a line of the commodity page: all that fits beside its labels.
const GOODS_WIDTH: usize = 44;
/// Characters on a line of the ore prices, which have labels on both sides.
const ORE_WIDTH: usize = 37;

/// The box sizes to choose from, in SCU, after "any".
const SIZES: [i64; 7] = [32, 24, 16, 8, 4, 2, 1];
/// The star systems to choose from, after "all", and the planets in them that
/// have terminals. The names are UEX's own, to the letter. Nyx's other terminals
/// are stations and gateways, which UEX puts at no planet.
const SYSTEMS: [(&str, &[&str]); 3] = [
    ("Stanton", &["ArcCorp", "Crusader", "Hurston", "MicroTech"]),
    ("Pyro", &["Pyro I", "Monox", "Bloom", "Pyro IV", "Pyro V", "Terminus"]),
    ("Nyx", &["Delamar"]),
];
/// Where the text below a list starts, in lines.
const NOTE_LINE: f32 = LINES as f32 + 1.15;
/// The lowest line of all: the age of the prices, and the page.
pub const LAST_LINE: f32 = NOTE_LINE + 1.0;
/// How many offers the expanded view lists for each direction.
const OFFERS: usize = 5;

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

/// What is drawn for a [`Panel`].
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    Sheet(Sheet),
    /// In the usual centre of a page.
    Lines(Vec<Line>),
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
    /// Opens the planets, or goes back if they are `open`.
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

/// How a [`TradeKey`] button looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeFace {
    pub label: String,
    /// Drawn in inverse video: the page or list being shown.
    pub highlighted: bool,
    /// What this button and the one below it change, written between them.
    pub caption: Option<&'static str>,
}

/// The filters and lists of one MFD window.
#[derive(Component, Debug, Clone)]
pub struct Trade {
    /// Keeps the planets chosen in every star system; [`effective`] goes by the
    /// current one.
    ///
    /// [`effective`]: Trade::effective
    filter: CommodityFilter,
    goods: List,
    ore: List,
    /// Whether the pilot has put the ore prices away.
    ores_hidden: bool,
    /// Whether what is chosen in `goods` is shown expanded.
    expanded: bool,
    market: Market,
    /// Whether anything has changed since the lists were filled.
    stale: bool,
    /// What is wrong with the updates, if anything.
    alert: Option<&'static str>,
    /// How old the prices are. `None` if there are none yet.
    age: Option<String>,
}

/// Everything about one commodity, for the expanded view.
#[derive(Debug, Clone, Default)]
struct Market {
    name: String,
    kinds: String,
    sell: Vec<Offer>,
    buy: Vec<Offer>,
}

impl Default for Trade {
    fn default() -> Self {
        Self {
            filter: CommodityFilter::default(),
            goods: List::default(),
            ore: List::default(),
            ores_hidden: false,
            expanded: false,
            market: Market::default(),
            stale: true,
            alert: None,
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
    fn planets(&self) -> &'static [&'static str] {
        let chosen = SYSTEMS.iter().find(|(name, _)| Some(*name) == self.filter.star_system);
        chosen.map_or(&[], |(_, planets)| planets)
    }

    /// The filters that apply. What was chosen in another star system is kept for
    /// when the pilot goes back there.
    fn effective(&self) -> CommodityFilter {
        let mut filter = self.filter.clone();
        let planets = self.planets();
        filter.places.retain(|place, _| planets.contains(place));
        filter
    }

    /// The list on `panel`, if it has one with a line to select.
    pub(crate) fn list(&self, panel: Panel) -> Option<&List> {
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

    /// Turns the list on `panel` `pages` pages on, or back if negative. In the
    /// expanded view, goes to the next commodity instead. A hidden list stays
    /// where it is.
    pub fn turn(&mut self, panel: Panel, pages: i32) {
        if self.hides(panel) {
            return;
        }
        let expanded = self.expanded && panel == Panel::Goods;
        let Some(list) = self.list_mut(panel) else { return };
        if expanded {
            list.step(pages);
            self.stale = true;
        } else {
            list.turn(pages);
        }
    }

    fn step(&mut self, panel: Panel, by: i32) {
        if let Some(list) = self.list_mut(panel) {
            list.step(by);
        }
        self.stale |= self.expanded && panel == Panel::Goods;
    }

    /// Does what `key` stands for. Returns the page to go to, if any.
    pub fn press(&mut self, key: TradeKey) -> Option<PageId> {
        // A blank button is dead.
        self.face(key)?;
        let planets = self.planets();
        let filter = &mut self.filter;
        match key {
            TradeKey::Planets { open: false } => return Some(PG_COMMODITY_PLANETS),
            TradeKey::Planets { open: true } => return Some(PG_COMMODITY),
            TradeKey::Up(panel) => {
                self.step(panel, -1);
                return None;
            }
            TradeKey::Down(panel) => {
                self.step(panel, 1);
                return None;
            }
            TradeKey::Ores => {
                self.ores_hidden = !self.ores_hidden;
                return None;
            }
            TradeKey::Expand => {
                // Expanding, the commodity is chosen once the list is up to date.
                if self.expanded && !self.goods.lists_chosen() {
                    self.goods.rewind();
                }
                self.expanded = !self.expanded;
                self.stale = true;
                return None;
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
        None
    }

    /// How `key` looks. `None` leaves the button blank and dead.
    pub fn face(&self, key: TradeKey) -> Option<TradeFace> {
        let filter = &self.filter;
        let plain = |label: String| {
            Some(TradeFace { label: label.to_uppercase(), highlighted: false, caption: None })
        };
        // As on the F-16: the name, with its setting on the line below.
        let set = |name: &str, setting: &str| plain(format!("{name}\n{setting}"));
        let choice = |name: &str, choice: Option<bool>| {
            set(name, choice.map_or("ANY", |only| if only { "ONLY" } else { "OMIT" }))
        };
        match key {
            TradeKey::Mineral => choice("MINERAL", filter.mineral),
            TradeKey::Refined => choice("REFINED", filter.refined),
            TradeKey::Raw => choice("RAW", filter.raw),
            TradeKey::Harvest => choice("HARVEST", filter.harvestable),
            TradeKey::Illegal => choice("ILLEGAL", filter.illegal),
            // Where to buy something is only ever about what can be bought.
            TradeKey::Buyable if filter.agg == AggMode::BestBuyPrice => None,
            TradeKey::Buyable => choice("BUYABLE", filter.buyable),
            TradeKey::Place(index) => {
                let place = self.planets().get(index)?;
                choice(place, filter.places.get(place).copied())
            }
            TradeKey::Planets { open } => {
                let face = set("PLNT", &self.planets_word())?;
                Some(TradeFace { highlighted: open, ..face })
            }
            TradeKey::Size => match filter.container_size {
                None => set("SCU", "ANY"),
                Some(scu) => set("SCU", &scu.to_string()),
            },
            TradeKey::System => set("SYS", filter.star_system.unwrap_or("ALL")),
            TradeKey::Price => set("BEST", match filter.agg {
                AggMode::BestSellPrice => "SELL",
                AggMode::BestBuyPrice => "BUY",
            }),
            TradeKey::Reset => plain("RST".into()),
            TradeKey::Up(panel) | TradeKey::Down(panel) => {
                if self.hides(panel) || self.list(panel)?.is_empty() {
                    return None;
                }
                let up = matches!(key, TradeKey::Up(_));
                let face = plain(if up { "▲" } else { "▼" }.into())?;
                Some(TradeFace { caption: up.then_some("LINE"), ..face })
            }
            TradeKey::Ores => {
                Some(TradeFace { highlighted: !self.ores_hidden, ..plain("ORES".into())? })
            }
            TradeKey::Expand if self.expanded => plain("EXP".into()),
            TradeKey::Expand if self.goods.is_empty() => None,
            TradeKey::Expand => plain("NORM".into()),
        }
    }

    /// Which planets the list covers. A minus means all but.
    fn planets_word(&self) -> String {
        let places = self.effective().places;
        // If any place is included, the excluded ones make no difference.
        let only = places.values().any(|include| *include);
        let named: Vec<_> = places.iter().filter(|(_, include)| **include == only).collect();
        let sign = if only { "" } else { "-" };
        match named[..] {
            [] => "ALL".into(),
            [(place, _)] => format!("{sign}{place}"),
            _ => format!("{sign}{}", named.len()),
        }
    }

    /// The filters by kind that are set, which the price page has no labels for.
    fn kinds_note(&self) -> String {
        let filter = &self.filter;
        let buyable = filter.buyable.filter(|_| filter.agg == AggMode::BestSellPrice);
        let set: Vec<_> = [
            (filter.mineral, "MINERAL"),
            (filter.refined, "REFINED"),
            (filter.raw, "RAW"),
            (filter.harvestable, "HARVEST"),
            (filter.illegal, "ILLEGAL"),
            (buyable, "BUYABLE"),
        ]
        .into_iter()
        .filter_map(|(choice, name)| {
            choice.map(|only| format!("{}{name}", if only { '+' } else { '-' }))
        })
        .collect();
        let note = set.join(" ");
        if note.len() > GOODS_WIDTH { format!("{} FILTERS", set.len()) } else { note }
    }

    pub fn show(&self, panel: Panel) -> Shown {
        match panel {
            Panel::Goods if self.expanded => Shown::Sheet(self.market_sheet()),
            Panel::Goods => Shown::Sheet(self.goods_sheet()),
            Panel::Ore => Shown::Sheet(self.ore_sheet()),
            Panel::Planets if self.planets().is_empty() => {
                Shown::Lines(vec![Line::text("SELECT A SYSTEM"), Line::text("WITH SYS")])
            }
            Panel::Summary | Panel::Planets => Shown::Lines(self.summary()),
        }
    }

    /// Why there is nothing to list.
    fn why_empty(&self) -> &'static str {
        match self.age {
            Some(_) => "NO MATCHES",
            None => self.alert.unwrap_or("LOADING"),
        }
    }

    fn summary(&self) -> Vec<Line> {
        let offers = self.goods.offers();
        if offers.is_empty() {
            return vec![Line::text(self.why_empty())];
        }
        let best = match self.filter.agg {
            AggMode::BestSellPrice => "BEST SELL",
            AggMode::BestBuyPrice => "BEST BUY",
        };
        let mut lines = vec![
            Line::pair("COMMODITIES", offers.len().to_string()),
            Line::Gap,
            Line::text(best),
            Line::Gap,
        ];
        let first = offers.iter().take(6);
        lines.extend(first.map(|o| {
            let (number, unit) = price_text(o.price);
            Line::pair_with_unit(o.commodity.as_str(), number, unit)
        }));
        if let Some(age) = &self.age {
            lines.extend([Line::Gap, Line::text(age.as_str())]);
        }
        lines.extend(self.alert.map(Line::text));
        lines
    }

    /// The two lines below a list: a note, then how old the prices are and where
    /// in the list this is.
    fn footer(&self, width: usize, note: String, place: Option<String>) -> [Row; 2] {
        let mut below = vec![Cell::new(0, self.age.as_deref().unwrap_or_default())];
        below.extend(place.map(|place| Cell::right(0, width, &place)));
        [Row::new(NOTE_LINE, vec![Cell::new(0, note)]), Row::new(LAST_LINE, below)]
    }

    /// What is wrong with the updates, if there are prices for it to matter to.
    /// Without any it takes the middle of the page instead.
    fn alert_cell(&self, column: usize) -> Option<Cell> {
        let alert = self.alert.filter(|_| self.age.is_some())?;
        Some(Cell::new(column, alert).alert_if(true))
    }

    /// The lines of a list, with `extra` for the cells after the names.
    fn list_rows(
        list: &List,
        width: usize,
        terminal_width: usize,
        header: Vec<Cell>,
        extra: impl Fn(&Offer) -> Vec<Cell>,
    ) -> Vec<Row> {
        let mut rows = vec![Row::new(0.0, header)];
        rows.extend(list.visible().enumerate().map(|(i, (offer, selected))| {
            let mut cells = vec![
                Cell::new(0, cut(&offer.commodity, 13)),
                Cell::new(14, cut(&offer.terminal, terminal_width)),
                Cell::new(14 + terminal_width + 1, cut(&offer.system, 1)),
            ];
            cells.extend(extra(offer));
            Row { filled: selected.then_some(width), ..Row::new(i as f32 + 1.0, cells) }
        }));
        rows
    }

    fn goods_sheet(&self) -> Sheet {
        let list = &self.goods;
        let mut rows = Vec::new();
        if !list.is_empty() {
            let header = vec![
                Cell::new(0, "COMMODITY"),
                Cell::new(14, "TERMINAL"),
                Cell::right(31, 5, scu_word(self.filter.agg)),
                Cell::right(37, 7, "PRICE"),
            ];
            rows = Self::list_rows(list, GOODS_WIDTH, 14, header, |offer| {
                let scu = Cell::right(31, 5, &offer.scu).alert_if(offer.scarce);
                [vec![scu], price_cells(37, offer.price)].concat()
            });
        }
        let empty = list.is_empty().then(|| self.why_empty());
        self.goods_page(rows, page_text(list), empty)
    }

    /// The commodity page around `rows`.
    fn goods_page(
        &self,
        mut rows: Vec<Row>,
        place: Option<String>,
        empty: Option<&'static str>,
    ) -> Sheet {
        let [note, mut below] = self.footer(GOODS_WIDTH, self.kinds_note(), place);
        let after_age = self.age.as_ref().map_or(0, |age| age.len() + 2);
        below.cells.extend(self.alert_cell(after_age));
        rows.extend([note, below]);
        Sheet { left: 86.0, rows, empty }
    }

    fn ore_sheet(&self) -> Sheet {
        let list = &self.ore;
        let mut rows = Vec::new();
        if !list.is_empty() {
            let header = vec![
                Cell::new(0, "REFINED ORE"),
                Cell::new(14, "SELL AT"),
                Cell::right(30, 7, "PRICE"),
            ];
            rows = Self::list_rows(list, ORE_WIDTH, 13, header, |offer| {
                price_cells(30, offer.price)
            });
        }
        // Too narrow for the alert to go beside the age.
        let [mut note, below] = self.footer(ORE_WIDTH, String::new(), page_text(list));
        note.cells.extend(self.alert_cell(0));
        rows.extend([note, below]);
        // Clear of the buttons on the left and their captions.
        Sheet { left: 112.0, rows, empty: list.is_empty().then(|| self.why_empty()) }
    }

    /// Where the chosen commodity is bought and sold, best first.
    fn market_sheet(&self) -> Sheet {
        let market = &self.market;
        let name = format!(" {} ", cut(&market.name, GOODS_WIDTH - 2));
        let filled = Some(name.chars().count());
        let mut rows = vec![
            Row { filled, ..Row::new(0.0, vec![Cell::new(0, name)]) },
            Row::new(1.0, vec![Cell::new(0, market.kinds.clone())]),
        ];
        // Names what may be in the way, so that the pilot can tell.
        let mut limits = String::new();
        if self.filter.star_system.is_some() {
            limits += " HERE";
        }
        if let Some(scu) = self.filter.container_size {
            limits += &format!(" IN {scu} SCU");
        }
        let sides = [
            (2.5, "SELL AT", AggMode::BestSellPrice, &market.sell, "NOBODY BUYS IT"),
            (9.0, "BUY AT", AggMode::BestBuyPrice, &market.buy, "NOT FOR SALE"),
        ];
        for (line, title, agg, offers, none) in sides {
            let title = match offers.len() {
                ..=OFFERS => title.to_string(),
                all => format!("{title}  {OFFERS} OF {all}"),
            };
            rows.push(Row::new(line, vec![
                Cell::new(0, title),
                Cell::right(30, 6, scu_word(agg)),
                Cell::right(37, 7, "PRICE"),
            ]));
            if offers.is_empty() {
                rows.push(Row::new(line + 1.0, vec![Cell::new(0, format!("{none}{limits}"))]));
            }
            rows.extend(offers.iter().take(OFFERS).enumerate().map(|(i, offer)| {
                let mut cells = vec![
                    Cell::new(0, cut(&offer.terminal, 21)),
                    Cell::new(22, cut(&offer.system, 7)),
                    Cell::right(30, 6, &offer.scu).alert_if(offer.scarce),
                ];
                cells.extend(price_cells(37, offer.price));
                Row::new(line + 1.0 + i as f32, cells)
            }));
        }
        if let (Some(sell), Some(buy)) = (market.sell.first(), market.buy.first()) {
            let margin = format!("MARGIN  {} PER SCU", format_thousands(sell.price - buy.price));
            rows.push(Row::new(15.5, vec![Cell::new(0, margin)]));
        }
        let place = match self.goods.offers().len() {
            0 => None,
            all if self.goods.lists_chosen() => Some(format!("{}/{all}", self.goods.line() + 1)),
            all => Some(format!("-/{all}")),
        };
        self.goods_page(rows, place, None)
    }

    fn fill(&mut self, uex: &UexData) {
        let filter = self.effective();
        self.goods.refill(best_offers(uex, &filter), self.expanded);
        let ores = CommodityFilter { refined_ore: true, ..Default::default() };
        self.ore.refill(best_offers(uex, &ores), false);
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
        let offers = |agg| -> Vec<Offer> {
            uex.offers(commodity, filter, agg).into_iter().map(|tc| offer(tc, agg)).collect()
        };
        let known = uex.terminal_commodities.iter().find(|tc| tc.commodity.name == commodity);
        let kinds = known.map_or(vec![], |tc| {
            let c = &tc.commodity;
            vec![
                (c.is_mineral, "MINERAL"),
                (c.is_refined, "REFINED"),
                (c.is_raw, "RAW"),
                (c.is_harvestable, "HARVEST"),
                (c.is_illegal, "ILLEGAL"),
            ]
        });
        let kinds: Vec<_> = kinds.iter().filter(|(is, _)| *is == 1).map(|(_, name)| *name).collect();
        Self {
            name: short_name(commodity),
            kinds: kinds.join("  "),
            sell: offers(AggMode::BestSellPrice),
            buy: offers(AggMode::BestBuyPrice),
        }
    }
}

fn scu_word(agg: AggMode) -> &'static str {
    match agg {
        AggMode::BestSellPrice => "DMND",
        AggMode::BestBuyPrice => "STOCK",
    }
}

fn page_text(list: &List) -> Option<String> {
    (!list.is_empty()).then(|| format!("PG {}/{}", list.page() + 1, list.pages()))
}

fn cut(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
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

/// Fills the lists of each MFD from the prices and its filters, when either has
/// changed. New prices keep the pilot's place.
pub fn fill_lists(uex: Res<UexData>, mut windows: Query<&mut Trade>) {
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
fn best_offers(uex: &UexData, filter: &CommodityFilter) -> Vec<Offer> {
    let mut best = uex.best_prices(filter);
    best.sort_by_key(|tc| (Reverse(filter.agg.price(tc)), &tc.commodity.name));
    best.into_iter().map(|tc| offer(tc, filter.agg)).collect()
}

fn offer(tc: &TerminalCommodity, agg: AggMode) -> Offer {
    // UEX's levels run from 1, empty, to 7, full.
    let (scu, scarce) = match agg {
        AggMode::BestSellPrice => (tc.demand(), tc.prices.status_sell >= 6),
        AggMode::BestBuyPrice => (tc.stock(), tc.prices.status_buy <= 2),
    };
    let system = tc.terminal.as_ref().map_or("", |t| t.star_system_name.as_str());
    // Gateways carry their own system in the name, which has its own column.
    let terminal = tc.prices.terminal_name.replace(&format!(" ({system})"), "");
    Offer {
        id: tc.commodity.name.clone(),
        commodity: short_name(&tc.commodity.name),
        terminal: terminal.to_uppercase(),
        system: system.to_uppercase(),
        scu: scu_text(scu),
        scarce,
        price: agg.price(tc),
    }
}

/// The lists cut off what doesn't fit; this makes sure that they still differ.
fn short_name(commodity: &str) -> String {
    commodity.replace("Ammunition - Size ", "Ammo S").to_uppercase()
}

/// The number and its unit, if any. At most 7 characters together.
fn price_text(price: i64) -> (String, &'static str) {
    match price {
        ..1_000_000 => (format_thousands(price), ""),
        ..100_000_000 => (format!("{:.2}", price as f64 / 1e6), "M"),
        _ => ((price / 1_000_000).to_string(), "M"),
    }
}

/// A price against the right edge of the 7 characters from `column`. Millions
/// must not be mistaken for a small price, so their unit stands out.
fn price_cells(column: usize, price: i64) -> Vec<Cell> {
    let (number, unit) = price_text(price);
    let width = 7 - unit.len();
    let mut cells = vec![Cell::right(column, width, &number)];
    if !unit.is_empty() {
        cells.push(Cell::new(column + width, unit).unit());
    }
    cells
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
    use crate::settings::ColorClass;
    use crate::table::tests::offers;
    use crate::uex::{Commodity, Terminal};

    /// UEX's row for `price` at a terminal in `system`, sold and bought alike.
    fn row(commodity: &str, system: &str, planet: &str, price: i64) -> TerminalCommodity {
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

    fn data() -> UexData {
        UexData {
            terminal_commodities: vec![
                row("Gold", "Stanton", "Hurston", 900),
                row("Gold", "Pyro", "Bloom", 500),
                row("Tin", "Stanton", "ArcCorp", 200),
                row("Tin", "Stanton", "Hurston", 100),
                row("Wax", "Pyro", "Bloom", 50),
            ],
            fetched: Some(std::time::SystemTime::now()),
            status: UexStatus::Ready,
        }
    }

    /// Presses the keys one after another, with the lists filled in between.
    fn press(trade: &mut Trade, uex: &UexData, keys: &[TradeKey]) {
        trade.fill(uex);
        trade.age = Some("FETCHED 1 MIN AGO".into());
        for key in keys {
            trade.press(*key);
            if trade.stale {
                trade.fill(uex);
            }
        }
    }

    fn label(trade: &Trade, key: TradeKey) -> Option<String> {
        trade.face(key).map(|face| face.label)
    }

    /// The text of each line, columns separated by a bar.
    fn text(trade: &Trade, panel: Panel) -> Vec<String> {
        let Shown::Sheet(sheet) = trade.show(panel) else { panic!("{panel:?} isn't a sheet") };
        let line = |row: &Row| {
            row.cells.iter().map(|cell| cell.text.trim()).collect::<Vec<_>>().join("|")
        };
        sheet.rows.iter().map(line).collect()
    }

    const DOWN: TradeKey = TradeKey::Down(Panel::Goods);

    #[test]
    fn a_choice_goes_round_and_reset_clears_every_one() {
        let mut trade = Trade::default();
        let mut round = |key, words: &[&str]| {
            for word in words {
                let label = label(&trade, key).unwrap();
                assert_eq!(label.split_once('\n').unwrap().1, *word);
                trade.press(key);
            }
        };
        round(TradeKey::Raw, &["ANY", "ONLY", "OMIT", "ANY"]);
        round(TradeKey::System, &["ALL", "STANTON", "PYRO", "NYX", "ALL"]);
        round(TradeKey::Place(2), &["ANY", "ONLY", "OMIT", "ANY"]);
        round(TradeKey::Size, &["ANY", "32", "24"]);
        round(TradeKey::Price, &["SELL", "BUY", "SELL"]);
        trade.press(TradeKey::Reset);
        assert_eq!(trade.filter, CommodityFilter::default());
    }

    #[test]
    fn buyable_goes_blank_and_dead_when_looking_for_where_to_buy() {
        let mut trade = Trade::default();
        trade.press(TradeKey::Buyable);
        assert_eq!(trade.kinds_note(), "+BUYABLE");
        trade.press(TradeKey::Price);
        trade.press(TradeKey::Buyable);
        assert_eq!((label(&trade, TradeKey::Buyable), trade.filter.buyable), (None, Some(true)));
        assert_eq!(trade.kinds_note(), "");
    }

    #[test]
    fn planets_are_those_of_the_system_and_are_kept_for_when_it_comes_back() {
        let (mut trade, uex) = (Trade::default(), data());
        assert_eq!(label(&trade, TradeKey::Place(0)), None);
        assert!(matches!(trade.show(Panel::Planets), Shown::Lines(l) if l.len() == 2));
        press(&mut trade, &uex, &[TradeKey::System, TradeKey::Place(2)]);
        assert_eq!(label(&trade, TradeKey::Place(2)).unwrap(), "HURSTON\nONLY");
        assert_eq!(label(&trade, TradeKey::Planets { open: false }).unwrap(), "PLNT\nHURSTON");
        assert_eq!(trade.goods.offers()[1].terminal, "HURSTON SHOP");

        // Pyro has none of its own chosen, so all of it counts.
        press(&mut trade, &uex, &[TradeKey::System]);
        assert_eq!(trade.goods.offers().len(), 2);
        assert_eq!(label(&trade, TradeKey::Planets { open: false }).unwrap(), "PLNT\nALL");
        press(&mut trade, &uex, &[TradeKey::Place(0), TradeKey::Place(0)]);
        assert_eq!(label(&trade, TradeKey::Planets { open: false }).unwrap(), "PLNT\n-PYRO I");
        press(&mut trade, &uex, &[TradeKey::Place(2), TradeKey::Place(2)]);
        assert_eq!(label(&trade, TradeKey::Planets { open: false }).unwrap(), "PLNT\n-2");
        assert!(trade.goods.is_empty(), "nothing but Bloom in Pyro here");

        press(&mut trade, &uex, &[TradeKey::System, TradeKey::System]);
        assert_eq!(trade.goods.offers().len(), 3, "all systems again");
        press(&mut trade, &uex, &[TradeKey::System]);
        assert_eq!(label(&trade, TradeKey::Planets { open: false }).unwrap(), "PLNT\nHURSTON");
    }

    #[test]
    fn the_note_names_the_kinds_and_always_fits() {
        let mut trade = Trade::default();
        for key in [TradeKey::Mineral, TradeKey::Refined, TradeKey::Raw, TradeKey::Harvest] {
            trade.press(key);
        }
        trade.press(TradeKey::Raw);
        assert_eq!(trade.kinds_note(), "+MINERAL +REFINED -RAW +HARVEST");
        trade.press(TradeKey::Illegal);
        assert_eq!(trade.kinds_note(), "+MINERAL +REFINED -RAW +HARVEST +ILLEGAL");
        trade.press(TradeKey::Buyable);
        assert_eq!(trade.kinds_note(), "6 FILTERS");
    }

    #[test]
    fn numbers_fit_their_columns() {
        for (price, text) in [(999_999, "999,999"), (34_000_000, "34.00|M"), (250_000_000, "250|M")] {
            let cells = price_cells(37, price);
            assert_eq!(cells.iter().map(|c| c.text.trim()).collect::<Vec<_>>().join("|"), text);
            let end = |cell: &Cell| cell.column + cell.text.len();
            assert_eq!(end(cells.last().unwrap()), 44);
            assert!(cells.windows(2).all(|pair| end(&pair[0]) == pair[1].column));
        }
        for (scu, text) in [(0, "-"), (99_999, "99999"), (250_000, "250K"), (1_248_160_000, "1248M")] {
            assert_eq!(scu_text(scu), text);
        }
    }

    #[test]
    fn an_empty_list_says_why_and_has_no_line_to_move() {
        let mut trade = Trade::default();
        let mut why = |status, fetched: Option<u64>| {
            trade.alert = alert(status);
            trade.age = fetched.map(|minutes| age(Some(Duration::from_secs(minutes * 60))));
            let Shown::Sheet(sheet) = trade.show(Panel::Goods) else { panic!("not a sheet") };
            (sheet.empty.unwrap(), text(&trade, Panel::Goods).last().unwrap().clone())
        };
        let failed = UexStatus::Failed(Failure::NoConnection);
        assert_eq!(why(UexStatus::Loading, None), ("LOADING", "".into()));
        assert_eq!(why(UexStatus::NoKey, None), ("NO UEX KEY", "".into()));
        assert_eq!(why(failed, None), ("NO CONNECTION", "".into()));
        let old = "FETCHED 2 H AGO|NO CONNECTION".into();
        assert_eq!(why(failed, Some(150)), ("NO MATCHES", old));
        for key in [TradeKey::Up(Panel::Goods), DOWN, TradeKey::Expand] {
            assert_eq!(trade.face(key), None);
        }
    }

    #[test]
    fn the_line_starts_over_with_another_selection() {
        let (mut trade, uex) = (Trade::default(), data());
        press(&mut trade, &uex, &[DOWN]);
        assert_eq!(trade.goods.line(), 1);
        press(&mut trade, &uex, &[TradeKey::Mineral]);
        assert_eq!((trade.goods.line(), trade.goods.chosen()), (0, None));
    }

    #[test]
    fn one_commodity_shows_every_offer_and_the_margin() {
        let (mut trade, uex) = (Trade::default(), data());
        press(&mut trade, &uex, &[TradeKey::Expand]);
        assert_eq!(label(&trade, TradeKey::Expand).unwrap(), "EXP");
        assert_eq!(text(&trade, Panel::Goods), [
            "GOLD",
            "MINERAL",
            "SELL AT|DMND|PRICE",
            "HURSTON SHOP|STANTON|40|1,000",
            "BLOOM SHOP|PYRO|40|600",
            "BUY AT|STOCK|PRICE",
            "BLOOM SHOP|PYRO|30|500",
            "HURSTON SHOP|STANTON|30|900",
            "MARGIN  500 PER SCU",
            "",
            "FETCHED 1 MIN AGO|1/3",
        ]);
        // Both the arrows and GAIN go on to the next commodity.
        press(&mut trade, &uex, &[DOWN]);
        assert_eq!(text(&trade, Panel::Goods)[0], "TIN");
        trade.turn(Panel::Goods, 1);
        press(&mut trade, &uex, &[]);
        assert_eq!(text(&trade, Panel::Goods)[0], "WAX");
    }

    #[test]
    fn one_commodity_stays_while_the_filters_change_even_if_they_leave_it_out() {
        let (mut trade, uex) = (Trade::default(), data());
        // Tin, which Pyro doesn't trade.
        press(&mut trade, &uex, &[DOWN, TradeKey::Expand, TradeKey::System, TradeKey::System]);
        let shown = text(&trade, Panel::Goods);
        assert_eq!((shown[0].as_str(), shown[3].as_str()), ("TIN", "NOBODY BUYS IT HERE"));
        assert_eq!(shown[5], "NOT FOR SALE HERE");
        assert!(shown.last().unwrap().ends_with("|-/2"));
        press(&mut trade, &uex, &[TradeKey::System, TradeKey::System]);
        assert!(text(&trade, Panel::Goods).last().unwrap().ends_with("|2/3"));

        // Back to a list that doesn't have it: the best of that list.
        press(&mut trade, &uex, &[TradeKey::System, TradeKey::System, TradeKey::Expand]);
        assert_eq!((trade.goods.line(), trade.goods.chosen()), (0, None));
        press(&mut trade, &uex, &[TradeKey::Expand, TradeKey::Reset]);
        assert_eq!(label(&trade, TradeKey::Expand).unwrap(), "NORM");
    }

    /// GAIN keeps working with an empty list, when the arrows are blank.
    #[test]
    fn the_expanded_view_keeps_up_after_gain_on_an_empty_list() {
        let (mut trade, uex) = (Trade::default(), data());
        press(&mut trade, &uex, &[TradeKey::Expand, TradeKey::Raw]);
        trade.turn(Panel::Goods, 1);
        press(&mut trade, &uex, &[TradeKey::Raw, TradeKey::Raw, DOWN, TradeKey::System]);
        assert_eq!(text(&trade, Panel::Goods)[0], "TIN");
        assert!(text(&trade, Panel::Goods).last().unwrap().ends_with("|2/2"));
    }

    /// After a stall two presses can come in before the list is filled again.
    #[test]
    fn expanding_right_after_a_filter_goes_by_the_new_list() {
        let (mut trade, mut uex) = (Trade::default(), data());
        press(&mut trade, &uex, &[DOWN]);
        trade.press(TradeKey::System);
        trade.press(TradeKey::System);
        uex.terminal_commodities.remove(1);
        trade.press(TradeKey::Expand);
        trade.fill(&uex);
        assert_eq!(text(&trade, Panel::Goods)[0], "WAX");
        // Nothing to expand after all.
        press(&mut trade, &uex, &[TradeKey::Reset]);
        trade.press(TradeKey::Raw);
        trade.press(TradeKey::Expand);
        trade.fill(&uex);
        assert!(!trade.expanded && trade.goods.is_empty());
    }

    #[test]
    fn the_expanded_view_names_the_limits_and_ignores_planets_elsewhere() {
        let (mut trade, uex) = (Trade::default(), data());
        let only_hurston = [TradeKey::System, TradeKey::Place(2), TradeKey::System];
        press(&mut trade, &uex, &only_hurston);
        press(&mut trade, &uex, &[TradeKey::Expand]);
        assert_eq!(text(&trade, Panel::Goods)[3], "BLOOM SHOP|PYRO|40|600");
        // The shops here have no boxes listed at all.
        press(&mut trade, &uex, &[TradeKey::Size]);
        assert_eq!(text(&trade, Panel::Goods)[3], "NOBODY BUYS IT HERE IN 32 SCU");
        press(&mut trade, &uex, &[TradeKey::System, TradeKey::System]);
        assert_eq!(text(&trade, Panel::Goods)[5], "NOT FOR SALE IN 32 SCU");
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

    /// An empty list mustn't trap the pilot in the expanded view.
    #[test]
    fn the_expanded_view_can_be_left_with_an_empty_list() {
        let (mut trade, uex) = (Trade::default(), data());
        press(&mut trade, &uex, &[TradeKey::Expand, TradeKey::Raw]);
        assert!(trade.goods.is_empty());
        assert_eq!(text(&trade, Panel::Goods)[0], "GOLD");
        press(&mut trade, &uex, &[TradeKey::Expand]);
        assert!(!trade.expanded);
    }

    /// Whatever is shown stays inside the columns the page has room for.
    #[test]
    fn no_line_is_too_long() {
        let mut trade = Trade::default();
        let name = "RE-AUTHORIZER CRYPTOKEY (RECALLED)";
        let long = |mut offer: Offer| {
            offer.commodity = name.into();
            offer.terminal = name.into();
            offer.scu = "1248M".into();
            offer.price = 34_567_890;
            offer
        };
        let all: Vec<_> = offers(0..1700).into_iter().map(long).collect();
        trade.goods.refill(all.clone(), false);
        trade.ore.refill(all.clone(), false);
        trade.goods.step(1650);
        trade.ore.step(1650);
        trade.market = Market {
            name: "X".repeat(99),
            kinds: "MINERAL  REFINED  RAW  HARVEST  ILLEGAL".into(),
            sell: all.clone(),
            buy: all,
        };
        trade.alert = Some("NO CONNECTION");
        trade.age = Some("FETCHED 100 H AGO".into());
        for (panel, expanded, width) in
            [(Panel::Goods, false, GOODS_WIDTH), (Panel::Goods, true, GOODS_WIDTH), (Panel::Ore, false, ORE_WIDTH)]
        {
            trade.expanded = expanded;
            let Shown::Sheet(sheet) = trade.show(panel) else { panic!("not a sheet") };
            let lines: Vec<_> = sheet.rows.iter().map(|row| row.line).collect();
            assert!(lines.windows(2).all(|pair| pair[1] - pair[0] >= 1.0), "{lines:?}");
            assert_eq!(lines.last(), Some(&LAST_LINE));
            for row in &sheet.rows {
                let mut spans: Vec<_> = row
                    .cells
                    .iter()
                    // A unit belongs right against its number.
                    .filter(|cell| cell.color != ColorClass::Secondary)
                    .filter(|cell| !cell.text.trim().is_empty())
                    .map(|cell| {
                        let padding = cell.text.len() - cell.text.trim_start().len();
                        (cell.column + padding, cell.column + cell.text.trim_end().chars().count())
                    })
                    .collect();
                spans.sort();
                assert!(spans.iter().all(|(_, end)| *end <= width), "{row:?}");
                assert!(spans.windows(2).all(|pair| pair[0].1 < pair[1].0), "{row:?}");
            }
        }
    }
}
