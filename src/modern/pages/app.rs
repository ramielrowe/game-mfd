//! The pages about the app itself.

use crate::buttons::ButtonKind;
use crate::seen::Seen;

use super::super::legends::{At, Legend};
use super::super::lists::{Headline, headline};
use super::super::look::Ink;
use super::super::pen::{Pen, figure, words};
use super::current;

/// Which panel belongs to this screen?
pub fn start(g: &mut Pen, seen: &Seen) {
    let name = format!("MFD{}", seen.mfd);
    g.legend(seen.claim_slot(), Legend::page(&name, false));
    g.legend(9, Legend::push("EXIT"));
    let press = format!("PRESS THE BUTTON AT {name}");
    let help = [press.as_str(), "ON THE PANEL THAT SHOWS IT"];
    let title = "WHICH PANEL IS THIS?";
    headline(g, Headline { name: title, word: &name, size: 104.0, y: 330.0, help: &help });
}

/// The first page.
pub fn root(g: &mut Pen, seen: &Seen) {
    g.legend(5, Legend::page("GAMES", false));
    g.legend(9, Legend::page("SYS", false));
    g.legend(10, Legend::push("EXIT"));
    let word = format!("MFD{}", seen.mfd);
    headline(g, Headline { name: "FIRST PAGE", word: &word, size: 104.0, y: 330.0, help: &[] });
}

pub fn games(g: &mut Pen, seen: &Seen) {
    g.legend(0, Legend::page("STAR CITIZEN", false));
    g.legend(7, Legend::page("ROOT", false));
    // It goes on where you were.
    let opens = format!("OPENS {}", current(seen));
    g.text(236.0, 141.0, &opens, words(24.0).ink(Ink::Dim));
    headline(g, Headline { name: "", word: "GAMES", size: 60.0, y: 340.0, help: &[] });
}

/// How many designs there are, and the place of this one.
const DESIGNS: (usize, usize) = (3, 1);

pub fn system(g: &mut Pen, seen: &Seen) {
    g.legend(5, Legend::page("BLK", false));
    g.legend(7, Legend::page("ROOT", false));
    g.legend(9, Legend::page("TEST", false));
    headline(g, Headline { name: "", word: "SYSTEM", size: 60.0, y: 230.0, help: &[] });
    for (y, name, text) in
        [(330.0, "BLK", "BLACK SCREEN, ALERTS STAY"), (374.0, "TEST", "TRY ALL 20 BUTTONS")]
    {
        g.text(192.0, y, name, figure(28.0));
        g.text(276.0, y, text, words(26.0).ink(Ink::Dim));
    }
    g.text(384.0, 460.0, "TO LEAVE THEM, PRESS THE KNOB", figure(28.0).center());
    if seen.design_key {
        let (of, this) = DESIGNS;
        let design = Legend::choice("DESIGN", of, At::Is(this), "MODERN");
        g.legend(crate::design::Design::SLOT, design);
        let style = words(26.0).ink(Ink::Dim).center();
        g.text(384.0, 530.0, "DESIGN CHANGES THE LOOK", style);
        g.text(384.0, 564.0, "OF ALL MFDS AT ONCE", style);
    }
}

/// Every button shows that it works.
pub fn test(g: &mut Pen, seen: &Seen) {
    for slot in 0..20 {
        match seen.buttons.and_then(|page| page.get(slot)) {
            Some(ButtonKind::Toggle { label, selected }) => {
                g.legend(slot, Legend::switch(label, Some(*selected)));
            }
            Some(ButtonKind::Momentary { label }) => g.legend(slot, Legend::push(label)),
            _ => {}
        }
    }
    let down: Vec<String> = (0..20).filter(|slot| g.down[*slot]).map(|i| i.to_string()).collect();
    let help = ["PRESS THE KNOB TO LEAVE"];
    let (name, word, size, y) = match down.len() {
        0 => ("BUTTON TEST", "PRESS ANY".into(), 60.0, 352.0),
        1 => ("BUTTON", down[0].clone(), 104.0, 330.0),
        _ => {
            let all = down.join("  ");
            let size = figure(104.0).fitting(&all, 440.0).size;
            ("BUTTONS", all, size.max(28.0), 330.0)
        }
    };
    headline(g, Headline { name, word: &word, size, y, help: &help });
}
