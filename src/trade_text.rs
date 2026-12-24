//! The words of the prices, laid out in columns, as Classic shows them. What there
//! is to say is in [`Trade`]: the filters, the lists and the offers.
//!
//! As on the F-16, nothing is drawn around the text: no box and no title. A
//! filled line is the selected one.
//!
//! Columns are measured in *characters*, not pixels: the MFD font is monospace
//! (Cascadia Mono), so `render` can turn them into exact positions.

use crate::readout::Line;
use crate::settings::ColorClass;
use crate::trade::{Age, List, Market, Offer, Panel, Trade, TradeKey};
use crate::uex::{AggMode, Failure, UexStatus};

/// Lines on a page of the list.
pub const LINES: usize = 16;

/// Characters on a line of the commodity page: all that fits beside its labels.
const GOODS_WIDTH: usize = 44;
/// Characters on a line of the ore prices, which have labels on both sides.
const ORE_WIDTH: usize = 37;

/// Where the text below a list starts, in lines.
const NOTE_LINE: f32 = LINES as f32 + 1.15;
/// The lowest line of all: the age of the prices, and the page.
pub const LAST_LINE: f32 = NOTE_LINE + 1.0;
/// How many offers the expanded view lists for each direction.
const OFFERS: usize = 5;

/// Text that starts at a column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub column: usize,
    pub text: String,
    pub color: ColorClass,
}

impl Cell {
    pub fn new(column: usize, text: impl Into<String>) -> Self {
        Self { column, text: text.into(), color: ColorClass::Primary }
    }

    /// `text` against the right edge of a column that starts at `column`. It must
    /// fit in `width` characters.
    pub fn right(column: usize, width: usize, text: &str) -> Self {
        Self::new(column, format!("{text:>width$}"))
    }

    /// In the colour that sets a unit apart from its number.
    pub fn unit(mut self) -> Self {
        self.color = ColorClass::Secondary;
        self
    }

    /// In the colour for what needs attention, if `yes`.
    pub fn alert_if(mut self, yes: bool) -> Self {
        if yes {
            self.color = ColorClass::Highlight;
        }
        self
    }
}

/// One line of text.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// How many lines down from the top of the sheet.
    pub line: f32,
    pub cells: Vec<Cell>,
    /// Black on a filled background this many characters wide: selected.
    pub filled: Option<usize>,
}

impl Row {
    pub fn new(line: f32, cells: Vec<Cell>) -> Self {
        Self { line, cells, filled: None }
    }
}

/// Text in columns, in place of the usual centre of a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// Where the columns start, in pixels from the left of the frame.
    pub left: f32,
    pub rows: Vec<Row>,
    /// In the middle, if there is nothing to list: why.
    pub empty: Option<&'static str>,
}

/// What is drawn for a [`Panel`].
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    Sheet(Sheet),
    /// In the usual centre of a page.
    Lines(Vec<Line>),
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

impl Trade {
    /// How `key` looks. `None` leaves the button blank and dead.
    pub fn face(&self, key: TradeKey) -> Option<TradeFace> {
        if !self.works(key) {
            return None;
        }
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
            TradeKey::Up(_) | TradeKey::Down(_) => {
                let up = matches!(key, TradeKey::Up(_));
                let face = plain(if up { "▲" } else { "▼" }.into())?;
                Some(TradeFace { caption: up.then_some("LINE"), ..face })
            }
            TradeKey::Ores => {
                Some(TradeFace { highlighted: !self.ores_hidden, ..plain("ORES".into())? })
            }
            TradeKey::Expand if self.expanded => plain("EXP".into()),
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
            None => alert(self.status).unwrap_or("LOADING"),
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
            Line::pair_with_unit(short_name(&o.name), number, unit)
        }));
        if let Some(age) = self.age {
            lines.extend([Line::Gap, Line::text(age_text(age))]);
        }
        lines.extend(alert(self.status).map(Line::text));
        lines
    }

    /// The two lines below a list: a note, then how old the prices are and where
    /// in the list this is.
    fn footer(&self, width: usize, note: String, place: Option<String>) -> [Row; 2] {
        let mut below = vec![Cell::new(0, self.age.map(age_text).unwrap_or_default())];
        below.extend(place.map(|place| Cell::right(0, width, &place)));
        [Row::new(NOTE_LINE, vec![Cell::new(0, note)]), Row::new(LAST_LINE, below)]
    }

    /// What is wrong with the updates, if there are prices for it to matter to.
    /// Without any it takes the middle of the page instead.
    fn alert_cell(&self, column: usize) -> Option<Cell> {
        let alert = alert(self.status).filter(|_| self.age.is_some())?;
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
        rows.extend(list.visible(LINES).enumerate().map(|(i, (offer, selected))| {
            let mut cells = vec![
                Cell::new(0, cut(&short_name(&offer.name), 13)),
                Cell::new(14, cut(&terminal_text(offer), terminal_width)),
                Cell::new(14 + terminal_width + 1, cut(&system_text(offer), 1)),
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
                let scu = Cell::right(31, 5, &scu_text(offer.amount.unwrap_or(0))).alert_if(offer.scarce);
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
        let after_age = self.age.map_or(0, |age| age_text(age).len() + 2);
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
        let name = format!(" {} ", cut(&short_name(&market.name), GOODS_WIDTH - 2));
        let filled = Some(name.chars().count());
        let mut rows = vec![
            Row { filled, ..Row::new(0.0, vec![Cell::new(0, name)]) },
            Row::new(1.0, vec![Cell::new(0, kinds_text(market))]),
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
                    Cell::new(0, cut(&terminal_text(offer), 21)),
                    Cell::new(22, cut(&system_text(offer), 7)),
                    Cell::right(30, 6, &scu_text(offer.amount.unwrap_or(0))).alert_if(offer.scarce),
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
}

/// What kinds of commodity it is.
fn kinds_text(market: &Market) -> String {
    let Some(c) = &market.commodity else { return String::new() };
    let kinds = [
        (c.is_mineral, "MINERAL"),
        (c.is_refined, "REFINED"),
        (c.is_raw, "RAW"),
        (c.is_harvestable, "HARVEST"),
        (c.is_illegal, "ILLEGAL"),
    ];
    let kinds: Vec<_> = kinds.iter().filter(|(is, _)| *is == 1).map(|(_, name)| *name).collect();
    kinds.join("  ")
}

fn scu_word(agg: AggMode) -> &'static str {
    match agg {
        AggMode::BestSellPrice => "DMND",
        AggMode::BestBuyPrice => "STOCK",
    }
}

fn page_text(list: &List) -> Option<String> {
    (!list.is_empty()).then(|| format!("PG {}/{}", list.page(LINES) + 1, list.pages(LINES)))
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

/// How old the prices are.
fn age_text(age: Age) -> String {
    match age {
        Age::Minutes(minutes @ ..60) => format!("FETCHED {minutes} MIN AGO"),
        Age::Minutes(minutes) => format!("FETCHED {} H AGO", minutes / 60),
        Age::Unknown => "AGE UNKNOWN".into(),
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

/// A gateway carries its own system in the name, which has its own column.
fn terminal_text(offer: &Offer) -> String {
    offer.terminal.replace(&format!(" ({})", offer.system), "").to_uppercase()
}

fn system_text(offer: &Offer) -> String {
    offer.system.to_uppercase()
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
    use crate::trade::tests::{data, offers, press};
    use crate::uex::{Commodity, CommodityFilter};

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
        assert_eq!(terminal_text(&trade.goods.offers()[1]), "HURSTON SHOP");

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
            trade.status = status;
            trade.age = fetched.map(Age::Minutes);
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
        trade.turn(Panel::Goods, 1, LINES);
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
        trade.turn(Panel::Goods, 1, LINES);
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
            offer.name = name.into();
            offer.terminal = name.into();
            offer.amount = Some(1_248_160_000);
            offer.price = 34_567_890;
            offer
        };
        let all: Vec<_> = offers(0..1700).into_iter().map(long).collect();
        trade.goods.refill(all.clone(), false);
        trade.ore.refill(all.clone(), false);
        trade.goods.step(1650);
        trade.ore.step(1650);
        let all_kinds = Commodity {
            is_mineral: 1,
            is_refined: 1,
            is_raw: 1,
            is_harvestable: 1,
            is_illegal: 1,
            ..Default::default()
        };
        trade.market = Market {
            name: "X".repeat(99),
            commodity: Some(all_kinds),
            sell: all.clone(),
            buy: all,
        };
        trade.status = UexStatus::Failed(Failure::NoConnection);
        trade.age = Some(Age::Minutes(100 * 60));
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
