//! What each page shows, and what several of them have in common.

use crate::actions::deployed;
use crate::f16::formats::{FORMAT_COUNT, FormatKey};
use crate::seen::Seen;
use crate::ship::{Controls, Deploy, MasterMode, Reading, SeatMode};

use super::legends::{At, Legend, UNKNOWN};
use super::pen::Pen;

pub mod app;
pub mod menu;
pub mod nav;
pub mod ore;
pub mod player;
pub mod prices;
pub mod settings;
pub mod ship;
pub mod util;
pub mod weapons;

/// SWAP and the three pages of the bottom row, on every page of the game.
fn bottom_row(g: &mut Pen, seen: &Seen) {
    let face = |key| seen.formats.face(key, seen.can_swap());
    if let Some((name, _)) = face(FormatKey::Swap) {
        g.legend(5, Legend::push(name));
    }
    for i in 0..FORMAT_COUNT {
        if let Some((name, shown)) = face(FormatKey::Slot(i)) {
            g.legend(6 + i as u8, Legend::page(name, shown));
        }
    }
}

/// The name of the page in the bottom row that is lit.
fn current(seen: &Seen) -> &'static str {
    let faces = (0..FORMAT_COUNT).filter_map(|i| seen.formats.face(FormatKey::Slot(i), false));
    faces.filter(|(_, shown)| *shown).map(|(name, _)| name).next().unwrap_or_default()
}

/// Whether something is on, for a legend. The outer `None` leaves the button blank: the
/// ship doesn't have it. The inner one says that it isn't reported.
fn state(reading: Reading<bool>) -> Option<Option<bool>> {
    match reading {
        Reading::NotFitted => None,
        Reading::Unknown => Some(None),
        Reading::Is(on) => Some(Some(on)),
    }
}

/// Something that is on or off.
fn switch(g: &mut Pen, slot: u8, name: &str, reading: Reading<bool>) {
    if let Some(on) = state(reading) {
        g.legend(slot, Legend::switch(name, on));
    }
}

/// A setting with a word for off and one for on.
fn setting(g: &mut Pen, slot: u8, name: &str, reading: Reading<bool>, words: [&str; 2]) {
    if let Some(on) = state(reading) {
        let at = on.map_or(At::Unknown, |on| At::Is(usize::from(on)));
        let word = on.map_or(UNKNOWN, |on| words[usize::from(on)]);
        g.legend(slot, Legend::choice(name, 2, at, word));
    }
}

/// A part of the ship that moves.
fn part(g: &mut Pen, slot: u8, name: &str, reading: Reading<Deploy>, words: [&str; 2]) {
    if reading == Reading::Is(Deploy::Moving) {
        g.legend(slot, Legend::choice(name, 2, At::Moving, "MOVING"));
    } else {
        setting(g, slot, name, deployed(reading), words);
    }
}

fn master(g: &mut Pen, c: &Controls) {
    let (at, word) = match c.master_mode {
        Reading::NotFitted => return,
        Reading::Unknown => (At::Unknown, UNKNOWN),
        Reading::Is(MasterMode::Scm) => (At::Is(0), "SCM"),
        Reading::Is(MasterMode::Nav) => (At::Is(1), "NAV"),
        Reading::Is(MasterMode::Stealth) => (At::Unknown, "STEALTH"),
        Reading::Is(MasterMode::Smp) => (At::Unknown, "SMP"),
    };
    g.legend(16, Legend::choice("MASTER", 2, at, word));
}

/// The mode of the seat, in short.
fn mode_word(c: &Controls) -> &'static str {
    match c.seat_mode {
        None => UNKNOWN,
        Some(SeatMode::Inactive) => "NONE",
        Some(SeatMode::Flight) => "FLT",
        Some(SeatMode::Guns) => "GUNS",
        Some(SeatMode::Turret) => "TRRT",
        Some(SeatMode::Missile) => "MSL",
        Some(SeatMode::Scan) => "SCAN",
        Some(SeatMode::Mining) => "MINE",
        Some(SeatMode::Quantum) => "QT",
        Some(SeatMode::Refuel) => "RFUEL",
        Some(SeatMode::Salvage) => "SALV",
    }
}

/// MODE, which opens the menu of the seat modes, or goes back from there.
fn mode(g: &mut Pen, c: &Controls, open: bool) {
    g.legend(17, Legend::page("MODE", open).value(mode_word(c)));
}
