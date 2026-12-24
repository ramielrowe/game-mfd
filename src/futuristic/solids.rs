//! What stands in the middle of a page: the ship, the disc, the well with the compass,
//! the shields, tanks, figures, and the rows that say what is wrong.

use crate::canvas::{Cap, Rgb, Seg};
use crate::limits::{self, Level};
use crate::ship::Warning;

use super::format::Figure;
use super::look::*;
use super::pen::{Pen, closed, line, through, wide, words, Words};

/// The right half of the ship from above, nose up, from its middle in hundredths of
/// its size. The left one is the same.
const HALF_SHIP: [(f64, f64); 9] = [
    (0.0, -100.0),
    (15.0, -70.0),
    (31.0, -34.0),
    (98.0, 34.0),
    (98.0, 56.0),
    (52.0, 58.0),
    (44.0, 84.0),
    (20.0, 84.0),
    (13.0, 72.0),
];

/// A thing that empties: serious trouble turns the whole of it red, without a level, as
/// the figure says it then.
fn solid(pen: &Pen, percent: u8, level: Level) -> (Rgb, f64) {
    match level {
        Level::Critical => (pen.l.bad, 1.0),
        _ => (pen.l.ink, f64::from(percent) / 100.0),
    }
}

/// The ship, as full as its hull is whole. `size` is half its length. It empties from
/// the nose.
pub fn ship(pen: &mut Pen, cx: f64, cy: f64, size: f64, hull: u8) {
    let (fill, full) = solid(pen, hull, limits::level(hull, &limits::HULL));
    let left = HALF_SHIP[1..].iter().rev().map(|(x, y)| (-x, *y));
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    let place = |(x, y): (f64, f64)| (tenth(cx + x * size / 100.0), tenth(cy + y * size / 100.0));
    let outline = closed(HALF_SHIP.into_iter().chain(left).map(place));
    // The line round it rounds its corners.
    let edge = size / 14.0;
    let (top, high, broad) = (cy - size - edge / 2.0, size * 1.84 + edge, size * 2.1);
    let mid = pen.l.mid;
    let mut part = |color, from: f64| {
        let clip = [cx - broad / 2.0, from, broad, top + high - from];
        pen.path(outline.clone(), Some(color), Some(line(edge, color)), Some(clip));
    };
    if full < 1.0 {
        part(mid, top);
    }
    if full > 0.0 {
        part(fill, top + high * (1.0 - full));
    }
}

/// The disc on a page: the one answer stands in it.
pub fn disc(pen: &mut Pen, at: (f64, f64), fill: Rgb) {
    pen.circle(at, DISC, fill);
}

/// The disc as you: it empties from the top.
pub fn health(pen: &mut Pen, (cx, cy): (f64, f64), percent: u8) {
    let r = DISC;
    let (fill, full) = solid(pen, percent, limits::level(percent, &limits::VITAL));
    if full >= 1.0 {
        return disc(pen, (cx, cy), fill);
    }
    disc(pen, (cx, cy), pen.l.mid);
    if full > 0.0 {
        let arc = |x: f64| Seg::Arc { r: r as f32, large: true, sweep: true, x: x as f32, y: cy as f32 };
        let round =
            vec![Seg::Move((cx - r) as f32, cy as f32), arc(cx + r), arc(cx - r), Seg::Close];
        let y = cy - r + 2.0 * r * (1.0 - full);
        pen.path(round, Some(fill), None, Some([cx - r, y, 2.0 * r, cy + r - y]));
    }
}

/// A figure in the disc, with what it is below.
pub struct InDisc<'a> {
    pub figure: &'a str,
    pub name: &'a str,
    /// Of both.
    pub on: Rgb,
}

/// A figure in the disc that changes all the time, in tenths and with a sign: it keeps
/// one size, whatever it is, and its digits stand still.
pub fn unsteady_in_disc(pen: &mut Pen, (cx, cy): (f64, f64), figure: &str, name: &str, on: Rgb) {
    let kind = Type::hero(figure.chars().count().max(4));
    let y = cy - 11.0 - kind.size * 0.56;
    pen.put(words(cx, y, figure, kind, on).center().steady());
    let below = y + (56.0 + kind.size * 0.56).round();
    pen.put(words(cx, below, name, LABEL, on).center());
}

impl InDisc<'_> {
    pub fn draw(self, pen: &mut Pen, at: (f64, f64)) {
        let named = words(0.0, 0.0, self.name, LABEL, self.on);
        self.named(pen, at, named);
    }

    /// With the name in a type and a colour of its own.
    pub fn named(self, pen: &mut Pen, (cx, cy): (f64, f64), name: Words) {
        let kind = Type::hero(self.figure.chars().count().min(5));
        let y = cy - 11.0 - kind.size * 0.56;
        pen.put(words(cx, y, self.figure, kind, self.on).center());
        pen.put(name.at(cx, y + (56.0 + kind.size * 0.56).round()).center());
    }
}

/// The well: a circle that fills from the middle out. When it is full, the wait is over.
pub struct Well {
    /// How much of it is filled. None is an empty one.
    pub part: Option<f64>,
    /// The radius that the filling starts at: that of the solid in it.
    pub from: f64,
    /// Kept dark until the end.
    pub rim: f64,
    /// Red.
    pub danger: bool,
}

impl Well {
    pub fn draw(self, pen: &mut Pen) {
        let l = pen.l;
        pen.circle(WELL, WELL_R, l.field);
        // Zero counts as nothing: a wait that has not begun.
        let Some(part) = self.part.filter(|part| *part > 0.0) else { return };
        let start = self.from + 3.0;
        let r = if part >= 1.0 { WELL_R } else { start + (WELL_R - self.rim - start) * part };
        // The brighter line round it tells full from empty.
        let (fill, edge) = if self.danger { (l.danger, l.bad) } else { (l.tide, l.live) };
        let (cx, cy) = WELL;
        pen.rect([cx - r, cy - r, 2.0 * r, 2.0 * r], [r; 4], Some(fill), Some((3.0, edge)));
    }
}

/// The compass, in the rim of the well: four letters, and a dot every 30 degrees
/// between them. It turns, so that the heading is at the top. The letters stay upright.
pub fn compass(pen: &mut Pen, color: Rgb, heading: u16) {
    let ((cx, cy), r) = (WELL, 149.0);
    for i in 0..12 {
        let angle = (f64::from(i) * 30.0 - f64::from(heading)) * std::f64::consts::PI / 180.0;
        let (x, y) = (cx + r * angle.sin(), cy - r * angle.cos());
        match i % 3 {
            0 => {
                let letter = ["N", "E", "S", "W"][i as usize / 3];
                pen.put(words(x, y - 12.0, letter, SMALL, color).center());
            }
            _ => pen.block([x - 2.5, y - 2.5, 5.0, 5.0], 2.5, color),
        }
    }
    // It is read at this mark, between the disc and the letters.
    let (from, to, ink) = (106.0, 124.0, pen.l.ink);
    let mark = closed([(cx - 13.0, cy - from), (cx + 13.0, cy - from), (cx, cy - to)]);
    let clip = [cx - 18.0, cy - to - 4.0, 36.0, to - from + 8.0];
    pen.path(mark, Some(ink), Some(line(3.0, ink)), Some(clip));
}

/// A figure with its unit, and its name below. 60 px high.
/// Next to others, a figure that is longer than its column stands a little smaller.
pub fn figure(pen: &mut Pen, x: f64, y: f64, (value, unit): Figure, name: &str, kind: Type) {
    let l = pen.l;
    // All digits are as wide as this one.
    let widest = value.replace(|c: char| c.is_ascii_digit(), "0");
    let long = !unit.is_empty() && wide(&widest, kind) + wide(unit, SMALL) > 128.0;
    let (y, name_y) = (y + if long { 5.0 } else { 0.0 }, y + (kind.size * 1.12).round());
    let kind = if long { Type { size: 28.0, ..kind } } else { kind };
    let text = words(x, y, value, kind, l.ink).center();
    pen.put(match unit {
        "" => text,
        // What is measured never stops changing.
        unit => text.and(format!(" {unit}"), SMALL, l.quiet).steady(),
    });
    pen.put(words(x, name_y, name, SMALL, l.quiet).center());
}

/// A tank round `x`: the percentage, a bar, the name. Low, its bar turns amber and it
/// says so. Serious, it is a red solid.
pub fn tank(pen: &mut Pen, x: f64, y: f64, name: &str, percent: Option<u8>, level: Level) {
    let Some(percent) = percent else { return };
    let (l, w) = (pen.l, 112.0);
    let (bad, low) = (level == Level::Critical, level != Level::Fine);
    let on = if bad { l.on_bad } else { l.ink };
    if bad {
        let plate = (w + 20.0_f64).max(wide(name, SMALL) + 20.0);
        pen.block([x - plate / 2.0, y - 4.0, plate, 74.0], CORNER, l.bad);
    }
    let figure = percent.to_string();
    pen.put(match low {
        true => words(x, y, figure, TANK.strong(), on).and(" low", LABEL.strong(), on).center(),
        false => words(x, y, figure, TANK, on).center(),
    });
    let left = x - w / 2.0;
    let mut bar = |w, color| pen.block([left, y + 34.0, w, 5.0], 2.5, color);
    bar(w, if bad { l.bad_dim } else { l.dim });
    if percent > 0 || level == Level::Low {
        let color = match level {
            Level::Critical => l.on_bad,
            Level::Low => l.warn,
            Level::Fine => l.ink,
        };
        bar((w * f64::from(percent) / 100.0).max(5.0), color);
    }
    pen.put(words(x, y + 43.0, name, SMALL, if low { on } else { l.quiet }).center());
}

/// The most that a row of [`fault`] needs beside its words.
pub const FAULT_AROUND: f64 = 36.0;

/// One row of a list that says what is wrong, 34 px high. Small: an amber dot. Serious:
/// a red row. Off: a hollow dot. In order: only its name, quietly, in the same place.
pub fn fault(pen: &mut Pen, x: f64, y: f64, w: f64, text: &str, warning: Warning) {
    let l = pen.l;
    let say = |pen: &mut Pen, kind, color| pen.put(words(x + 24.0, y + 5.0, text, kind, color));
    if warning == Warning::Nominal {
        return say(pen, ROW, l.quiet);
    }
    let bad = matches!(warning, Warning::Major | Warning::MajorFlashing);
    let row = match warning {
        Warning::MajorFlashing => pen.flash(l.bad, l.bad_dim),
        Warning::Major => l.bad,
        _ => l.plate,
    };
    pen.block([x, y, w, 34.0], 8.0, row);
    let dot = [x + 8.0, y + 12.0, 10.0, 10.0];
    if warning == Warning::Off {
        pen.frame(dot, 5.0, 2.0, l.mid);
        return say(pen, ROW, l.quiet);
    }
    pen.block(dot, 5.0, if bad { l.on_bad } else { l.warn });
    match bad {
        true => say(pen, ROW.strong(), l.on_bad),
        false => say(pen, ROW, l.ink),
    }
}

/// The shields round the ship: on each side that has one a thin line, and on it a slab
/// as long as the shield is strong. `half` is from the middle to the far edge of a slab.
/// The faces are in the game's order: front, back, left, right. A single shield is a
/// ring.
pub fn shields(pen: &mut Pen, (cx, cy): (f64, f64), half: f64, thick: f64, faces: &[u8]) {
    let l = pen.l;
    let color = |percent: u8| match limits::level(percent, &limits::SHIELD) {
        Level::Fine => l.ink,
        Level::Low => l.warn,
        Level::Critical => l.bad,
    };
    if let [percent] = *faces {
        let r = half - thick / 2.0;
        let mut arc = |large, (x, y): (f64, f64), color| {
            let from = Seg::Move(cx as f32, (cy - r) as f32);
            let along = Seg::Arc { r: r as f32, large, sweep: true, x: x as f32, y: y as f32 };
            let ring = crate::canvas::Line { cap: Cap::Butt, ..line(thick, color) };
            pen.path(vec![from, along], None, Some(ring), None);
        };
        // All the way round, but for a hair: an arc can't be a whole circle.
        arc(true, (cx - 0.1, cy - r), if percent > 0 { l.dim } else { l.bad });
        if percent > 0 {
            let angle = (f64::from(percent) * 3.6).min(359.9) * std::f64::consts::PI / 180.0;
            let end = (cx + r * angle.sin(), cy - r * angle.cos());
            arc(percent > 50, end, color(percent));
        }
        return;
    }
    let long = 2.0 * half - 2.0 * thick - (half * 0.12).max(8.0);
    let known = if matches!(faces.len(), 2 | 4) { faces } else { &[] };
    for (side, percent) in known.iter().enumerate() {
        let mut slab = |n: f64, t: f64, color| {
            // The front and the left one lie before the middle.
            let off = half - thick / 2.0;
            let off = if side % 2 == 0 { -off } else { off };
            let area = match side {
                0 | 1 => [cx - n / 2.0, cy + off - t / 2.0, n, t],
                _ => [cx + off - t / 2.0, cy - n / 2.0, t, n],
            };
            pen.block(area, (t / 2.0).min(3.0), color);
        };
        // The line turns red when the shield is gone: a shot goes through, also when the
        // pilot has turned it off.
        slab(long, thick / 3.0, if *percent > 0 { l.dim } else { l.bad });
        if *percent > 0 {
            slab((long * f64::from(*percent) / 100.0).max(thick), thick, color(*percent));
        }
    }
}

/// A page with little to say: a title and a line or two below it.
pub fn say(pen: &mut Pen, y: f64, title: &str, lines: &[&str]) {
    let l = pen.l;
    pen.put(words(CENTRE, y, title, TITLE, l.ink).center());
    for (i, text) in lines.iter().enumerate() {
        pen.put(words(CENTRE, y + 62.0 + i as f64 * 28.0, *text, SMALL, l.quiet).center());
    }
}

/// Shown where the game sends nothing.
pub fn no_data(pen: &mut Pen) {
    say(pen, 290.0, "No data", &["The game is not sending any"]);
}

/// The chevron of a page, 6 px round `x`, `y`. It points along `way`.
pub fn chevron(pen: &mut Pen, (x, y): (f64, f64), way: (f64, f64), color: Rgb) {
    let (dx, dy) = way;
    // Across the way, then along it to the tip.
    let place = |(across, along): (f64, f64)| {
        (x + across * 6.0 * dy.abs() + along * 3.0 * dx, y + across * 6.0 * dx.abs() + along * 3.0 * dy)
    };
    let points = [(-1.0, -1.0), (0.0, 1.0), (1.0, -1.0)].map(place);
    let clip = [x - 10.0, y - 10.0, 20.0, 20.0];
    pen.path(through(points), None, Some(line(2.4, color)), Some(clip));
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::canvas::Shape;

    /// The slabs that say how strong a shield is, by their middle.
    fn slabs(faces: &[u8]) -> Vec<((f32, f32), Rgb)> {
        let mut pen = Pen::new(&NIGHT, NIGHT.ground, Duration::ZERO);
        shields(&mut pen, (0.0, 0.0), 100.0, 10.0, faces);
        let slab = |shape: &Shape| match shape {
            Shape::Rect { x, y, w, h, fill: Some(fill), .. } if *fill != NIGHT.dim => {
                Some(((x + w / 2.0, y + h / 2.0), *fill))
            }
            _ => None,
        };
        pen.picture.shapes.iter().filter_map(slab).collect()
    }

    #[test]
    fn each_shield_is_on_its_own_side() {
        let (ink, bad) = (NIGHT.ink, NIGHT.bad);
        let [front, back, left, right] = [(0.0, -95.0), (0.0, 95.0), (-95.0, 0.0), (95.0, 0.0)];
        let sides = [front, back, left, right];
        for (i, side) in sides.into_iter().enumerate() {
            let mut faces = [100; 4];
            faces[i] = 0;
            let slabs = slabs(&faces);
            for (at, color) in slabs {
                assert_eq!(color, if at == side { bad } else { ink }, "{i}");
            }
        }
        assert_eq!(slabs(&[100, 0]), [(front, ink), (back, bad)]);
        assert_eq!(slabs(&[100, 100, 100]), [], "there is no ship with three");
    }
}
