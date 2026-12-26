//! The pages about the app itself.

use crate::buttons::ButtonKind;
use crate::design::Design;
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
    g.legend(10, Legend::hold("EXIT"));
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
        // One cell for each design, in the order in which the key goes through them.
        let (names, on) = seen.scripts.names(Design::Modern);
        let name = names.get(on).map(|name| name.to_uppercase()).unwrap_or_default();
        g.legend(Design::SLOT, Legend::choice("DESIGN", names.len(), At::Is(on), name));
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
            // Their frames show which, and there is no room for the numbers of them all.
            let all = down.join("  ");
            match figure(104.0).fitting(&all, 440.0).size {
                size @ 36.0.. => ("BUTTONS", all, size, 330.0),
                _ => ("BUTTONS", format!("{} DOWN", down.len()), 72.0, 330.0),
            }
        }
    };
    headline(g, Headline { name, word: &word, size, y, help: &help });
}
