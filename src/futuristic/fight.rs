//! Fight: what keeps you alive, and below it the guns you have.

use crate::actions;
use crate::limits::{self, Level};
use crate::seen::Seen;
use crate::ship::{ALERTS, Gun, RADAR, Reading, Warning};

use super::keys::{Bar, Key, Keys};
use super::look::*;
use super::pages::FIGHT_SEAT;
use super::pen::{Pen, fit, wide, words};
use super::seat;
use super::solids::{self, FAULT_AROUND, fault, figure};

/// The game doesn't say how the power is split, so these keys have plain words and never
/// a setting. Three of them are kept down: none is where another page has a hold.
pub fn keys(keys: &mut Keys, seen: &Seen) {
    let c = &seen.ship.controls;
    keys.put(19, Key::once("More to\nweapons").vjoy(actions::VBUTTON_WEAPONS_MAX));
    keys.put(14, Key::once("More to\nengines").vjoy(actions::VBUTTON_ENGINE_MAX));
    keys.put(13, Key::once("More to\nshields").vjoy(actions::VBUTTON_SHIELDS_MAX));
    keys.put(12, Key::once("Split\nevenly").vjoy(actions::VBUTTON_POWER_RESET));

    keys.put(0, Key::step("Next\ntarget", true).vjoy(actions::VBUTTON_TGT_CYCLE_ALL_FORWARD));
    keys.put(1, Key::step("Previous\ntarget", false).vjoy(actions::VBUTTON_TGT_CYCLE_ALL_BACK));
    keys.put(11, Key::once("First\ntarget").vjoy(actions::VBUTTON_TGT_CYCLE_ALL_RESET));
    keys.put(2, Key::once("Hail\ntarget").sends(actions::HAIL));

    let set = |state: Reading<bool>| match state {
        Reading::Is(second) => Some(usize::from(second)),
        _ => None,
    };
    let two = |name, words: [&'static str; 2], state, switch: actions::Switch| {
        Some(Key::choice(name, &words, set(state)).sends(switch.press(state)?))
    };
    keys.maybe(18, two("Gimbals", ["Free", "Fixed"], c.gimbals_locked, actions::GIMBALS));
    keys.maybe(3, two("Aim by", ["Lead", "Lag"], c.lag_pips, actions::LAG_PIPS));
    let on = |name, state, switch: actions::Switch| {
        Some(Key::toggle(name, Bar::of(state)?).sends(switch.press(state)?))
    };
    keys.maybe(17, on("Stagger", c.staggered_fire, actions::STAGGERED_FIRE));
    keys.maybe(4, on("Precision\nlines", c.precision_lines, actions::PRECISION_LINES));

    let marks = ["Per group", "Per gun"];
    match c.single_pips {
        Reading::NotFitted => {}
        // Nothing is known that would be safe to send.
        Reading::Unknown => keys.put(16, Key::choice("Aim\nmarks", &marks, None)),
        Reading::Is(single) => {
            let other = if single { actions::PIP_FOR_GROUP } else { actions::PIP_FOR_EACH };
            let key = Key::choice("Aim marks", &marks, Some(usize::from(single)));
            keys.put(16, key.sends(other));
        }
    }
    keys.put(10, seat::opens(seen, FIGHT_SEAT));
}

/// So many guns have a row each. With more, the last row says how many are left.
const ROWS: usize = 10;

/// Who has this ship in their radar. In order, or not reported, it is nobody.
fn radar(warning: Warning) -> Option<&'static str> {
    match warning {
        Warning::Nominal => None,
        Warning::Off => Some("Radar off"),
        Warning::Minor | Warning::MinorFlashing => Some("Targeted"),
        Warning::Major | Warning::MajorFlashing => Some("Enemy aiming"),
    }
}

/// From top to bottom: what keeps you alive, a line with the weapon group and whoever is
/// aiming at you, the guns. The sizes follow from the number of guns alone, so that
/// nothing moves in a fight.
pub fn middle(pen: &mut Pen, seen: &Seen) {
    const LINE: f64 = 34.0;
    let l = pen.l;
    let readouts = &seen.ship.readouts;
    let Some(stores) = &readouts.stores else { return solids::no_data(pen) };
    let (count, faces) = (stores.guns.len(), &readouts.shield_faces);
    let rows = count.min(ROWS);
    // Few guns leave room for a larger ship.
    let half = match rows {
        9.. => 68.0,
        3..=8 => 88.0,
        _ => 100.0,
    };
    let countermeasures = [stores.decoys, stores.noise];
    let ship = readouts.hull.is_some()
        || !faces.is_empty()
        || countermeasures.iter().any(Option::is_some);

    let head = if ship { 2.0 * half + 54.0 } else { 0.0 } + LINE;
    let room = 548.0 - head - 8.0;
    let step = match rows {
        0 => 0.0,
        rows => ((room + 6.0) / rows as f64).floor().min(92.0),
    };
    let share = if rows > 0 { 0.4 } else { 0.45 };
    let mut y = 108.0 + (room - rows as f64 * step).max(0.0) * share;

    // The ship of the Ship page, between the countermeasures.
    if ship {
        let cy = y + half;
        let thick = if half > 80.0 { 11.0 } else { 9.0 };
        solids::shields(pen, (CENTRE, cy), half, thick, faces);
        if let Some(hull) = readouts.hull {
            let inside = if faces.len() == 1 { 0.6 } else { 0.72 };
            solids::ship(pen, CENTRE, cy + half * 0.05, half * inside, hull);
            // Only a low one has a figure. Its place is kept free.
            let level = limits::level(hull, &limits::HULL);
            if level != Level::Fine {
                let bad = level == Level::Critical;
                let (plate, on) = if bad { (l.bad, l.on_bad) } else { (l.warn, l.on_warn) };
                let top = y + 2.0 * half + 8.0;
                pen.block([CENTRE - 70.0, top, 140.0, 30.0], 8.0, plate);
                let text = format!("Hull low {hull}");
                pen.put(words(CENTRE, top + 2.0, text, LABEL.strong(), on).center());
            }
        }
        let beside = (LEFT + CENTRE - half) / 2.0 + 2.0;
        let places = [(beside, "Decoys"), (2.0 * CENTRE - beside, "Noise")];
        for ((x, name), left) in places.into_iter().zip(countermeasures) {
            let Some(left) = left else { continue };
            figure(pen, x, cy - 32.0, (left.to_string(), ""), name, TITLE);
        }
        y += 2.0 * half + 54.0;
    }

    // With nothing at all to show, words in the middle, as on every page with no answer.
    let bare = !ship && count == 0;
    if bare {
        pen.put(words(CENTRE, 290.0, "No guns", TITLE, l.ink).center());
    } else {
        // Always as short as it has to be beside the warning, so that it stays the same
        // when that comes.
        let group = if count > 0 { &stores.group } else { "No guns" };
        pen.put(words(LEFT, y + 3.0, fit(group, 202.0, SAY), SAY, l.ink));
    }
    // An alert for a missile says it louder.
    let missile = readouts.alerts().iter().any(|(name, _)| *name == ALERTS[1]);
    if let Some((_, warning)) = readouts.light(RADAR).filter(|_| !missile)
        && let Some(word) = radar(warning)
    {
        let w = FAULT_AROUND + wide(word, LABEL.strong()).ceil();
        let (x, y) = if bare { (CENTRE - w / 2.0, 356.0) } else { (RIGHT - w, y) };
        fault(pen, x, y, w, word, warning);
    }
    y += LINE + 8.0;

    let gap = if step > 60.0 {
        10.0
    } else if step > 38.0 {
        6.0
    } else {
        3.0
    };
    let high = step - gap;
    let shown = if count > ROWS { ROWS - 1 } else { count };
    for each in &stores.guns[..shown] {
        gun(pen, each, y, high);
        y += step;
    }
    if count > shown {
        let more = format!("and {} more", count - shown);
        pen.put(words(LEFT + 32.0, y + high / 2.0 - 12.0, more, SMALL, l.quiet));
    }
}

/// A row, with the bar of a switch: it is lit if the gun is in the group and fires.
fn gun(pen: &mut Pen, gun: &Gun, y: f64, high: f64) {
    let l = pen.l;
    let on = gun.selected && gun.powered && gun.ready;
    let state = match (gun.powered, gun.ready) {
        (false, _) => "Off",
        (true, true) => "Ready",
        (true, false) => "Wait",
    };
    let (fill, ink, quiet) = if on { (l.tab, l.on_tab, l.on_tab) } else { (l.plate, l.ink, l.quiet) };
    let long = (high - 14.0).min(36.0);
    pen.block([LEFT, y, RIGHT - LEFT, high], CORNER.min(high / 4.0), fill);
    let bar = [LEFT + 13.0, y + (high - long) / 2.0, 5.0, long];
    pen.block(bar, 2.5, if gun.selected { ink } else { l.dim });
    let kind = if gun.selected { ROW.strong() } else { ROW };
    let middle = y + high / 2.0;
    pen.put(words(LEFT + 32.0, middle - 12.5, fit(&gun.name, 280.0, kind), kind, ink));
    pen.put(words(RIGHT - 14.0, middle - 12.0, state, SMALL, quiet).right());
}
