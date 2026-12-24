//! The menu behind the bottom row, and the page for binding the vJoy buttons.

use crate::actions::*;
use crate::seen::Seen;

use super::super::legends::Legend;
use super::super::lists::{Headline, headline};
use super::super::look::{CENTRES, Ink};
use super::super::pen::{Pen, figure, words};
use super::{bottom_row, current};

/// Beside its name, what is behind each page.
const PAGES: [(u8, &str, &str); 7] = [
    (0, "NAV", "FLY AND TRAVEL"),
    (1, "SHIP", "DAMAGE, POWER"),
    (2, "PLYR", "ON FOOT"),
    (4, "BINDS", "VJOY KEYS"),
    (14, "WPN", "FIGHT"),
    (13, "UTIL", "MINE, SCAN, SALVAGE"),
    (12, "TRDE", "PRICES"),
];

fn about(g: &mut Pen, slot: u8, text: &str) {
    let style = words(24.0).ink(Ink::Dim);
    let slot = usize::from(slot);
    match slot {
        ..5 => g.text(150.0, CENTRES[slot], text, style),
        _ => g.text(618.0, CENTRES[14 - slot], text, style.right()),
    }
}

pub fn menu(g: &mut Pen, seen: &Seen) {
    let now = current(seen);
    for (slot, name, text) in PAGES {
        g.legend(slot, Legend::page(name, name == now));
        about(g, slot, text);
    }
    g.legend(10, Legend::page("GAMES", false));
    about(g, 10, "LIST OF GAMES");
    bottom_row(g, seen);
    // The page that is picked goes to the place in the bottom row that is lit.
    let title = format!("PICK A PAGE TO REPLACE {now}");
    g.text(384.0, 62.0, &title, figure(30.0).center());
}

/// Every vJoy button with its number, which is how the game names it.
const BINDS: [(u8, u32, &str); 12] = [
    (0, VBUTTON_ENGINE_MAX, "ENG MAX"),
    (1, VBUTTON_SHIELDS_MAX, "SHIELD MAX"),
    (2, VBUTTON_WEAPONS_MAX, "WPN MAX"),
    (3, VBUTTON_POWER_RESET, "EVEN SPLIT"),
    (4, VBUTTON_JUMP, "JUMP"),
    (14, VBUTTON_TGT_CYCLE_ALL_FORWARD, "TARGET +"),
    (13, VBUTTON_TGT_CYCLE_ALL_BACK, "TARGET -"),
    (12, VBUTTON_TGT_CYCLE_ALL_RESET, "TARGET RESET"),
    (11, VBUTTON_GUN_MODE, "GUN MODE"),
    (10, VBUTTON_RESPAWN, "RESPAWN"),
    (15, VBUTTON_PIT_MENU, "PIT WHEEL"),
    (17, VBUTTON_PLAYER_EXIT_SEAT, "PLAY SEAT"),
];

pub fn binds(g: &mut Pen, seen: &Seen) {
    for (slot, vbutton, name) in BINDS {
        g.legend(slot, Legend::push(vbutton.to_string()).value(name));
    }
    g.rail(0, 3);
    g.rail(14, 12);
    g.rail(11, 10);
    bottom_row(g, seen);
    let title =
        Headline { name: "BUTTONS TO BIND", word: "VJOY 1", size: 60.0, y: 270.0, help: &[] };
    headline(g, title);
    let help = words(24.0).ink(Ink::Dim).center();
    let below = words(24.0).ink(Ink::Dim);
    g.lines((384.0, 442.0), ("BIND THEM ONE BY ONE", help), ("IN THE GAME", below), 32.0);
    // They are real buttons, so the game reacts.
    g.frame([218.0, 556.0, 332.0, 40.0], 3.0, Ink::Data);
    g.text(384.0, 576.0, "PRESSES REACH THE GAME", figure(26.0).center());
}
