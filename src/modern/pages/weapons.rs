//! WPN: the whole fight on one page. On top what keeps you alive, below it whose radar is
//! on you and what throws missiles off, and then the guns: what fires when the trigger is
//! pulled.

use crate::limits;
use crate::seen::Seen;
use crate::ship::{Controls, Gun, RADAR, Reading, Stores};

use super::super::alerts::no_data;
use super::super::instruments::{LAMP_W, VitalSize, lamp, vital};
use super::super::legends::{At, Legend, UNKNOWN};
use super::super::look::{Ink, NAME};
use super::super::pen::{Pen, figure, words};
use super::{bottom_row, master, mode, setting, switch};

/// Where the centre begins and ends.
const LEFT: f64 = 160.0;
const RIGHT: f64 = 608.0;

/// Two settings on one button: the mark leads the target or lags behind it, and there is
/// one for the group or one for each gun. The cells are in the order in which a press
/// goes round.
fn pipper(g: &mut Pen, c: &Controls) {
    let of = |reading: Reading<bool>, words: [&'static str; 2]| match reading {
        Reading::Is(on) => words[usize::from(on)],
        Reading::Unknown | Reading::NotFitted => UNKNOWN,
    };
    let at = match (c.lag_pips, c.single_pips) {
        (Reading::Is(false), Reading::Is(false)) => At::Is(0),
        (Reading::Is(false), Reading::Is(true)) => At::Is(1),
        (Reading::Is(true), Reading::Is(true)) => At::Is(2),
        (Reading::Is(true), Reading::Is(false)) => At::Is(3),
        _ => At::Unknown,
    };
    let (lag, each) = (of(c.lag_pips, ["LEAD", "LAG"]), of(c.single_pips, ["GROUP", "EACH GUN"]));
    g.legend(3, Legend::choice("PIPPER", 4, at, format!("{lag}\n{each}")));
}

/// Guns that fit. A ship with more lists one less, and how many are left out.
const GUNS_SHOWN: usize = 10;

/// The guns share the same room, however many there are, so the height of a line depends
/// on the ship and not on the moment.
fn guns(g: &mut Pen, guns: &[Gun], top: f64, foot: f64) {
    let w = RIGHT - LEFT;
    let shown = if guns.len() > GUNS_SHOWN { GUNS_SHOWN - 1 } else { guns.len() };
    let more = guns.len() - shown;
    let lines = (shown + usize::from(more > 0)).max(1);
    let pitch = ((foot - top + 4.0) / lines as f64).floor().min(98.0);
    let h = pitch - if pitch > 50.0 { 8.0 } else { 4.0 };
    let tall = h >= 60.0;
    let status_w = if tall { 88.0 } else { 66.0 };
    let line_size = (h * 0.6).floor().clamp(22.0, 28.0);
    for (i, gun) in guns.iter().take(shown).enumerate() {
        let y = top + i as f64 * pitch;
        let middle = y + h / 2.0;
        let (block, room) = ([LEFT, y, w - status_w - 6.0, h], w - status_w - 32.0);
        let ink = if gun.selected {
            g.fill(block, Ink::Data);
            Ink::Black
        } else {
            g.frame(block, 2.0, Ink::Rule);
            Ink::Dim
        };
        let name = gun.name.to_uppercase();
        let x = LEFT + 13.0;
        match name.split_once(' ').filter(|_| tall) {
            Some((first, second)) => {
                let (largest, apart) = if h > 70.0 { (34.0, 34.0) } else { (30.0, 29.0) };
                let size = figure(34.0).fitting(second, room).size.min(largest).max(26.0);
                let style = figure(size).ink(ink);
                let above = words(24.0).ink(ink);
                let second = style.cut(second, room);
                let first = above.cut(first, room);
                g.lines((x, middle - apart / 2.0), (&first, above), (&second, style), apart);
            }
            None => {
                let style = words(line_size).ink(ink);
                g.text(x, middle, &style.cut(&name, room), style);
            }
        }
        let status = match (gun.powered, gun.ready) {
            (false, _) => "OFF",
            (true, true) => "RDY",
            (true, false) => "",
        };
        let block = [RIGHT - status_w, y, status_w, h];
        let ink = if gun.selected && status == "RDY" {
            g.fill(block, Ink::Go);
            Ink::Black
        } else {
            let (line, ink) =
                if gun.selected { (Ink::Data, Ink::Data) } else { (Ink::Rule, Ink::Dim) };
            g.frame(block, 2.0, line);
            ink
        };
        let style = figure(if tall { 34.0 } else { line_size }).ink(ink).center();
        g.text(RIGHT - status_w / 2.0, middle, status, style);
    }
    if more > 0 {
        let y = top + shown as f64 * pitch + h / 2.0;
        g.text(LEFT + 13.0, y, &format!("+{more} MORE"), figure(NAME).ink(Ink::Dim));
    }
}

fn legends(g: &mut Pen, seen: &Seen) {
    let c = &seen.ship.controls;
    g.step_pair([0, 1], "TARGET", false);
    g.legend(2, Legend::push("RESET"));
    g.rail_after_steps(1, 2);
    pipper(g, c);
    switch(g, 4, "PREC\nLINE", c.precision_lines);
    // Where SHIP has the power switch of the same system.
    g.legend(14, Legend::push("WPN\nMAX"));
    g.legend(13, Legend::push("ENG\nMAX"));
    g.legend(12, Legend::push("SHIELD\nMAX"));
    g.legend(11, Legend::push("EVEN\nSPLIT"));
    g.rail(14, 11);
    g.group_name(14, "POWER", 54.0);
    g.legend(15, Legend::push("HAIL"));
    master(g, c);
    mode(g, c, false);
    switch(g, 18, "STAGGER", c.staggered_fire);
    setting(g, 19, "GIMBAL", c.gimbals_locked, ["FREE", "FIXED"]);
    g.legend(9, Legend::hold("EJECT"));
    bottom_row(g, seen);
}

pub fn draw(g: &mut Pen, seen: &Seen) {
    g.keep_off = vec![[LEFT, 100.0, RIGHT - LEFT, 540.0]];
    legends(g, seen);
    let readouts = &seen.ship.readouts;
    let (stores, radar) = (readouts.stores.as_ref(), readouts.light(RADAR));
    let (shields, hull) = (readouts.shield_level, readouts.hull);
    if stores.is_none() && shields.is_none() && hull.is_none() && radar.is_none() {
        return no_data(g);
    }

    // The shields go first, so they are the biggest thing here. Without any, the hull is
    // all there is, and has the whole width.
    let large = VitalSize { figure: 80.0, bar: 24.0, top: Some(182.0) };
    if shields.is_some() {
        vital(g, [LEFT, 136.0, 256.0], "SHIELDS", shields, &limits::SHIELD, large);
        let small = VitalSize { figure: 56.0, ..large };
        vital(g, [444.0, 136.0, RIGHT - 444.0], "HULL", hull, &limits::HULL, small);
    } else {
        vital(g, [LEFT, 136.0, RIGHT - LEFT], "HULL", hull, &limits::HULL, large);
    }

    // Whose radar is on you, between the two things that throw a missile off. Not carried
    // is not the same as none left: then there is no figure.
    let y = 230.0;
    if let Some((name, warning)) = radar {
        lamp(g, (LEFT + RIGHT - LAMP_W) / 2.0, y, name, warning);
    }
    let Some(stores) = stores else { return };
    let (dim, count) = (words(NAME).ink(Ink::Dim), figure(36.0));
    if let Some(left) = stores.decoys {
        g.lines((LEFT, y + 9.0), ("DECOY", dim), (&left.to_string(), count), 31.0);
    }
    if let Some(left) = stores.noise {
        g.lines((RIGHT, y + 9.0), ("NOISE", dim.right()), (&left.to_string(), count), 31.0);
    }
    fired(g, stores);
}

/// Which group fires, how much of it can, and the guns.
fn fired(g: &mut Pen, stores: &Stores) {
    if stores.guns.is_empty() {
        return g.text(384.0, 460.0, "NO GUNS", words(28.0).ink(Ink::Dim).center());
    }
    let group: Vec<_> = stores.guns.iter().filter(|gun| gun.selected).collect();
    let ready = group.iter().filter(|gun| gun.powered && gun.ready).count();
    let mut room = RIGHT - LEFT;
    if !group.is_empty() {
        let tally = format!("{ready} OF {} READY", group.len());
        let ink = if ready == group.len() { Ink::Go } else { Ink::Data };
        let style = figure(26.0).ink(ink).right();
        g.text(RIGHT, 317.0, &tally, style);
        room -= style.width(&tally) + 20.0;
    }
    let name = stores.group.to_uppercase();
    let style = figure(figure(32.0).fitting(&name, room).size.max(24.0));
    g.text(LEFT, 317.0, &style.cut(&name, room), style);
    guns(g, &stores.guns, 341.0, 632.0);
}
