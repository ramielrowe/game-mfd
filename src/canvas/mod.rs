//! What the designs draw with: a [`Picture`] is a list of shapes and texts, [`paint()`]
//! turns it into pixels without a graphics card, and [`show_pictures`] puts it on the
//! screen of an MFD.
//!
//! All measures are pixels of the 768 x 768 square that an MFD shows, from its top left
//! corner.

use std::time::Duration;

mod font;
mod paint;
mod screen;

pub use font::{Font, baseline, drawn_width, width};
pub use paint::paint;
pub use screen::{Canvas, show_pictures};

/// Width and height of a picture.
pub const SIZE: f32 = 768.0;

/// One turn of a flashing light: 1.25 times a second.
const FLASH: Duration = Duration::from_millis(800);
/// How long of that it is lit.
const FLASH_LIT: Duration = Duration::from_millis(480);

/// All that is on the screen, from back to front. Two that are equal look the same.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub ground: Rgb,
    pub shapes: Vec<Shape>,
}

impl Picture {
    /// An empty one.
    pub fn new(ground: Rgb) -> Self {
        Self { ground, shapes: Vec::new() }
    }
}

/// A colour: red, green and blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// The way they are written on the boards: `Rgb::hex(0x35FF7A)`.
    pub const fn hex(rgb: u32) -> Self {
        Self((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// A box. The line lies inside it. The radii are those of the corners, clockwise
    /// from the top left, and at most half the shorter side.
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radii: [f32; 4],
        fill: Option<Rgb>,
        line: Option<(f32, Rgb)>,
    },
    /// Any other shape. The line lies on its edge, half on either side. Nothing is
    /// painted outside `clip`, which is x, y, width and height.
    Path { d: Vec<Seg>, fill: Option<Rgb>, line: Option<Line>, clip: Option<[f32; 4]> },
    /// A filled shape beside letters of [`Font::CascadiaMono`], with an edge like theirs.
    Symbol { d: Vec<Seg>, fill: Rgb },
    /// One line of text. `base` is where the letters stand, see [`baseline`]. `x` is
    /// the left end, the middle or the right end of all runs together.
    Text { x: f32, base: f32, align: Align, runs: Vec<Run> },
}

/// A step of a path, as in SVG. All places are absolute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    /// Along a circle to `x`, `y`. `large` takes the longer way round, `sweep` goes
    /// clockwise. It can't be a whole circle: that takes two.
    Arc {
        r: f32,
        large: bool,
        sweep: bool,
        x: f32,
        y: f32,
    },
    /// Back to where this part of the path began.
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub width: f32,
    pub color: Rgb,
    pub cap: Cap,
    pub join: Join,
}

/// How a line ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cap {
    /// Right at its last point.
    Butt,
    Round,
}

/// How a line goes round a corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Join {
    Miter,
    Round,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// A piece of a text in one font, size and colour.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub text: String,
    pub font: Font,
    pub size: f32,
    pub color: Rgb,
    /// Added after each letter.
    pub spacing: f32,
    /// All digits as wide as each other, so that a number that counts stands still.
    pub equal_digits: bool,
}

/// Whether what flashes is lit at `now`. Everything that flashes does so together.
pub fn flash_lit(now: Duration) -> bool {
    now.as_nanos() % FLASH.as_nanos() < FLASH_LIT.as_nanos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_is_lit_for_the_first_part_of_each_turn() {
        let lit = |millis| flash_lit(Duration::from_millis(millis));
        assert!(lit(0) && lit(479) && lit(800) && lit(1_279));
        assert!(!lit(480) && !lit(799) && !lit(1_280));
    }

    #[test]
    fn a_colour_reads_as_on_the_boards() {
        assert_eq!(Rgb::hex(0x35FF7A), Rgb(0x35, 0xFF, 0x7A));
    }
}
