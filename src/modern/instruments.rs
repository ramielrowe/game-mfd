//! Figures that have a shape.

use crate::canvas::Align;
use crate::limits::{self, Level, Limits};
use crate::ship::Warning;

use super::alerts::{cause, is_dark, is_major};
use super::figures::thousands;
use super::look::*;
use super::pen::{Pen, along, arc, closed, figure, level, polar, upright, words};

/// The colour of a level.
pub fn ink_of(level: Level) -> Ink {
    match level {
        Level::Fine => Ink::Data,
        Level::Low => Ink::Caution,
        Level::Critical => Ink::Warning,
    }
}

fn cardinal(heading: i32) -> Option<&'static str> {
    match heading {
        0 => Some("N"),
        90 => Some("E"),
        180 => Some("S"),
        270 => Some("W"),
        _ => None,
    }
}

/// The middle of the heading's box, and where its pointer touches the scale below.
const HEADING_X: f64 = 384.0;
const HEADING_Y: f64 = 184.0;

/// The heading in a box with a pointer. It never moves: the scale runs below it.
fn heading_box(g: &mut Pen, heading: u16) {
    let (cx, y) = (HEADING_X, HEADING_Y);
    g.panel([cx - 58.0, y - 82.0, 116.0, 58.0], Ink::Black, 3.0, Ink::Data);
    g.text(cx, y - 53.0, &format!("{heading:03}"), figure(50.0).center());
    g.shape(closed(&[(cx - 12.0, y - 24.0), (cx, y - 4.0), (cx + 12.0, y - 24.0)]), Ink::Data);
}

/// The heading on a scale that moves below it, as on top of the head-up display.
pub fn heading_tape(g: &mut Pen, heading: u16) {
    let (cx, y, half, per_degree) = (HEADING_X, HEADING_Y, 216.0, 5.2);
    let exact = f64::from(heading);
    let near = (exact / 90.0).round() * 90.0;
    let off = near - exact;
    let end = if off < 0.0 { -1.0 } else { 1.0 };
    let beyond = (off * per_degree).abs() >= half - 8.0;

    let mut ticks = Vec::new();
    let first = (((exact - half / per_degree) / 5.0).ceil() * 5.0) as i32;
    // One mark for every 5 degrees that the scale is long.
    let marks = (2.0 * half / per_degree / 5.0) as i32 + 1;
    for degrees in (0..marks).map(|mark| first + 5 * mark) {
        if (f64::from(degrees) - exact) * per_degree > half {
            break;
        }
        let x = cx + (f64::from(degrees) - exact) * per_degree;
        let ten = degrees % 10 == 0;
        ticks.extend(upright(x, y, if ten { -16.0 } else { -9.0 }));
        let away = (x - cx).abs();
        let taken = beyond && end * (x - cx) > half - 58.0;
        if ten && away > 76.0 && away < half - 8.0 && !taken {
            let named = (degrees + 360) % 360;
            match cardinal(named) {
                Some(letter) => g.text(x, y - 34.0, letter, words(26.0).center()),
                None => {
                    let style = words(22.0).ink(Ink::Dim).center();
                    g.text(x, y - 34.0, &format!("{:02}", named / 10), style);
                }
            }
        }
    }
    g.stroke(ticks, 3.0, Ink::Dim);
    // The nearest cardinal, at the end where it lies, when the scale doesn't reach it.
    if beyond {
        let x = cx + end * (half - 6.0);
        let align = if end < 0.0 { Align::Left } else { Align::Right };
        let letter = cardinal(near as i32 % 360).unwrap_or_default();
        g.text(x - end * 14.0, y - 34.0, letter, figure(26.0).align(align));
        let base = x - end * 9.0;
        g.shape(closed(&[(x, y - 34.0), (base, y - 42.0), (base, y - 26.0)]), Ink::Data);
    }
    heading_box(g, heading);
}

/// The scale opened into a full card, as on the horizontal situation display. The card
/// turns, and the ship in the middle points up.
pub fn compass_rose(g: &mut Pen, heading: u16) {
    let r = 108.0;
    let (cx, cy) = (HEADING_X, HEADING_Y + r);
    let mut ticks = Vec::new();
    for degrees in (0..360).step_by(10) {
        let at = f64::from(degrees) - f64::from(heading);
        let big = degrees % 30 == 0;
        let inner = r - if big { 16.0 } else { 9.0 };
        ticks.extend(along(&[polar(cx, cy, r, at), polar(cx, cy, inner, at)]));
        if !big {
            continue;
        }
        let (x, y) = polar(cx, cy, r - 32.0, at);
        match cardinal(degrees) {
            Some(letter) => g.text(x, y, letter, figure(26.0).center()),
            None => {
                let style = words(22.0).ink(Ink::Dim).center();
                g.text(x, y, &(degrees / 10).to_string(), style);
            }
        }
    }
    g.stroke(ticks, 3.0, Ink::Dim);
    // The ship, seen from above.
    let lines = [
        [(cx, cy - 26.0), (cx, cy + 24.0)],
        [(cx - 24.0, cy), (cx + 24.0, cy)],
        [(cx - 11.0, cy + 20.0), (cx + 11.0, cy + 20.0)],
    ];
    g.stroke(lines.iter().flat_map(|line| along(line)).collect(), 4.0, Ink::Data);
    heading_box(g, heading);
}

/// The scale of a [`side_tape`].
pub struct Scale {
    /// Between two ticks, and between two with a figure.
    pub minor: i32,
    pub major: i32,
    /// Between two ticks, in pixels.
    pub apart: f64,
    /// Where it ends.
    pub least: i32,
    /// What the figures are divided by.
    pub unit: i32,
}

/// Where the pointed box of a [`side_tape`] is.
pub fn side_box(left: bool) -> [f64; 4] {
    [if left { 136.0 } else { 500.0 }, 303.0, 132.0, 58.0]
}

/// Speed on the left or height on the right: a pointed box on a scale that moves behind
/// it, as on the head-up display. Without a scale, for a speed that none can follow, it
/// is the box alone.
pub fn side_tape(
    g: &mut Pen,
    left: bool,
    name: &str,
    value: i32,
    text: &str,
    scale: Option<Scale>,
) {
    let (y, high) = (332.0, 212.0);
    let (x, out) = if left { (268.0, -1.0) } else { (500.0, 1.0) };
    let (top, foot) = (y - high / 2.0, y + high / 2.0);
    let outward = if left { Align::Right } else { Align::Left };
    g.text(x, top - 27.0, name, words(NAME).ink(Ink::Dim).align(outward));
    if let Some(scale) = scale {
        let (minor, exact) = (f64::from(scale.minor), f64::from(value));
        let first = ((exact - high / 2.0 / scale.apart * minor) / minor).ceil() as i32;
        let mut ticks = Vec::new();
        for step in first..=first + (high / scale.apart) as i32 {
            let at = y - (f64::from(step) * minor - exact) / minor * scale.apart;
            if at < top {
                break;
            }
            let figure = i64::from(step) * i64::from(scale.minor);
            if figure < scale.least.into() {
                continue;
            }
            let big = figure % i64::from(scale.major) == 0;
            ticks.extend(level(x, at, out * if big { 16.0 } else { 9.0 }));
            if big && (at - y).abs() > 46.0 && at > top && at < foot {
                let text = thousands(figure / i64::from(scale.unit));
                g.text(x + out * 24.0, at, &text, words(22.0).ink(Ink::Dim).align(outward));
            }
        }
        g.stroke(ticks, 3.0, Ink::Dim);
    }
    let wide = 124.0;
    let (near, far) = (x + out * 20.0, x + out * (wide + 8.0));
    let pointed = [(far, y - 29.0), (near, y - 29.0), (x, y), (near, y + 29.0), (far, y + 29.0)];
    g.edged(closed(&pointed), Ink::Black, 3.0, Ink::Data);
    // A long figure gets smaller, so that it stays in its box.
    let style = figure(44.0).fitting(text, wide - 22.0).right();
    g.text(if left { near - 2.0 } else { far - 7.0 }, y, text, style);
}

/// A percentage as a bar below its name and its figure.
pub struct Bar<'a> {
    pub name: &'a str,
    pub value: u8,
    pub level: Level,
    /// Where it changes colour, if anywhere.
    pub limits: Option<&'a Limits>,
    /// What it says at the worst level.
    pub worst: &'a str,
}

/// Notches below a bar where it changes colour. They stay grey, so that a colour on the
/// screen always means something.
fn notches(g: &mut Pen, x: f64, y: f64, w: f64, limits: &Limits) {
    let mut notches = Vec::new();
    for (percent, _) in limits.iter().rev().filter(|(percent, _)| *percent > 0) {
        notches.extend(upright(x + w * f64::from(*percent) / 100.0, y, 8.0));
    }
    g.stroke(notches, 3.0, Ink::Dim);
}

/// An empty bar with `percent` of it filled.
pub fn gauge(g: &mut Pen, [x, y, w, h]: [f64; 4], percent: u8, ink: Ink) {
    g.frame([x, y, w, h], 2.0, Ink::Rule);
    if percent > 0 {
        let percent = f64::from(percent.min(100));
        g.fill([x, y, (w * percent / 100.0).max(3.0), h], ink);
    }
}

pub fn bar(g: &mut Pen, x: f64, y: f64, w: f64, bar: Bar) {
    let ink = ink_of(bar.level);
    let style = words(NAME);
    let block = [x - 2.0, y - 15.0, style.width(bar.name) + 12.0, 30.0];
    // The name of a figure that is low is framed, and at the worst filled.
    match bar.level {
        Level::Fine => g.text(x, y, bar.name, style.ink(Ink::Dim)),
        Level::Low => {
            g.frame(block, 2.0, ink);
            g.text(x + 4.0, y, bar.name, style.ink(ink));
        }
        Level::Critical => {
            g.fill(block, ink);
            g.text(x + 4.0, y, bar.name, style.ink(Ink::Black));
        }
    }
    g.text(x + w, y, &bar.value.to_string(), figure(36.0).ink(ink).right());
    let (top, high) = (y + 24.0, 14.0);
    gauge(g, [x, top, w, high], bar.value, ink);
    // In a word too, below the bar: the name keeps its place.
    let word = match bar.level {
        Level::Fine => "",
        Level::Low => "LOW",
        Level::Critical => bar.worst,
    };
    if !word.is_empty() {
        g.text(x + w, top + high + 17.0, word, figure(22.0).ink(ink).right());
    }
    if let Some(limits) = bar.limits {
        notches(g, x, top + high + 3.0, w, limits);
    }
}

/// How large a [`vital`] is.
#[derive(Clone, Copy)]
pub struct VitalSize {
    pub figure: f64,
    pub bar: f64,
    /// The top of the bar, for a smaller figure that stands on one line with a larger.
    pub top: Option<f64>,
}

/// A figure over a thick bar with its name beside it: what can kill you. `y` is the
/// middle of the figure.
pub fn vital(
    g: &mut Pen,
    [x, y, w]: [f64; 3],
    name: &str,
    percent: Option<u8>,
    limits: &Limits,
    size: VitalSize,
) {
    let Some(percent) = percent else { return };
    let level = limits::level(percent, limits);
    let ink = ink_of(level);
    let top = size.top.unwrap_or(y + size.figure * 0.36 + 14.0);
    let middle = top - 23.0;
    let style = words(24.0);
    let block = [x, middle - 16.0, style.width(name).ceil() + 14.0, 32.0];
    match level {
        Level::Fine => g.text(x, middle, name, style.ink(Ink::Dim)),
        Level::Low => {
            g.frame(block, 3.0, ink);
            g.text(x + 7.0, middle, name, style.ink(ink));
        }
        Level::Critical => {
            g.fill(block, ink);
            g.text(x + 7.0, middle, name, style.ink(Ink::Black));
        }
    }
    if level != Level::Fine {
        let word = if percent == 0 && name == "SHIELDS" { "DOWN" } else { "LOW" };
        g.text(x, middle - 34.0, word, figure(24.0).ink(ink));
    }
    let style = figure(size.figure).ink(ink).right();
    g.text(x + w, top - 14.0 - size.figure * 0.36, &percent.to_string(), style);
    gauge(g, [x, top, w, size.bar], percent, ink);
    notches(g, x, top + size.bar + 3.0, w, limits);
}

/// The shields round the hull, seen from above with the nose up: their middles in
/// degrees, in the game's order.
pub fn shield_sides(count: usize) -> &'static [f64] {
    match count {
        4 => &[0.0, 180.0, 270.0, 90.0],
        2 => &[0.0, 180.0],
        1 => &[0.0],
        _ => &[],
    }
}

/// Each arc shrinks towards the middle of its side, so that a hole in the ring is a hole
/// in the protection.
pub fn shield_ring(g: &mut Pen, faces: &[u8], (cx, cy): (f64, f64), r: f64, wide: f64) {
    let span = match faces.len() {
        4 => 80.0,
        2 => 168.0,
        _ => 360.0,
    };
    for (&at, &percent) in shield_sides(faces.len()).iter().zip(faces) {
        let level = limits::level(percent, &limits::SHIELD);
        let rail = if level == Level::Critical { Ink::Warning } else { Ink::Rule };
        let (from, to) = (at - span / 2.0, at + span / 2.0);
        let (inner, outer) = (r - wide / 2.0, r + wide / 2.0);
        // The rail that the arc runs on is always there.
        for r in [outer - 1.5, inner + 1.5] {
            g.stroke(arc(cx, cy, r, from, to), 3.0, rail);
        }
        if span < 360.0 {
            for end in [from, to] {
                let line = [polar(cx, cy, inner, end), polar(cx, cy, outer, end)];
                g.stroke(along(&line), 3.0, rail);
            }
        }
        if percent > 0 {
            let half = span * f64::from(percent.min(100)) / 200.0;
            g.stroke(arc(cx, cy, r, at - half, at + half), wide, ink_of(level));
        }
    }
}

/// How large a [`lamp`] is.
pub const LAMP_W: f64 = 254.0;
pub const LAMP_H: f64 = 56.0;

/// A warning light. While all is well it is a grey name in a grey frame. The name never
/// moves, and the cause comes beside it.
pub fn lamp(g: &mut Pen, x: f64, y: f64, name: &str, warning: Warning) {
    let (block, middle) = ([x, y, LAMP_W, LAMP_H], y + LAMP_H / 2.0);
    let (left, right) = (x + 14.0, x + LAMP_W - 14.0);
    let ink = match warning {
        Warning::Nominal => {
            g.frame(block, 2.0, Ink::Rule);
            return g.text(left, middle, name, words(28.0).ink(Ink::Dim));
        }
        Warning::Off => {
            g.text(left, middle, name, words(28.0).ink(Ink::Dim));
            return g.text(right, middle, "OFF", figure(24.0).right());
        }
        lit if is_major(lit) => {
            let dark = is_dark(g, lit);
            let ground = if dark { Ink::Black } else { Ink::Warning };
            g.panel(block, ground, 3.0, Ink::Warning);
            if dark { Ink::Warning } else { Ink::Black }
        }
        lit => {
            if !is_dark(g, lit) {
                g.frame(block, 4.0, Ink::Caution);
            }
            Ink::Caution
        }
    };
    g.text(left, middle, name, figure(28.0).ink(ink));
    g.text(right, middle, meaning(name, warning), figure(23.0).ink(ink).right());
}

/// What a light means, in a word or two. Those that are also alerts say the same here as
/// there.
fn meaning(name: &str, warning: Warning) -> &'static str {
    use Warning::*;
    match (name, warning) {
        ("PWR", Minor) => "TOO LOW",
        ("PWR", Major) => "NO POWER",
        ("THR" | "WPN" | "COOL", Minor) => "DEGRADED",
        ("THR" | "WPN" | "COOL" | "QDRV", Major) => "FAILED",
        ("PWR" | "THR" | "WPN", MinorFlashing) => "MISFIRE",
        ("PWR" | "THR" | "WPN", MajorFlashing) => "TOO HOT",
        ("SHLD", Minor) => "ONE DOWN",
        ("QDRV", Minor) => "BOOST FAIL",
        ("QDRV", MajorFlashing) => "BREAKING",
        ("RADR", Minor) => "TARGETED",
        ("RADR", Major) => "HOSTILE",
        _ => cause(name, warning),
    }
}
