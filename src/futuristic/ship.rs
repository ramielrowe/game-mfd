//! Ship: is she whole? Everything that is wrong, in words, and nothing when nothing is.

use crate::actions;
use crate::buttons::{GameAction, Press};
use crate::canvas::Align;
use crate::limits::{self, Level};
use crate::seen::Seen;
use crate::ship::{ALERTS, Reading, Readouts, Warning};

use super::keys::{Bar, Key, Keys};
use super::look::*;
use super::pen::{Pen, words};
use super::solids;

pub const KEY: f64 = 174.0;

pub fn keys(keys: &mut Keys, seen: &Seen) {
    let c = &seen.ship.controls;
    let groups = [c.engines, c.shields, c.weapons];
    keys.maybe(0, power("Engines", c.engines, may_be_on(c.engines), actions::ENGINE_POWER));
    keys.maybe(1, power("Shields", c.shields, may_be_on(c.shields), actions::SHIELD_POWER));
    keys.maybe(2, power("Weapons", c.weapons, may_be_on(c.weapons), actions::WEAPON_POWER));
    let any = groups.into_iter().any(may_be_on);
    keys.maybe(3, power("All power", c.all_power, any, actions::ALL_POWER));

    let two = |name, state, words: [&'static str; 2], switch: actions::Switch| {
        let key = Key::toggle(name, Bar::of(state)?).sends(switch.press(state)?);
        Some(match state {
            Reading::Is(on) => key.value(if on { words[0] } else { words[1] }),
            _ => key,
        })
    };
    keys.maybe(17, two("Doors", c.doors_open, ["Open", "Closed"], actions::DOORS));
    keys.maybe(16, two("Locks", c.doors_locked, ["Locked", "Unlocked"], actions::LOCKS));
    // Out of the seat at once, also in flight.
    keys.put(15, Key::hold("Leave\nseat", false, actions::LEAVE_SEAT));
    keys.put(11, Key::hold("Eject", true, actions::EJECT));
    keys.put(10, Key::hold("Self\ndestruct", true, actions::SELF_DESTRUCT));
}

/// Whether there may be something to turn off: it is on, or nobody can tell.
fn may_be_on(state: Reading<bool>) -> bool {
    matches!(state, Reading::Is(true) | Reading::Unknown)
}

/// A press only ever turns it on. Off is a hold, and only while there may be something to
/// turn off: without that it is a plain press.
fn power(name: &'static str, state: Reading<bool>, hold: bool, action: GameAction) -> Option<Key> {
    let Press::Confirm { tap: Some(on), .. } = action.press else { return None };
    let sends = if hold { action.tap_within(actions::POWER_TAP) } else { GameAction::tap(on) };
    Some(Key::toggle(name, Bar::of(state)?).sends(sends))
}

/// One of the ship's systems: its light, its column and row, its name, and the word for
/// a small fault, a small one that flashes, a serious one, and one that flashes.
type System = (&'static str, usize, usize, &'static str, [&'static str; 4]);

/// The worst to lose is at the top.
const SYSTEMS: [System; 6] = [
    ("PWR", 0, 0, "Power", ["Short", "Misfire", "Out", "Hot"]),
    ("THR", 0, 1, "Thrusters", ["Weak", "Misfire", "Failed", "Hot"]),
    ("WPN", 0, 2, "Weapons", ["Weak", "Misfire", "Failed", "Hot"]),
    ("QDRV", 1, 0, "Drive", ["No boost", "No boost", "Out", "Breaking"]),
    ("COOL", 1, 1, "Coolers", ["Weak", "Weak", "Failed", "Failed"]),
    ("SHLD", 1, 2, "Shields", ["1 out", "Misfire", "Down", "Hot"]),
];

/// The box of a system, and how far its words stay from its ends.
const BOX: (f64, f64) = (197.0, 36.0);
const BOX_IN: f64 = 10.0;

/// A system that is not in order: its name on the left, and what it has on the right.
/// Coloured like an alert, but one that is off is no fault.
fn system(pen: &mut Pen, system: &System, warning: Warning) {
    let l = pen.l;
    let (_, column, row, name, [small, small_flashing, serious, serious_flashing]) = *system;
    let bad = (l.on_bad, l.on_bad);
    let (says, plate, (name_on, on)) = match warning {
        Warning::Nominal => return,
        Warning::Off => ("Off", l.plate, (l.quiet, l.ink)),
        Warning::Minor => (small, l.warn, (l.on_warn, l.on_warn)),
        // Amber never flashes.
        Warning::MinorFlashing => (small_flashing, l.warn, (l.on_warn, l.on_warn)),
        Warning::Major => (serious, l.bad, bad),
        Warning::MajorFlashing => (serious_flashing, pen.flash(l.bad, l.bad_dim), bad),
    };
    let (x, y) = ([184.0, 387.0][column], 514.0 + row as f64 * 42.0);
    pen.block([x, y, BOX.0, BOX.1], 8.0, plate);
    pen.put(words(x + BOX_IN, y + 6.0, name, SMALL, name_on));
    pen.put(words(x + BOX.0 - BOX_IN, y + 6.0, says, SMALL.strong(), on).right());
}

/// Only what is not in order has a box. Each has its own place, whatever the others do,
/// so that a pilot learns where to look.
fn systems(pen: &mut Pen, readouts: &Readouts) {
    let known: Vec<_> = SYSTEMS.iter().filter_map(|s| Some((s, readouts.light(s.0)?.1))).collect();
    if known.iter().any(|(_, warning)| *warning != Warning::Nominal) {
        return known.into_iter().for_each(|(of, warning)| system(pen, of, warning));
    }
    // Good news only when there is no bad news anywhere. Low fuel is no fault and can last
    // for an hour, so the line stays beside it, but not when it is critical.
    let calm = |(name, warning): (&str, Warning)| name == ALERTS[4] && warning == Warning::Minor;
    let whole = readouts.alerts().into_iter().all(calm)
        && readouts.hull.is_none_or(|hull| limits::level(hull, &limits::HULL) == Level::Fine)
        && readouts.shield_faces.iter().all(|f| limits::level(*f, &limits::SHIELD) == Level::Fine);
    if whole && !known.is_empty() {
        let count = match known.len() {
            6 => "All systems normal".to_string(),
            1 => "1 system normal".to_string(),
            count => format!("{count} systems normal"),
        };
        pen.put(words(CENTRE, 552.0, count, SAY, pen.l.ink).center());
    }
}

/// The figure of one shield, beside its slab. One that is gone is a red solid.
fn face(pen: &mut Pen, x: f64, y: f64, name: &str, percent: u8, align: Align) {
    let (l, w) = (pen.l, 72.0);
    let level = limits::level(percent, &limits::SHIELD);
    let kind = if level == Level::Fine { TANK } else { TANK.strong() };
    let (x, align, name_on, on) = match level {
        Level::Critical => {
            let left = match align {
                Align::Left => x - 8.0,
                Align::Right => x - w + 8.0,
                Align::Center => x - w / 2.0,
            };
            pen.block([left, y - 4.0, w, 60.0], CORNER, l.bad);
            (left + w / 2.0, Align::Center, l.on_bad, l.on_bad)
        }
        _ => (x, align, l.quiet, l.ink),
    };
    pen.put(words(x, y, name, SMALL, name_on).align(align));
    pen.put(words(x, y + 24.0, percent.to_string(), kind, on).align(align));
}

pub fn middle(pen: &mut Pen, seen: &Seen) {
    let l = pen.l;
    let readouts = &seen.ship.readouts;
    let faces = &readouts.shield_faces;
    if readouts.hull.is_none() && faces.is_empty() && readouts.warnings.is_empty() {
        return solids::no_data(pen);
    }
    let (cx, cy, half) = (CENTRE, 290.0, 116.0);
    solids::shields(pen, (cx, cy), half, 12.0, faces);
    if let [front, back] | [front, back, _, _] = faces[..] {
        face(pen, cx, cy - half - 64.0, "Front", front, Align::Center);
        face(pen, cx, cy + half + 11.0, "Back", back, Align::Center);
    }
    if let [_, _, left, right] = faces[..] {
        face(pen, cx - half - 14.0, cy - 27.0, "Left", left, Align::Right);
        face(pen, cx + half + 14.0, cy - 27.0, "Right", right, Align::Left);
    }
    if let [all] = faces[..] {
        face(pen, cx, cy + half + 11.0, "Shield", all, Align::Center);
    }

    if let Some(hull) = readouts.hull {
        let level = limits::level(hull, &limits::HULL);
        // A ring leaves less room.
        let (size, below) = if faces.len() == 1 { (82.0, 32.0) } else { (90.0, 38.0) };
        solids::ship(pen, cx, cy, size, hull);
        let on = if level == Level::Critical { l.on_bad } else { l.on_ink };
        let (name, name_on) = match level {
            Level::Fine => ("Hull", on),
            Level::Low => ("Hull low", l.on_warn),
            Level::Critical => ("Hull low", on),
        };
        if level == Level::Low {
            pen.block([cx - 50.0, cy + below, 100.0, 28.0], 7.0, l.warn);
        }
        pen.put(words(cx, cy - 26.0, hull.to_string(), HULL, on).center());
        pen.put(words(cx, cy + below + 2.0, name, LABEL.strong(), name_on).center());
    }
    systems(pen, readouts);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::pen::wide;
    use super::*;
    use crate::canvas::Shape;

    /// The words can be read on their box, and only a serious one ever goes dark.
    #[test]
    fn a_box_has_the_colours_of_its_warning() {
        for l in [&NIGHT, &DAY] {
            for dark in [false, true] {
                let hot = if dark { l.bad_dim } else { l.bad };
                for (warning, plate, on) in [
                    (Warning::Off, l.plate, [l.quiet, l.ink]),
                    (Warning::Minor, l.warn, [l.on_warn; 2]),
                    (Warning::MinorFlashing, l.warn, [l.on_warn; 2]),
                    (Warning::Major, l.bad, [l.on_bad; 2]),
                    (Warning::MajorFlashing, hot, [l.on_bad; 2]),
                ] {
                    let now = Duration::from_millis(if dark { 600 } else { 0 });
                    let mut pen = Pen::new(l, l.ground, now);
                    system(&mut pen, &SYSTEMS[0], warning);
                    let [Shape::Rect { fill, .. }, words @ ..] = &pen.picture.shapes[..] else {
                        panic!("{warning:?} has no box");
                    };
                    let colors = words.iter().map(|words| match words {
                        Shape::Text { runs, .. } => runs[0].color,
                        other => panic!("{other:?}"),
                    });
                    assert_eq!(*fill, Some(plate), "{warning:?}");
                    assert_eq!(colors.collect::<Vec<_>>(), on, "{warning:?}");
                }
            }
        }
    }

    /// The name and the word of a box never come close to each other.
    #[test]
    fn a_name_and_its_word_fit_into_a_box() {
        for (_, _, _, name, says) in SYSTEMS {
            for says in says.into_iter().chain(["Off"]) {
                let gap = BOX.0 - 2.0 * BOX_IN - wide(name, SMALL) - wide(says, SMALL.strong());
                assert!(gap >= 8.0, "{name} {says}: {gap}");
            }
        }
    }
}
