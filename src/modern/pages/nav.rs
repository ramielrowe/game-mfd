//! NAV: flying, quantum travel and landing. It is laid out like the head-up display:
//! the heading on top, the speed on the left, the height on the right, and in the middle
//! the one thing that counts now.

use crate::actions::{FLIGHT_MODE, QUANTUM_MODE, quantum_step};
use crate::limits::{self, Level};
use crate::seen::Seen;
use crate::ship::{Controls, Flight, Quantum, QuantumPhase as Phase, Reading};

use super::super::alerts::{CRITICAL, no_data};
use super::super::figures::{clock, distance, height, speed};
use super::super::instruments::{
    Bar, Scale, bar, compass_rose, gauge, heading_tape, side_box, side_tape,
};
use super::super::legends::{Legend, UNKNOWN};
use super::super::look::*;
use super::super::pen::{Pen, figure, words};
use super::{bottom_row, master, mode, part, switch};

fn legends(g: &mut Pen, seen: &Seen) {
    let c = &seen.ship.controls;
    // Left: the parts of the ship that move.
    part(g, 0, "GEAR", c.gear, ["UP", "DOWN"]);
    // The game doesn't report the wings today, so they are a plain press until it does.
    match c.wings {
        Reading::Unknown => g.legend(1, Legend::push("WINGS")),
        wings => part(g, 1, "WINGS", wings, ["IN", "OUT"]),
    }
    part(g, 2, "VTOL", c.vtol, ["OFF", "ON"]);
    g.rail(0, 2);
    g.legend(3, Legend::push("JUMP"));
    switch(g, 4, "LIGHTS", c.lights);
    // Right: what is asked of the station.
    g.legend(14, Legend::push("FLIGHT\nREADY"));
    g.legend(13, Legend::push("ATC"));
    g.legend(12, Legend::push("DOCK\nREQUEST"));
    g.legend(11, Legend::push("LOAD\nAREA"));
    g.rail(13, 11);
    g.group_name(13, "LANDING", 43.0);
    g.legend(10, Legend::hold("SHIP\nSEAT"));
    g.legend(15, Legend::page("CNTL", false));
    master(g, c);
    mode(g, c, false);
    quantum_drive(g, c);
    g.legend(19, Legend::push("MAP"));
    bottom_row(g, seen);
}

/// The drive, and what a press does to it.
fn quantum_drive(g: &mut Pen, c: &Controls) {
    let legend = Legend::push("QD");
    let legend = match c.quantum {
        Reading::NotFitted => return,
        Reading::Unknown => legend.value(UNKNOWN),
        Reading::Is(phase) => match phase {
            Phase::Ready => legend.value("GO").go(),
            Phase::Aligning | Phase::Traveling => legend.tag("ABORT"),
            Phase::Off => legend.value("OFF"),
            Phase::Standby => legend.value("STBY"),
            Phase::Spooling => legend.value("SPOOL"),
            Phase::Spooled => legend.value("WARM"),
            Phase::Calibrating => legend.value("CAL"),
            Phase::Cooldown => legend.value("COOL"),
        },
    };
    g.legend(18, legend);
}

/// The middle, between the two scales.
const CX: f64 = 384.0;
const X: f64 = 284.0;
const W: f64 = 200.0;

/// A name and below it the one thing to look at, never wider than the room between the
/// two scales.
fn hero(g: &mut Pen, name: &str, text: &str, largest: f64) {
    let size = figure(104.0).fitting(text, 206.0).size.min(largest);
    let above = words(26.0).ink(Ink::Dim).center();
    g.lines((CX, 228.0), (name, above), (text, figure(size)), 68.0);
}

/// Two lines about the next press.
fn say(g: &mut Pen, first: &str, second: &str) {
    let style = words(28.0).center();
    g.lines((CX, 385.0), (first, style), (second, style), PITCH);
}

/// How far the drive has come. `None` is not reported.
fn share(percent: Option<u8>) -> String {
    percent.map_or(UNKNOWN.into(), |percent| percent.to_string())
}

/// The figure that is being waited for, with a bar.
fn filling(g: &mut Pen, name: &str, percent: Option<u8>) {
    hero(g, name, &share(percent), 104.0);
    gauge(g, [X, 360.0, W, 18.0], percent.unwrap_or(0), Ink::Data);
}

/// The other half of getting ready, small below it.
fn other_half(g: &mut Pen, name: &str, percent: Option<u8>) {
    g.text(X, 406.0, name, words(NAME).ink(Ink::Dim));
    g.text(X + W, 406.0, &share(percent), figure(30.0).right());
    gauge(g, [X, 425.0, W, 8.0], percent.unwrap_or(0), Ink::Data);
}

/// The step of a quantum trip that is going on, or how far it is to the ground. Returns
/// whether it is a trip.
fn middle(g: &mut Pen, c: &Controls, trip: Option<&Quantum>, flight: Option<&Flight>) -> bool {
    let Some(phase) = trip_phase(c) else {
        if let Some(metres) = flight.and_then(|flight| flight.radar_altitude) {
            let (ground, unit) = height(metres);
            hero(g, &format!("GROUND {unit}"), &ground, 104.0);
        }
        return false;
    };
    let spool = trip.map(|trip| trip.spool);
    let calibration = trip.map(|trip| trip.calibration);
    // What the next press of QD does, as the app picks it.
    let next = quantum_step(c);
    let ask_mode = |g: &mut Pen| {
        let style = words(24.0).center();
        g.lines((CX, 397.0), ("PRESS QD FOR", style), ("QUANTUM MODE", style), 26.0);
    };
    match phase {
        Phase::Off | Phase::Standby => {}
        Phase::Spooling => {
            filling(g, "SPOOLING", spool);
            if next == Some(QUANTUM_MODE) {
                ask_mode(g);
            } else {
                other_half(g, "CAL", calibration);
            }
        }
        Phase::Spooled if next == Some(QUANTUM_MODE) => {
            hero(g, "QUANTUM DRIVE", "WARM", 80.0);
            ask_mode(g);
        }
        // It waits for a place to go to, or for the ship to point there. The game names
        // the place only once the ship lines up, so which of the two isn't known.
        Phase::Spooled => {
            hero(g, "DRIVE WARM", "MAP", 80.0);
            say(g, "PICK A PLACE", "THEN FACE IT");
        }
        Phase::Calibrating => {
            filling(g, "CALIBRATING", calibration);
            other_half(g, "SPOOL", spool);
        }
        Phase::Ready => {
            g.text(CX, 228.0, "QUANTUM", words(26.0).ink(Ink::Dim).center());
            g.fill([X - 6.0, 256.0, W + 12.0, 88.0], Ink::Go);
            g.text(CX, 300.0, "READY", figure(64.0).ink(Ink::Black).center());
            say(g, "PRESS QD", "TO GO");
        }
        Phase::Aligning => {
            hero(g, "QUANTUM", "ALIGN", 76.0);
            say(g, "PRESS QD", "TO ABORT");
        }
        Phase::Traveling => {
            let left = trip.and_then(|trip| trip.eta_seconds);
            hero(g, "ARRIVE IN", &left.map_or(UNKNOWN.into(), clock), 92.0);
            say(g, "PRESS QD", "TO ABORT");
        }
        Phase::Cooldown => {
            hero(g, "QUANTUM", "COOLING", 50.0);
            // Quantum mode is still on until a press ends it.
            if next == Some(FLIGHT_MODE) {
                say(g, "PRESS QD FOR", "FLIGHT MODE");
            } else {
                g.text(CX, 394.0, "PLEASE WAIT", words(28.0).ink(Ink::Dim).center());
            }
        }
    }
    true
}

/// What the drive is doing, if it is about a trip.
fn trip_phase(c: &Controls) -> Option<Phase> {
    match c.quantum {
        Reading::Is(Phase::Off | Phase::Standby) | Reading::Unknown | Reading::NotFitted => None,
        Reading::Is(phase) => Some(phase),
    }
}

/// One or two names with their figures, the first always in the upper place and the
/// second in the lower. The figures have one size.
fn facts(g: &mut Pen, [left, right]: [f64; 2], facts: [Option<(&str, String)>; 2]) {
    let style = words(NAME).ink(Ink::Dim);
    let room = |name| right - left - style.width(name) - 10.0;
    let sizes = facts.iter().flatten().map(|(name, text)| figure(28.0).fitting(text, room(name)));
    let size = sizes.map(|style| style.size).fold(28.0, f64::min);
    for ((name, text), y) in
        facts.iter().zip([495.0, 525.0]).filter_map(|(f, y)| Some((f.as_ref()?, y)))
    {
        g.text(left, y, name, style);
        g.text(right, y, text, figure(size).right());
    }
}

pub fn draw(g: &mut Pen, seen: &Seen) {
    let (ship, c) = (seen.ship, &seen.ship.controls);
    let (flight, trip) = (ship.readouts.flight.as_ref(), ship.readouts.quantum.as_ref());
    if let Some(flight) = flight {
        g.keep_off = vec![side_box(true)];
        g.keep_off.extend(flight.altitude.map(|_| side_box(false)));
    }
    legends(g, seen);
    // No trip is a million gigametres long, so that is no distance.
    let far = trip.and_then(|trip| trip.metres).filter(|metres| (0.0..1e15).contains(metres));
    let goes = far.is_some() || trip.is_some_and(|trip| trip.destination.is_some());
    if flight.is_none() && trip_phase(c).is_none() && !goes {
        return no_data(g);
    }
    if let Some(flight) = flight {
        // With the middle free, the scale of the heading opens into the whole card.
        if flight.radar_altitude.is_none() && trip_phase(c).is_none() {
            compass_rose(g, flight.heading);
        } else {
            heading_tape(g, flight.heading);
        }
        let (text, unit) = speed(flight.speed);
        let scale = Scale { minor: 10, major: 50, apart: 11.6, least: 0, unit: 1 };
        let scale = (unit == "M/S").then_some(scale);
        side_tape(g, true, &format!("SPD {unit}"), flight.speed, &text, scale);
        if let Some(altitude) = flight.altitude {
            let (text, unit) = height(altitude);
            let least = i32::MIN;
            let scale = if unit == "KM" {
                Scale { minor: 1_000, major: 5_000, apart: 14.0, least, unit: 1_000 }
            } else {
                Scale { minor: 100, major: 500, apart: 13.0, least, unit: 1 }
            };
            side_tape(g, false, &format!("ALT {unit}"), altitude, &text, Some(scale));
        }
    }
    let travels = middle(g, c, trip, flight);

    // Below the scales, each always in its own place: where to on a line of its own,
    // because names are long, how far below it, and on the right the climb and the
    // ground.
    if let Some(to) = trip.and_then(|trip| trip.destination.as_ref()) {
        let to = to.to_uppercase();
        let room = 412.0;
        let style = figure(if figure(32.0).width(&to) > room { 28.0 } else { 32.0 });
        g.text(160.0, 455.0, "TO", words(NAME).ink(Ink::Dim));
        g.text(196.0, 455.0, &style.cut(&to, room), style);
    }
    facts(g, [160.0, 370.0], [far.map(|metres| ("DISTANCE", distance(metres))), None]);
    let Some(flight) = flight else { return };
    let with_unit = |(figure, unit): (String, &str)| format!("{figure} {unit}");
    // Climbing means something only where there is an up.
    let climb = flight.climb.filter(|_| flight.altitude.is_some()).map(|climb| {
        let text = with_unit(speed(climb));
        ("CLIMB", if climb < 0 { text } else { format!("+{text}") })
    });
    let ground = flight.radar_altitude.filter(|_| travels);
    facts(g, [398.0, 608.0], [climb, ground.map(|metres| ("GROUND", with_unit(height(metres))))]);

    let of_fuel = |percent| limits::level(percent, &limits::FUEL);
    let boost =
        flight.boost.map(|boost| (boost.reserve, if boost.low { Level::Low } else { Level::Fine }));
    let gauges = [
        ("H2", flight.hydrogen_fuel.map(|fuel| (fuel, of_fuel(fuel))), Some(&limits::FUEL)),
        ("QF", flight.quantum_fuel.map(|fuel| (fuel, of_fuel(fuel))), Some(&limits::FUEL)),
        ("BOOST", boost, None),
    ];
    for (i, (name, gauge, limits)) in gauges.into_iter().enumerate() {
        let Some((value, level)) = gauge else {
            continue;
        };
        let x = 160.0 + i as f64 * 156.0;
        // Fuel has an alert, and the two say the same word.
        bar(g, x, 570.0, 136.0, Bar { name, value, level, limits, worst: CRITICAL });
    }
}
