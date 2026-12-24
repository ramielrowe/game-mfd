//! Draws the keys. Each button that does something has the same one: a plate that runs
//! in from the edge. What the key is shows in one place, the gutter between the edge
//! and the words, and no word says how to press it.

use crate::canvas::{Align, Rgb};

use super::holds::Finger;
use super::keys::{Bar, Key, Kind};
use super::look::*;
use super::pen::{Area, Pen, closed, line, through, wide, words};
use super::solids::chevron;

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Bottom,
    Right,
    Top,
}

/// The side a slot is on, and the middle of the button along it.
fn place(slot: u8) -> (Side, f64) {
    let (side, along) = match slot {
        0..5 => (Side::Left, slot),
        5..10 => (Side::Bottom, slot - 5),
        10..15 => (Side::Right, 14 - slot),
        _ => (Side::Top, 19 - slot.min(19)),
    };
    (side, CENTRES[usize::from(along)])
}

impl Side {
    /// A box that reaches from `from` to `to` deep into the screen.
    fn area(self, c: f64, from: f64, to: f64) -> Area {
        let (deep, w, h) = (to - from, TOP_WIDE, SIDE_HIGH);
        match self {
            Side::Left => [from, c - h / 2.0, deep, h],
            Side::Right => [SIZE - to, c - h / 2.0, deep, h],
            Side::Top => [c - w / 2.0, from, w, deep],
            Side::Bottom => [c - w / 2.0, SIZE - to, w, deep],
        }
    }

    /// The corners that point into the screen are round, by `r`.
    fn radii(self, r: f64) -> [f64; 4] {
        match self {
            Side::Left => [0.0, r, r, 0.0],
            Side::Right => [r, 0.0, 0.0, r],
            Side::Top => [0.0, 0.0, r, r],
            Side::Bottom => [r, r, 0.0, 0.0],
        }
    }

    /// The point `along` the edge from the button and `deep` into the screen.
    fn at(self, c: f64, along: f64, deep: f64) -> (f64, f64) {
        match self {
            Side::Left => (deep, c + along),
            Side::Right => (SIZE - deep, c + along),
            Side::Top => (c + along, deep),
            Side::Bottom => (c + along, SIZE - deep),
        }
    }

    /// Which way is into the screen.
    fn inward(self) -> (f64, f64) {
        match self {
            Side::Left => (1.0, 0.0),
            Side::Right => (-1.0, 0.0),
            Side::Top => (0.0, 1.0),
            Side::Bottom => (0.0, -1.0),
        }
    }

    fn is_upright(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
}

/// The colours of a key: the plate, its words, and those that say less.
struct Inks {
    fill: Rgb,
    ink: Rgb,
    quiet: Rgb,
}

fn inks(l: &Colors, kind: Kind) -> Inks {
    let one = |fill, on| Inks { fill, ink: on, quiet: on };
    match kind {
        Kind::Toggle(Bar::On) | Kind::Page { open: true } => one(l.tab, l.on_tab),
        Kind::Go | Kind::Here => one(l.live, l.on_live),
        Kind::Stop => one(l.ink, l.on_ink),
        Kind::Hold { deadly: true } => Inks { fill: l.deadly, ink: l.ink, quiet: l.quiet },
        _ => Inks { fill: l.plate, ink: l.ink, quiet: l.quiet },
    }
}

/// How far the key at `slot` runs in, and how much of that its end piece takes. `len` is
/// the length of the keys on that side.
fn depth(side: Side, key: &Key, len: f64) -> (f64, f64) {
    let end = if key.is_held() { STOP + STOP_GAP } else { 0.0 };
    let deep = match side {
        Side::Left | Side::Right => len,
        // It hangs below the row, so that the words of the row stay in line.
        Side::Top => TOP_DEEP + end,
        // Only the start screen has one that is held here.
        Side::Bottom if key.is_held() => TOP_DEEP,
        Side::Bottom => SIZE - PAGES,
    };
    (deep, end)
}

/// The box that the words of a key have to stay in.
#[cfg(test)]
pub fn room(slot: u8, key: &Key, len: f64) -> Area {
    let (side, c) = place(slot);
    let (deep, end) = depth(side, key, len);
    let from = if side.is_upright() { WORDS_IN } else { BEZEL };
    side.area(c, from, deep - end)
}

/// The box that a key covers.
#[cfg(test)]
pub fn plate(slot: u8, key: &Key, len: f64) -> Area {
    let (side, c) = place(slot);
    side.area(c, 0.0, depth(side, key, len).0)
}

/// A key. `len` is how long the keys on this side are, if it is the left or the right.
pub fn label(pen: &mut Pen, slot: u8, key: &Key, len: f64, finger: Finger) {
    if let Kind::Tab { open } = key.kind {
        return tab(pen, slot, key, open, finger);
    }
    let l = pen.l;
    let (side, c) = place(slot);
    let (deep, end) = depth(side, key, len);
    let Inks { fill, ink, quiet } = inks(l, key.kind);
    let deadly = key.kind == Kind::Hold { deadly: true };
    let lit = matches!(key.kind, Kind::Toggle(Bar::On) | Kind::Page { open: true });

    // The plate. One that is held is a track: the colour runs from the button to the
    // stop at its end.
    if key.is_held() {
        let body = deep - end;
        pen.block(side.area(c, 0.0, body), 0.0, fill);
        if let Some(part) = finger.run {
            let color = match lit {
                _ if deadly => l.run_bad,
                true => l.run_lit,
                false => l.run,
            };
            // What the bezel can hide doesn't count.
            let to = BEZEL + (body - BEZEL) * part.min(1.0);
            pen.block(side.area(c, 0.0, to), 0.0, color);
        }
        let stop = match finger.run {
            Some(_) if deadly => l.bad,
            None if deadly => l.stop_bad,
            _ => l.stop,
        };
        pen.rect(side.area(c, body + STOP_GAP, deep), side.radii(CORNER), Some(stop), None);
    } else {
        pen.rect(side.area(c, 0.0, deep), side.radii(CORNER), Some(fill), None);
    }
    // Under the finger. Where the colour runs, that is the sign instead.
    if finger.down && finger.run.is_none() {
        let edge = if key.kind == Kind::Stop { l.mid } else { l.ink };
        // Its line at the edge of the screen lies outside.
        pen.rect(side.area(c, -6.0, deep), side.radii(CORNER), None, Some((2.0, edge)));
    }
    if side != Side::Bottom {
        mark(pen, side, c, key.kind, ink);
    }

    let lines = lines(side, key, deep - end);
    let high: f64 = lines.iter().map(|line| line.high).sum();
    let mut y = match side {
        Side::Left | Side::Right => c - high / 2.0,
        Side::Top if high > 56.0 => 92.0 - high,
        Side::Top => 37.0 + (54.0 - high) / 2.0,
        Side::Bottom => SIZE - deep + end + (deep - end - BEZEL - high) / 2.0,
    };
    let (x, align) = match side {
        Side::Left => (WORDS_IN, Align::Left),
        Side::Right => (SIZE - WORDS_IN, Align::Right),
        Side::Top | Side::Bottom => (c, Align::Center),
    };
    for line in lines {
        let top = y + (line.high - line.kind.line()) / 2.0;
        let color = if line.quiet { quiet } else { ink };
        let text = words(x, top, line.text, line.kind, color).align(align);
        pen.put(if key.counts { text.steady() } else { text });
        y += line.high;
    }
}

/// The mark in the gutter.
fn mark(pen: &mut Pen, side: Side, c: f64, kind: Kind, ink: Rgb) {
    let l = pen.l;
    let full = if side.is_upright() { 40.0 } else { 56.0 };
    let bar = |along: f64, long: f64, thick: f64| -> Area {
        let (x, y) = side.at(c, along, MARK_IN);
        match side.is_upright() {
            true => [x - thick / 2.0, y - long / 2.0, thick, long],
            false => [x - long / 2.0, y - thick / 2.0, long, thick],
        }
    };
    let (x, y) = side.at(c, 0.0, MARK_IN);
    match kind {
        Kind::Toggle(Bar::Unknown) => pen.frame(bar(0.0, full, 8.0), 4.0, 2.0, l.mid),
        Kind::Toggle(state) => {
            let color = match state {
                Bar::On => l.on_tab,
                Bar::Moving => between(l.ink, l.dim, pen.now.as_secs_f64() / 2.0),
                _ => l.dim,
            };
            pen.block(bar(0.0, full, 5.0), 2.5, color);
        }
        Kind::Choice { n, lit } => {
            let gap = if n > 4 { 2.0 } else { 4.0 };
            let long = (full - gap * (n as f64 - 1.0)) / n as f64;
            for i in 0..n {
                let along = (i as f64 - (n as f64 - 1.0) / 2.0) * (long + gap);
                pen.block(bar(along, long, 5.0), 2.5, if lit == Some(i) { l.ink } else { l.dim });
            }
        }
        Kind::Step { up } => {
            let way = if up { -1.0 } else { 1.0 };
            let base = y - 5.0 * way;
            let points = [(x - 6.5, base), (x + 6.5, base), (x, y + 5.0 * way)];
            pen.path(closed(points), Some(l.ink), None, Some([x - 9.0, y - 9.0, 18.0, 18.0]));
        }
        Kind::Here => {
            let mut arrow = through([(x, y + 9.0), (x, y - 7.0)]);
            arrow.extend(through([(x - 7.0, y), (x, y - 7.0), (x + 7.0, y)]));
            let clip = [x - 12.0, y - 12.0, 24.0, 24.0];
            pen.path(arrow, None, Some(line(3.0, ink)), Some(clip));
        }
        Kind::Page { open } => {
            let (dx, dy) = side.inward();
            let way = if open { (-dx, -dy) } else { (dx, dy) };
            chevron(pen, (x, y), way, ink);
        }
        Kind::Stop => pen.block([x - 6.0, y - 6.0, 12.0, 12.0], 1.0, ink),
        Kind::Once | Kind::Hold { .. } | Kind::Go | Kind::Tab { .. } => {}
    }
}

/// One of the two at the start of each turn, and the other half way through it.
fn between(a: Rgb, b: Rgb, turns: f64) -> Rgb {
    let share = (1.0 + (turns * std::f64::consts::TAU).cos()) / 2.0;
    let mix = |a: u8, b: u8| (f64::from(a) * share + f64::from(b) * (1.0 - share)).round() as u8;
    Rgb(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

struct TextLine {
    text: String,
    kind: Type,
    quiet: bool,
    high: f64,
}

/// The words of a key: its name, its setting, stronger, and a hint. `room` is how far
/// they may run in.
fn lines(side: Side, key: &Key, room: f64) -> Vec<TextLine> {
    let small = |text: &str, high| TextLine { text: text.into(), kind: SMALL, quiet: true, high };
    let strong = matches!(
        key.kind,
        Kind::Toggle(Bar::On) | Kind::Page { open: true } | Kind::Stop | Kind::Go | Kind::Here
    );
    let name = |text: &str| match key.value {
        Some(_) => small(text, 24.0),
        None => {
            let kind = if strong { LABEL.strong() } else { LABEL };
            TextLine { text: text.into(), kind, quiet: false, high: 25.0 }
        }
    };
    let mut lines: Vec<_> = key.name.split('\n').map(name).collect();
    for text in key.value.iter().flat_map(|value| value.split('\n')) {
        // The largest that there is room for.
        let kind = match side.is_upright() {
            true if wide(text, VALUE) < room - WORDS_IN - 8.0 => VALUE,
            true => LABEL.strong(),
            false if wide(text, LABEL.strong()) < TOP_WIDE - 9.0 => LABEL.strong(),
            false => SMALL.strong(),
        };
        lines.push(TextLine { text: text.into(), kind, quiet: false, high: 26.0 });
    }
    lines.extend(key.hint.map(|hint| small(hint, 22.0)));
    if lines.len() > 2 {
        // Three lines stand a little closer.
        lines.iter_mut().for_each(|line| line.high = 23.0);
    }
    lines
}

/// One of the pages in the row at the bottom. The one that is open is lit, with a chevron:
/// a press goes up. The word and the chevron stand in the middle together.
fn tab(pen: &mut Pen, slot: u8, key: &Key, open: bool, finger: Finger) {
    let l = pen.l;
    let (side, c) = place(slot);
    let deep = SIZE - PAGES;
    let fill = if open { l.tab } else { l.plate };
    pen.rect(side.area(c, 0.0, deep), side.radii(CORNER), Some(fill), None);
    if finger.down {
        pen.rect(side.area(c, -6.0, deep), side.radii(CORNER), None, Some((2.0, l.ink)));
    }
    let y = PAGES + 6.0;
    if !open {
        return pen.put(words(c, y, key.name.as_ref(), SMALL, l.ink).center());
    }
    let w = wide(&key.name, SMALL);
    let left = c - (w + 20.0) / 2.0;
    pen.put(words(left, y, key.name.as_ref(), SMALL, l.on_tab));
    chevron(pen, (left + w + 14.0, y + 13.0), side.inward(), l.on_tab);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_moves_goes_to_and_fro() {
        let (a, b) = (Rgb(200, 0, 0), Rgb(0, 100, 0));
        assert_eq!([0.0, 0.5, 1.0].map(|turns| between(a, b, turns)), [a, b, a]);
        assert_eq!(between(a, b, 0.25), Rgb(100, 50, 0));
    }

    #[test]
    fn slots_are_where_the_buttons_are() {
        let at = |slot| place(slot);
        assert!(at(0) == (Side::Left, 141.0) && at(4) == (Side::Left, 625.0));
        assert!(at(5) == (Side::Bottom, 141.0) && at(9) == (Side::Bottom, 625.0));
        assert!(at(10) == (Side::Right, 625.0) && at(14) == (Side::Right, 141.0));
        assert!(at(15) == (Side::Top, 625.0) && at(19) == (Side::Top, 141.0));
    }
}
