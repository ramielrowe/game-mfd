//! PLYR: the player on foot. What kills in seconds is large and on top, what takes hours
//! is below it, and then where you are and what you are doing.

use crate::limits;
use crate::seen::Seen;
use crate::ship::{Contract, Player};

use super::super::alerts::no_data;
use super::super::figures::clock;
use super::super::instruments::{VitalSize, vital};
use super::super::legends::Legend;
use super::super::look::{Ink, NAME};
use super::super::pen::{Pen, Type, along, figure, words};
use super::bottom_row;

/// Two columns.
const LEFT: f64 = 152.0;
const MIDDLE: f64 = 398.0;
const W: f64 = 218.0;
const RIGHT: f64 = MIDDLE + W;

/// `text` on at most two lines.
fn wrapped(text: &str, style: Type, room: f64) -> (String, Option<String>) {
    let mut words = text.split_whitespace().peekable();
    let mut first = String::from(words.next().unwrap_or_default());
    while let Some(word) = words.peek() {
        let longer = format!("{first} {word}");
        if style.width(&longer) > room {
            break;
        }
        first = longer;
        words.next();
    }
    let second = words.collect::<Vec<_>>().join(" ");
    let second = (!second.is_empty()).then(|| style.cut(&second, room));
    (style.cut(&first, room), second)
}

fn legends(g: &mut Pen, seen: &Seen) {
    // Left: what you wear and carry. Right: what helps you see and sit.
    g.legend(0, Legend::push("HELMET"));
    g.legend(1, Legend::push("VISOR\nWIPE"));
    g.rail(0, 1);
    g.legend(2, Legend::push("GUN\nMODE"));
    g.legend(4, Legend::push("LIGHT"));
    g.legend(14, Legend::push("HEAD\nTRACK"));
    g.legend(13, Legend::push("HEAD\nRESET"));
    g.rail(14, 13);
    g.legend(11, Legend::push("PIT\nWHEEL"));
    g.legend(10, Legend::push("PLAY\nSEAT"));
    g.legend(15, Legend::push("RESPAWN"));
    g.legend(17, Legend::push("INVENTORY"));
    g.legend(18, Legend::push("MOBI\nGLAS"));
    g.legend(19, Legend::push("MAP"));
    bottom_row(g, seen);
}

/// A name and a word, from `x` on and `w` wide, in a frame if it is a danger.
fn fact(g: &mut Pen, [x, y, w]: [f64; 3], name: &str, value: &str, danger: bool) {
    let (title, style) = (words(NAME).ink(Ink::Dim), figure(28.0));
    g.text(x, y, name, title);
    let value = style.cut(value, w - title.width(name) - 12.0);
    if !danger {
        return g.text(x + w, y, &value, style.right());
    }
    let block = style.width(&value).ceil() + 16.0;
    g.frame([x + w - block, y - 19.0, block, 38.0], 3.0, Ink::Caution);
    g.text(x + w - 8.0, y, &value, style.ink(Ink::Caution).right());
}

fn has_vitals(player: &Player) -> bool {
    [player.health, player.oxygen, player.food, player.water].iter().any(Option::is_some)
}

fn has_facts(player: &Player) -> bool {
    player.breathable.is_some() || player.crime_stat.is_some() || player.place.is_some()
}

fn body(g: &mut Pen, player: &Player) {
    let large = VitalSize { figure: 76.0, bar: 26.0, top: None };
    let small = VitalSize { figure: 44.0, bar: 14.0, top: None };
    vital(g, [LEFT, 162.0, W], "HEALTH", player.health, &limits::VITAL, large);
    vital(g, [MIDDLE, 162.0, W], "O2", player.oxygen, &limits::VITAL, large);
    vital(g, [LEFT, 294.0, W], "FOOD", player.food, &limits::SUPPLY, small);
    vital(g, [MIDDLE, 294.0, W], "WATER", player.water, &limits::SUPPLY, small);
    // A line between two halves, so only if there is something in both.
    if has_vitals(player) && has_facts(player) {
        g.stroke(along(&[(LEFT, 372.0), (RIGHT, 372.0)]), 2.0, Ink::Rule);
    }
    // What the game leaves out leaves its place dark.
    if let Some(breathable) = player.breathable {
        let word = if breathable { "SAFE" } else { "UNSAFE" };
        fact(g, [LEFT, 402.0, W], "AIR", word, !breathable);
    }
    if let Some(crime) = player.crime_stat {
        fact(g, [LEFT, 444.0, 98.0], "CRIME", &crime.to_string(), false);
    }
    if let Some(place) = &player.place {
        let armistice = if place.armistice { "YES" } else { "NO" };
        fact(g, [MIDDLE, 402.0, W], "ARMISTICE", armistice, false);
        let law = match place.law.as_deref() {
            None => "NONE".into(),
            Some("") => "UNKNOWN".into(),
            Some(law) => law.to_uppercase(),
        };
        fact(g, [278.0, 444.0, RIGHT - 278.0], "LAW", &law, false);
    }
}

fn contract(g: &mut Pen, contract: &Contract) {
    let (title, style) = (words(NAME).ink(Ink::Dim), figure(28.0));
    g.text(LEFT, 504.0, "CONTRACT", title);
    let mut room = RIGHT - LEFT;
    if let Some(left) = contract.seconds_left {
        let time = (&*clock(left), figure(40.0));
        g.lines((RIGHT, 504.0), ("TIME LEFT", title.right()), time, 42.0);
        room -= 150.0;
    }
    let name = contract.title.trim().to_uppercase();
    let (first, second) = wrapped(if name.is_empty() { "UNNAMED" } else { &name }, style, room);
    match second {
        Some(second) => g.lines((LEFT, 542.0), (&first, style), (&second, style), 34.0),
        None => g.text(LEFT, 542.0, &first, style),
    }
}

pub fn draw(g: &mut Pen, seen: &Seen) {
    g.keep_off = vec![[LEFT, 100.0, RIGHT - LEFT, 540.0]];
    legends(g, seen);
    let readouts = &seen.ship.readouts;
    let player = readouts.player.as_ref().filter(|it| has_vitals(it) || has_facts(it));
    if player.is_none() && readouts.contract.is_none() {
        return no_data(g);
    }
    if let Some(player) = player {
        body(g, player);
    }
    if let Some(it) = &readouts.contract {
        if player.is_some() {
            g.stroke(along(&[(LEFT, 474.0), (RIGHT, 474.0)]), 2.0, Ink::Rule);
        }
        contract(g, it);
    }
}
