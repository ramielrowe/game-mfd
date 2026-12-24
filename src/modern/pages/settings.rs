//! The two pages below NAV: how the ship flies, and what the seat is for.

use crate::seen::Seen;
use crate::ship::SeatMode;

use super::super::alerts::no_data;
use super::super::figures::speed;
use super::super::legends::{Legend, UNKNOWN};
use super::super::lists::{Headline, headline};
use super::super::look::Ink;
use super::super::pen::{Pen, along, figure, words};
use super::{bottom_row, current, mode, switch};

pub fn flight(g: &mut Pen, seen: &Seen) {
    let c = &seen.ship.controls;
    // Left: how the ship answers to the stick.
    switch(g, 0, "COUPLED", c.coupled);
    switch(g, 1, "STABILITY", c.stability);
    switch(g, 2, "COMMAND", c.command_behaviour);
    switch(g, 3, "ESP", c.esp);
    switch(g, 4, "LIGHT\nAMP", c.light_amplification);
    // Right: how fast it goes.
    switch(g, 10, "PROX\nASSIST", c.proximity_assist);
    switch(g, 11, "CRUISE", c.cruise);
    switch(g, 14, "SPEED\nLIMIT", c.speed_limiter);
    g.step_pair([13, 12], "LIMIT", true);
    g.rail_after_steps(14, 13);
    // Top: what pulls at the ship.
    g.legend(15, Legend::page("CNTL", true));
    g.legend(16, Legend::push("G\nRESET"));
    switch(g, 17, "G\nSAFE", c.g_safe);
    switch(g, 18, "WIND\nCOMP", c.wind_compensation);
    switch(g, 19, "GRAVITY\nCOMP", c.gravity_compensation);
    bottom_row(g, seen);

    let Some(flight) = &seen.ship.readouts.flight else {
        return no_data(g);
    };
    let tenths = |tenths: i32| format!("{:.1}", f64::from(tenths) / 10.0);
    // Not every ship reports it.
    let (now, peak) = match flight.g {
        Some((now, peak)) => (tenths(now), tenths(peak)),
        None => (UNKNOWN.into(), UNKNOWN.into()),
    };
    let name = words(26.0).ink(Ink::Dim).center();
    let style = figure(104.0).fitting(&now, 240.0);
    g.lines((384.0, 246.0), ("G NOW", name), (&now, style), 74.0);
    g.stroke(along(&[(264.0, 392.0), (504.0, 392.0)]), 2.0, Ink::Rule);
    let mut line = |y, name: &str, value: &str| {
        let style = words(24.0).ink(Ink::Dim);
        g.text(264.0, y, name, style);
        let figure = figure(36.0).fitting(value, 228.0 - style.width(name));
        g.text(504.0, y, value, figure.right());
    };
    line(426.0, "G PEAK", &peak);
    let (speed, unit) = speed(flight.speed);
    line(478.0, "SPEED", &format!("{speed} {unit}"));
}

const MODES: [(u8, &str, SeatMode); 7] = [
    (0, "FLT", SeatMode::Flight),
    (1, "GUNS", SeatMode::Guns),
    (2, "SCAN", SeatMode::Scan),
    (3, "MINE", SeatMode::Mining),
    (4, "SALV", SeatMode::Salvage),
    (14, "QT", SeatMode::Quantum),
    (13, "RFUEL", SeatMode::Refuel),
];

pub fn modes(g: &mut Pen, seen: &Seen) {
    let c = &seen.ship.controls;
    for (slot, name, it) in MODES {
        g.legend(slot, Legend::page(name, c.seat_mode == Some(it)));
    }
    // The game doesn't say which turret you are in, so none of them lights up.
    g.legend(12, Legend::page("TURRET 1", false));
    g.legend(11, Legend::page("TURRET 2", false));
    g.legend(10, Legend::page("TURRET 3", false));
    g.rail(12, 10);
    mode(g, c, true);
    bottom_row(g, seen);
    let word = match c.seat_mode {
        None => {
            let help = ["NOT REPORTED", "YOU CAN STILL PICK ONE"];
            let name = "SEAT MODE";
            let unknown = Headline { name, word: UNKNOWN, size: 72.0, y: 330.0, help: &help };
            return headline(g, unknown);
        }
        Some(SeatMode::Inactive) => "NO MODE",
        Some(SeatMode::Flight) => "FLIGHT",
        Some(SeatMode::Guns) => "GUNS",
        Some(SeatMode::Turret) => "TURRET",
        Some(SeatMode::Missile) => "MISSILES",
        Some(SeatMode::Scan) => "SCANNING",
        Some(SeatMode::Mining) => "MINING",
        Some(SeatMode::Quantum) => "QUANTUM",
        Some(SeatMode::Refuel) => "REFUELING",
        Some(SeatMode::Salvage) => "SALVAGE",
    };
    let back = format!("AND GOES BACK TO {}", current(seen));
    let help = ["A PRESS SETS THE MODE", back.as_str()];
    headline(g, Headline { name: "SEAT MODE NOW", word, size: 64.0, y: 330.0, help: &help });
}
