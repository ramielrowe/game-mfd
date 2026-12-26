//! The picture of a page: what stands in the middle, the keys, the row of pages and the
//! alerts, from back to front.

use crate::canvas::Picture;
use crate::f16::CurrentPage;
use crate::scripts::{Drawing, Own};
use crate::seen::Seen;

use super::keys::{Key, Kind, keys};
use super::label::label;
use super::look::*;
use super::pages::*;
use super::pen::{Pen, wide, words};
use super::solids::{self, InDisc};
use super::{State, alerts, fight, fly, foot, holds, ore, seat, settings, setup, ship, trade, work};

pub fn draw(seen: &Seen, my: &State) -> Picture {
    match seen.scripts.draw(seen, &Own::Futuristic(my)) {
        Some(drawing) => scripted(seen, my, drawing),
        None => built_in(seen, my),
    }
}

/// The furthest that the labels of a script can come in, so that there is always room to
/// say what a hold does.
const DEEPEST: f64 = 226.0;

/// The page as a script has it. The alerts and what is said during a hold are not up to the
/// script, and they are always on top.
fn scripted(seen: &Seen, my: &State, drawing: Drawing) -> Picture {
    let l = colors(seen, my);
    let ground = drawing.ground.unwrap_or(l.ground);
    let mut pen = Pen::new(l, ground, seen.now);
    pen.picture.shapes.extend(drawing.page);
    match holds::busy(seen) {
        Some(busy) => {
            let [left, right] = drawing.keys.unwrap_or([SIDE; 2]).map(|deep| deep.min(DEEPEST));
            let room = SIZE - left - right;
            let high = WELL_R + 8.0;
            pen.block([left, WELL.1 - high, room, 2.0 * high], 0.0, ground);
            busy.draw(&mut pen, room);
        }
        None => pen.picture.shapes.extend(drawing.center),
    }
    alerts::alerts(&mut pen, seen);
    pen.picture
}

/// The blank screen is as dark as it gets, by day too.
fn colors(seen: &Seen, my: &State) -> &'static Colors {
    let is_blank = seen.page == CurrentPage::Registered(BLANK);
    if is_blank { &DARK } else { my.look.colors() }
}

/// The same without any script.
pub fn built_in(seen: &Seen, my: &State) -> Picture {
    let l = colors(seen, my);
    let mut pen = Pen::new(l, if *l == DARK { l.field } else { l.ground }, seen.now);
    let [left, right] = sides(seen);
    match holds::busy(seen) {
        Some(busy) => busy.draw(&mut pen, SIZE - left - right),
        None => middle(&mut pen, seen),
    }

    let keys = keys(seen, my);
    let is_tab = |key: &Key| matches!(key.kind, Kind::Tab { .. });
    let (tabs, others): (Vec<_>, Vec<_>) = keys.iter().partition(|(_, key)| is_tab(key));
    for (slot, key) in others.into_iter().chain(tabs) {
        let len = if slot < 5 { left } else { right };
        label(&mut pen, slot, key, len, holds::finger(seen, slot, key));
    }
    // On the start screen nobody has a panel yet.
    if seen.page != CurrentPage::Init {
        alerts::alerts(&mut pen, seen);
    }
    pen.picture
}

/// How long the keys are on the left and on the right.
pub fn sides(seen: &Seen) -> [f64; 2] {
    let CurrentPage::Registered(page) = seen.page else { return [SIDE; 2] };
    match page {
        FLIGHT_SETTINGS => [settings::KEY; 2],
        SHIP => [ship::KEY; 2],
        SET_UP => [setup::KEY; 2],
        WORK => [work::left_keys(seen), SIDE],
        TRADE | ORE => [SHORT, SIDE],
        _ => [SIDE; 2],
    }
}

fn middle(pen: &mut Pen, seen: &Seen) {
    let CurrentPage::Registered(page) = seen.page else { return start(pen, seen) };
    match page {
        ALL_PAGES => all_pages(pen, seen),
        SWITCH_GAME => solids::say(pen, 296.0, "Pick a game", &["It opens on the page you had"]),
        TEST => {
            let lines = [
                "Left and bottom switch on and off",
                "Top and right react while you press",
                "Top 4 takes you back, as the knob does",
            ];
            solids::say(pen, 296.0, "Test buttons", &lines);
        }
        FLY => fly::middle(pen, seen),
        FLIGHT_SETTINGS => settings::middle(pen, seen),
        FLY_SEAT | FIGHT_SEAT | WORK_SEAT => seat::middle(pen, seen),
        FIGHT => fight::middle(pen, seen),
        SHIP => ship::middle(pen, seen),
        WORK => work::middle(pen, seen),
        ORE => ore::middle(pen, seen),
        TRADE => trade::middle(pen, seen),
        FILTERS => trade::whats_left(pen, seen),
        PLANETS => trade::planets(pen, seen),
        ON_FOOT => foot::middle(pen, seen),
        SET_UP => setup::middle(pen, seen),
        _ => {}
    }
}

/// Which screen is this? A press on the button at the arrow ties the panel to it.
fn start(pen: &mut Pen, seen: &Seen) {
    let l = pen.l;
    solids::disc(pen, WELL, l.ink);
    InDisc { figure: &seen.mfd.to_string(), name: "Screen", on: l.on_ink }.draw(pen, WELL);
    let mut say = |y, text, kind, color| pen.put(words(CENTRE, y, text, kind, color).center());
    say(446.0, "Press the button at the top", SAY, l.ink);
    say(484.0, "It ties these buttons to this screen", SMALL, l.quiet);
}

fn all_pages(pen: &mut Pen, seen: &Seen) {
    let (l, cy) = (pen.l, WELL.1);
    pen.put(words(CENTRE, cy - 30.0, "All pages", TITLE, l.ink).center());
    let share = [
        "Trade, On foot and Set up share",
        "the last button below. It keeps",
        "the one you opened last.",
    ];
    for (i, text) in share.into_iter().enumerate() {
        pen.put(words(CENTRE, cy + 34.0 + i as f64 * 28.0, text, SMALL, l.quiet).center());
    }
    let (say, dot) = match seen.ship.linked {
        true => ("Star Citizen is connected", l.ink),
        false => ("No connection to Star Citizen", l.warn),
    };
    let left = CENTRE - (wide(say, SMALL) + 20.0) / 2.0;
    pen.block([left, 516.0, 10.0, 10.0], 5.0, dot);
    pen.put(words(left + 20.0, 509.0, say, SMALL, l.ink));
}
