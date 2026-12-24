//! One ore of Work: everywhere to sell it and to refine it, in two lists that each have
//! their own line. The answer above says where these two are. Nothing here goes to the game.

use crate::canvas::Rgb;
use crate::seen::Seen;
use crate::trade::{List, TradeKey};
use crate::uex::Refinery;

use super::format::{grouped, price};
use super::keys::{Deed, Key, Keys};
use super::look::*;
use super::pages::WORK;
use super::pen::{Pen, fit, wide, words};
use super::trade::{self, foot, per_scu, place, put_amount};
use super::work::{REFINE_AT, SELL_AT, bonus, refine, way, without};

/// Lines of each of the two lists.
const LINES: usize = 4;
/// Places to sell, if there are no refineries.
const ONLY_SELLING: usize = 8;
/// The heads of the first list, a head, a line, and the gap between the lists.
const TOP: f64 = 286.0;
const HEAD: f64 = 28.0;
const STEP: f64 = 32.0;
const APART: f64 = 16.0;
/// Where the star systems begin and the amounts end, in both lists.
const SYSTEM: f64 = 412.0;
const AMOUNT: f64 = 622.0;

pub fn keys(keys: &mut Keys, seen: &Seen) {
    let trade = seen.trade;
    keys.put(15, Key::open_page("Details", WORK));
    let mut pair = |slot, up, down| {
        if trade.works(up) {
            keys.put(slot, Key::step("Up", true).does(Deed::Trade(up)));
            keys.put(slot + 1, Key::step("Down", false).does(Deed::Trade(down)));
        }
    };
    pair(0, TradeKey::SellAt { up: true }, TradeKey::SellAt { up: false });
    pair(3, TradeKey::RefineAt { up: true }, TradeKey::RefineAt { up: false });
}

/// What the two keys around it move, between the keys at `slot` and the next.
fn pair_name(pen: &mut Pen, slot: usize, name: &str) {
    let middle = (CENTRES[slot] + CENTRES[slot + 1]) / 2.0;
    pen.put(words(WORDS_IN, middle - LABEL.line() / 2.0, name, LABEL, pen.l.ink));
}

pub fn middle(pen: &mut Pen, seen: &Seen) {
    let (l, trade, one) = (pen.l, seen.trade, &seen.trade.one_ore);
    if trade.works(TradeKey::SellAt { up: true }) {
        pair_name(pen, 0, "Sell");
    }
    if trade.works(TradeKey::RefineAt { up: true }) {
        pair_name(pen, 3, "Refine");
    }
    let Some(on) = one.sell.selected() else { return trade::nothing(pen, trade) };
    let (x0, x1) = (LIST, FAR);

    // The answer stands where that of Work does, with the demand at the right.
    let there = on.amount.map_or("–".into(), |amount| format!("{} SCU", grouped(amount)));
    let there = wanted(pen, &there, on.scarce);
    pen.put(words(x0, 104.0, fit(&one.name, there - 24.0 - x0, TANK), TANK, l.ink));
    pen.put(per_scu(x0, 135.0, on.price, l.ink));
    way(pen, SELL_AT, (x0, x1), "Sell at", (&place(on), &on.system), "");
    let refining = trade.refining_one();
    refine(pen, REFINE_AT, (x0, x1), refining);

    let second = |lines: usize| TOP + HEAD + lines as f64 * STEP + APART;
    if let Some(why) = without(refining) {
        // The places to sell have the room, and one line says why there is nothing else.
        let lines = selling(pen, &one.sell, ONLY_SELLING);
        let y = second(lines.max(LINES));
        pen.put(words(x0, y, "Refine at", SMALL, l.quiet));
        pen.put(words(x1, y, why, SMALL, l.ink).right());
    } else {
        selling(pen, &one.sell, LINES);
        refineries(pen, second(LINES), &one.refine);
    }
    foot(pen, trade, (x0, x1), "", "");
}

/// How much of it the place wants, on the line of the name. On amber if that is almost
/// nothing. Gives where that begins.
fn wanted(pen: &mut Pen, text: &str, scarce: bool) -> f64 {
    let (l, y, left) = (pen.l, 108.0, FAR - wide(text, LABEL));
    let (ink, gap) = if scarce { (l.on_warn, 16.0) } else { (l.ink, 8.0) };
    if scarce {
        pen.block([left - 7.0, y - 1.0, FAR - left + 14.0, 28.0], 8.0, l.warn);
    }
    pen.put(words(FAR, y, text, LABEL, ink).right());
    pen.put(words(left - gap, y, "Wants", LABEL, l.quiet).right());
    left - gap - wide("Wants", LABEL)
}

/// The title of a list, with which line of how many it is. A single one has no number.
fn title<T>(name: &str, list: &List<T>) -> String {
    match list.len() {
        ..=1 => name.into(),
        all => format!("{name}, {} of {all}", list.line() + 1),
    }
}

/// The white line, if this one is chosen. Gives where its words are, and their two inks.
fn line(pen: &mut Pen, top: f64, chosen: bool) -> (f64, Inks) {
    let l = pen.l;
    if chosen {
        pen.block([LIST - 10.0, top, FAR - LIST + 20.0, STEP], 8.0, l.ink);
        return (top + 4.0, Inks { ink: l.on_ink, quiet: l.on_ink });
    }
    (top + 4.0, Inks { ink: l.ink, quiet: l.quiet })
}

struct Inks {
    ink: Rgb,
    quiet: Rgb,
}

/// The places to sell. Gives how many lines there are.
fn selling(pen: &mut Pen, list: &List, count: usize) -> usize {
    let quiet = pen.l.quiet;
    pen.put(words(LIST, TOP, title("Sell at", list), SMALL, quiet));
    pen.put(words(AMOUNT, TOP, "Wants", SMALL, quiet).right());
    pen.put(words(FAR, TOP, "Price", SMALL, quiet).right());
    let mut lines = 0;
    for (offer, chosen) in list.visible(count) {
        let (y, on) = line(pen, TOP + HEAD + lines as f64 * STEP, chosen);
        let name = fit(&place(offer), SYSTEM - LIST - 14.0, ROW);
        pen.put(words(LIST, y, name, ROW, on.ink));
        pen.put(words(SYSTEM, y, offer.system.as_str(), SMALL, on.quiet));
        put_amount(pen, AMOUNT, y, offer, on.quiet);
        pen.put(words(FAR, y, price(offer.price), ROW.strong(), on.ink).right());
        lines += 1;
    }
    lines
}

/// The refineries, from the best to the worst, and then those that nothing is known about.
/// Only those that give more than usual are bright. A bar stands beside the ones that give
/// less, so that their figures stay easy to read.
fn refineries(pen: &mut Pen, y: f64, list: &List<Refinery>) {
    let l = pen.l;
    pen.put(words(LIST, y, title("Refine at", list), SMALL, l.quiet));
    pen.put(words(FAR, y, "Yield", SMALL, l.quiet).right());
    let top = |i: usize| y + HEAD + i as f64 * STEP;
    for (i, (it, chosen)) in list.visible(LINES).enumerate() {
        let (y, on) = line(pen, top(i), chosen);
        let (name, figure) = match it.bonus {
            Some(1..) => (on.ink, ROW.strong()),
            _ => (on.quiet, ROW),
        };
        let color = if it.bonus.is_some() { on.ink } else { on.quiet };
        pen.put(words(LIST, y, fit(&it.place, SYSTEM - LIST - 14.0, ROW), ROW, name));
        pen.put(words(SYSTEM, y, it.system.as_str(), SMALL, on.quiet));
        pen.put(words(FAR, y, bonus(it), figure, color).right());
    }
    let is_poor = |(i, (it, _)): (usize, (&Refinery, bool))| it.is_poor().then_some(i);
    let poor: Vec<_> = list.visible(LINES).enumerate().filter_map(is_poor).collect();
    if let [first, ..] = poor[..] {
        let high = poor.len() as f64 * STEP - 6.0;
        pen.block([FAR - 52.0, top(first) + 3.0, 4.0, high], 2.0, l.warn);
    }
}
