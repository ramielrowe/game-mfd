//! The words of the prices, laid out in columns, as Classic shows them. What there
//! is to say is in [`Trade`]: the filters, the lists and the offers.
//!
//! Above every list is its [`Answer`], which is what a pilot looks at the page for. It is
//! in a box, as the F-16 has one around the threats that HARM detects. Nothing is drawn
//! around the rest, and a filled line is the selected one.
//!
//! Columns are measured in *characters*, not pixels: the MFD font is monospace
//! (Cascadia Mono), so `centre` can turn them into exact positions.

use crate::classic::readout::Line;
use crate::classic::settings::ColorClass;
use crate::trade::{Age, Deal, List, Market, Offer, Panel, Refining, Trade, TradeKey};
use crate::uex::{AggMode, Failure, Refinery, UexStatus};

/// Lines on a page of the list.
pub const LINES: usize = 12;

/// Characters on a line of the commodity page: all that fits beside its labels.
const GOODS_WIDTH: usize = 44;
/// Characters on a line of the ore prices, which have labels on both sides.
const ORE_WIDTH: usize = 37;
/// Characters on a line of the page of one ore, which has labels only on the left.
const ONE_ORE_WIDTH: usize = 41;

/// From one line to the next, in pixels, as every height here.
pub const ROW: f32 = 29.0;

/// Top of the answer, from the top of the frame: clear of two-line labels.
pub const ANSWER_TOP: f32 = 82.0;
/// The line of its name and figure, with the edges of the box, and each line below that.
const ANSWER_NAME: f32 = 60.0;
const ANSWER_ROW: f32 = 31.0;

/// Top of the two lines below a list: a note, and the age of the prices with the page.
const NOTE: f32 = 581.0;
pub const LAST: f32 = NOTE + ROW;

/// How many offers the expanded view lists for each direction, and how many places the page
/// of one ore has in each of its lists.
const OFFERS: usize = 5;
/// How many places to sell there are on that page if no refinery is.
const ONLY_SELLING: usize = 11;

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
    /// Its top, from the top of the frame.
    pub top: f32,
    pub cells: Vec<Cell>,
    /// Black on a filled background this many characters wide: selected.
    pub filled: Option<usize>,
}

impl Row {
    pub fn new(top: f32, cells: Vec<Cell>) -> Self {
        Self { top, cells, filled: None }
    }
}

/// What a page is looked at for, in a box above the rest: a name, the figure that counts,
/// larger, and lines with where to go for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub name: String,
    /// `None` if there is none to give.
    pub figure: Option<String>,
    pub lines: Vec<AnswerLine>,
}

/// A line below the name and the figure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerLine {
    /// What to do there, if this is a place.
    pub word: &'static str,
    pub text: String,
    /// Against the right edge.
    pub right: String,
    pub color: ColorClass,
}

impl Answer {
    /// The column that the places start at, behind the words.
    pub const PLACES: usize = 7;

    /// How high the box is.
    pub fn height(&self) -> f32 {
        ANSWER_NAME + self.lines.len() as f32 * ANSWER_ROW
    }

    /// Top of a line below the name.
    pub fn line_top(line: usize) -> f32 {
        ANSWER_TOP + 54.0 + line as f32 * ANSWER_ROW
    }

    /// Top of what is `gap` below the box.
    fn below(&self, gap: f32) -> f32 {
        ANSWER_TOP + self.height() + gap
    }
}

impl AnswerLine {
    fn new(word: &'static str, text: String) -> Self {
        Self { word, text, right: String::new(), color: ColorClass::Primary }
    }
}

/// Text in columns, in place of the usual centre of a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// Where the columns start, in pixels from the left of the frame.
    pub left: f32,
    /// How many characters wide it is.
    pub width: usize,
    /// `None` if there is nothing to list.
    pub answer: Option<Answer>,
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

/// How `key` looks. `None` leaves the button blank and dead.
pub fn face(trade: &Trade, key: TradeKey) -> Option<TradeFace> {
    if !trade.works(key) {
        return None;
    }
    let filter = &trade.filter;
    let plain = |label: String| {
        Some(TradeFace { label: label.to_uppercase(), highlighted: false, caption: None })
    };
    // As on the F-16: the name, with its setting on the line below.
    let set = |name: &str, setting: &str| plain(format!("{name}\n{setting}"));
    // The upper one of a pair has what they move below it.
    let arrow = |up: bool, what| {
        let face = plain(if up { "▲" } else { "▼" }.into())?;
        Some(TradeFace { caption: up.then_some(what), ..face })
    };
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
            let place = trade.planets().get(index)?;
            choice(place, filter.places.get(place).copied())
        }
        TradeKey::Planets { open } => {
            let face = set("PLNT", &planets_word(trade))?;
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
        TradeKey::Up(_) => arrow(true, "LINE"),
        TradeKey::Down(_) => arrow(false, "LINE"),
        TradeKey::Ores => {
            Some(TradeFace { highlighted: !trade.ores_hidden, ..plain("ORES".into())? })
        }
        TradeKey::Expand if trade.expanded => plain("EXP".into()),
        TradeKey::OneOre { open: true } => plain("EXP".into()),
        TradeKey::Expand | TradeKey::OneOre { .. } => plain("NORM".into()),
        TradeKey::SellAt { up } => arrow(up, "SELL"),
        TradeKey::RefineAt { up } => arrow(up, "REFINE"),
    }
}

/// Which planets the list covers. A minus means all but.
fn planets_word(trade: &Trade) -> String {
    let places = trade.effective().places;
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
fn kinds_note(trade: &Trade) -> String {
    let filter = &trade.filter;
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

pub fn show(trade: &Trade, panel: Panel) -> Shown {
    match panel {
        Panel::Goods if trade.expanded => Shown::Sheet(market_sheet(trade)),
        Panel::Goods => Shown::Sheet(goods_sheet(trade)),
        Panel::Ore => Shown::Sheet(ore_sheet(trade)),
        Panel::OneOre => Shown::Sheet(one_ore_sheet(trade)),
        Panel::Planets if trade.planets().is_empty() => {
            Shown::Lines(vec![Line::text("SELECT A SYSTEM"), Line::text("WITH SYS")])
        }
        Panel::Summary | Panel::Planets => Shown::Lines(summary(trade)),
    }
}

/// Why there is nothing to list.
fn why_empty(trade: &Trade) -> &'static str {
    match trade.age {
        Some(_) => "NO MATCHES",
        None => alert(trade.status).unwrap_or("LOADING"),
    }
}

fn summary(trade: &Trade) -> Vec<Line> {
    let offers = trade.goods.offers();
    if offers.is_empty() {
        return vec![Line::text(why_empty(trade))];
    }
    let best = match trade.filter.agg {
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
    if let Some(age) = trade.age {
        lines.extend([Line::Gap, Line::text(age_text(age))]);
    }
    lines.extend(alert(trade.status).map(Line::text));
    lines
}

/// How many characters fit in the box of an answer over a sheet of `width` characters.
const fn answer_width(width: usize) -> usize {
    width - 2
}

/// Where something is, with the star system in full, or with only the first letter of that
/// if there isn't room in `width` characters. Only then is the place cut.
fn whereabouts(place: &str, system: &str, width: usize) -> String {
    if system.is_empty() {
        return cut(place, width);
    }
    let whole = format!("{place}, {system}");
    if whole.chars().count() <= width {
        return whole;
    }
    format!("{} {}", cut(place, width - 2).trim_end(), cut(system, 1))
}

/// The line of the answer that says where to go with an offer, and what to do there.
fn go_to(word: &'static str, offer: &Offer, width: usize) -> AnswerLine {
    let room = answer_width(width) - Answer::PLACES;
    AnswerLine::new(word, whereabouts(&terminal_text(offer), &system_text(offer), room))
}

/// The selected line of a list in full.
fn list_answer(list: &List, width: usize, word: &'static str) -> Option<Answer> {
    let on = list.selected()?;
    Some(Answer {
        name: short_name(&on.name),
        figure: Some(format_thousands(on.price)),
        lines: vec![go_to(word, on, width)],
    })
}

/// Why there is no refinery to name.
fn no_refinery(refining: Refining) -> Option<&'static str> {
    match refining {
        Refining::NotLoaded => Some("NO DATA"),
        Refining::NotKnown => Some("NOT KNOWN"),
        Refining::In(..) => None,
    }
}

/// A refinery for an ore. If several are as good as the best, how many.
fn refine_at(refining: Refining, width: usize) -> AnswerLine {
    let Refining::In(on, equal) = refining else {
        let why = no_refinery(refining).unwrap_or_default();
        return AnswerLine::new("REFINE", why.into());
    };
    let bonus = on.signed();
    let right = if equal > 1 { format!("{equal} AT {bonus}") } else { bonus };
    let place = on.place.to_uppercase().replace("GATEWAY", "GTWY");
    let room = answer_width(width) - Answer::PLACES - right.len() - 1;
    AnswerLine {
        word: "REFINE",
        text: whereabouts(&place, &on.system.to_uppercase(), room),
        right,
        color: if on.is_poor() { ColorClass::Highlight } else { ColorClass::Primary },
    }
}

/// The lowest line of a sheet: how old the prices are, and where in the list this is.
fn last_line(age: impl IntoIterator<Item = Cell>, width: usize, place: Option<String>) -> Row {
    let place = place.map(|place| Cell::right(0, width, &place));
    Row::new(LAST, age.into_iter().chain(place).collect())
}

/// What is wrong with the updates, if there are prices for it to matter to.
/// Without any it takes the middle of the page instead.
fn alert_cell(trade: &Trade, column: usize) -> Option<Cell> {
    let alert = alert(trade.status).filter(|_| trade.age.is_some())?;
    Some(Cell::new(column, alert).alert_if(true))
}

/// The names of the columns at `top`, and the lines of a list below them, with `extra`
/// for the cells after the names.
fn list_rows(
    top: f32,
    list: &List,
    width: usize,
    terminal_width: usize,
    header: Vec<Cell>,
    extra: impl Fn(&Offer) -> Vec<Cell>,
) -> Vec<Row> {
    let mut rows = vec![Row::new(top, header)];
    rows.extend(list.visible(LINES).enumerate().map(|(i, (offer, selected))| {
        let mut cells = vec![
            Cell::new(0, cut(&short_name(&offer.name), 13)),
            Cell::new(14, cut(&terminal_text(offer), terminal_width)),
            Cell::new(14 + terminal_width + 1, cut(&system_text(offer), 1)),
        ];
        cells.extend(extra(offer));
        Row { filled: selected.then_some(width), ..Row::new(top + (i + 1) as f32 * ROW, cells) }
    }));
    rows
}

fn goods_sheet(trade: &Trade) -> Sheet {
    let list = &trade.goods;
    let word = match trade.filter.agg {
        AggMode::BestSellPrice => "SELL",
        AggMode::BestBuyPrice => "BUY",
    };
    let answer = list_answer(list, GOODS_WIDTH, word);
    let rows = answer.as_ref().map_or(Vec::new(), |answer| {
        let header = vec![
            Cell::new(0, "COMMODITY"),
            Cell::new(14, "TERMINAL"),
            Cell::right(31, 5, scu_word(trade.filter.agg)),
            Cell::right(37, 7, "PRICE"),
        ];
        list_rows(answer.below(22.0), list, GOODS_WIDTH, 14, header, |offer| {
            let scu = Cell::right(31, 5, &scu_text(offer.amount.unwrap_or(0))).alert_if(offer.scarce);
            [vec![scu], price_cells(37, offer.price)].concat()
        })
    });
    let empty = list.is_empty().then(|| why_empty(trade));
    goods_page(trade, answer, rows, page_text(list), empty)
}

/// The commodity page around `rows`.
fn goods_page(
    trade: &Trade,
    answer: Option<Answer>,
    mut rows: Vec<Row>,
    place: Option<String>,
    empty: Option<&'static str>,
) -> Sheet {
    let age = trade.age.map(age_text).unwrap_or_default();
    let alert = alert_cell(trade, age.len() + 2);
    rows.push(Row::new(NOTE, vec![Cell::new(0, kinds_note(trade))]));
    rows.push(last_line([Cell::new(0, age)].into_iter().chain(alert), GOODS_WIDTH, place));
    Sheet { left: 86.0, width: GOODS_WIDTH, answer, rows, empty }
}

fn ore_sheet(trade: &Trade) -> Sheet {
    let list = &trade.ore;
    let mut answer = list_answer(list, ORE_WIDTH, "SELL");
    if let (Some(answer), Some(on)) = (&mut answer, list.selected()) {
        answer.lines.push(refine_at(trade.refining(on), ORE_WIDTH));
    }
    let mut rows = answer.as_ref().map_or(Vec::new(), |answer| {
        let header = vec![
            Cell::new(0, "REFINED ORE"),
            Cell::new(14, "SELL AT"),
            Cell::right(30, 7, "PRICE"),
        ];
        list_rows(answer.below(18.0), list, ORE_WIDTH, 13, header, |offer| {
            price_cells(30, offer.price)
        })
    });
    rows.push(last_line(ore_age(trade), ORE_WIDTH, page_text(list)));
    let empty = list.is_empty().then(|| why_empty(trade));
    // Clear of the buttons on the left and their captions.
    Sheet { left: 112.0, width: ORE_WIDTH, answer, rows, empty }
}

/// How old the prices of the ores are. There is one line for that and for what is wrong with
/// the updates, which makes it shorter.
fn ore_age(trade: &Trade) -> Vec<Cell> {
    let age = trade.age.map(age_text).unwrap_or_default();
    match alert_cell(trade, 0) {
        Some(alert) => {
            let age = Cell::new(alert.text.len() + 2, age.trim_start_matches("FETCHED "));
            vec![alert, age]
        }
        None => vec![Cell::new(0, age)],
    }
}

/// Everywhere to sell and to refine the selected ore, in two lists that each have their own
/// line. The answer says where these two are.
fn one_ore_sheet(trade: &Trade) -> Sheet {
    let one = &trade.one_ore;
    let refining = trade.refining_one();
    let mut answer = list_answer(&one.sell, ONE_ORE_WIDTH, "SELL");
    let mut rows = Vec::new();
    if let Some(answer) = &mut answer {
        answer.lines.push(refine_at(refining, ONE_ORE_WIDTH));
        let top = answer.below(14.0);
        let below = top + (OFFERS + 1) as f32 * ROW + 22.0;
        rows.push(Row::new(top, vec![
            Cell::new(0, format!("SELL AT{}", line_of(&one.sell))),
            Cell::right(28, 5, scu_word(AggMode::BestSellPrice)),
            Cell::right(34, 7, "PRICE"),
        ]));
        let count = if one.refine.is_empty() { ONLY_SELLING } else { OFFERS };
        rows.extend(one.sell.visible(count).enumerate().map(|(i, (offer, selected))| {
            let mut cells = vec![
                Cell::new(0, cut(&terminal_text(offer), 19)),
                Cell::new(20, cut(&system_text(offer), 7)),
                Cell::right(28, 5, &scu_text(offer.amount.unwrap_or(0))).alert_if(offer.scarce),
            ];
            cells.extend(price_cells(34, offer.price));
            let row = Row::new(top + (i + 1) as f32 * ROW, cells);
            Row { filled: selected.then_some(ONE_ORE_WIDTH), ..row }
        }));
        if let Some(why) = no_refinery(refining) {
            // Below the places to sell, which have the room of the refineries.
            let end = rows.last().map_or(top, |row| row.top) + ROW + 12.0;
            let cells = vec![Cell::new(0, "REFINE AT"), Cell::right(0, ONE_ORE_WIDTH, why)];
            rows.push(Row::new(end.max(below), cells));
        } else {
            rows.extend(refinery_rows(below, &one.refine));
        }
    }
    rows.push(last_line(ore_age(trade), ONE_ORE_WIDTH, None));
    let empty = one.sell.is_empty().then(|| why_empty(trade));
    // Clear of the captions on the left. There is nothing on the right.
    Sheet { left: 126.0, width: ONE_ORE_WIDTH, answer, rows, empty }
}

/// The list of refineries from `top` on, with what each makes of the ore.
fn refinery_rows(top: f32, list: &List<Refinery>) -> Vec<Row> {
    let title = format!("REFINE AT{}", line_of(list));
    let mut rows = vec![Row::new(top, vec![
        Cell::new(0, title),
        Cell::right(34, 7, "YIELD"),
    ])];
    rows.extend(list.visible(OFFERS).enumerate().map(|(i, (it, selected))| {
        let cells = vec![
            Cell::new(0, cut(&it.place.to_uppercase(), 19)),
            Cell::new(20, cut(&it.system.to_uppercase(), 7)),
            Cell::right(34, 7, &it.signed()).alert_if(it.is_poor()),
        ];
        // What is less than usual stays yellow, so the fill ends before it.
        let filled = if it.is_poor() { ONE_ORE_WIDTH - 3 } else { ONE_ORE_WIDTH };
        Row { filled: selected.then_some(filled), ..Row::new(top + (i + 1) as f32 * ROW, cells) }
    }));
    rows
}

/// Which line of how many it is, behind the title of a list. Nothing for a single one.
fn line_of<T>(list: &List<T>) -> String {
    match list.len() {
        ..=1 => String::new(),
        all => format!("  {}/{all}", list.line() + 1),
    }
}

/// What one earns on the chosen commodity. If it can only be sold or only be bought, the
/// best price for that, and where. `limits` are what may be in the way of an offer.
fn market_answer(market: &Market, limits: &str) -> Answer {
    let (figure, line) = match market.deal() {
        Deal::Margin(margin) => {
            let right = if margin < 0 { "LOSS PER SCU" } else { "MARGIN PER SCU" };
            let kinds = cut(&kinds_text(market), answer_width(GOODS_WIDTH) - right.len() - 2);
            (Some(margin), AnswerLine { right: right.into(), ..AnswerLine::new("", kinds) })
        }
        Deal::Sell(offer) => (Some(offer.price), go_to("SELL", offer, GOODS_WIDTH)),
        Deal::Buy(offer) => (Some(offer.price), go_to("BUY", offer, GOODS_WIDTH)),
        Deal::None => (None, AnswerLine::new("", format!("NOT TRADED{limits}"))),
    };
    Answer {
        name: short_name(&market.name),
        figure: figure.map(format_thousands),
        lines: vec![line],
    }
}

/// Where the chosen commodity is bought and sold, best first.
fn market_sheet(trade: &Trade) -> Sheet {
    let market = &trade.market;
    // Names what may be in the way, so that the pilot can tell.
    let mut limits = String::new();
    if trade.filter.star_system.is_some() {
        limits += " HERE";
    }
    if let Some(scu) = trade.filter.container_size {
        limits += &format!(" IN {scu} SCU");
    }
    let answer = market_answer(market, &limits);
    let top = answer.below(20.0);
    let sides = [
        (top, "SELL AT", AggMode::BestSellPrice, &market.sell, "NOBODY BUYS IT"),
        (top + 6.0 * ROW + 20.0, "BUY AT", AggMode::BestBuyPrice, &market.buy, "NOT FOR SALE"),
    ];
    let mut rows = Vec::new();
    for (top, title, agg, offers, none) in sides {
        let title = match offers.len() {
            ..=OFFERS => title.to_string(),
            all => format!("{title}  {OFFERS} OF {all}"),
        };
        rows.push(Row::new(top, vec![
            Cell::new(0, title),
            Cell::right(30, 6, scu_word(agg)),
            Cell::right(37, 7, "PRICE"),
        ]));
        if offers.is_empty() {
            rows.push(Row::new(top + ROW, vec![Cell::new(0, format!("{none}{limits}"))]));
        }
        rows.extend(offers.iter().take(OFFERS).enumerate().map(|(i, offer)| {
            let mut cells = vec![
                Cell::new(0, cut(&terminal_text(offer), 21)),
                Cell::new(22, cut(&system_text(offer), 7)),
                Cell::right(30, 6, &scu_text(offer.amount.unwrap_or(0))).alert_if(offer.scarce),
            ];
            cells.extend(price_cells(37, offer.price));
            Row::new(top + (i + 1) as f32 * ROW, cells)
        }));
    }
    let place = match trade.goods.offers().len() {
        0 => None,
        all if trade.goods.lists_chosen() => Some(format!("{}/{all}", trade.goods.line() + 1)),
        all => Some(format!("-/{all}")),
    };
    goods_page(trade, Some(answer), rows, place, None)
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
        Age::Minutes(minutes) => format!("FETCHED {minutes} MIN AGO"),
        Age::Hours(hours) => format!("FETCHED {hours} H AGO"),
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
    use crate::trade::age;
    use crate::trade::tests::{data, offers, press};
    use std::time::Duration;
    use crate::uex::{Commodity, CommodityFilter, Refineries, UexData};

    fn label(trade: &Trade, key: TradeKey) -> Option<String> {
        face(trade, key).map(|face| face.label)
    }

    /// The name in the answer, its figure with the line below, and each other line of it.
    /// Then the text of each line of the sheet, columns separated by a bar.
    fn text(trade: &Trade, panel: Panel) -> Vec<String> {
        let Shown::Sheet(sheet) = show(trade, panel) else { panic!("{panel:?} isn't a sheet") };
        let mut all = Vec::new();
        if let Some(answer) = sheet.answer {
            all.push(answer.name);
            let mut figure = answer.figure;
            all.extend(answer.lines.into_iter().map(|it| {
                let line = [figure.take().unwrap_or_default(), it.word.into(), it.text, it.right];
                line.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("|")
            }));
        }
        let line = |row: &Row| {
            row.cells.iter().map(|cell| cell.text.trim()).collect::<Vec<_>>().join("|")
        };
        all.extend(sheet.rows.iter().map(line));
        all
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
        assert_eq!(kinds_note(&trade), "+BUYABLE");
        trade.press(TradeKey::Price);
        trade.press(TradeKey::Buyable);
        assert_eq!((label(&trade, TradeKey::Buyable), trade.filter.buyable), (None, Some(true)));
        assert_eq!(kinds_note(&trade), "");
    }

    #[test]
    fn planets_are_those_of_the_system_and_are_kept_for_when_it_comes_back() {
        let (mut trade, uex) = (Trade::default(), data());
        assert_eq!(label(&trade, TradeKey::Place(0)), None);
        assert!(matches!(show(&trade, Panel::Planets), Shown::Lines(l) if l.len() == 2));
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
        assert_eq!(kinds_note(&trade), "+MINERAL +REFINED -RAW +HARVEST");
        trade.press(TradeKey::Illegal);
        assert_eq!(kinds_note(&trade), "+MINERAL +REFINED -RAW +HARVEST +ILLEGAL");
        trade.press(TradeKey::Buyable);
        assert_eq!(kinds_note(&trade), "6 FILTERS");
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
            trade.age = fetched.map(|minutes| age(Some(Duration::from_secs(minutes * 60))));
            let Shown::Sheet(sheet) = show(&trade, Panel::Goods) else { panic!("not a sheet") };
            (sheet.empty.unwrap(), text(&trade, Panel::Goods).last().unwrap().clone())
        };
        let failed = UexStatus::Failed(Failure::NoConnection);
        assert_eq!(why(UexStatus::Loading, None), ("LOADING", "".into()));
        assert_eq!(why(UexStatus::NoKey, None), ("NO UEX KEY", "".into()));
        assert_eq!(why(failed, None), ("NO CONNECTION", "".into()));
        let old = "FETCHED 2 H AGO|NO CONNECTION".into();
        assert_eq!(why(failed, Some(150)), ("NO MATCHES", old));
        for key in [TradeKey::Up(Panel::Goods), DOWN, TradeKey::Expand] {
            assert_eq!(face(&trade, key), None);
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
            "500|MINERAL|MARGIN PER SCU",
            "SELL AT|DMND|PRICE",
            "HURSTON SHOP|STANTON|40|1,000",
            "BLOOM SHOP|PYRO|40|600",
            "BUY AT|STOCK|PRICE",
            "BLOOM SHOP|PYRO|30|500",
            "HURSTON SHOP|STANTON|30|900",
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

    /// The rest of a line that the list has to cut is in the answer.
    #[test]
    fn the_answer_is_the_selected_line_in_full() {
        let (mut trade, mut uex) = (Trade::default(), data());
        let row = &mut uex.terminal_commodities[2];
        row.prices.terminal_name = "Pyro Gateway (Stanton)".into();
        row.commodity.name = "Re-Authorizer Cryptokey (Recalled)".into();
        press(&mut trade, &uex, &[DOWN]);
        let shown = text(&trade, Panel::Goods);
        let whole = ["RE-AUTHORIZER CRYPTOKEY (RECALLED)", "300|SELL|PYRO GATEWAY, STANTON"];
        assert_eq!(shown[..2], whole);
        assert_eq!(shown[4], "RE-AUTHORIZER|PYRO GATEWAY|S|40|300");
        press(&mut trade, &uex, &[TradeKey::Price]);
        assert_eq!(text(&trade, Panel::Goods)[..2], ["GOLD", "500|BUY|BLOOM SHOP, PYRO"]);
        // Nothing is listed, so there is nothing to say either.
        press(&mut trade, &uex, &[TradeKey::Raw]);
        assert_eq!(text(&trade, Panel::Goods), ["+RAW", "FETCHED 1 MIN AGO"]);
    }

    /// Too long, a place keeps the first letter of its star system.
    #[test]
    fn a_long_place_is_cut_before_its_star_system_is_lost() {
        let long = "AREA18 TRADE AND DEVELOPMENT DIVISION";
        assert_eq!(whereabouts(long, "STANTON", 46), format!("{long}, STANTON"));
        assert_eq!(whereabouts(long, "STANTON", 45), format!("{long} S"));
        assert_eq!(whereabouts(long, "STANTON", 28), "AREA18 TRADE AND DEVELOPME S");
        // No space is left where it was cut between two words.
        assert_eq!(whereabouts(long, "STANTON", 15), "AREA18 TRADE S");
        assert_eq!(whereabouts("SHOP", "", 28), "SHOP");
    }

    #[test]
    fn without_a_margin_the_best_price_is_the_answer() {
        let (mut trade, uex) = (Trade::default(), data());
        let mut answer = |sell: &str, buy: &str, keys: &[TradeKey]| {
            let mut uex = UexData { terminal_commodities: uex.terminal_commodities.clone(), ..data() };
            uex.terminal_commodities.truncate(1);
            uex.terminal_commodities[0].prices.price_sell = sell.into();
            uex.terminal_commodities[0].prices.price_buy = buy.into();
            trade = Trade::default();
            press(&mut trade, &uex, keys);
            text(&trade, Panel::Goods)[1].clone()
        };
        let expand = [TradeKey::Expand];
        assert_eq!(answer("900", "250", &expand), "650|MINERAL|MARGIN PER SCU");
        assert_eq!(answer("250", "900", &expand), "-650|MINERAL|LOSS PER SCU");
        assert_eq!(answer("900", "0", &expand), "900|SELL|HURSTON SHOP, STANTON");
        let buying = [TradeKey::Price, TradeKey::Expand];
        assert_eq!(answer("0", "250", &buying), "250|BUY|HURSTON SHOP, STANTON");
        let elsewhere = [TradeKey::Expand, TradeKey::System, TradeKey::System, TradeKey::Size];
        assert_eq!(answer("900", "250", &elsewhere), "NOT TRADED HERE IN 32 SCU");
    }

    #[test]
    fn the_answer_of_an_ore_names_the_best_refinery() {
        let (mut trade, mut uex) = (Trade::default(), data());
        uex.terminal_commodities[0].commodity.is_refined_ore = true;
        let mut line = |refineries: Option<&[(&str, &str, i64)]>| {
            uex.refineries = refineries.map(|all| {
                let mut refineries = Refineries::default();
                for (place, system, bonus) in all {
                    refineries.add("Gold", place, system, *bonus);
                }
                refineries.into()
            });
            press(&mut trade, &uex, &[]);
            let Shown::Sheet(sheet) = show(&trade, Panel::Ore) else { panic!("not a sheet") };
            let line = sheet.answer.unwrap().lines.remove(1);
            assert_eq!(line.word, "REFINE");
            (format!("{}|{}", line.text, line.right), line.color == ColorClass::Highlight)
        };
        let good = |text: &str| (text.to_string(), false);
        assert_eq!(line(None), good("NO DATA|"));
        assert_eq!(line(Some(&[])), good("NOT KNOWN|"));
        assert_eq!(line(Some(&[("Levski", "Nyx", 12)])), good("LEVSKI, NYX|+12"));
        assert_eq!(line(Some(&[("Levski", "Nyx", 0)])), good("LEVSKI, NYX|0"));
        // Only less than usual is worth a warning.
        assert_eq!(line(Some(&[("Levski", "Nyx", -2)])), ("LEVSKI, NYX|-2".into(), true));
        let equal = [("Pyro Gateway", "Stanton", 8), ("Levski", "Nyx", 8), ("ARC-L1", "Stanton", 7)];
        assert_eq!(line(Some(&equal)), good("PYRO GTWY, STANTON|2 AT +8"));
    }

    /// The page of one ore from the samples, after these keys.
    fn one_ore(change: fn(&mut UexData), keys: &[TradeKey]) -> Trade {
        let (mut trade, mut uex) = (Trade::default(), crate::samples::prices());
        change(&mut uex);
        press(&mut trade, &uex, keys);
        trade
    }

    #[test]
    fn one_ore_has_a_list_to_sell_and_one_to_refine() {
        let (sell, refine) = (TradeKey::SellAt { up: false }, TradeKey::RefineAt { up: false });
        let bexalite = [TradeKey::Down(Panel::Ore); 3];
        let said = |keys: &[TradeKey]| {
            text(&one_ore(|_| (), &[&bexalite[..], keys].concat()), Panel::OneOre)
        };
        let first = said(&[]);
        assert_eq!(first[..5], [
            "BEXALITE",
            "47,689|SELL|RUIN STATION, PYRO",
            "REFINE|MIC-L5, STANTON|+11",
            "SELL AT  1/7|DMND|PRICE",
            "RUIN STATION|PYRO|6550|47,689",
        ]);
        assert_eq!((first[9].as_str(), first[10].as_str()), ("REFINE AT  1/20|YIELD", "MIC-L5|STANTON|+11"));
        assert_eq!(first[14..], ["CHECKMATE|PYRO|-2", "FETCHED 1 MIN AGO"]);
        // The answer goes along with either line, and the other one stays.
        let moved = said(&[sell, sell, refine]);
        assert_eq!(moved[1..4], [
            "45,837|SELL|CBD LORVILLE, STANTON",
            "REFINE|MIC-L2, STANTON|+8",
            "SELL AT  3/7|DMND|PRICE",
        ]);
        // On a refinery that nothing is known about, a dash says so.
        let last = said(&[refine; 19]);
        assert_eq!(last[2], "REFINE|TERRA GTWY, STANTON|-");
        assert_eq!(last[1], first[1]);
    }

    /// One line says why there are no refineries, and the places to sell have their room.
    #[test]
    fn without_refineries_there_are_more_places_to_sell() {
        let many = one_ore(|uex| {
            uex.refineries = Some(Default::default());
            crate::samples::buyers(uex, 27);
        }, &[]);
        let said = text(&many, Panel::OneOre);
        assert_eq!(said[2], "REFINE|NOT KNOWN");
        assert_eq!(said.len(), 3 + 1 + ONLY_SELLING + 2);
        assert_eq!(said[4 + ONLY_SELLING], "REFINE AT|NOT KNOWN");
        // Every one of them can be reached.
        let end = one_ore(|uex| crate::samples::buyers(uex, 27), &[TradeKey::SellAt { up: false }; 26]);
        assert!(text(&end, Panel::OneOre)[1].contains("RAYARI OUTPOST 27"));
        let not_loaded = text(&one_ore(|uex| uex.refineries = None, &[]), Panel::OneOre);
        assert!(not_loaded.contains(&"REFINE AT|NO DATA".to_string()));
        // A single place has no number, as there is no other to go to.
        let one = text(&one_ore(|uex| crate::samples::buyers(uex, 1), &[]), Panel::OneOre);
        assert_eq!(one[3], "SELL AT|DMND|PRICE");
        let none = show(&one_ore(|uex| *uex = UexData::default(), &[]), Panel::OneOre);
        let Shown::Sheet(sheet) = none else { panic!("not a sheet") };
        assert!(sheet.answer.is_none() && sheet.empty.is_some());
    }

    /// Black on white it would no longer be yellow.
    #[test]
    fn the_fill_ends_before_what_a_refinery_takes_away() {
        let refine = TradeKey::RefineAt { up: false };
        let fill = |times: usize| {
            let keys = [&[TradeKey::Down(Panel::Ore); 3][..], &vec![refine; times]].concat();
            let Shown::Sheet(sheet) = show(&one_ore(|_| (), &keys), Panel::OneOre) else {
                panic!("not a sheet")
            };
            let filled = |row: &&Row| row.filled.is_some();
            let row = sheet.rows.iter().filter(filled).nth(1).expect("each list has one");
            let figure = row.cells.last().unwrap();
            (figure.text.trim().to_string(), figure.color == ColorClass::Highlight, row.filled)
        };
        assert_eq!(fill(0), ("+11".into(), false, Some(ONE_ORE_WIDTH)));
        assert_eq!(fill(4), ("-2".into(), true, Some(ONE_ORE_WIDTH - 3)));
        assert_eq!(fill(19), ("-".into(), false, Some(ONE_ORE_WIDTH)));
    }

    /// Beside a fault there is no room for the whole sentence.
    #[test]
    fn the_ore_prices_say_what_is_wrong_and_how_old_they_are() {
        let (mut trade, mut uex) = (Trade::default(), data());
        uex.terminal_commodities[0].commodity.is_refined_ore = true;
        press(&mut trade, &uex, &[]);
        assert_eq!(text(&trade, Panel::Ore).last().unwrap(), "FETCHED 1 MIN AGO|PG 1/1");
        trade.status = UexStatus::Failed(Failure::NoConnection);
        assert_eq!(text(&trade, Panel::Ore).last().unwrap(), "NO CONNECTION|1 MIN AGO|PG 1/1");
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
        trade.age = Some(Age::Hours(100));
        let mut refineries = Refineries::default();
        for i in 0..20 {
            refineries.add(name, &format!("A Very Long Way From Anything {i}"), "Stanton", -100);
        }
        trade.one_ore.name = name.into();
        trade.one_ore.sell.refill(trade.market.sell.clone(), false);
        trade.one_ore.sell.step(1650);
        trade.one_ore.refine.refill(refineries.of(name).to_vec(), false);
        trade.refineries = Some(refineries.into());
        for (panel, expanded, width) in [
            (Panel::Goods, false, GOODS_WIDTH),
            (Panel::Goods, true, GOODS_WIDTH),
            (Panel::Ore, false, ORE_WIDTH),
            (Panel::OneOre, false, ONE_ORE_WIDTH),
        ] {
            trade.expanded = expanded;
            let Shown::Sheet(sheet) = show(&trade, panel) else { panic!("not a sheet") };
            let lines: Vec<_> = sheet.rows.iter().map(|row| row.top).collect();
            assert!(lines.windows(2).all(|pair| pair[1] - pair[0] >= ROW), "{lines:?}");
            assert_eq!(lines.last(), Some(&LAST));
            let answer = sheet.answer.expect("something is listed");
            assert!(ANSWER_TOP + answer.height() + 14.0 <= lines[0], "{lines:?}");
            for line in answer.lines {
                let column = if line.word.is_empty() { 0 } else { Answer::PLACES };
                assert!(line.word.len() < Answer::PLACES);
                let gap = usize::from(!line.right.is_empty());
                let wide = column + line.text.chars().count() + gap + line.right.len();
                assert!(wide <= answer_width(width), "{line:?}");
            }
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
