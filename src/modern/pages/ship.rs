//! SHIP: what still protects the ship, seen from above, what is broken, and the switches
//! and last resorts.

use crate::limits::{self, Level, Limits};
use crate::seen::Seen;
use crate::ship::SYSTEMS;

use super::super::alerts::no_data;
use super::super::instruments::{LAMP_W, ink_of, lamp, shield_ring, shield_sides};
use super::super::legends::Legend;
use super::super::look::Ink;
use super::super::pen::{Pen, closed, figure, words};
use super::{bottom_row, setting, state};

/// A percentage in the colour of its level, filled at the worst one, `gap` below its
/// name if it has one. If the name says that it is low, that is enough.
fn percentage(
    g: &mut Pen,
    (x, y): (f64, f64),
    percent: u8,
    limits: &Limits,
    size: f64,
    name: Option<(&str, f64)>,
) {
    let level = limits::level(percent, limits);
    let (text, style) = (percent.to_string(), figure(size).center());
    let says_low = name.is_some_and(|(name, _)| name.ends_with("LOW"));
    let w = style.width(&text) + 18.0;
    let ink = match level {
        Level::Critical => {
            g.fill([x - w / 2.0, y - size * 0.53, w, size], Ink::Warning);
            Ink::Black
        }
        Level::Low if !says_low => {
            g.frame([x - w / 2.0, y - size * 0.5, w, size], 3.0, Ink::Caution);
            Ink::Caution
        }
        level => ink_of(level),
    };
    let style = style.ink(ink);
    match name {
        Some((name, gap)) => {
            let above = words(24.0).ink(if says_low { ink_of(level) } else { Ink::Dim });
            g.lines((x, y - gap), (name, above.center()), (&text, style), gap);
        }
        None => g.text(x, y, &text, style),
    }
}

pub fn draw(g: &mut Pen, seen: &Seen) {
    let (c, readouts) = (&seen.ship.controls, &seen.ship.readouts);
    setting(g, 0, "DOORS", c.doors_open, ["CLOSED", "OPEN"]);
    setting(g, 1, "LOCKS", c.doors_locked, ["UNLOCKED", "LOCKED"]);
    g.rail(0, 1);
    g.legend(4, Legend::hold("SELF\nDEST"));
    // In the order of the MAX buttons on WPN, each where the other page has its own. A
    // switch for something that the ship doesn't have still works, so it is there too.
    let mut power = |slot, name, on| {
        g.legend(slot, Legend::power(name, state(on).flatten()));
    };
    power(14, "WPN\nPWR", c.weapons);
    power(13, "ENG\nPWR", c.engines);
    power(12, "SHIELD\nPWR", c.shields);
    power(11, "ALL\nPWR", c.all_power);
    g.rail(14, 11);
    g.legend(9, Legend::hold("EJECT"));
    bottom_row(g, seen);

    let lights: Vec<_> = SYSTEMS.iter().map(|name| readouts.light(name)).collect();
    // None, for a number of them that the game doesn't have.
    let faces = &readouts.shield_faces[..shield_sides(readouts.shield_faces.len()).len()];
    if readouts.hull.is_none() && faces.is_empty() && lights.iter().all(Option::is_none) {
        return no_data(g);
    }

    let (cx, cy, r) = (384.0, 234.0, 106.0);
    shield_ring(g, faces, (cx, cy), r, 22.0);
    // In the game's order: front, back, left and right.
    let sides =
        [(cx, cy - r - 45.0), (cx, cy + r + 46.0), (cx - r - 58.0, cy), (cx + r + 58.0, cy)];
    let title = match faces.len() {
        1 => "SHIELD",
        _ => "SHIELDS",
    };
    for (i, (at, percent)) in sides.into_iter().zip(faces).enumerate() {
        let name = (i == 0).then_some((title, 39.0));
        percentage(g, at, *percent, &limits::SHIELD, 44.0, name);
    }
    if let Some(hull) = readouts.hull {
        // A plain dart that stands for any ship, nose up.
        let nose = [(cx, cy - 82.0), (cx + 20.0, cy - 51.0), (cx - 20.0, cy - 51.0)];
        g.shape(closed(&nose), Ink::Dim);
        let fine = limits::level(hull, &limits::HULL) == Level::Fine;
        let name = if fine { "HULL" } else { "HULL LOW" };
        percentage(g, (cx, cy + 28.0), hull, &limits::HULL, 78.0, Some((name, 57.0)));
    }
    // A light that the game doesn't report leaves its place dark.
    for (i, light) in lights.into_iter().enumerate() {
        let Some((name, warning)) = light else {
            continue;
        };
        let x = if i % 2 == 0 { cx - 4.0 - LAMP_W } else { cx + 4.0 };
        lamp(g, x, 448.0 + (i / 2) as f64 * 64.0, name, warning);
    }
}
