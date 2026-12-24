//! What each button does. The mark at the bezel says what kind of press it takes,
//! before the word is read.

use crate::canvas::Align;

use super::look::*;
use super::pen::{Pen, Type, along, closed, figure, words};

/// What stands in place of a setting that isn't reported.
pub const UNKNOWN: &str = "- -";

/// Which of several settings is the current one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    Unknown,
    /// Between two.
    Moving,
    Is(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Does it once.
    Push,
    /// On or off. `None` is not reported.
    Switch(Option<bool>),
    /// One of so many settings.
    Choice(usize, At),
    /// Opens a page. True is the page being shown.
    Page(bool),
    /// Has to be held.
    Hold,
    /// A tap turns it on, and only a hold turns it off. So it has the block of a switch
    /// and the stripes of a button that has to be held.
    Power(Option<bool>),
}

/// What is said at one button.
#[derive(Debug, Clone, PartialEq)]
pub struct Legend {
    kind: Kind,
    /// One or two lines.
    name: String,
    /// The current setting, below the name.
    value: Option<String>,
    /// What a press does right now, in a frame in place of the setting.
    tag: Option<&'static str>,
    /// The press will act at once.
    go: bool,
}

impl Legend {
    fn new(kind: Kind, name: impl Into<String>) -> Self {
        Self { kind, name: name.into(), value: None, tag: None, go: false }
    }

    pub fn push(name: impl Into<String>) -> Self {
        Self::new(Kind::Push, name)
    }

    pub fn switch(name: impl Into<String>, on: Option<bool>) -> Self {
        Self::new(Kind::Switch(on), name)
    }

    pub fn choice(name: impl Into<String>, of: usize, at: At, value: impl Into<String>) -> Self {
        Self::new(Kind::Choice(of, at), name).value(value)
    }

    pub fn page(name: impl Into<String>, shown: bool) -> Self {
        Self::new(Kind::Page(shown), name)
    }

    pub fn hold(name: impl Into<String>) -> Self {
        Self::new(Kind::Hold, name)
    }

    pub fn power(name: impl Into<String>, on: Option<bool>) -> Self {
        Self::new(Kind::Power(on), name)
    }

    pub fn value(self, value: impl Into<String>) -> Self {
        Self { value: Some(value.into()), ..self }
    }

    pub fn tag(self, tag: &'static str) -> Self {
        Self { tag: Some(tag), ..self }
    }

    pub fn go(self) -> Self {
        Self { go: true, ..self }
    }

    /// What it says, with its mark in words.
    #[cfg(test)]
    pub fn told(&self) -> String {
        let said = [Some(self.name.as_str()), self.value.as_deref().or(self.tag)];
        let said = said.into_iter().flatten().collect::<Vec<_>>().join(" ").replace('\n', " ");
        let on = |on| match on {
            None => "unknown",
            Some(true) => "on",
            Some(false) => "off",
        };
        let mark = match self.kind {
            Kind::Push if self.go => "push, green".into(),
            Kind::Push => "push".into(),
            Kind::Switch(state) => on(state).into(),
            Kind::Choice(of, At::Is(at)) => format!("{} of {of}", at + 1),
            Kind::Choice(of, at) => format!("{at:?} of {of}").to_lowercase(),
            Kind::Page(true) => "this page".into(),
            Kind::Page(false) => "page".into(),
            Kind::Hold => "hold".into(),
            Kind::Power(state) => format!("hold, {}", on(state)),
        };
        format!("{said} [{mark}]")
    }

    fn is_filled(&self) -> bool {
        self.go || matches!(self.kind, Kind::Switch(Some(true)) | Kind::Page(true))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Bottom,
    Right,
    Top,
}

/// The side a button is on, and its middle along that side.
fn place(slot: u8) -> (Side, f64) {
    let slot = usize::from(slot);
    match slot {
        ..5 => (Side::Left, CENTRES[slot]),
        5..10 => (Side::Bottom, CENTRES[slot - 5]),
        10..15 => (Side::Right, CENTRES[14 - slot]),
        _ => (Side::Top, CENTRES[19 - slot]),
    }
}

const FAR: f64 = SIZE - EDGE;

/// A bar against the bezel, from `at` along the side, `long` and `deep`.
fn edge_bar(side: Side, at: f64, long: f64, deep: f64) -> [f64; 4] {
    match side {
        Side::Left => [EDGE, at, deep, long],
        Side::Right => [FAR - deep, at, deep, long],
        Side::Top => [at, EDGE, long, deep],
        Side::Bottom => [at, FAR - deep, long, deep],
    }
}

fn push_mark(g: &mut Pen, side: Side, c: f64) {
    g.fill(edge_bar(side, c - 15.0, 30.0, MARK), Ink::Key);
}

/// One cell for each setting, with the current one filled.
fn choice_mark(g: &mut Pen, side: Side, c: f64, of: usize, at: At) {
    let n = of as f64;
    let (long, gap) = ((n * 15.0).max(60.0), 5.0);
    let cell = (long - gap * (n - 1.0)) / n;
    for k in 0..of {
        let bar = edge_bar(side, c - long / 2.0 + k as f64 * (cell + gap), cell, MARK);
        if at == At::Is(k) {
            g.fill(bar, Ink::Key);
        } else {
            g.frame(bar, 2.0, Ink::Rule);
        }
    }
    if at == At::Moving {
        g.fill(edge_bar(side, c - cell / 2.0, cell, MARK), Ink::Key);
    }
}

/// A chevron.
fn page_mark(g: &mut Pen, side: Side, c: f64) {
    let (e, f, a, b) = (EDGE + 2.0, FAR - 2.0, 11.0, 9.0);
    let chevron = match side {
        Side::Left => [(e + b, c - a), (e, c), (e + b, c + a)],
        Side::Right => [(f - b, c - a), (f, c), (f - b, c + a)],
        Side::Top => [(c - a, e + b), (c, e), (c + a, e + b)],
        Side::Bottom => [(c - a, f - b), (c, f), (c + a, f - b)],
    };
    g.stroke(along(&chevron), 4.0, Ink::Key);
}

/// The stripes of a guard, which fill while the button is held.
fn hold_mark(g: &mut Pen, slot: u8) {
    let (side, c) = place(slot);
    let (long, deep) = (72.0, 12.0);
    let start = c - long / 2.0;
    let mut stripes = Vec::new();
    for k in 0..5 {
        let s = start + 3.0 + f64::from(k) * 14.0;
        stripes.extend(closed(&match side {
            Side::Left => [(20.0, s + 8.0), (32.0, s), (32.0, s + 8.0), (20.0, s + 16.0)],
            Side::Right => [(748.0, s), (736.0, s + 8.0), (736.0, s + 16.0), (748.0, s + 8.0)],
            Side::Top => [(s, 32.0), (s + 8.0, 20.0), (s + 16.0, 20.0), (s + 8.0, 32.0)],
            Side::Bottom => [(s, 748.0), (s + 8.0, 736.0), (s + 16.0, 736.0), (s + 8.0, 748.0)],
        }));
    }
    g.shape(stripes, Ink::Key);
    if let Some((held, done)) = g.holding
        && held == slot
        && done > 0.0
    {
        g.fill(edge_bar(side, start, long * done, deep), Ink::Key);
    }
}

/// Whether something from `left` to `right` stands above or below the alerts.
fn at_alerts(left: f64, right: f64) -> bool {
    left < ALERT_END + 4.0 && right > ALERT_X - 4.0
}

/// The frame of a button that is down, outside the word and inside the glass, and clear
/// of the alerts and of what is in the centre.
fn pressed(g: &mut Pen, [x, y, w, h]: [f64; 4]) {
    let (mut left, mut right) = ((x - 5.0).max(EDGE), (x + w + 5.0).min(FAR));
    let (mut top, mut foot) = ((y - 5.0).max(EDGE), (y + h + 5.0).min(FAR));
    if at_alerts(left, right) {
        if top < ALERT_Y {
            foot = foot.min(ALERT_Y - 4.0);
        } else {
            top = top.max(ALERT_FOOT + 4.0);
        }
    }
    // Which corner a box takes away: how far the frame is cut in, and down to where.
    let mut corner = None;
    for [bx, by, bw, bh] in g.keep_off.clone() {
        let (from, to, under) = (bx - 4.0, bx + bw + 4.0, by + bh + 4.0);
        if right <= from || left >= to || foot <= by - 4.0 || top >= under {
            continue;
        }
        let is_left = left < from;
        // An open corner shows less room than a whole side, so it gets more.
        match (under >= foot, is_left) {
            (true, true) => right = from,
            (true, false) => left = to,
            (false, true) => corner = Some((is_left, from - 3.0, under + 3.0)),
            (false, false) => corner = Some((is_left, to + 3.0, under + 3.0)),
        }
    }
    let Some((is_left, x, y)) = corner else {
        return g.frame([left, top, right - left, foot - top], 3.0, Ink::Data);
    };
    // The line of a frame is inside it, and that of a path on its edge.
    let half = 1.5;
    let (left, right, top, foot) = (left + half, right - half, top + half, foot - half);
    let (x, y) = (if is_left { x - half } else { x + half }, y + half);
    let around = if is_left {
        [(left, top), (x, top), (x, y), (right, y), (right, foot), (left, foot)]
    } else {
        [(x, top), (right, top), (right, foot), (left, foot), (left, y), (x, y)]
    };
    g.stroke(closed(&around), 3.0, Ink::Data);
}

/// Where the text of a legend starts, and how it stands there.
fn start(side: Side, c: f64) -> (f64, Align) {
    match side {
        Side::Left => (LEFT, Align::Left),
        Side::Right => (RIGHT, Align::Right),
        Side::Top | Side::Bottom => (c, Align::Center),
    }
}

impl Pen {
    /// What the button at `slot` does.
    pub fn legend(&mut self, slot: u8, legend: Legend) {
        self.legends.insert(slot, legend.clone());
        self.at_button(|g| match (&legend.value, legend.kind) {
            (Some(value), Kind::Choice(of, at)) if value.contains('\n') => {
                double(g, slot, &legend.name, value, of, at);
            }
            (_, Kind::Switch(on) | Kind::Power(on)) => switch(g, slot, &legend, on),
            _ => plain(g, slot, &legend),
        });
    }

    /// Two buttons that step something up and down, joined by a rail with the name of
    /// what they change. `held` is for a pair that goes on while it is held.
    pub fn step_pair(&mut self, [up, down]: [u8; 2], name: &str, held: bool) {
        self.legends.insert(up, Legend::push(format!("{name} up")));
        self.legends.insert(down, Legend::push(format!("{name} down")));
        self.at_button(|g| {
            let ((side, top), (_, foot)) = (place(up), place(down));
            let left = side == Side::Left;
            let (cx, middle) = (if left { 38.0 } else { 730.0 }, (top + foot) / 2.0);
            let mut rail = along(&[(cx, top + 24.0), (cx, middle - 20.0)]);
            rail.extend(along(&[(cx, middle + 20.0), (cx, foot - 24.0)]));
            g.stroke(rail, 3.0, Ink::Rule);
            for (y, way) in [(top, 1.0), (foot, -1.0)] {
                let arrow = |y: f64| {
                    let (base, tip) = (y + way * 10.0, y - way * 12.0);
                    closed(&[(cx - 15.0, base), (cx, tip), (cx + 15.0, base)])
                };
                let arrows =
                    if held { [arrow(y - 9.0), arrow(y + 11.0)].concat() } else { arrow(y) };
                g.shape(arrows, Ink::Key);
            }
            for (slot, y) in [(up, top), (down, foot)] {
                if g.down[usize::from(slot)] {
                    let high = if held { 56.0 } else { 44.0 };
                    pressed(g, [cx - 18.0, y - high / 2.0, 36.0, high]);
                }
            }
            let (x, align) =
                if left { (EDGE + 4.0, Align::Left) } else { (FAR - 4.0, Align::Right) };
            g.text(x, middle, name, words(24.0).ink(Ink::Key).align(align));
        });
    }

    /// A line along the bezel that makes one group of the buttons from `top` to `foot`.
    /// Their legends come first: what isn't there isn't joined to anything.
    pub fn rail(&mut self, top: u8, foot: u8) {
        self.rail_at(top, foot, [24.0, 744.0]);
    }

    /// The same, below a pair of steps and in line with it.
    pub fn rail_after_steps(&mut self, top: u8, foot: u8) {
        self.rail_at(top, foot, [38.0, 730.0]);
    }

    fn rail_at(&mut self, top: u8, foot: u8, [left, right]: [f64; 2]) {
        let ((side, from), (_, to)) = (place(top), place(foot));
        let x = if side == Side::Left { left } else { right };
        let there: Vec<f64> = self
            .legends
            .keys()
            .map(|slot| place(*slot))
            .filter(|(at, c)| *at == side && (from..=to).contains(c))
            .map(|(_, c)| c)
            .collect();
        let above = CENTRES.windows(2).filter(|two| two.iter().all(|c| there.contains(c)));
        let line = above.flat_map(|two| along(&[(x, two[0] + 42.0), (x, two[0] + 79.0)]));
        let line = line.collect();
        self.at_button(|g| g.stroke(line, 3.0, Ink::Rule));
    }

    /// The name of a group, `gap` above the middle of its first button.
    pub fn group_name(&mut self, top: u8, name: &str, gap: f64) {
        let (side, c) = place(top);
        let (x, align) = start(side, c);
        let style = words(NAME).ink(Ink::Dim).align(align);
        self.at_button(|g| g.text(x, c - gap, name, style));
    }
}

/// A switch: a cell at the bezel and a block round the word, both lit while it is on.
/// It is inverse video in a darker colour than a page that is open, so that a switch
/// never outranks what the page is about.
fn switch(g: &mut Pen, slot: u8, legend: &Legend, on: Option<bool>) {
    let guard = matches!(legend.kind, Kind::Power(_));
    let Some(on) = on else {
        return unknown_switch(g, slot, legend, guard);
    };
    let (side, c) = place(slot);
    let names: Vec<&str> = legend.name.split('\n').collect();
    let two = names.len() > 1;
    let style = words(if two { 24.0 } else { 26.0 }).center();
    let (pitch, high) = (27.0, if two { 60.0 } else { 34.0 });
    let wide = names.iter().map(|name| style.width(name)).fold(0.0, f64::max).ceil() + 16.0;
    // Stripes are deeper than the cell of a switch, so the block stands off from them.
    let out = if guard { 1.0 } else { 6.0 };
    let x = match side {
        Side::Left => LEFT - out,
        Side::Right => RIGHT + out - wide,
        Side::Top | Side::Bottom => c - wide / 2.0,
    };
    // The lowest one stands a little higher, clear of the alerts.
    let lift = if two && c == CENTRES[4] { 10.0 } else { 0.0 };
    let y = match side {
        Side::Left | Side::Right => c - high / 2.0 - lift,
        Side::Top => EDGE + MARK + 5.0,
        Side::Bottom => FAR - MARK - 5.0 - high,
    };
    let cell = edge_bar(side, c - 15.0, 30.0, MARK);
    let block = [x, y, wide, high];
    if guard {
        hold_mark(g, slot);
    }
    if on {
        if !guard {
            g.fill(cell, Ink::Key);
        }
        g.fill(block, Ink::Lit);
    } else {
        if !guard {
            g.frame(cell, 2.0, Ink::Rule);
        }
        g.frame(block, 2.0, Ink::Rule);
    }
    let style = style.ink(if on { Ink::Black } else { Ink::Key });
    let (x, middle) = (x + wide / 2.0, y + high / 2.0);
    match names[..] {
        [first, second, ..] => {
            g.lines((x, middle - pitch / 2.0), (first, style), (second, style), pitch);
        }
        _ => g.text(x, middle, names[0], style),
    }
    if g.down[usize::from(slot)] {
        pressed(g, block);
    }
}

/// A switch whose state isn't reported claims neither: it has two empty cells, and
/// dashes below its name.
fn unknown_switch(g: &mut Pen, slot: u8, legend: &Legend, guard: bool) {
    let (side, c) = place(slot);
    let top = side == Side::Top;
    let names = legend.name.split_once('\n').filter(|_| guard || top);
    let Some((first, second)) = names else {
        let kind = if guard { Kind::Hold } else { Kind::Choice(2, At::Unknown) };
        let legend = Legend { kind, value: Some(UNKNOWN.into()), ..legend.clone() };
        return plain(g, slot, &legend);
    };
    // At a power switch and along the top there is no room for the whole name in one
    // line, so it keeps its two, with the dashes as a third.
    let (x, align) = start(side, c);
    let style = words(if top { NAME + 2.0 } else { NAME }).ink(Ink::Key).align(align);
    let (y, step) = if top { (TOP - 3.0, 24.0) } else { (c - 28.0, 31.0) };
    let wide = style.width(first).max(style.width(second));
    if guard {
        hold_mark(g, slot);
    } else {
        choice_mark(g, side, c, 2, At::Unknown);
    }
    g.text(x, y, first, style);
    let pitch = if top { 25.0 } else { 28.0 };
    g.lines((x, y + step), (second, style), (UNKNOWN, figure(LEGEND)), pitch);
    if g.down[usize::from(slot)] {
        let (left, more) = match side {
            Side::Left => (x - 2.0, 4.0),
            Side::Right => (x - wide - 2.0, 4.0),
            Side::Top | Side::Bottom => (x - wide / 2.0 - 3.0, 6.0),
        };
        pressed(g, [left, y - 9.0, wide + more, step + 45.0]);
    }
}

/// A name of one or two lines, or a name with a setting below it.
fn plain(g: &mut Pen, slot: u8, legend: &Legend) {
    let (side, c) = place(slot);
    let across = matches!(side, Side::Left | Side::Right);
    let filled = legend.is_filled();
    let name = legend.name.replace('\n', " ");
    let value = legend.value.as_deref().or(legend.tag);
    // The one or two lines and how they look.
    let (first, second): ((&str, Type), Option<(&str, Type)>) =
        match (value, legend.name.split_once('\n')) {
            (Some(value), _) => ((&name, words(NAME).ink(Ink::Key)), Some((value, figure(LEGEND)))),
            (None, Some((first, second))) => {
                let style = words(26.0).ink(Ink::Key);
                ((first, style), Some((second, style)))
            }
            (None, None) => ((&name, words(LEGEND).ink(Ink::Key)), None),
        };
    let two = second.is_some();
    let width = |(text, style): (&str, Type)| style.width(text);
    // The frame round a word, with the room that keeps another frame off it.
    let tag = legend.tag.map(|tag| (tag, figure(24.0).width(tag).ceil() + 18.0));
    let framed = tag.map(|(_, wide)| wide + 6.0);
    let wide = width(first).max(framed.or(second.map(width)).unwrap_or_default());
    let high = if two { 74.0 } else { 46.0 };

    // The lowest pair on a side stands a little higher, clear of the alerts, and more
    // so if it is long enough to reach over them.
    let over = match side {
        Side::Left => at_alerts(0.0, LEFT + wide + 7.0),
        _ => at_alerts(RIGHT - wide - 7.0, FAR),
    };
    let lift = match across && two && c == CENTRES[4] {
        false => 0.0,
        true if over => 10.0,
        true => 4.0,
    };

    // The block of the page that is open touches the bezel, in place of the mark.
    let block = {
        let w = if across { wide + LEFT - EDGE + 10.0 } else { wide + 24.0 }.ceil();
        let x = match side {
            Side::Left => EDGE,
            Side::Right => FAR - w,
            Side::Top | Side::Bottom => c - w / 2.0,
        };
        let y = match side {
            Side::Left | Side::Right => c - high / 2.0 - lift,
            Side::Top => EDGE,
            Side::Bottom => FAR - high,
        };
        [x, y, w, high]
    };
    if filled {
        g.fill(block, if legend.go { Ink::Go } else { Ink::Key });
    } else {
        match legend.kind {
            Kind::Push | Kind::Switch(_) => push_mark(g, side, c),
            Kind::Choice(of, at) => choice_mark(g, side, c, of, at),
            Kind::Page(_) => page_mark(g, side, c),
            Kind::Hold | Kind::Power(_) => hold_mark(g, slot),
        }
    }

    let half = if two { PITCH / 2.0 } else { 0.0 };
    let (x, align) = start(side, c);
    let y = match side {
        Side::Left | Side::Right => c - lift - half,
        _ if filled => block[1] + high / 2.0 - half,
        // The chevron is deeper than the other marks.
        Side::Top if matches!(legend.kind, Kind::Page(_)) && !two => TOP + 4.0,
        Side::Top => TOP,
        Side::Bottom => BOTTOM - if two { PITCH } else { 0.0 },
    };
    let look = |style: Type| if filled { style.ink(Ink::Black) } else { style }.align(align);
    let first = (first.0, look(first.1));
    match (second, legend.tag) {
        (Some(second), None) => g.lines((x, y), first, (second.0, look(second.1)), PITCH),
        _ => g.text(x, y, first.0, first.1),
    }
    if let Some((tag, w)) = tag {
        let style = figure(24.0).center();
        let left = match side {
            Side::Left => x,
            Side::Right => x - w,
            Side::Top | Side::Bottom => c - w / 2.0,
        };
        g.frame([left, y + 15.0, w, 34.0], 3.0, Ink::Data);
        g.text(left + w / 2.0, y + 32.0, tag, style);
    }

    if !g.down[usize::from(slot)] {
        return;
    }
    let [bx, by, bw, bh] = block;
    // It stops short of the mark, which goes on showing what kind of button this is.
    pressed(
        g,
        match side {
            _ if filled => [bx + 2.0, by + 2.0, bw - 4.0, bh - 4.0],
            Side::Left | Side::Right => {
                let left = if side == Side::Left { LEFT - 2.0 } else { RIGHT - wide - 2.0 };
                let (above, high) = if two { (27.0, 54.0) } else { (17.0, 34.0) };
                [left, c - lift - above, wide + 4.0, high]
            }
            Side::Top => {
                let high = match (two, tag) {
                    (_, Some(_)) => 63.0,
                    (true, None) => 54.0,
                    (false, None) => 30.0,
                };
                [c - wide / 2.0 - 3.0, 37.0, wide + 6.0, high]
            }
            Side::Bottom => {
                let (top, high) = if two { (672.0, 57.0) } else { (701.0, 28.0) };
                [c - wide / 2.0 - 3.0, top, wide + 6.0, high]
            }
        },
    );
}

/// Two settings on one button at the side, each on a line of its own.
fn double(g: &mut Pen, slot: u8, name: &str, value: &str, of: usize, at: At) {
    let (side, c) = place(slot);
    let (x, align) = start(side, c);
    let (first, second) = value.split_once('\n').unwrap_or((value, ""));
    let (title, style) = (words(NAME).ink(Ink::Key).align(align), figure(24.0).align(align));
    choice_mark(g, side, c, of, at);
    g.text(x, c - 32.0, name, title);
    g.lines((x, c + 1.0), (first, style), (second, style), 28.0);
    if g.down[usize::from(slot)] {
        let wide = title.width(name).max(style.width(first)).max(style.width(second)) + 11.0;
        let left = if side == Side::Left { x - 2.0 } else { x - wide + 2.0 };
        pressed(g, [left, c - 43.0, wide, 84.0]);
    }
}
