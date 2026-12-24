//! Set up: the twelve controls that go through vJoy, with their button numbers. A press
//! is real.

use crate::actions::*;
use crate::seen::Seen;

use super::keys::{Key, Keys};
use super::look::*;
use super::pen::{Pen, words};
use super::solids::{self, InDisc};

pub const KEY: f64 = 226.0;

/// Where a control has its place on Fight, Fly or On foot, it has the same one here, as
/// far as they leave room for each other.
const BINDS: [(u8, u32, &str); 12] = [
    (19, VBUTTON_WEAPONS_MAX, "More to\nweapons"),
    (17, VBUTTON_RESPAWN, "Respawn"),
    (0, VBUTTON_TGT_CYCLE_ALL_FORWARD, "Next target"),
    (1, VBUTTON_TGT_CYCLE_ALL_BACK, "Previous target"),
    (2, VBUTTON_PIT_MENU, "Inner thoughts"),
    (3, VBUTTON_JUMP, "Jump point"),
    (4, VBUTTON_PLAYER_EXIT_SEAT, "Get up"),
    (14, VBUTTON_ENGINE_MAX, "More to engines"),
    (13, VBUTTON_SHIELDS_MAX, "More to shields"),
    (12, VBUTTON_POWER_RESET, "Split evenly"),
    (11, VBUTTON_TGT_CYCLE_ALL_RESET, "First target"),
    (10, VBUTTON_GUN_MODE, "Fire mode"),
];

pub fn keys(keys: &mut Keys) {
    for (slot, button, name) in BINDS {
        keys.put(slot, Key::once(button.to_string()).value(name).vjoy(button));
    }
}

pub fn middle(pen: &mut Pen, seen: &Seen) {
    let l = pen.l;
    let down = BINDS.iter().find(|(slot, ..)| seen.held.is_held(*slot, seen.page));
    if let Some((_, button, name)) = down {
        solids::disc(pen, WELL, l.ink);
        InDisc { figure: &button.to_string(), name: "vJoy", on: l.on_ink }.draw(pen, WELL);
        pen.put(words(CENTRE, 436.0, name.replace('\n', " "), PLACE, l.ink).center());
        pen.put(words(CENTRE, 494.0, "Pressed on vJoy", SAY, l.ink).center());
        return;
    }
    pen.put(words(CENTRE, 176.0, "vJoy buttons", TITLE, l.ink).center());
    // In the order that they are done.
    let steps = [
        ["Open the game’s", "key settings"],
        ["Pick the command", "to set"],
        ["Press its button", "here"],
    ];
    for (i, lines) in steps.into_iter().enumerate() {
        let y = 266.0 + i as f64 * 92.0;
        pen.block([248.0, y, 44.0, 44.0], 22.0, l.plate);
        pen.put(words(270.0, y + 8.0, (i + 1).to_string(), VALUE, l.ink).center());
        for (j, line) in lines.into_iter().enumerate() {
            pen.put(words(310.0, y - 4.0 + j as f64 * 27.0, line, LABEL, l.ink));
        }
    }
}
