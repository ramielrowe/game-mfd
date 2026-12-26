//! What a page is drawn with: texts, boxes and lines, with the measures and the
//! rounding of the boards.

use std::collections::BTreeMap;
use std::f64::consts::PI;

use crate::canvas::{self, Align, Cap, Font, Join, Line, Picture, Rgb, Run, Seg, Shape, baseline};

use super::Light;
use super::legends::Legend;
use super::look::Ink;

/// From the top of a line of text to the middle of its capitals, in parts of its size.
const MIDDLE: f64 = 0.5 + (1.133 - 0.388) / 2.0 - 0.688 / 2.0;

/// How a text looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Type {
    pub size: f64,
    pub font: Font,
    pub ink: Ink,
    pub align: Align,
}

/// Plain words of this size.
pub const fn words(size: f64) -> Type {
    Type { size, font: Font::TitilliumSemiBold, ink: Ink::Data, align: Align::Left }
}

/// What the ship reports.
pub const fn figure(size: f64) -> Type {
    Type { font: Font::TitilliumBold, ..words(size) }
}

impl Type {
    pub const fn ink(self, ink: Ink) -> Self {
        Self { ink, ..self }
    }

    pub const fn align(self, align: Align) -> Self {
        Self { align, ..self }
    }

    pub const fn center(self) -> Self {
        self.align(Align::Center)
    }

    pub const fn right(self) -> Self {
        self.align(Align::Right)
    }

    /// How wide this text is.
    pub fn width(&self, text: &str) -> f64 {
        // The letters are a whole number of thousandths wide. What is below that is
        // noise, which must not make a box a pixel wider.
        let width = f64::from(canvas::width(text, self.font, 1.0));
        (width * 1000.0).round() / 1000.0 * self.size
    }

    /// The largest whole size up to this one at which `text` is no wider than `room`.
    pub fn fitting(self, text: &str, room: f64) -> Self {
        let width = self.width(text);
        let size = if width > room { (self.size * room / width).floor() } else { self.size };
        Self { size, ..self }
    }

    /// `text`, or the start of it with a full stop if it is wider than `room`, which is
    /// at most the screen.
    pub fn cut(&self, text: &str, room: f64) -> String {
        if self.width(text) <= room {
            return text.into();
        }
        // The game can send a name of any length, and no line has room for this many.
        let mut letters: Vec<char> = text.chars().take(200).collect();
        loop {
            letters.pop();
            let short: String = letters.iter().collect();
            let short = format!("{short}.");
            if letters.is_empty() || self.width(&short) <= room {
                return format!("{}.", short.trim_end_matches('.').trim_end());
            }
        }
    }
}

/// To a tenth of a pixel, which is how precisely the boards say where things are.
fn tenth(value: f64) -> f64 {
    let tenths = value * 10.0;
    // Halfway between two, what the multiplication has rounded away decides.
    let lost = value.mul_add(10.0, -tenths);
    if (tenths - tenths.trunc()).abs() == 0.5 && lost != 0.0 && (lost < 0.0) == (tenths > 0.0) {
        return tenths.trunc() / 10.0;
    }
    tenths.round() / 10.0
}

/// A place on a circle, by degrees clockwise from the top.
pub fn polar(cx: f64, cy: f64, r: f64, degrees: f64) -> (f64, f64) {
    let angle = degrees * PI / 180.0;
    (tenth(cx + r * angle.sin()), tenth(cy - r * angle.cos()))
}

/// Lines from place to place.
pub fn along(places: &[(f64, f64)]) -> Vec<Seg> {
    let step = |(i, &(x, y)): (usize, &(f64, f64))| {
        let (x, y) = (x as f32, y as f32);
        if i == 0 { Seg::Move(x, y) } else { Seg::Line(x, y) }
    };
    places.iter().enumerate().map(step).collect()
}

/// The same, and back to the start.
pub fn closed(places: &[(f64, f64)]) -> Vec<Seg> {
    let mut path = along(places);
    path.push(Seg::Close);
    path
}

/// An arc from `from` to `to` degrees, clockwise from the top.
pub fn arc(cx: f64, cy: f64, r: f64, from: f64, to: f64) -> Vec<Seg> {
    let start = |degrees| {
        let (x, y) = polar(cx, cy, r, degrees);
        Seg::Move(x as f32, y as f32)
    };
    let end = |degrees, large| {
        let (x, y) = polar(cx, cy, r, degrees);
        Seg::Arc { r: r as f32, large, sweep: true, x: x as f32, y: y as f32 }
    };
    if to - from >= 359.9 {
        return vec![start(0.0), end(180.0, true), end(0.0, true)];
    }
    vec![start(from), end(to, to - from > 180.0)]
}

/// A tick of a scale, `long` down or up from `y`.
pub fn upright(x: f64, y: f64, long: f64) -> [Seg; 2] {
    let x = tenth(x) as f32;
    [Seg::Move(x, y as f32), Seg::Line(x, (y + long) as f32)]
}

/// A tick of a scale, `long` to the right or the left of `x`.
pub fn level(x: f64, y: f64, long: f64) -> [Seg; 2] {
    let y = tenth(y) as f32;
    [Seg::Move(x as f32, y), Seg::Line((x + long) as f32, y)]
}

/// Draws one screen.
pub struct Pen {
    light: Light,
    picture: Picture,
    /// Whether what flashes is lit.
    pub lit: bool,
    /// The buttons that are down.
    pub down: [bool; 20],
    /// The button that is being held for something that takes a hold, and how much of
    /// that time is over, from 0 to 1.
    pub holding: Option<(u8, f64)>,
    /// Something else has the centre, so only what belongs to a button is drawn.
    pub centre_taken: bool,
    at_button: bool,
    /// The boxes in the centre that the frame of a button that is down stays clear of.
    /// Each begins above the frame, or no lower.
    pub keep_off: Vec<[f64; 4]>,
    /// The buttons with a legend, and what it says.
    pub legends: BTreeMap<u8, Legend>,
}

impl Pen {
    pub fn new(light: Light) -> Self {
        Self {
            light,
            picture: Picture::new(Ink::Black.at(light)),
            lit: true,
            down: [false; 20],
            holding: None,
            centre_taken: false,
            at_button: false,
            keep_off: Vec::new(),
            legends: BTreeMap::new(),
        }
    }

    pub fn finish(self) -> Picture {
        self.picture
    }

    /// What a script has drawn, on its own ground if it has one.
    pub fn add(&mut self, shapes: Vec<Shape>) {
        self.picture.shapes.extend(shapes);
    }

    pub fn ground(&mut self, color: Rgb) {
        self.picture.ground = color;
    }

    /// What `draw` draws belongs to a button, so it stays while something else has the
    /// centre.
    pub fn at_button(&mut self, draw: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.at_button, true);
        draw(self);
        self.at_button = before;
    }

    fn push(&mut self, shape: Shape) {
        if self.at_button || !self.centre_taken {
            self.picture.shapes.push(shape);
        }
    }

    fn put_text(&mut self, x: f64, top: f64, text: &str, style: Type) {
        if text.is_empty() {
            return;
        }
        let (font, size) = (style.font, style.size as f32);
        let color = style.ink.at(self.light);
        self.push(Shape::Text {
            x: tenth(x) as f32,
            base: baseline(font, size, top as f32, size),
            align: style.align,
            runs: vec![Run {
                text: text.into(),
                font,
                size,
                color,
                spacing: 0.0,
                equal_digits: false,
            }],
        });
    }

    /// `y` is the middle of the capitals.
    pub fn text(&mut self, x: f64, y: f64, text: &str, style: Type) {
        self.put_text(x, tenth(y - MIDDLE * style.size), text, style);
    }

    /// A text with a second line `pitch` below the first.
    pub fn lines(
        &mut self,
        (x, y): (f64, f64),
        (first, style): (&str, Type),
        (second, below): (&str, Type),
        pitch: f64,
    ) {
        let top = tenth(y - MIDDLE * style.size);
        self.put_text(x, top, first, style);
        let gap = tenth(pitch - style.size + MIDDLE * (style.size - below.size));
        self.put_text(x, top + style.size + gap, second, below.align(style.align));
    }

    fn rect(&mut self, [x, y, w, h]: [f64; 4], fill: Option<Ink>, line: Option<(f64, Ink)>) {
        let light = self.light;
        let [x, y, w, h] = [x, y, w, h].map(|v| tenth(v) as f32);
        self.push(Shape::Rect {
            x,
            y,
            w,
            h,
            radii: [0.0; 4],
            fill: fill.map(|ink| ink.at(light)),
            line: line.map(|(width, ink)| (width as f32, ink.at(light))),
        });
    }

    /// A filled box: x, y, width and height.
    pub fn fill(&mut self, place: [f64; 4], ink: Ink) {
        self.rect(place, Some(ink), None);
    }

    /// An empty box. Its line is inside.
    pub fn frame(&mut self, place: [f64; 4], width: f64, ink: Ink) {
        self.rect(place, None, Some((width, ink)));
    }

    /// A box with a line inside its edge that hides what is behind it.
    pub fn panel(&mut self, place: [f64; 4], ground: Ink, width: f64, ink: Ink) {
        self.rect(place, Some(ground), Some((width, ink)));
    }

    fn path(&mut self, d: Vec<Seg>, fill: Option<Ink>, line: Option<(f64, Ink)>) {
        if d.is_empty() {
            return;
        }
        let light = self.light;
        let line = line.map(|(width, ink)| Line {
            width: width as f32,
            color: ink.at(light),
            cap: Cap::Butt,
            join: Join::Miter,
        });
        self.push(Shape::Path { d, fill: fill.map(|ink| ink.at(light)), line, clip: None });
    }

    pub fn stroke(&mut self, d: Vec<Seg>, width: f64, ink: Ink) {
        self.path(d, None, Some((width, ink)));
    }

    pub fn shape(&mut self, d: Vec<Seg>, ink: Ink) {
        self.path(d, Some(ink), None);
    }

    /// A filled shape with a line on its edge.
    pub fn edged(&mut self, d: Vec<Seg>, ground: Ink, width: f64, ink: Ink) {
        self.path(d, Some(ground), Some((width, ink)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tenth_is_rounded_as_on_the_boards() {
        // What JavaScript's toFixed(1) makes of them.
        for (value, is) in [
            (0.25, 0.3),
            (-0.25, -0.3),
            (0.35, 0.3),
            (0.45, 0.5),
            (1.05, 1.1),
            (1.15, 1.1),
            (8.35, 8.3),
            (12.34, 12.3),
            (99.96, 100.0),
            (-3.15, -3.1),
        ] {
            assert_eq!(tenth(value), is, "{value}");
        }
    }

    #[test]
    fn a_text_is_cut_with_a_full_stop() {
        let style = words(20.0);
        assert_eq!(style.cut("GEAR", 500.0), "GEAR");
        let whole = style.width("CONSTRUCTION MATERIALS");
        let cut = style.cut("CONSTRUCTION MATERIALS", whole - 1.0);
        assert!(cut.ends_with('.') && style.width(&cut) < whole, "{cut}");
        // Not a space before the full stop, nor two of them.
        let room = style.width("CONSTRUCTION .");
        assert_eq!(style.cut("CONSTRUCTION MATERIALS", room), "CONSTRUCTION.");
        assert_eq!(style.cut("TDD A.B", style.width("TDD A..") - 0.1), "TDD A.");
        assert_eq!(style.cut("GEAR", 0.0), ".");
    }

    #[test]
    fn a_text_gets_smaller_only_if_it_has_to() {
        let style = figure(44.0);
        assert_eq!(style.fitting("12", 100.0).size, 44.0);
        let small = style.fitting("123,456", 100.0);
        assert!(small.size < 44.0 && small.width("123,456") <= 100.0);
        assert_eq!(small.size, small.size.floor());
    }
}
