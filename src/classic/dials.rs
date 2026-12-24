//! The shapes: a gauge, a compass, and the triangles.

use crate::canvas::{Rgb, Seg};
use crate::limits::Level;

use super::centre::ROW;
use super::pen::{CHAR, LINE, Pen, closed, polar, text_width};
use super::readout::Gauge;
use super::settings::ColorClass;

/// Width and height of a triangle: all sides are as long, and it is about as tall as a
/// capital. It stands in for the arrows on a button, which the font draws too small to
/// stand out.
pub const TRIANGLE: (f32, f32) = (24.0, 21.0);

/// Width and height of a gauge, without its name.
pub const GAUGE: f32 = 96.0;
/// Thickness of the lines of a gauge and of the compass.
const THICK: f32 = 4.0;
/// Outer radius of the dial, and the length of the marks around it.
const GAUGE_RADIUS: f32 = 42.0;
const GAUGE_MARK: f32 = 5.0;
/// How far the needle turns from empty, at the top, to full, at the left. The
/// quarter that is left open is for the figure.
const GAUGE_SWEEP: f32 = 270.0;
/// Space between the figure and the middle, where the needle of an empty gauge is.
const FIGURE_GAP: f32 = 5.0;

/// Width and height of the compass, which its ring fills.
const COMPASS: f32 = 156.0;
const COMPASS_RADIUS: f32 = COMPASS / 2.0;
/// Length of the marks inside the ring.
const COMPASS_MARK: f32 = 8.0;
/// How far the letters are from the middle.
const COMPASS_LETTERS: f32 = 58.0;
/// The size of the pointer above the ring, and the space between them.
const POINTER: (f32, f32) = (20.0, 17.0);
const POINTER_GAP: f32 = 3.0;
/// Height of a compass with its pointer above it, and space below.
pub const COMPASS_HEIGHT: f32 = 210.0;
/// Space between the middle of the ring and the lines in the corners.
const CORNER_GAP: f32 = 10.0;

/// A solid triangle in a box that begins at `x`, `y`.
pub fn triangle((x, y): (f32, f32), (w, h): (f32, f32), up: bool) -> Vec<Seg> {
    let (point, base) = if up { (y, y + h) } else { (y + h, y) };
    closed(&[(x + w / 2.0, point), (x + w, base), (x, base)])
}

/// A thick line that leaves the middle of a dial at `degrees` clockwise from the top,
/// between two distances from the middle.
fn spoke(middle: (f32, f32), degrees: f32, from: f32, to: f32) -> Vec<Seg> {
    let half = THICK / 2.0;
    let corners = [(from, -half), (to, -half), (to, half), (from, half)];
    closed(&corners.map(|(along, aside)| polar(middle, degrees, along, aside)))
}

/// A ring from the top to `end` degrees, open or whole. It goes the same way round as a
/// spoke, so that the two together are one shape.
fn ring(middle: (f32, f32), outer: f32, end: f32) -> Vec<Seg> {
    let inner = outer - THICK;
    let place = |degrees, radius| polar(middle, degrees, radius, 0.0);
    let arc = |r, degrees, sweep| {
        let (x, y) = place(degrees, r);
        Seg::Arc { r, large: false, sweep, x, y }
    };
    let start = |r, degrees| {
        let (x, y) = place(degrees, r);
        Seg::Move(x, y)
    };
    let half = end / 2.0;
    let mut path = vec![start(outer, 0.0), arc(outer, half, true), arc(outer, end, true)];
    if end < 360.0 {
        let (x, y) = place(end, inner);
        path.push(Seg::Line(x, y));
    } else {
        path.extend([Seg::Close, start(inner, end)]);
    }
    path.extend([arc(inner, half, false), arc(inner, 0.0, false), Seg::Close]);
    path
}

/// A round gauge like those of the F-22's engine pages, in a box that begins at `x`,
/// `y`: the needle turns clockwise from the top, and the figure is in the quarter that
/// it never enters.
pub fn gauge(g: &mut Pen, x: f32, y: f32, gauge: &Gauge) {
    let color_of = |g: &Pen, level| {
        g.color(match level {
            Level::Fine => ColorClass::Primary,
            Level::Low => ColorClass::Highlight,
            Level::Critical => ColorClass::Negative,
        })
    };
    let color = color_of(g, gauge.level);
    let middle = (x + GAUGE / 2.0, y + GAUGE / 2.0);
    let turned_to = |percent: u8| f32::from(percent.min(100)) / 100.0 * GAUGE_SWEEP;
    let inner = GAUGE_RADIUS - THICK;
    let outside = GAUGE_RADIUS + GAUGE_MARK;

    // A mark at every quarter of the scale. The first would touch those of the limits.
    let first = if gauge.limits.is_empty() { 1 } else { 2 };
    let marks = (first..=4u8).flat_map(|i| spoke(middle, turned_to(i * 25), inner, outside));
    let dial = ring(middle, GAUGE_RADIUS, GAUGE_SWEEP).into_iter().chain(marks);
    g.shape(dial.collect(), color);
    // Those of the limits go across the ring, so that they aren't taken for a quarter.
    for (limit, level) in gauge.limits {
        let mark = spoke(middle, turned_to(*limit), inner - GAUGE_MARK, outside);
        g.shape(mark, color_of(g, *level));
    }
    let needle = spoke(middle, turned_to(gauge.percent), -THICK / 2.0, GAUGE_RADIUS - THICK / 2.0);
    g.shape(needle, color);

    let figure = gauge.percent.to_string();
    g.text(middle.0 - FIGURE_GAP - text_width(&figure), y, &figure, color);

    let name = match gauge.level {
        Level::Low | Level::Critical if gauge.says_low => format!("{} LOW", gauge.name),
        _ => gauge.name.to_string(),
    };
    let left = ((GAUGE - text_width(&name)) / 2.0).round();
    g.in_row(x + left, y + GAUGE, ROW, &name, gauge.level == Level::Critical, color);
}

/// The heading as a figure, in a ring that turns under a fixed pointer, with other
/// figures in the corners that the ring leaves free. The box begins at `x`, `y` and is
/// `width` wide.
pub fn compass(
    g: &mut Pen,
    (x, y, width): (f32, f32, f32),
    heading: u16,
    corners: &[Option<(&'static str, String)>; 4],
    color: Rgb,
) {
    let pointer = (x + ((width - POINTER.0) / 2.0).round(), y + ROW - POINTER_GAP - POINTER.1);
    g.shape(triangle(pointer, POINTER, false), color);

    let (left, top) = (x + ((width - COMPASS) / 2.0).round(), y + ROW);
    let middle = (left + COMPASS_RADIUS, top + COMPASS_RADIUS);
    // The ring turns the other way, so that the heading is at the top.
    let turned = |degrees: f32| degrees - f32::from(heading);
    let inner = COMPASS_RADIUS - THICK;
    // A mark every 30 degrees, but for where the letters go.
    let marks = (0..12u8).filter(|i| !i.is_multiple_of(3)).flat_map(|i| {
        spoke(middle, turned(f32::from(i) * 30.0), inner - COMPASS_MARK, inner)
    });
    g.shape(ring(middle, COMPASS_RADIUS, 360.0).into_iter().chain(marks).collect(), color);

    let mut write = |text: &str, (dx, dy): (f32, f32)| {
        let wide = text.chars().count() as f32 * CHAR;
        let [dx, dy] = [(COMPASS - wide) / 2.0 + dx, (COMPASS - LINE) / 2.0 + dy].map(f32::round);
        g.text(left + dx, top + dy, text, color);
    };
    // The letters go around with the ring, but stay upright.
    for (letter, degrees) in [("N", 0.0), ("E", 90.0), ("S", 180.0), ("W", 270.0)] {
        write(letter, polar((0.0, 0.0), turned(degrees), COMPASS_LETTERS, 0.0));
    }
    write(&format!("{heading:03}"), (0.0, 0.0));

    // Each pair of lines is as far from the middle of the ring as the other.
    let middle = ROW + COMPASS_RADIUS;
    let (upper, lower) = (middle - CORNER_GAP - 2.0 * ROW, middle + CORNER_GAP);
    let places = [(true, upper), (false, upper), (true, lower), (false, lower)];
    for (corner, (at_left, top)) in corners.iter().zip(places) {
        let Some((name, value)) = corner else { continue };
        let widest = text_width(name).max(text_width(value));
        for (i, text) in [*name, value].into_iter().enumerate() {
            let left = match at_left {
                true => 0.0,
                false => (width - widest).round() + widest - text_width(text),
            };
            g.text(x + left, y + top + ROW * i as f32, text, color);
        }
    }
}
