//! Seat mode: what the seat you are in is set to. A pick goes back to the page you came
//! from.

use crate::actions;
use crate::buttons::GameAction;
use crate::f16::PageId;
use crate::seen::Seen;
use crate::ship::SeatMode;

use super::keys::{Bar, Deed, Key, Keys};
use super::look::*;
use super::pen::{Pen, words};
use super::solids;

/// The one that a pick leads to, if the game would say so. It says no more of a turret
/// than that you are in one.
const SEATS: [(u8, &str, SeatMode, GameAction); 10] = [
    (0, "Flight", SeatMode::Flight, actions::FLIGHT_MODE),
    (1, "Guns", SeatMode::Guns, actions::GUNS_MODE),
    (2, "Scanning", SeatMode::Scan, actions::SCAN_MODE),
    (3, "Mining", SeatMode::Mining, actions::MINING_MODE),
    (4, "Salvage", SeatMode::Salvage, actions::SALVAGE_MODE),
    (14, "Quantum", SeatMode::Quantum, actions::QUANTUM_MODE),
    (13, "Refuel", SeatMode::Refuel, actions::REFUEL_MODE),
    (19, "Turret 1", SeatMode::Turret, actions::TURRET_1),
    (18, "Turret 2", SeatMode::Turret, actions::TURRET_2),
    (17, "Turret 3", SeatMode::Turret, actions::TURRET_3),
];

fn name(mode: SeatMode) -> &'static str {
    match mode {
        SeatMode::Inactive => "No mode",
        SeatMode::Flight => "Flight",
        SeatMode::Guns => "Guns",
        SeatMode::Turret => "Turret",
        SeatMode::Missile => "Missiles",
        SeatMode::Scan => "Scanning",
        SeatMode::Mining => "Mining",
        SeatMode::Quantum => "Quantum",
        SeatMode::Refuel => "Refuel",
        SeatMode::Salvage => "Salvage",
    }
}

/// The key that opens this page, on the pages that have it. It says the mode.
pub fn opens(seen: &Seen, page: PageId) -> Key {
    match seen.ship.controls.seat_mode {
        Some(mode) => Key::page("Seat mode", page).value(name(mode)),
        None => Key::page("Seat\nmode", page),
    }
}

pub fn keys(keys: &mut Keys, seen: &Seen, above: PageId) {
    let now = seen.ship.controls.seat_mode;
    for (slot, name, mode, action) in SEATS {
        let bar = match now {
            None => Bar::Unknown,
            // Which one of them isn't known.
            Some(SeatMode::Turret) if mode == SeatMode::Turret => Bar::Unknown,
            Some(now) if now == mode => Bar::On,
            Some(_) => Bar::Off,
        };
        let key = Key::toggle(name, bar).sends(action);
        keys.put(slot, key.does(Deed::Open(above)).rests());
    }
    keys.put(10, Key::open_page("Seat\nmode", above));
}

pub fn middle(pen: &mut Pen, seen: &Seen) {
    let l = pen.l;
    match seen.ship.controls.seat_mode {
        None if seen.ship.linked => {
            solids::say(pen, 290.0, "No data", &["The seat mode is not known"]);
        }
        None => solids::no_data(pen),
        Some(SeatMode::Inactive) => solids::say(pen, 296.0, "No seat mode", &["Pick one"]),
        Some(mode) => {
            let (cx, cy) = WELL;
            solids::disc(pen, WELL, l.ink);
            pen.put(words(cx, cy - 38.0, name(mode), TITLE, l.on_ink).center());
            pen.put(words(cx, cy + 18.0, "Seat mode", LABEL, l.on_ink).center());
        }
    }
}

/// The modes that Work offers while the seat is in none with tools.
pub fn pick(name: &'static str, action: GameAction) -> Key {
    Key::once(name).sends(action).rests()
}
