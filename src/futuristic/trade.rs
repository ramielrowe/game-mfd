//! Trade: the best deal, large, and the rest below it. With its details, its filters and
//! the planets.

use std::borrow::Cow;

use crate::canvas::Rgb;
use crate::f16::{CurrentPage, PageId};
use crate::seen::Seen;
use crate::trade::{Age, Deal, List, Offer, Panel, SIZES, SYSTEMS, Trade, TradeKey};
use crate::uex::{AggMode, Commodity, Failure, UexStatus};

use super::format::{self, grouped, price};
use super::keys::{Deed, Key, Keys, Kind};
use super::look::*;
use super::pages::*;
use super::pen::{Pen, Words, fit, wide, words};
use super::solids;

/// Lines of the list on a page.
pub const LINES: usize = 11;

/// Whether the details of one item are open.
pub fn is_expanded(seen: &Seen) -> bool {
    seen.page == CurrentPage::Registered(TRADE) && seen.trade.expanded
}

// ---------------------------------------------------------------------------
// The keys.
// ---------------------------------------------------------------------------

fn press(key: Key, does: TradeKey) -> Key {
    key.does(Deed::Trade(does))
}

fn sells(trade: &Trade) -> bool {
    trade.filter.agg == AggMode::BestSellPrice
}

/// The keys at the top of Trade and of the pages below it. The one of the page that is
/// `open` is lit.
fn top(keys: &mut Keys, trade: &Trade, open: Option<PageId>) {
    let system = SYSTEMS.iter().position(|(name, _)| Some(*name) == trade.filter.star_system);
    let names = ["All", SYSTEMS[0].0, SYSTEMS[1].0, SYSTEMS[2].0];
    let system_key = Key::choice("System", &names, Some(system.map_or(0, |i| i + 1)));
    keys.put(19, press(system_key, TradeKey::System));
    let side = Key::choice("Where to", &["Sell", "Buy"], Some(usize::from(!sells(trade))));
    keys.put(18, press(side, TradeKey::Price));

    let page = |name, page: PageId, value: Cow<'static, str>| {
        let key = match open == Some(page) {
            true => Key::open_page(name, TRADE),
            false => Key::page(name, page),
        };
        key.value(value)
    };
    // Without a system there are none to choose.
    if system.is_some() || open == Some(PLANETS) {
        keys.put(17, page("Planets", PLANETS, chosen_planets(trade)));
    }
    let set = match filter_words(trade).len() {
        0 => "None".into(),
        count => format!("{count} set").into(),
    };
    keys.put(16, page("Filters", FILTERS, set));
    keys.put(15, press(Key::once("Clear\nall"), TradeKey::Reset));
}

pub fn keys(keys: &mut Keys, seen: &Seen) {
    let trade = seen.trade;
    top(keys, trade, None);
    let (up, down) = (TradeKey::Up(Panel::Goods), TradeKey::Down(Panel::Goods));
    if trade.works(up) {
        keys.put(0, press(Key::step("Up", true), up));
        keys.put(1, press(Key::step("Down", false), down));
    }
    if trade.works(TradeKey::Expand) {
        let kind = Kind::Page { open: trade.expanded };
        keys.put(2, press(Key::new(kind, "Details"), TradeKey::Expand));
    }
}

/// Any, only these, or all but these.
fn three(name: &'static str, set: Option<bool>, does: TradeKey) -> Key {
    let set = match set {
        None => 0,
        Some(true) => 1,
        Some(false) => 2,
    };
    press(Key::choice(name, &["Any", "Only", "Hide"], Some(set)), does)
}

pub fn filter_keys(keys: &mut Keys, seen: &Seen) {
    let trade = seen.trade;
    let filter = &trade.filter;
    top(keys, trade, Some(FILTERS));
    keys.put(0, three("Mineral", filter.mineral, TradeKey::Mineral));
    keys.put(1, three("Refined", filter.refined, TradeKey::Refined));
    keys.put(14, three("Raw", filter.raw, TradeKey::Raw));
    keys.put(13, three("Harvested", filter.harvestable, TradeKey::Harvest));
    keys.put(12, three("Illegal", filter.illegal, TradeKey::Illegal));
    // What you can buy is always sold by a shop.
    if trade.works(TradeKey::Buyable) {
        keys.put(11, three("In shops", filter.buyable, TradeKey::Buyable));
    }
    let size = SIZES.iter().position(|size| Some(*size) == filter.container_size);
    let kind = Kind::Choice { n: SIZES.len() + 1, lit: Some(size.map_or(0, |i| i + 1)) };
    let word = filter.container_size.map_or("Any".into(), |size| format!("{size} SCU"));
    keys.put(10, press(Key::new(kind, "Box size").value(word), TradeKey::Size));
}

pub fn planet_keys(keys: &mut Keys, seen: &Seen) {
    let trade = seen.trade;
    top(keys, trade, Some(PLANETS));
    for (i, (slot, planet)) in [0, 1, 14, 13, 12, 11].into_iter().zip(trade.planets()).enumerate() {
        let set = trade.filter.places.get(planet).copied();
        keys.put(slot, three(planet, set, TradeKey::Place(i)));
    }
}

// ---------------------------------------------------------------------------
// The words.
// ---------------------------------------------------------------------------

/// The planets that are chosen, in a word or two.
fn chosen_planets(trade: &Trade) -> Cow<'static, str> {
    let all = trade.planets();
    let set = |wanted: bool| {
        all.iter().filter(move |planet| trade.filter.places.get(*planet) == Some(&wanted))
    };
    match (set(true).count(), set(false).count()) {
        (0, 0) => "All".into(),
        (0, hidden) => format!("All but {hidden}").into(),
        (1, _) => (*set(true).next().unwrap_or(&"")).into(),
        (only, _) => format!("{only} of {}", all.len()).into(),
    }
}

/// Everything that is set on Filters.
fn filter_words(trade: &Trade) -> Vec<String> {
    let f = &trade.filter;
    let kinds = [
        (f.mineral, "Only minerals", "No minerals"),
        (f.refined, "Only refined", "No refined"),
        (f.raw, "Only raw", "No raw"),
        (f.harvestable, "Only harvested", "No harvested"),
        (f.illegal, "Only illegal", "No illegal"),
        (f.buyable.filter(|_| sells(trade)), "Only what shops sell", "Not what shops sell"),
    ];
    let word = |(set, only, hide): (Option<bool>, &str, &str)| {
        set.map(|set| if set { only } else { hide }.to_string())
    };
    let size = f.container_size.map(|size| format!("{size} SCU boxes"));
    kinds.into_iter().filter_map(word).chain(size).collect()
}

/// What is wrong with the updates, and what to do about it.
fn trouble(status: UexStatus) -> Option<(&'static str, &'static str)> {
    const BY_ITSELF: &str = "The app tries again by itself";
    Some(match status {
        UexStatus::Loading | UexStatus::Ready => return None,
        UexStatus::NoKey => ("No UEX key", "Open Settings from the tray icon"),
        UexStatus::Failed(failure) => match failure {
            Failure::NoConnection => ("No connection to UEX", "Check your internet connection"),
            Failure::KeyRejected => ("Key rejected", "Open Settings from the tray icon"),
            Failure::Blocked => ("UEX blocked us", BY_ITSELF),
            Failure::RateLimited => ("UEX asked us to wait", BY_ITSELF),
            Failure::UexError => ("UEX has a problem", BY_ITSELF),
        },
    })
}

/// Why there is nothing to list, in the middle of a page of prices.
pub fn nothing(pen: &mut Pen, trade: &Trade) {
    let (why, next) = match (trade.age, trouble(trade.status)) {
        (Some(_), _) => ("No matches", Some("Clear all brings everything back")),
        (None, Some((why, next))) => (why, Some(next)),
        (None, None) => ("Loading prices", None),
    };
    solids::say(pen, 296.0, why, next.as_slice());
}

/// The line at the bottom of every page of prices: what is wrong, or how old they are,
/// and where you are.
pub fn foot(pen: &mut Pen, trade: &Trade, x: (f64, f64), left: &str, right: &str) {
    let l = pen.l;
    let age = match trade.age {
        Some(Age::Minutes(minutes)) => format!("{minutes} min old"),
        Some(Age::Hours(hours)) => format!("{hours} h old"),
        Some(Age::Unknown) | None => "Age not known".into(),
    };
    let (mut text, start, color) = match trouble(trade.status) {
        Some((why, _)) => {
            pen.block([x.0, 646.0, 10.0, 10.0], 5.0, l.warn);
            (why.to_string(), x.0 + 18.0, l.ink)
        }
        None => (age, x.0, l.quiet),
    };
    if !left.is_empty() {
        text = format!("{text}. {left}");
    }
    pen.put(words(start, 638.0, text, SMALL, color));
    if !right.is_empty() {
        pen.put(words(x.1, 638.0, right, SMALL, l.quiet).right());
    }
}

/// A price as the answer of a page.
pub fn per_scu(x: f64, y: f64, of: i64, color: Rgb) -> Words {
    words(x - 3.0, y, price(of), BIG, color).and(" per SCU", SAY, color)
}

/// The place, without the system that a gateway has in its name: that stands beside it,
/// or is the only one that the list covers.
pub fn place(offer: &Offer) -> String {
    offer.terminal.replace(&format!(" ({})", offer.system), "")
}

/// How much there is.
fn amount(offer: &Offer) -> String {
    offer.amount.map_or("–".into(), format::amount)
}

/// How much there is, right of a place. If that is almost nothing, it stands on amber. No
/// word says so: the room is for the place.
pub fn put_amount(pen: &mut Pen, x: f64, y: f64, offer: &Offer, color: Rgb) {
    let l = pen.l;
    let text = amount(offer);
    if offer.scarce {
        let w = wide(&text, ROW);
        pen.block([x - w - 7.0, y - 1.0, w + 14.0, 28.0], 8.0, l.warn);
    }
    pen.put(words(x, y, text, ROW, if offer.scarce { l.on_warn } else { color }).right());
}

/// Where the amounts end, from the left of the list. The widest price, "888,888", begins 24 px on:
/// closer, the two would read as one number.
const AMOUNT: f64 = 466.0;

// ---------------------------------------------------------------------------
// The middle.
// ---------------------------------------------------------------------------

pub fn middle(pen: &mut Pen, seen: &Seen) {
    let trade = seen.trade;
    if trade.age.is_some() && trade.expanded && !trade.market.name.is_empty() {
        details(pen, trade);
    } else if let Some(offer) = trade.goods.offers().get(trade.goods.line()) {
        list(pen, trade, offer);
    } else {
        nothing(pen, trade);
    }
}

fn list(pen: &mut Pen, trade: &Trade, on: &Offer) {
    let (l, x0, x1) = (pen.l, LIST, FAR);
    let every_system = trade.filter.star_system.is_none();
    let (at_word, amount_word, none) = match sells(trade) {
        true => ("Sell at", "Wants", "Demand not known"),
        false => ("Buy at", "Has", "Stock not known"),
    };

    // The one you are on. A long place takes two lines.
    pen.put(words(x0, 104.0, fit(&on.name, 576.0, TANK), TANK, l.ink));
    pen.put(per_scu(x0, 143.0, on.price, l.ink));
    let at = match every_system {
        true => format!("{}, {}", place(on), on.system),
        false => place(on),
    };
    let room = x1 - x0 - wide(&price(on.price), BIG) - wide(" per SCU", SAY) - 16.0;
    let at = fit(&at, 2.0 * room, SMALL);
    if wide(&at, LABEL) * 24.0 / 22.0 <= room {
        pen.put(words(x1, 160.0, at, LABEL, l.ink).right());
    } else {
        let mut first = at.as_str();
        while wide(first, SMALL) > room
            && let Some((shorter, _)) = first.rsplit_once(' ')
        {
            first = shorter;
        }
        let rest = fit(at[first.len()..].trim_start(), room, SMALL);
        for (i, text) in [fit(first, room, SMALL), rest].into_iter().enumerate() {
            pen.put(words(x1, 136.0 + i as f64 * 25.0, text, SMALL, l.ink).right());
        }
    }
    let there = match on.amount {
        Some(amount) => format!("{amount_word} {} SCU", grouped(amount)),
        None => none.to_string(),
    };
    pen.put(words(x1, 188.0, there, SMALL, l.quiet).right());

    // The rows never move: the line does.
    let columns = [x0, x0 + 222.0, x0 + AMOUNT, x1];
    for (i, head) in ["Goods", at_word, amount_word, "Price"].into_iter().enumerate() {
        let head = words(columns[i], 232.0, head, SMALL, l.quiet);
        pen.put(if i > 1 { head.right() } else { head });
    }
    for (i, (offer, chosen)) in trade.goods.visible(LINES).enumerate() {
        let y = 258.0 + i as f64 * 34.0;
        let top = y + 5.0;
        let (ink, quiet, kind) = match chosen {
            true => (l.on_ink, l.on_ink, ROW.strong()),
            false => (l.ink, l.quiet, ROW),
        };
        if chosen {
            pen.block([x0 - 10.0, y, x1 - x0 + 20.0, 34.0], 8.0, l.ink);
        }
        pen.put(words(columns[0], top, fit(&offer.name, 216.0, kind), kind, ink));
        // The first letter of the system is enough.
        let system = match every_system {
            true => offer.system.chars().next().map_or(String::new(), |c| format!(", {c}")),
            false => String::new(),
        };
        // The letter takes room too.
        let beside = if every_system { 38.0 } else { 18.0 };
        let room = columns[2] - columns[1] - wide(&amount(offer), ROW) - beside;
        let at = fit(&place(offer), room, SMALL) + &system;
        pen.put(words(columns[1], top, at, SMALL, quiet));
        put_amount(pen, columns[2], top, offer, quiet);
        pen.put(words(x1, top, price(offer.price), ROW.strong(), ink).right());
    }

    let set = filter_words(trade);
    let mut said = sentence(set.iter().map(String::as_str));
    if said.chars().count() > 26 {
        said = format!("{} filters set", set.len());
    }
    foot(pen, trade, (x0, x1), &said, &page_of(&trade.goods, LINES));
}

pub fn page_of(list: &List, lines: usize) -> String {
    format!("Page {} of {}", list.page(lines) + 1, list.pages(lines))
}

/// The words with commas between them. Only the first begins with a capital.
fn sentence<'a>(words: impl IntoIterator<Item = &'a str>) -> String {
    let mut text = String::new();
    for word in words {
        if text.is_empty() {
            text.push_str(word);
        } else {
            let (first, rest) = word.split_at(1);
            text.extend([", ", &first.to_lowercase(), rest]);
        }
    }
    text
}

/// The line you were on, opened up: what you earn on it, and the best places to sell and
/// to buy it.
fn details(pen: &mut Pen, trade: &Trade) {
    let (l, x0, x1) = (pen.l, LIST, FAR);
    let market = &trade.market;
    let kinds = market.commodity.as_ref().map(kinds).unwrap_or_default();

    // The chosen line of the list, grown.
    pen.block([x0 - 10.0, 104.0, x1 - x0 + 20.0, 118.0], CORNER, l.ink);
    let name = fit(&market.name, 530.0 - wide(&kinds, SMALL), TANK.strong());
    pen.put(words(x0 + 6.0, 112.0, name, TANK.strong(), l.on_ink));
    pen.put(words(x1 - 6.0, 117.0, kinds, SMALL, l.on_ink).right());
    // If it can only be sold or only be bought, the best price for that, and where.
    match market.deal() {
        Deal::Margin(margin) => {
            let word = if margin < 0 { " loss per SCU" } else { " margin per SCU" };
            let figure = words(x0 + 3.0, 146.0, price(margin.abs()), BIG, l.on_ink);
            pen.put(figure.and(word, SAY, l.on_ink));
        }
        Deal::Sell(offer) => only(pen, trade, "Sell at", offer),
        Deal::Buy(offer) => only(pen, trade, "Buy at", offer),
        Deal::None => {
            let text = format!("Not traded{}", limits(trade));
            pen.put(words(x0 + 6.0, 160.0, text, TITLE, l.on_ink));
        }
    }

    let sell = ("Sell at", "Wants", "Nobody buys it");
    let buy = ("Buy at", "Has", "Not for sale");
    offers(pen, trade, 238.0, sell, &market.sell);
    offers(pen, trade, 440.0, buy, &market.buy);
    let goods = &trade.goods;
    let place = match goods.lists_chosen() && !goods.is_empty() {
        true => format!("{} of {}", goods.line() + 1, goods.offers().len()),
        false => "Not in the list".into(),
    };
    foot(pen, trade, (x0, x1), "", &place);
}

/// What may be in the way of an offer, so that the pilot can tell.
fn limits(trade: &Trade) -> String {
    let here = if trade.filter.star_system.is_some() { " here" } else { "" };
    let boxes = trade.filter.container_size.map(|size| format!(" in {size} SCU"));
    format!("{here}{}", boxes.unwrap_or_default())
}

/// The price in the grown line, with the place right of it: what to do there, then where
/// that is. The first row below has the star system, so a long place does without it.
fn only(pen: &mut Pen, trade: &Trade, to: &str, offer: &Offer) {
    let (l, x0, x1) = (pen.l, LIST, FAR);
    pen.put(per_scu(x0 + 6.0, 146.0, offer.price, l.on_ink));
    let room = x1 - x0 - 12.0 - wide(&price(offer.price), BIG) - wide(" per SCU", SAY) - 16.0;
    let at = place(offer);
    let whole = match trade.filter.star_system {
        Some(_) => format!("{to} {at}"),
        None => format!("{to} {at}, {}", offer.system),
    };
    let mut lines = wrapped(&whole, room);
    if lines.len() > 3 {
        lines = wrapped(&format!("{to} {at}"), room);
    }
    // One or two stand at the foot of the price. Three need all the room below the kinds.
    let (last, pitch) = if lines.len() > 2 { (192.0, 23.0) } else { (185.0, 25.0) };
    let top = last - pitch * (lines.len().min(3) - 1) as f64;
    for (i, line) in lines.iter().take(3).enumerate() {
        let line = fit(line, room, SMALL);
        pen.put(words(x1 - 6.0, top + i as f64 * pitch, line, SMALL, l.on_ink).right());
    }
}

/// `text` in lines of whole words, each no wider than `room` unless it is one word.
fn wrapped(text: &str, room: f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if wide(&format!("{line} {word}"), SMALL) <= room => {
                *line = format!("{line} {word}");
            }
            _ => lines.push(word.into()),
        }
    }
    lines
}

/// The five best places on one side of the market. `words` are for the place, the amount,
/// and for when there is none.
fn offers(pen: &mut Pen, trade: &Trade, y: f64, (at, much, none): (&str, &str, &str), list: &[Offer]) {
    let (l, x0, x1) = (pen.l, LIST, FAR);
    let every_system = trade.filter.star_system.is_none();
    let title = match list.len() {
        ..=5 => at.to_string(),
        count => format!("{at}, 5 of {count}"),
    };
    pen.put(words(x0, y, title, SMALL, l.quiet));
    if list.is_empty() {
        let text = format!("{none}{}", limits(trade));
        return pen.put(words(x0, y + 34.0, text, SAY, l.ink));
    }
    let columns = [x0, x0 + 222.0, x0 + AMOUNT, x1];
    pen.put(words(columns[2], y, much, SMALL, l.quiet).right());
    pen.put(words(x1, y, "Price", SMALL, l.quiet).right());
    for (i, offer) in list.iter().take(5).enumerate() {
        let y = y + 29.0 + i as f64 * 32.0;
        let kind = if i == 0 { ROW.strong() } else { ROW };
        // The system stands behind the place, or else the amount.
        let max = match every_system {
            true => 215.0,
            false => columns[2] - columns[0] - wide(&amount(offer), ROW) - 18.0,
        };
        pen.put(words(columns[0], y, fit(&place(offer), max, kind), kind, l.ink));
        if every_system {
            pen.put(words(columns[1], y, fit(&offer.system, 100.0, ROW), ROW, l.quiet));
        }
        put_amount(pen, columns[2], y, offer, l.quiet);
        pen.put(words(x1, y, price(offer.price), ROW.strong(), l.ink).right());
    }
}

fn kinds(commodity: &Commodity) -> String {
    let kinds = [
        (commodity.is_mineral, "Mineral"),
        (commodity.is_refined, "Refined"),
        (commodity.is_raw, "Raw"),
        (commodity.is_harvestable, "Harvested"),
        (commodity.is_illegal, "Illegal"),
    ];
    sentence(kinds.into_iter().filter(|(is, _)| *is == 1).map(|(_, word)| word))
}

/// What the filters leave: how many, and the best six.
pub fn whats_left(pen: &mut Pen, seen: &Seen) {
    let trade = seen.trade;
    let (l, x0, x1) = (pen.l, LEFT, RIGHT);
    let goods = trade.goods.offers();
    if goods.is_empty() {
        return nothing(pen, trade);
    }
    let unit = if goods.len() == 1 { " kind of goods" } else { " kinds of goods" };
    let count = goods.len().to_string();
    pen.put(words(x0 - 3.0, 143.0, count, BIG, l.ink).and(unit, SAY, l.ink));
    let head = if sells(trade) { "Best to sell" } else { "Dearest to buy" };
    pen.put(words(x0, 276.0, head, SMALL, l.quiet));
    pen.put(words(x1, 276.0, "Price", SMALL, l.quiet).right());
    for (i, offer) in goods.iter().take(6).enumerate() {
        let y = 308.0 + i as f64 * 36.0;
        pen.put(words(x0, y, fit(&offer.name, 260.0, ROW), ROW, l.ink));
        pen.put(words(x1, y, price(offer.price), ROW.strong(), l.ink).right());
    }
    foot(pen, trade, (x0, x1), "", "");
}

pub fn planets(pen: &mut Pen, seen: &Seen) {
    match seen.trade.planets() {
        [] => solids::say(pen, 296.0, "Pick a system first", &["With System, at the top"]),
        _ => whats_left(pen, seen),
    }
}
