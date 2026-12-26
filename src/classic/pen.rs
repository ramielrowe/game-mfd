//! What a page is drawn with. A text is a column of characters, all as wide as each other,
//! and every box and every text begins on a whole pixel.

use crate::canvas::{Align, Font, Picture, Rgb, Run, SIZE, Seg, Shape, width};

use super::settings::{ColorClass, MfdSettings};

/// The frame round the page. The bezel of the MFD covers what is outside.
pub const FRAME: f32 = 20.0;
/// Where the page begins, inside the line of the frame.
pub const INSIDE: f32 = FRAME + 1.0;

pub const BLACK: Rgb = Rgb(0, 0, 0);

/// 18 points, in pixels of a screen with 96 to the inch.
const TEXT_SIZE: f32 = 24.0;
/// The figure of an answer.
const BIG_SIZE: f32 = 40.0;
/// How wide a character is.
pub const CHAR: f32 = 14.0625;
/// From one line of a label to the next.
pub const LINE: f32 = 28.8;
/// How high the box of one line is.
pub const TEXT_HEIGHT: f32 = 29.0;
/// From the top of a text to the line that its letters stand on.
const BASE: f32 = 22.72;

/// How wide the box of a text is.
pub fn text_width(text: &str) -> f32 {
    exact_width(text).ceil()
}

/// How wide a text is as [`Pen::big`] writes it.
pub fn big_width(text: &str) -> f32 {
    width(text, Font::CascadiaMono, BIG_SIZE)
}

fn exact_width(text: &str) -> f32 {
    width(text, Font::CascadiaMono, TEXT_SIZE)
}

fn run(text: &str, size: f32, color: Rgb) -> Run {
    Run {
        text: text.into(),
        font: Font::CascadiaMono,
        size,
        color,
        spacing: 0.0,
        equal_digits: false,
    }
}

/// A place next to a circle, `along` a line that leaves its middle at `degrees`
/// clockwise from the top, and `aside` to the right of that line.
pub fn polar((x, y): (f32, f32), degrees: f32, along: f32, aside: f32) -> (f32, f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (x + along * sin + aside * cos, y - along * cos + aside * sin)
}

/// Lines from place to place and back to the first.
pub fn closed(places: &[(f32, f32)]) -> Vec<Seg> {
    let step = |(i, &(x, y))| if i == 0 { Seg::Move(x, y) } else { Seg::Line(x, y) };
    places.iter().enumerate().map(step).chain([Seg::Close]).collect()
}

/// Draws one screen.
pub struct Pen<'a> {
    picture: Picture,
    settings: &'a MfdSettings,
}

impl<'a> Pen<'a> {
    pub fn new(settings: &'a MfdSettings) -> Self {
        Self { picture: Picture::new(BLACK), settings }
    }

    /// What a script has drawn.
    pub fn add(&mut self, shapes: Vec<Shape>) {
        self.picture.shapes.extend(shapes);
    }

    /// The colour of the empty screen.
    pub fn ground(&mut self, color: Rgb) {
        self.picture.ground = color;
    }

    pub fn finish(self) -> Picture {
        self.picture
    }

    pub fn color(&self, class: ColorClass) -> Rgb {
        self.settings.color(class)
    }

    pub fn primary(&self) -> Rgb {
        self.color(ColorClass::Primary)
    }

    /// The frame of the page.
    pub fn frame(&mut self) {
        let side = SIZE - 2.0 * FRAME;
        self.outlined([FRAME, FRAME, side, side], None, self.primary());
    }

    fn rect(&mut self, [x, y, w, h]: [f32; 4], fill: Option<Rgb>, line: Option<(f32, Rgb)>) {
        self.picture.shapes.push(Shape::Rect { x, y, w, h, radii: [0.0; 4], fill, line });
    }

    /// A box without a line: x, y, width and height.
    pub fn filled(&mut self, place: [f32; 4], fill: Rgb) {
        self.rect(place, Some(fill), None);
    }

    /// A box with a thin line inside its edge.
    pub fn outlined(&mut self, place: [f32; 4], fill: Option<Rgb>, line: Rgb) {
        self.rect(place, fill, Some((1.0, line)));
    }

    /// A box whose line stands out from the frame of the page.
    pub fn boxed(&mut self, place: [f32; 4], line: Rgb) {
        self.rect(place, None, Some((2.0, line)));
    }

    /// A box that has room for a line, whether or not there is one.
    pub fn framed(&mut self, place: [f32; 4], fill: Option<Rgb>, line: Option<Rgb>) {
        match (line, fill) {
            (Some(line), _) => self.outlined(place, fill, line),
            (None, Some(fill)) => {
                let [x, y, w, h] = place;
                self.filled([x + 1.0, y + 1.0, w - 2.0, h - 2.0], fill);
            }
            (None, None) => {}
        }
    }

    pub fn shape(&mut self, d: Vec<Seg>, fill: Rgb) {
        self.picture.shapes.push(Shape::Symbol { d, fill });
    }

    /// A larger text that ends at `right`. Its letters stand on the same line as those of a
    /// normal one with this `top`.
    pub fn big(&mut self, right: f32, top: f32, text: &str, color: Rgb) {
        self.picture.shapes.push(Shape::Text {
            x: right - big_width(text),
            base: top + BASE.round(),
            align: Align::Left,
            runs: vec![run(text, BIG_SIZE, color)],
        });
    }

    /// One line of text whose box begins at `x`, `top`.
    pub fn text(&mut self, x: f32, top: f32, text: &str, color: Rgb) {
        self.lines(x, top, text, Align::Left, color);
    }

    /// Lines below each other, in a box that is as wide as the longest.
    pub fn lines(&mut self, x: f32, top: f32, text: &str, align: Align, color: Rgb) {
        let room = text.lines().map(text_width).fold(0.0, f32::max);
        for (i, line) in text.lines().enumerate().filter(|(_, line)| !line.is_empty()) {
            let left = room - exact_width(line);
            self.picture.shapes.push(Shape::Text {
                x: x + match align {
                    Align::Left => 0.0,
                    Align::Center => left / 2.0,
                    Align::Right => left,
                },
                base: top + (BASE + LINE * i as f32).round(),
                align: Align::Left,
                runs: vec![run(line, TEXT_SIZE, color)],
            });
        }
    }

    /// A text in a row of this height. Inverse, it is black on a box of its colour.
    pub fn in_row(&mut self, x: f32, top: f32, height: f32, text: &str, inverse: bool, color: Rgb) {
        if inverse {
            self.filled([x, top, text_width(text), height], color);
        }
        self.text(x, top, text, if inverse { BLACK } else { color });
    }
}
