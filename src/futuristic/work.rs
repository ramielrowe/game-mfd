//! Work: the tools of the seat you are in, and what the ore is worth.

use crate::actions;
use crate::seen::Seen;
use crate::ship::{SeatMode, Tool};
use crate::trade::{Offer, Panel, Refining, SALVAGED, Trade, TradeKey};
use crate::uex::Refinery;

use super::format::{price, signed};
use super::keys::{Bar, Deed, Key, Keys};
use super::look::*;
use super::pages::{ORE, WORK_SEAT};
use super::pen::{Pen, fit, wide, words};
use super::solids::{self, Well};
use super::{fly, seat, trade};

/// Lines of the ore prices on a page.
pub const LINES: usize = 9;
/// The least that is left between the name of an ore and where it sells, and the most
/// that both get.
const GAP: f64 = 4.0;
const MOST: f64 = 176.0;
/// The lines of the answer that say where to go.
pub const SELL_AT: f64 = 211.0;
pub const REFINE_AT: f64 = 239.0;

fn tool(seen: &Seen) -> Option<Tool> {
    seen.ship.controls.tool()
}

/// Whether the ore prices are to be shown. In salvage there are others.
fn shows_ores(seen: &Seen) -> bool {
    tool(seen) != Some(Tool::Salvage) && !seen.trade.hides(Panel::Ore)
}

/// How much of a scan is done, while one runs and this page is about scanning.
fn scanning(seen: &Seen) -> Option<f64> {
    let scan = seen.held.scan.filter(|_| tool(seen) == Some(Tool::Scan))?;
    let whole = scan.until.saturating_sub(scan.since).as_secs_f64();
    Some((seen.now.saturating_sub(scan.since).as_secs_f64() / whole).min(1.0))
}

/// How long the keys on the left are.
pub fn left_keys(seen: &Seen) -> f64 {
    match tool(seen) {
        Some(Tool::Salvage) => 184.0,
        Some(_) => SHORT,
        None => 148.0,
    }
}

pub fn keys(keys: &mut Keys, seen: &Seen) {
    let tool = tool(seen);
    keys.put(19, Key::once("Ping").sends(actions::PING));
    if tool == Some(Tool::Salvage) {
        keys.put(18, Key::once("Aim\nmode").sends(actions::SALVAGE_AIM));
        keys.put(17, Key::once("Left\nhead").sends(actions::SALVAGE_LEFT));
        keys.put(16, Key::once("All\nheads").sends(actions::SALVAGE_ALL_HEADS));
        keys.put(15, Key::once("Right\nhead").sends(actions::SALVAGE_RIGHT));
    } else {
        keys.maybe(18, fly::lights(seen));
        let shown = if seen.trade.hides(Panel::Ore) { Bar::Off } else { Bar::On };
        keys.put(16, Key::toggle("Ore\nprices", shown).does(Deed::Trade(TradeKey::Ores)));
    }
    // Moving along the list, where there is one, and opening what is selected in it.
    let (up, down) = (TradeKey::Up(Panel::Ore), TradeKey::Down(Panel::Ore));
    if shows_ores(seen) && seen.trade.works(up) && scanning(seen).is_none() {
        keys.put(0, Key::step("Up", true).does(Deed::Trade(up)));
        keys.put(1, Key::step("Down", false).does(Deed::Trade(down)));
        keys.put(15, Key::page("Details", ORE));
    }
    match tool {
        Some(Tool::Mining) => {
            keys.put(2, Key::once("Laser\ntype").sends(actions::MINING_HEAD));
            keys.put(3, Key::once("Fixed\nmodule").sends(actions::MINING_PERMANENT_MODULE));
            for (i, (slot, action)) in [14, 13, 12].into_iter().zip(actions::MINING_MODULES).enumerate()
            {
                keys.put(slot, Key::once(format!("Module {}", i + 1)).sends(action));
            }
        }
        Some(Tool::Scan) => {
            let scan = Key::once("Scan");
            // Another press would start the one that runs anew.
            let runs = seen.held.scan.is_some();
            keys.put(14, if runs { scan } else { scan.sends(actions::SCAN) });
            keys.put(13, Key::step("Focus\nup", true).sends(actions::SCAN_FOCUS_UP));
            keys.put(12, Key::step("Focus\ndown", false).sends(actions::SCAN_FOCUS_DOWN));
        }
        Some(Tool::Salvage) => {
            keys.put(0, Key::step("Beams\nwider", true).sends(actions::SALVAGE_WIDER));
            keys.put(1, Key::step("Beams\ncloser", false).sends(actions::SALVAGE_NARROWER));
            keys.put(2, Key::once("Beam\naxis").sends(actions::SALVAGE_AXIS));
            keys.put(3, Key::once("Fracture").sends(actions::SALVAGE_FRACTURE));
            keys.put(4, Key::once("Disintegrate").sends(actions::SALVAGE_DISINTEGRATE));
            // Each press takes the next one.
            keys.put(14, Key::once("Head\nmodule").sends(actions::SALVAGE_HEAD_MODULE));
            keys.put(13, Key::once("Left\nmodule").sends(actions::SALVAGE_LEFT_MODULE));
            keys.put(12, Key::once("Right\nmodule").sends(actions::SALVAGE_RIGHT_MODULE));
            keys.put(11, Key::once("Structure\nmodule").sends(actions::SALVAGE_STRUCTURAL_MODULE));
        }
        None => {
            keys.put(2, seat::pick("Mining", actions::MINING_MODE));
            keys.put(3, seat::pick("Scanning", actions::SCAN_MODE));
            keys.put(4, seat::pick("Salvage", actions::SALVAGE_MODE));
        }
    }
    // Offered unless the game certainly says Salvage: a turret keeps the salvage tools on
    // the page, and may still have a load to drop.
    if seen.ship.controls.seat_mode != Some(SeatMode::Salvage) {
        keys.put(11, Key::hold("Drop\nvolatile", true, actions::JETTISON_VOLATILE));
    }
    keys.put(10, seat::opens(seen, WORK_SEAT));
}

pub fn middle(pen: &mut Pen, seen: &Seen) {
    let tool = tool(seen);
    if let Some(part) = scanning(seen) {
        return scan(pen, part);
    }
    if tool == Some(Tool::Salvage) {
        return match seen.trade.age {
            Some(_) => salvage(pen, seen.trade),
            None => trade::nothing(pen, seen.trade),
        };
    }
    if !shows_ores(seen) {
        let hidden = "Ore prices are hidden";
        return match tool {
            None => {
                solids::say(pen, 296.0, "No tools", &["Pick a seat mode on the left", hidden]);
            }
            Some(Tool::Scan) => solids::say(pen, 296.0, "Scanning", &[hidden]),
            Some(_) => solids::say(pen, 296.0, "Mining", &[hidden]),
        };
    }
    match seen.trade.ore.selected() {
        Some(on) => ores(pen, seen, on),
        None => trade::nothing(pen, seen.trade),
    }
}

/// One press scans for five seconds, and the well fills, as for every wait.
fn scan(pen: &mut Pen, part: f64) {
    let (l, (cx, cy)) = (pen.l, WELL);
    Well { part: Some(part), from: CORE, rim: 0.0, danger: false }.draw(pen);
    pen.circle(WELL, CORE, l.ink);
    pen.put(words(cx, cy - 42.0, "Scanning", TITLE, l.on_ink).center());
    let left = (actions::SCAN_HOLD.as_secs_f64() * (1.0 - part)).ceil();
    let text = if left > 0.0 { format!("{left} s to go") } else { "Done".into() };
    pen.put(words(cx, cy + 14.0, text, SAY, l.on_ink).center().steady());
}

/// The place and its system. A long place is cut before the system is.
fn at(offer: &Offer, max: f64, kind: Type) -> String {
    let system = fit(&format!(", {}", offer.system), max / 2.0, kind);
    fit(&trade::place(offer), max - wide(&system, kind), kind) + &system
}

/// What you are collecting, and where it sells best. The game says nothing about the
/// beams, the heads or the modules, so nothing here does.
fn salvage(pen: &mut Pen, trade: &Trade) {
    let (l, x0, x1) = (pen.l, 204.0, RIGHT);
    for (i, (name, offers)) in SALVAGED.iter().zip(&trade.salvaged).enumerate() {
        let y = 104.0 + i as f64 * 268.0;
        pen.put(words(x0, y + 2.0, fit(name, x1 - x0, SAY), SAY, l.ink));
        let Some((best, others)) = offers.split_first() else {
            pen.put(words(x0, y + 46.0, "Nobody buys it", LABEL, l.quiet));
            continue;
        };
        pen.put(trade::per_scu(x0, y + 41.0, best.price, l.ink));
        pen.put(words(x0, y + 124.0, at(best, x1 - x0, LABEL), LABEL, l.ink));
        for (j, offer) in others.iter().take(3).enumerate() {
            let y = y + 158.0 + j as f64 * 30.0;
            let price = price(offer.price);
            let room = x1 - x0 - wide(&price, ROW.strong()) - 16.0;
            pen.put(words(x0, y, at(offer, room, LABEL), LABEL, l.quiet));
            pen.put(words(x1, y, price, ROW.strong(), l.ink).right());
        }
    }
    trade::foot(pen, trade, (x0, x1), "", "");
}

/// Where to go with an ore: what for, and the place with its system. If there isn't room for
/// both, the first letter of the system is enough. `right` stands at the end of the line.
pub fn way(pen: &mut Pen, y: f64, (x0, x1): (f64, f64), what: &str, at: (&str, &str), right: &str) {
    let l = pen.l;
    let (x, (place, system)) = (x0 + 106.0, at);
    let taken = if right.is_empty() { 0.0 } else { wide(right, LABEL.strong()) + 24.0 };
    let room = x1 - x - taken;
    let tail = match system.chars().next() {
        None => String::new(),
        Some(_) if wide(&format!("{place}, {system}"), LABEL) <= room => format!(", {system}"),
        Some(letter) => format!(", {letter}"),
    };
    pen.put(words(x0, y, what, LABEL, l.quiet));
    let place = fit(place, room - wide(&tail, LABEL), LABEL) + &tail;
    pen.put(words(x, y, place, LABEL, l.ink));
    pen.put(words(x1, y, right, LABEL.strong(), l.ink).right());
}

/// Why there is no refinery to name.
pub fn without(refining: Refining) -> Option<&'static str> {
    match refining {
        Refining::NotLoaded => Some("Not loaded"),
        Refining::NotKnown => Some("Not known"),
        Refining::In(..) => None,
    }
}

/// What a refinery makes of the ore.
pub fn bonus(it: &Refinery) -> String {
    it.bonus.map_or("–".into(), |_| signed(it.signed()))
}

/// A refinery, and how much more than usual comes out there. If several are as good as the
/// best, how many. An amber bar stands before what is less than usual.
pub fn refine(pen: &mut Pen, y: f64, x: (f64, f64), refining: Refining) {
    let Refining::In(on, equal) = refining else {
        let why = without(refining).unwrap_or_default();
        return way(pen, y, x, "Refine at", (why, ""), "");
    };
    let bonus = bonus(on);
    let bonus = if equal > 1 { format!("{equal} at {bonus}") } else { bonus };
    if on.is_poor() {
        let left = x.1 - wide(&bonus, LABEL.strong()) - 12.0;
        pen.block([left, y + 2.0, 4.0, 22.0], 2.0, pen.l.warn);
    }
    way(pen, y, x, "Refine at", (&on.place, &on.system), &bonus);
}

/// The ore you are on, large, with where to sell and to refine it, and the list below.
fn ores(pen: &mut Pen, seen: &Seen, on: &Offer) {
    let l = pen.l;
    let (x0, x1) = (left_keys(seen) + 20.0, RIGHT);
    pen.put(words(x0, 104.0, fit(&on.name, x1 - x0, TANK), TANK, l.ink));
    pen.put(trade::per_scu(x0, 135.0, on.price, l.ink));
    way(pen, SELL_AT, (x0, x1), "Sell at", (&trade::place(on), &on.system), "");
    refine(pen, REFINE_AT, (x0, x1), seen.trade.refining(on));

    // Without a tool the keys are longer. The longest name of the whole list sets the
    // column, so that it doesn't move from page to page.
    let least = if tool(seen).is_some() { 146.0 } else { 138.0 };
    let names = seen.trade.ore.offers().iter().take(100).map(|offer| wide(&fit(&offer.name, MOST, ROW), ROW) + GAP);
    let column = names.fold(least, f64::max).min(MOST);
    let columns = [x0, x0 + column, x1];
    for (i, head) in ["Refined ore", "Sells at", "Price"].into_iter().enumerate() {
        let head = words(columns[i], 281.0, head, SMALL, l.quiet);
        pen.put(if i > 1 { head.right() } else { head });
    }
    for (i, (offer, chosen)) in seen.trade.ore.visible(LINES).enumerate() {
        let y = 307.0 + i as f64 * 35.0;
        let (ink, quiet) = if chosen { (l.on_ink, l.on_ink) } else { (l.ink, l.quiet) };
        if chosen {
            pen.block([x0 - 10.0, y, x1 - x0 + 20.0, 35.0], 8.0, l.ink);
        }
        let price = price(offer.price);
        let room = x1 - columns[1] - 6.0 - wide(&price, ROW.strong());
        pen.put(words(columns[0], y + 5.0, fit(&offer.name, column - GAP, ROW), ROW, ink));
        let at = fit(&trade::place(offer), room, SMALL);
        pen.put(words(columns[1], y + 5.0, at, SMALL, quiet));
        pen.put(words(x1, y + 5.0, price, ROW.strong(), ink).right());
    }
    let page = trade::page_of(&seen.trade.ore, LINES);
    trade::foot(pen, seen.trade, (x0, x1), "", &page);
}
