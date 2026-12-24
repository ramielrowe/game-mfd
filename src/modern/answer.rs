//! The answer: what a page of prices is asked for, large, above its list. Its name, the
//! one figure that counts, and where that is.

use super::look::*;
use super::pages::prices::{initial, whereabouts};
use super::pen::{Pen, Type, figure, words};

/// Between two texts on a line.
const GAP: f64 = 20.0;
/// The smallest that a name is written.
const NAME_LEAST: f64 = 24.0;

/// The name, as large as fits in `room`. It is cut when it would be too small.
pub fn name(g: &mut Pen, y: f64, x: f64, text: &str, room: f64) {
    let style = fitting(28.0, NAME_LEAST, text, room);
    g.text(x, y, &style.cut(text, room), style);
}

/// The words as large as they fit in `room`, but no smaller than `least`.
fn fitting(size: f64, least: f64, text: &str, room: f64) -> Type {
    let style = words(size).fitting(text, room);
    Type { size: style.size.max(least), ..style }
}

/// How much of it there is, at the right end of the line of the name. `title` says what
/// that is. In a frame if it is `scarce`. Gives the room that is left for the name.
pub fn amount(
    g: &mut Pen,
    y: f64,
    [left, right]: [f64; 2],
    title: &str,
    text: &str,
    scarce: bool,
) -> f64 {
    let style = words(NAME).ink(if scarce { Ink::Caution } else { Ink::Data }).right();
    let wide = style.width(text);
    let mut x = right - wide - 8.0;
    if scarce {
        // Up to the edge of the list, as far as the selected line.
        g.frame([right - wide - 7.0, y - 14.0, wide + 14.0, 28.0], 2.0, Ink::Caution);
        x -= 6.0;
    }
    g.text(right, y, text, style);
    let dim = words(NAME).ink(Ink::Dim).right();
    g.text(x, y, title, dim);
    x - dim.width(title) - GAP - left
}

/// The kinds of cargo, at the right end of the line of `name`. They are cut before that
/// is: the page is about it. Gives the room that is left for the name.
pub fn kinds(g: &mut Pen, [left, right]: [f64; 2], name: &str, kinds: &str) -> f64 {
    let whole = right - left;
    if kinds.is_empty() {
        return whole;
    }
    let style = words(NAME).ink(Ink::Dim).right();
    let least = words(NAME_LEAST).width(name);
    let cut = style.cut(kinds, (whole - GAP - least).max(style.width("MINERAL.")));
    g.text(right, ANSWER_NAME, &cut, style);
    whole - GAP - style.width(&cut)
}

/// The figure. Gives the place where what stands beside it begins.
pub fn figure_at(g: &mut Pen, y: f64, x: f64, text: &str) -> f64 {
    let style = figure(50.0);
    g.text(x - 2.0, y, text, style);
    x - 2.0 + style.width(text) + 13.0
}

/// What the figure at `y` is, at its foot.
pub fn unit(g: &mut Pen, y: f64, x: f64, text: &str) {
    g.text(x, y + 10.0, text, words(NAME).ink(Ink::Dim));
}

/// The place, on a line of its own below the figure.
pub fn place(g: &mut Pen, x: f64, text: &str, room: f64) {
    let style = fitting(24.0, 20.0, text, room);
    g.text(x, ANSWER_PLACE, &style.cut(text, room), style);
}

/// What the figure is and the place, both beside the figure. Of `places`, the first one
/// that fits.
pub fn unit_and_place(g: &mut Pen, x: f64, text: &str, places: &[String; 2], room: f64) {
    let least = words(20.0);
    let [whole, short] = places;
    let place = if least.width(whole) <= room { whole } else { short };
    let style = fitting(NAME, least.size, place, room);
    let title = words(NAME).ink(Ink::Dim);
    let place = style.cut(place, room);
    g.lines((x, ANSWER_FIGURE - 11.0), (text, title), (&place, style), 24.0);
}

/// Where to go with an ore: what for, the place, and its star system. That is only a letter
/// where there is no room for all of it, and then the place is cut. `right` stands at the
/// end of the line.
pub fn way(g: &mut Pen, [left, right]: [f64; 2], y: f64, way: Way) {
    g.text(left, y, way.what, words(NAME).ink(Ink::Dim));
    let x = left + 82.0;
    let mut room = right - x;
    if let Some((text, ink)) = way.right {
        let style = figure(24.0).ink(ink).right();
        g.text(right, y, &text, style);
        room -= style.width(&text) + GAP;
    }
    let whole = whereabouts(&way.place, way.system);
    let style = words(24.0).fitting(&whole, room);
    if style.size >= 20.0 {
        return g.text(x, y, &whole, style);
    }
    let (style, letter) = (words(20.0), initial(way.system));
    let place = style.cut(&way.place, room - style.width(&letter) - 8.0);
    g.text(x, y, &place, style);
    g.text(x + style.width(&place) + 8.0, y, &letter, style);
}

/// What [`way`] says.
pub struct Way<'a> {
    pub what: &'a str,
    pub place: String,
    /// Empty if it isn't known, or if there is no place either.
    pub system: &'a str,
    pub right: Option<(String, Ink)>,
}

/// Words in place of a figure.
pub fn instead(g: &mut Pen, x: f64, text: &str, room: f64) {
    g.text(x, ANSWER_FIGURE, text, figure(44.0).fitting(text, room));
}
