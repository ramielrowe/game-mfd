//! Lists with columns, the line below them, and what stands in their place when there is
//! nothing to list.

use crate::canvas::Align;
use crate::trade::{Age, Trade};
use crate::uex::{Failure, UexStatus};

use super::look::*;
use super::pen::{Pen, Type, along, figure, words};

/// A column of a [`table`], from `x` on and so wide.
pub struct Column {
    pub name: String,
    pub x: f64,
    pub w: f64,
    pub style: Type,
}

impl Column {
    pub fn new(name: impl Into<String>, x: f64, w: f64, style: Type) -> Self {
        Self { name: name.into(), x, w, style }
    }

    /// Where its texts are.
    fn at(&self) -> f64 {
        if self.style.align == Align::Right { self.x + self.w } else { self.x }
    }
}

/// A line of a [`table`]: a text for each column.
#[derive(Default)]
pub struct Row {
    pub cells: Vec<String>,
    /// Cells in a colour of their own.
    pub marked: Vec<(usize, Ink)>,
    pub selected: bool,
}

/// How wide the edge of the selected line is. Half of it stands left of the list. Further
/// left it would meet the frame of SCU, further right the text.
const EDGE_W: f64 = 6.0;

/// The names of the columns at `y`, a line, and the rows. The selected one stands on a dark
/// ground with a bright edge.
pub fn table(g: &mut Pen, [x, y, w]: [f64; 3], pitch: f64, columns: &[Column], rows: &[Row]) {
    for column in columns.iter().filter(|column| !column.name.is_empty()) {
        let style = words(NAME).ink(Ink::Dim).align(column.style.align);
        g.text(column.at(), y, &column.name, style);
    }
    g.stroke(along(&[(x, y + 19.0), (x + w, y + 19.0)]), 2.0, Ink::Rule);
    for (i, row) in rows.iter().enumerate() {
        let middle = y + 24.0 + pitch * (i as f64 + 0.5);
        if row.selected {
            // The bright edge is what finds the line in the dark.
            g.fill([x, middle - pitch / 2.0, w, pitch], Ink::Chosen);
            g.fill([x - EDGE_W / 2.0, middle - pitch / 2.0, EDGE_W, pitch], Ink::Key);
        }
        for (k, (column, text)) in columns.iter().zip(&row.cells).enumerate() {
            if text.is_empty() {
                continue;
            }
            let own = row.marked.iter().find(|(marked, _)| *marked == k).map(|(_, ink)| *ink);
            let ink = match own {
                Some(Ink::Caution) => Ink::Caution,
                _ if row.selected => Ink::Data,
                _ => own.unwrap_or(column.style.ink),
            };
            let text = column.style.cut(text, column.w);
            g.text(column.at(), middle, &text, column.style.ink(ink));
        }
    }
}

/// One big word in the middle with its name above and lines of help below.
pub struct Headline<'a> {
    pub name: &'a str,
    pub word: &'a str,
    pub size: f64,
    /// The middle of the word.
    pub y: f64,
    pub help: &'a [&'a str],
}

pub fn headline(g: &mut Pen, headline: Headline) {
    let Headline { name, word, size, y, help } = headline;
    let (cx, gap, style) = (384.0, size * 0.4 + 32.0, figure(size).center());
    if name.is_empty() {
        g.text(cx, y, word, style);
    } else {
        let above = words(24.0).ink(Ink::Dim).center();
        g.lines((cx, y - gap), (name, above), (word, style), gap);
    }
    for (i, line) in help.iter().enumerate() {
        let y = y + size * 0.6 + 32.0 + i as f64 * 34.0;
        g.text(cx, y, line, words(26.0).ink(Ink::Dim).center());
    }
}

/// Why there are no prices, or that there is nothing to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Loading,
    NoMatches,
    /// The same without any choice.
    Nothing,
    /// Prices, but none of an ore.
    NoOre,
    NoSystem,
    Fault(&'static str),
}

/// What is wrong with the updates of the prices, if anything.
pub fn fault(status: UexStatus) -> Option<&'static str> {
    match status {
        UexStatus::Loading | UexStatus::Ready => None,
        UexStatus::NoKey => Some("NO UEX KEY"),
        UexStatus::Failed(failure) => Some(match failure {
            Failure::NoConnection => "NO CONNECTION",
            Failure::KeyRejected => "KEY REJECTED",
            Failure::Blocked => "UEX BLOCKED",
            Failure::RateLimited => "RATE LIMITED",
            Failure::UexError => "UEX ERROR",
        }),
    }
}

/// Why a list is empty, which can be because of what the player has `chosen`.
pub fn why_empty(trade: &Trade, chosen: bool) -> Missing {
    match trade.age {
        Some(_) if chosen => Missing::NoMatches,
        Some(_) => Missing::Nothing,
        None => fault(trade.status).map_or(Missing::Loading, Missing::Fault),
    }
}

impl Missing {
    /// The word for it, and what to do about it.
    fn words(self) -> (&'static str, [&'static str; 2]) {
        match self {
            Self::Loading => ("LOADING", ["THE FIRST PRICES", "ARE ON THEIR WAY"]),
            Self::NoMatches => ("NO MATCHES", ["NOTHING FITS YOUR CHOICES", "RESET CLEARS THEM"]),
            Self::Nothing => ("NO PRICES", ["UEX HAS NOTHING TO LIST", ""]),
            Self::NoOre => ("NO ORE PRICES", ["UEX HAS NONE TO LIST", ""]),
            Self::NoSystem => {
                ("SELECT A SYSTEM", ["PRESS SYSTEM TO PICK ONE", "THEN CHOOSE ITS PLANETS"])
            }
            Self::Fault(word) => (
                word,
                match word {
                    "NO UEX KEY" => ["ADD YOUR KEY IN SETTINGS", "FROM THE TRAY ICON"],
                    "KEY REJECTED" => ["UEX DID NOT ACCEPT THE KEY", "CHECK IT IN SETTINGS"],
                    "NO CONNECTION" => ["UEX CANNOT BE REACHED", "CHECK YOUR INTERNET"],
                    "RATE LIMITED" => ["UEX ASKED FOR A PAUSE", "THE APP TRIES AGAIN"],
                    "UEX BLOCKED" => ["THE SITE TURNED US AWAY", "THE APP TRIES AGAIN"],
                    _ => ["SOMETHING IS WRONG AT UEX", "THE APP TRIES AGAIN"],
                },
            ),
        }
    }
}

/// Says in the middle, at `cx`, what is missing. `choices` are the filters in words.
pub fn price_message(g: &mut Pen, cx: f64, missing: Missing, choices: &str) {
    let (y, style) = (320.0, figure(50.0).center());
    let (word, [first, second]) = missing.words();
    // Those that are faults are in a frame.
    let faulty = matches!(missing, Missing::Fault(_));
    if faulty {
        let w = style.width(word) + 44.0;
        g.frame([cx - w / 2.0, y - 38.0, w, 76.0], 4.0, Ink::Caution);
    }
    g.text(cx, y, word, style.ink(if faulty { Ink::Caution } else { Ink::Data }));
    let choices = Some(choices).filter(|it| missing == Missing::NoMatches && !it.is_empty());
    let help = [Some(first), choices, Some(second)];
    for (i, line) in help.into_iter().flatten().enumerate() {
        g.text(cx, y + 76.0 + i as f64 * 36.0, line, words(26.0).center());
    }
}

/// How old the prices are.
fn age_words(age: Age) -> String {
    match age {
        Age::Minutes(minutes) => format!("FETCHED {minutes} MIN AGO"),
        Age::Hours(hours) => format!("FETCHED {hours} H AGO"),
        Age::Unknown => "AGE UNKNOWN".into(),
    }
}

/// The line below a list, from `left` to `right`: how old the prices are, a note, and
/// the place in the list. What is wrong with the updates goes first, in a frame, and has
/// the room of the note.
pub fn footer(g: &mut Pen, [left, right]: [f64; 2], trade: &Trade, note: &str, place: &str) {
    // Without prices, what is wrong has the middle of the page.
    let Some(age) = trade.age else { return };
    let (y, style) = (LIST_FOOT, words(NAME).ink(Ink::Dim));
    if !place.is_empty() {
        g.text(right, y, place, style.right());
    }
    let fault = fault(trade.status);
    let mut x = left;
    if let Some(fault) = fault {
        let style = figure(NAME).ink(Ink::Caution).center();
        let w = style.width(fault).ceil() + 20.0;
        g.frame([x, y - 15.0, w, 30.0], 3.0, Ink::Caution);
        g.text(x + w / 2.0, y, fault, style);
        x += w + 14.0;
    }
    let ink = if fault.is_some() { Ink::Data } else { Ink::Dim };
    g.text(x, y, &age_words(age), style.ink(ink));
    if fault.is_none() && !note.is_empty() {
        g.text(450.0, y, note, words(NAME).center());
    }
}
