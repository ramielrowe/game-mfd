//! Puts shapes and words on a picture. Places are counted in `f64`, as on the boards,
//! and rounded only at the end.

use std::time::Duration;

use crate::canvas::{self, Align, Cap, Font, Join, Line, Picture, Rgb, Run, Seg, Shape, baseline};

use super::look::{Colors, Type};

/// A box: x, y, width and height.
pub type Area = [f64; 4];

pub struct Pen {
    pub l: &'static Colors,
    /// The time that everything that moves goes by.
    pub now: Duration,
    pub picture: Picture,
}

impl Pen {
    pub fn new(l: &'static Colors, ground: Rgb, now: Duration) -> Self {
        Self { l, now, picture: Picture::new(ground) }
    }

    /// `on` and `off` in turn, for what flashes. All of it does so together.
    pub fn flash(&self, on: Rgb, off: Rgb) -> Rgb {
        if canvas::flash_lit(self.now) { on } else { off }
    }

    /// A box in one colour.
    pub fn block(&mut self, area: Area, radius: f64, fill: Rgb) {
        self.rect(area, [radius; 4], Some(fill), None);
    }

    /// Only the line of a box, inside it.
    pub fn frame(&mut self, area: Area, radius: f64, width: f64, color: Rgb) {
        self.rect(area, [radius; 4], None, Some((width, color)));
    }

    /// The radii are those of the corners, clockwise from the top left.
    pub fn rect(&mut self, area: Area, radii: [f64; 4], fill: Option<Rgb>, line: Option<(f64, Rgb)>) {
        let [x, y, w, h] = area.map(|v| v as f32);
        let radii = radii.map(|v| v as f32);
        let line = line.map(|(width, color)| (width as f32, color));
        self.picture.shapes.push(Shape::Rect { x, y, w, h, radii, fill, line });
    }

    /// A full circle.
    pub fn circle(&mut self, (cx, cy): (f64, f64), r: f64, fill: Rgb) {
        self.block([cx - r, cy - r, 2.0 * r, 2.0 * r], r, fill);
    }

    pub fn path(&mut self, d: Vec<Seg>, fill: Option<Rgb>, line: Option<Line>, clip: Option<Area>) {
        let clip = clip.map(|clip| clip.map(|v| v as f32));
        self.picture.shapes.push(Shape::Path { d, fill, line, clip });
    }

    pub fn put(&mut self, words: Words) {
        let first = words.runs[0].1;
        let (size, line) = (first.size as f32, first.line() as f32);
        // Large figures stand a little closer. The largest needs that most when all of
        // its digits are wide, and then stands right in the middle of the disc.
        let tight = words.steady && first.size > 100.0;
        let closer = match first.size {
            _ if tight => -0.06 * first.size,
            60.1.. => -0.035 * first.size,
            _ => 0.0,
        };
        let x = if tight { words.x + closer / 2.0 } else { words.x };
        let runs = words.runs.into_iter().enumerate().map(|(i, (text, kind, color))| Run {
            equal_digits: words.steady,
            text,
            font: kind.font,
            size: kind.size as f32,
            color,
            spacing: if i == 0 { closer as f32 } else { 0.0 },
        });
        self.picture.shapes.push(Shape::Text {
            x: x as f32,
            base: baseline(first.font, size, words.y as f32, line),
            align: words.align,
            runs: runs.collect(),
        });
    }
}

/// One line of words. `y` is the top of its box.
pub struct Words {
    x: f64,
    y: f64,
    align: Align,
    runs: Vec<(String, Type, Rgb)>,
    steady: bool,
}

pub fn words(x: f64, y: f64, text: impl Into<String>, kind: Type, color: Rgb) -> Words {
    let runs = vec![(text.into(), kind, color)];
    Words { x, y, align: Align::Left, runs, steady: false }
}

impl Words {
    /// The same words in another place.
    pub fn at(self, x: f64, y: f64) -> Self {
        Self { x, y, ..self }
    }

    /// `x` is their middle.
    pub fn center(self) -> Self {
        Self { align: Align::Center, ..self }
    }

    /// `x` is their right end.
    pub fn right(self) -> Self {
        Self { align: Align::Right, ..self }
    }

    pub fn align(self, align: Align) -> Self {
        Self { align, ..self }
    }

    /// Goes on in another type.
    pub fn and(mut self, text: impl Into<String>, kind: Type, color: Rgb) -> Self {
        self.runs.push((text.into(), kind, color));
        self
    }

    /// For a figure that keeps changing: all digits are equally wide, so that it
    /// stands still.
    pub fn steady(self) -> Self {
        Self { steady: true, ..self }
    }
}

pub fn line(width: f64, color: Rgb) -> Line {
    Line { width: width as f32, color, cap: Cap::Round, join: Join::Round }
}

/// The path through these points.
pub fn through(points: impl IntoIterator<Item = (f64, f64)>) -> Vec<Seg> {
    let step = |(i, (x, y)): (usize, (f64, f64))| match i {
        0 => Seg::Move(x as f32, y as f32),
        _ => Seg::Line(x as f32, y as f32),
    };
    points.into_iter().enumerate().map(step).collect()
}

/// The same, and back to the first.
pub fn closed(points: impl IntoIterator<Item = (f64, f64)>) -> Vec<Seg> {
    let mut path = through(points);
    path.push(Seg::Close);
    path
}

/// The width of a letter in thousandths of its size, as medium unless it is strong.
fn thousandths(letter: char, kind: Type) -> f64 {
    let font = if kind.font == Font::GeistSemiBold { kind.font } else { Font::GeistMedium };
    f64::from(canvas::width(letter.encode_utf8(&mut [0; 4]), font, 1000.0).round())
}

/// How wide a text is, counted as on the boards.
pub fn wide(text: &str, kind: Type) -> f64 {
    text.chars().map(|letter| thousandths(letter, kind)).sum::<f64>() * kind.size / 1000.0
}

/// More letters than any line on the screen has room for. The names come from the game
/// and from UEX, and nothing says how long they can be.
const MOST: usize = 200;

/// The text, cut to `max` with an ellipsis if it is wider.
pub fn fit(text: &str, max: f64, kind: Type) -> String {
    let most = max * 1000.0 / kind.size;
    let dots = thousandths('…', kind);
    // How much of it there is room for, and how much with the ellipsis behind it.
    let (mut so_far, mut cut, mut whole) = (0.0, 0, true);
    for (i, (at, letter)) in text.char_indices().enumerate() {
        so_far += thousandths(letter, kind);
        if so_far > most || i >= MOST {
            whole = false;
            break;
        }
        if so_far + dots <= most {
            cut = at + letter.len_utf8();
        }
    }
    if whole {
        return text.to_string();
    }
    format!("{}…", text[..cut].trim_end_matches([' ', ',', '.']))
}

#[cfg(test)]
mod tests {
    use super::super::look::*;
    use super::*;

    #[test]
    fn a_text_is_cut_to_its_width() {
        assert_eq!(fit("Levski", 200.0, SMALL), "Levski");
        let long = "Every weapon on the port side";
        for max in [40, 100, 202, 250] {
            let cut = fit(long, max.into(), SAY);
            assert!(wide(&cut, SAY) <= max.into(), "{cut}");
            assert!(cut.ends_with('…'), "{cut}");
        }
        // No space and no comma before the sign, and whole letters.
        assert_eq!(fit("Hurston, Stanton", wide("Hurston, …", SMALL), SMALL), "Hurston…");
        assert_eq!(fit("ÄÄÄÄ", wide("ÄÄ…", SMALL), SMALL), "ÄÄ…");
        assert_eq!(fit("Hurston", 1.0, SMALL), "…");
        assert_eq!(fit("", 100.0, SMALL), "");
        // Not even a text of letters without a width is ever longer.
        assert!(fit(&"\u{300}".repeat(100_000), 400.0, SAY).chars().count() <= MOST + 1);
        assert_eq!(fit(&"M".repeat(1_000_000), 400.0, SAY), fit(&"M".repeat(99), 400.0, SAY));
    }
}
