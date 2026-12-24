//! TRDE: the best price of each commodity, or everything about one, with the filters and
//! the planets one level below.

use crate::seen::Seen;
use crate::trade::{Deal, Offer, Panel, SIZES, SYSTEMS, Trade, TradeKey};
use crate::uex::AggMode;

use super::super::answer;
use super::super::figures::{money, short};
use super::super::legends::{At, Legend};
use super::super::lines;
use super::super::lists::{Column, Missing, Row, footer, price_message, table, why_empty};
use super::super::look::*;
use super::super::pen::{Pen, figure, words};
use super::bottom_row;

/// Where a list on the whole width begins, and its texts from `LEFT` to `RIGHT`.
const X: f64 = 102.0;
const W: f64 = 646.0;
const LEFT: f64 = 110.0;
const RIGHT: f64 = 740.0;

/// The name of a terminal. That of a gateway has its star system in it, which stands
/// beside it already.
pub fn terminal(offer: &Offer) -> String {
    offer.terminal.replace(&format!(" ({})", offer.system), "").to_uppercase()
}

/// The first letter of a star system.
pub fn initial(system: &str) -> String {
    system.chars().next().map(|letter| letter.to_uppercase().collect()).unwrap_or_default()
}

/// The lists cut what doesn't fit, and what is left has to tell these apart.
fn commodity(name: &str) -> String {
    name.replace("Ammunition - Size ", "Ammo S").to_uppercase()
}

fn buys(trade: &Trade) -> bool {
    trade.filter.agg == AggMode::BestBuyPrice
}

/// The filters by kind of cargo that are set, in words.
fn kinds(trade: &Trade) -> Vec<String> {
    let filter = &trade.filter;
    // Where to buy something is only ever about what can be bought.
    let buyable = filter.buyable.filter(|_| !buys(trade));
    let choices = [
        (filter.mineral, "MINERAL"),
        (filter.refined, "REFINED"),
        (filter.raw, "RAW"),
        (filter.harvestable, "HARVEST"),
        (filter.illegal, "ILLEGAL"),
        (buyable, "BUYABLE"),
    ];
    let set = choices.into_iter().filter_map(|(choice, name)| Some((choice?, name)));
    set.map(|(only, name)| in_words(only, name)).collect()
}

fn in_words(only: bool, name: &str) -> String {
    format!("{} {name}", if only { "ONLY" } else { "NO" })
}

/// How many planets the choices leave, and those that are named, in words.
fn planets(trade: &Trade) -> (String, Vec<String>) {
    let all = trade.planets();
    let chosen = |include| {
        all.iter().filter(move |place| trade.filter.places.get(**place) == Some(&include))
    };
    // If any planet is included, the excluded ones make no difference.
    let only = chosen(true).next().is_some();
    let named: Vec<_> = chosen(only).map(|place| in_words(only, &place.to_uppercase())).collect();
    let left = if only { named.len() } else { all.len() - named.len() };
    let word = if named.is_empty() { "ALL".into() } else { format!("{left} OF {}", all.len()) };
    (word, named)
}

/// Everything that the choices leave out, in words if they are no wider than `room`, or
/// else how much there is of it, as the legends say it.
fn choices(trade: &Trade, size: f64, room: f64) -> String {
    let (kinds, (left, places)) = (kinds(trade), planets(trade));
    let all = [kinds.as_slice(), &places].concat();
    let filters = match kinds.len() {
        0 => None,
        1 => Some("1 FILTER".into()),
        set => Some(format!("{set} FILTERS")),
    };
    let places = (!places.is_empty()).then(|| format!("{left} PLANETS"));
    let counts: Vec<String> = filters.into_iter().chain(places).collect();
    let shorter = [all.join(", "), counts.join(", ")];
    let fits = |text: &String| words(size).width(text) <= room;
    shorter.into_iter().find(fits).unwrap_or_else(|| format!("{} CHOICES", all.len()))
}

/// The same for the line below a list.
fn note(trade: &Trade) -> String {
    choices(trade, NAME, 250.0)
}

/// Whether any choice can leave something out.
fn leaves_out(trade: &Trade) -> bool {
    let filter = &trade.filter;
    let place = filter.star_system.is_some() || !planets(trade).1.is_empty();
    place || filter.container_size.is_some() || !kinds(trade).is_empty()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Open {
    List,
    Filters,
    Planets,
}

/// The same on all of these pages. The page that is open is filled.
fn legends(g: &mut Pen, seen: &Seen, open: Open) {
    let trade = seen.trade;
    let (at, word) = if buys(trade) { (1, "BUY") } else { (0, "SELL") };
    g.legend(19, Legend::choice("BEST", 2, At::Is(at), word));
    let system = trade.filter.star_system;
    let place = SYSTEMS.iter().position(|(name, _)| Some(*name) == system);
    let word = system.unwrap_or("ALL").to_uppercase();
    let at = At::Is(place.map_or(0, |place| place + 1));
    g.legend(18, Legend::choice("SYSTEM", SYSTEMS.len() + 1, at, word));
    let planets_page = Legend::page("PLANETS", open == Open::Planets);
    g.legend(16, planets_page.value(planets(trade).0));
    let set = match kinds(trade).len() {
        0 => "NONE".into(),
        set => set.to_string(),
    };
    g.legend(15, Legend::page("FILTERS", open == Open::Filters).value(set));
    g.legend(9, Legend::push("RESET"));
    bottom_row(g, seen);
}

/// The buttons of the list and of what is chosen in it.
fn list_legends(g: &mut Pen, trade: &Trade) {
    let size = trade.filter.container_size;
    let place = SIZES.iter().position(|scu| Some(*scu) == size);
    let at = At::Is(place.map_or(0, |place| place + 1));
    let word = size.map_or("ANY".into(), |scu| scu.to_string());
    g.legend(2, Legend::choice("SCU", SIZES.len() + 1, at, word));
    if trade.works(TradeKey::Up(Panel::Goods)) {
        g.step_pair([0, 1], "LINE", false);
    }
    if trade.works(TradeKey::Expand) {
        g.legend(17, Legend::page("DETAIL", trade.expanded));
    }
}

/// What a shop wants or has. It doesn't always say.
pub fn amount(offer: &Offer) -> String {
    offer.amount.map_or("-".into(), short)
}

/// The name of the column of [`amount`].
pub fn amount_name(buy: bool) -> &'static str {
    if buy { "STOCK" } else { "DMND" }
}

pub fn draw(g: &mut Pen, seen: &Seen) {
    legends(g, seen, Open::List);
    list_legends(g, seen.trade);
    if seen.trade.expanded {
        detail(g, seen.trade);
    } else {
        list(g, seen.trade);
    }
}

/// A place and its star system, as far as that is known.
pub fn whereabouts(place: &str, system: &str) -> String {
    let system = system.to_uppercase();
    if system.is_empty() { place.into() } else { format!("{place}, {system}") }
}

/// The terminal and its star system, which SYSTEM says already if one is set.
fn place(trade: &Trade, offer: &Offer) -> String {
    match trade.filter.star_system {
        Some(_) => terminal(offer),
        None => whereabouts(&terminal(offer), &offer.system),
    }
}

/// The selected line opened up, but for the place: all of what the list has to cut. Its
/// name is at `y`.
pub fn best(g: &mut Pen, y: f64, ends: [f64; 2], on: &Offer, buy: bool) {
    let wanted = match on.amount {
        Some(amount) => format!("{} SCU", money(amount)),
        None => amount(on),
    };
    let room = answer::amount(g, y, ends, amount_name(buy), &wanted, on.scarce);
    answer::name(g, y, ends[0], &commodity(&on.name), room);
    let figure = y + ANSWER_FIGURE - ANSWER_NAME;
    let beside = answer::figure_at(g, figure, ends[0], &money(on.price));
    answer::unit(g, figure, beside, "PER SCU");
}

fn list(g: &mut Pen, trade: &Trade) {
    let goods = &trade.goods;
    if goods.is_empty() {
        price_message(g, 384.0, why_empty(trade, leaves_out(trade)), &choices(trade, 26.0, 440.0));
        return footer(g, [LEFT, RIGHT], trade, "", "");
    }
    if let Some(on) = goods.offers().get(goods.line()) {
        best(g, ANSWER_NAME, [LEFT, RIGHT], on, buys(trade));
        answer::place(g, LEFT, &place(trade, on), RIGHT - LEFT);
    }
    let count = lines(Panel::Goods);
    let small = words(21.0).ink(Ink::Dim);
    // The letter of the star system, unless SYSTEM already says it for every line. Then
    // the terminals have the room that the amounts leave.
    let one_system = trade.filter.star_system.is_some();
    let amounts = goods.visible(count).map(|(offer, _)| small.width(&amount(offer)) + 12.0);
    let widest = amounts.fold(46.0, f64::max);
    let room = if one_system { (608.0 - widest - 10.0 - 392.0).min(186.0) } else { 143.0 };
    let buy = buys(trade);
    let columns = [
        Column::new("COMMODITY", LEFT, 274.0, words(24.0)),
        Column::new(if buy { "BUY AT" } else { "SELL AT" }, 392.0, room, small),
        Column::new("", 540.0, 18.0, small),
        Column::new(amount_name(buy), 558.0, 50.0, small.right()),
        Column::new("PRICE", 610.0, 130.0, figure(24.0).right()),
    ];
    let row = |(offer, selected): (&Offer, bool)| Row {
        cells: vec![
            commodity(&offer.name),
            terminal(offer),
            if one_system { String::new() } else { initial(&offer.system) },
            amount(offer),
            money(offer.price),
        ],
        marked: offer.scarce.then_some((3, Ink::Caution)).into_iter().collect(),
        selected,
    };
    let rows: Vec<_> = goods.visible(count).map(row).collect();
    table(g, [X, GOODS_TOP, W], GOODS_PITCH, &columns, &rows);
    // Almost sold out, or almost enough: a frame as well as a colour.
    for (i, (offer, selected)) in goods.visible(count).enumerate().filter(|(_, (o, _))| o.scarce) {
        let w = small.width(&amount(offer)) + 10.0;
        let y = GOODS_TOP + 24.0 + GOODS_PITCH * i as f64 + 2.0;
        let ink = if selected { Ink::Black } else { Ink::Caution };
        g.frame([613.0 - w, y, w, 28.0], 2.0, ink);
    }
    let place = format!("PAGE {}/{}", goods.page(count) + 1, goods.pages(count));
    footer(g, [LEFT, RIGHT], trade, &note(trade), &place);
}

/// How many offers there is room for on each side.
const OFFERS: usize = 5;

/// What may be in the way of an offer, so that the pilot can tell.
fn limits(trade: &Trade) -> String {
    let here = if trade.filter.star_system.is_some() { " HERE" } else { "" };
    let boxes = trade.filter.container_size.map(|scu| format!(" IN {scu} SCU"));
    format!("{here}{}", boxes.unwrap_or_default())
}

/// What one earns on the chosen commodity. If it can only be sold or only be bought, the
/// best price for that.
fn earned(g: &mut Pen, trade: &Trade) {
    let market = &trade.market;
    let kinds = market.commodity.as_ref().map_or(Vec::new(), |it| {
        let kinds = [
            (it.is_mineral, "MINERAL"),
            (it.is_refined, "REFINED"),
            (it.is_raw, "RAW"),
            (it.is_harvestable, "HARVEST"),
            (it.is_illegal, "ILLEGAL"),
        ];
        kinds.into_iter().filter(|(is, _)| *is == 1).map(|(_, kind)| kind).collect()
    });
    let name = commodity(&market.name);
    let room = answer::kinds(g, [LEFT, RIGHT], &name, &kinds.join(", "));
    answer::name(g, ANSWER_NAME, LEFT, &name, room);

    let (offer, unit) = match market.deal() {
        Deal::Margin(margin) => {
            let beside = answer::figure_at(g, ANSWER_FIGURE, LEFT, &money(margin));
            let unit = if margin < 0 { "LOSS PER SCU" } else { "MARGIN PER SCU" };
            return answer::unit(g, ANSWER_FIGURE, beside, unit);
        }
        Deal::None => {
            let words = format!("NOT TRADED{}", limits(trade));
            return answer::instead(g, LEFT, &words, RIGHT - LEFT);
        }
        Deal::Sell(offer) => (offer, "SELL PRICE PER SCU"),
        Deal::Buy(offer) => (offer, "BUY PRICE PER SCU"),
    };
    let beside = answer::figure_at(g, ANSWER_FIGURE, LEFT, &money(offer.price));
    // The star system also stands in the first line of the table.
    let places = [place(trade, offer), terminal(offer)];
    answer::unit_and_place(g, beside, unit, &places, RIGHT - beside);
}

/// Where the chosen commodity is bought and sold, best first.
fn detail(g: &mut Pen, trade: &Trade) {
    earned(g, trade);
    let (market, limits) = (&trade.market, limits(trade));
    let sides = [
        (206.0, "SELL AT", &market.sell, false, "NOBODY BUYS IT"),
        (414.0, "BUY AT", &market.buy, true, "NOT FOR SALE"),
    ];
    for (y, title, offers, buy, none) in sides {
        let small = words(21.0).ink(Ink::Dim);
        let best = match offers.len() {
            ..=OFFERS => String::new(),
            all => format!("BEST {OFFERS} OF {all}"),
        };
        let columns = [
            Column::new(title, LEFT, 280.0, words(24.0)),
            Column::new(best, 400.0, 110.0, small),
            Column::new(amount_name(buy), 530.0, 70.0, small.right()),
            Column::new("PRICE", 610.0, 130.0, figure(24.0).right()),
        ];
        let shown = offers.iter().take(OFFERS);
        let row = |offer: &Offer| Row {
            cells: vec![
                terminal(offer),
                offer.system.to_uppercase(),
                amount(offer),
                money(offer.price),
            ],
            marked: offer.scarce.then_some((2, Ink::Caution)).into_iter().collect(),
            selected: false,
        };
        let pitch = 32.0;
        table(g, [X, y, W], pitch, &columns, &shown.clone().map(row).collect::<Vec<_>>());
        for (i, offer) in shown.enumerate().filter(|(_, offer)| offer.scarce) {
            let w = small.width(&amount(offer)) + 14.0;
            g.frame([607.0 - w, y + 26.0 + pitch * i as f64, w, 28.0], 2.0, Ink::Caution);
        }
        if offers.is_empty() {
            g.text(LEFT, y + 50.0, &format!("{none}{limits}"), figure(28.0));
        }
    }
    let goods = &trade.goods;
    let place = match goods.offers().len() {
        0 => String::new(),
        all if goods.lists_chosen() => format!("{}/{all}", goods.line() + 1),
        all => format!("-/{all}"),
    };
    footer(g, [LEFT, RIGHT], trade, &note(trade), &place);
}

/// A filter: any, only these, or all but these.
fn rule(g: &mut Pen, slot: u8, name: &str, choice: Option<bool>) {
    let (at, word) = match choice {
        None => (0, "ANY"),
        Some(true) => (1, "ONLY"),
        Some(false) => (2, "OMIT"),
    };
    g.legend(slot, Legend::choice(name, 3, At::Is(at), word));
}

/// What the choices leave: how many, and the first six.
fn summary(g: &mut Pen, trade: &Trade) {
    let (x, w) = (180.0, 420.0);
    let offers = trade.goods.offers();
    if offers.is_empty() {
        price_message(g, 384.0, why_empty(trade, leaves_out(trade)), &choices(trade, 26.0, 440.0));
        return footer(g, [x + 8.0, x + w - 8.0], trade, "", "");
    }
    let (count, style) = (offers.len().to_string(), figure(80.0));
    g.text(x, 178.0, &count, style);
    let [name, fit] = match offers.len() {
        1 => ["COMMODITY", "FITS YOUR CHOICES"],
        _ => ["COMMODITIES", "FIT YOUR CHOICES"],
    };
    let beside = words(24.0).ink(Ink::Dim);
    let at = (x + style.width(&count) + 18.0, 162.0);
    g.lines(at, (name, beside), (fit, beside), 30.0);
    let title = if buys(trade) { "BEST TO BUY" } else { "BEST TO SELL" };
    let columns = [
        Column::new(title, x + 8.0, 264.0, words(24.0)),
        Column::new("PRICE", x + 282.0, 130.0, figure(24.0).right()),
    ];
    let row = |offer: &Offer| Row {
        cells: vec![commodity(&offer.name), money(offer.price)],
        ..Row::default()
    };
    let rows: Vec<_> = offers.iter().take(6).map(row).collect();
    table(g, [x, 262.0, w], 42.0, &columns, &rows);
    footer(g, [x + 8.0, x + w - 8.0], trade, "", "");
}

pub fn filters(g: &mut Pen, seen: &Seen) {
    let (trade, filter) = (seen.trade, &seen.trade.filter);
    legends(g, seen, Open::Filters);
    rule(g, 0, "MINERAL", filter.mineral);
    rule(g, 1, "REFINED", filter.refined);
    rule(g, 2, "RAW", filter.raw);
    rule(g, 3, "HARVEST", filter.harvestable);
    rule(g, 4, "ILLEGAL", filter.illegal);
    if trade.works(TradeKey::Buyable) {
        rule(g, 14, "BUYABLE", filter.buyable);
    }
    summary(g, trade);
}

/// The buttons of the planets.
const PLACES: [u8; 6] = [0, 1, 2, 3, 4, 14];

pub fn places(g: &mut Pen, seen: &Seen) {
    let trade = seen.trade;
    legends(g, seen, Open::Planets);
    if trade.planets().is_empty() {
        return price_message(g, 384.0, Missing::NoSystem, "");
    }
    for (slot, place) in PLACES.into_iter().zip(trade.planets()) {
        rule(g, slot, &place.to_uppercase(), trade.filter.places.get(place).copied());
    }
    summary(g, trade);
}
