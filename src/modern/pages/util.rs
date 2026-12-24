//! UTIL: the tools of the mode the ship is in, with nothing between the hand and the
//! button. The ore prices are there to glance at.

use std::time::Duration;

use crate::seen::Seen;
use crate::ship::{SeatMode, Tool};
use crate::trade::{Offer, Panel, Refining, Trade, TradeKey};

use super::super::answer::{self, Way};
use super::super::figures::{money, short};
use super::super::legends::Legend;
use super::super::lines;
use super::super::lists::{
    Column, Headline, Missing, Row, footer, headline, price_message, table, why_empty,
};
use super::super::look::{ANSWER_NAME, ANSWER_REFINE, ANSWER_SELL, Ink, ORES_PITCH, ORES_TOP};
use super::super::pen::{Pen, words};
use super::prices::{best, initial, terminal};
use super::{bottom_row, mode, switch};

/// A refinery for an ore. If several are as good as the best, how many.
pub fn refine_at(refining: Refining) -> Way {
    let what = "REFINE";
    let without = |words: &str| Way { what, place: words.into(), system: "", right: None };
    let (on, equal) = match refining {
        Refining::NotLoaded => return without("NO DATA"),
        Refining::NotKnown => return without("NOT KNOWN"),
        Refining::In(on, equal) => (on, equal),
    };
    let bonus = on.signed();
    let text = if equal > 1 { format!("{equal} AT {bonus}") } else { bonus };
    // Less than usual is worth a second look, but nothing that has to be framed.
    let ink = if on.is_poor() { Ink::Caution } else { Ink::Data };
    Way { what, place: on.place.to_uppercase(), system: &on.system, right: Some((text, ink)) }
}

/// Says why there are no ores, in the middle between `ends`.
pub fn no_ores(g: &mut Pen, ends: [f64; 2], trade: &Trade) {
    // The choices on TRDE change nothing here.
    let why = match why_empty(trade, false) {
        Missing::Nothing => Missing::NoOre,
        why => why,
    };
    price_message(g, (ends[0] + ends[1]) / 2.0, why, "");
    footer(g, ends, trade, "", "");
}

/// The ore prices, clear of the legends on both sides.
fn ores(g: &mut Pen, seen: &Seen) {
    let trade = seen.trade;
    let count = lines(Panel::Ore);
    let (x, w) = (148.0, 500.0);
    let ends = [x + 8.0, x + w - 8.0];
    if trade.ore.is_empty() {
        return no_ores(g, ends, trade);
    }
    if let Some(on) = trade.ore.selected() {
        best(g, ANSWER_NAME, ends, on, false);
        let shop = Way { what: "SELL", place: terminal(on), system: &on.system, right: None };
        answer::way(g, ends, ANSWER_SELL, shop);
        answer::way(g, ends, ANSWER_REFINE, refine_at(trade.refining(on)));
    }
    let small = words(21.0).ink(Ink::Dim);
    let columns = [
        Column::new("REFINED ORE", x + 8.0, 160.0, words(23.0)),
        Column::new("SELL AT", x + 178.0, 200.0, small),
        Column::new("", x + 382.0, 18.0, small),
        Column::new("PRICE", x + 392.0, 100.0, words(23.0).right()),
    ];
    // No ore costs that much today. If one does, its price is made shorter, never cut.
    let price = |offer: &Offer| {
        let full = money(offer.price);
        if columns[3].style.width(&full) > 88.0 { short(offer.price) } else { full }
    };
    let row = |(offer, selected): (&Offer, bool)| Row {
        cells: vec![
            offer.name.to_uppercase(),
            terminal(offer),
            initial(&offer.system),
            price(offer),
        ],
        selected,
        ..Row::default()
    };
    let rows: Vec<_> = trade.ore.visible(count).map(row).collect();
    table(g, [x, ORES_TOP, w], ORES_PITCH, &columns, &rows);
    let place = format!("PAGE {}/{}", trade.ore.page(count) + 1, trade.ore.pages(count));
    footer(g, ends, trade, "", &place);
}

fn mining(g: &mut Pen) {
    g.legend(0, Legend::push("LASER\nTYPE"));
    g.legend(1, Legend::push("MOD 1"));
    g.legend(2, Legend::push("MOD 2"));
    g.legend(3, Legend::push("MOD 3"));
    g.rail(1, 3);
    g.group_name(1, "MODULES", 43.0);
    g.legend(10, Legend::push("PERM\nMOD"));
}

fn scanning(g: &mut Pen, seen: &Seen) {
    g.step_pair([0, 1], "FOCUS", false);
    // One press holds the scan for some seconds, and another does nothing until then.
    let left = seen.held.scan.and_then(|scan| scan.until.checked_sub(seen.now));
    let scan = Legend::push("SCAN");
    g.legend(
        2,
        match left.filter(|left| *left > Duration::ZERO) {
            Some(left) => scan.value(format!("{} SEC", left.as_millis().div_ceil(1000))),
            None => scan,
        },
    );
}

/// The left head is on the left and the right one on the right, each above its module.
/// Below them is how the beams stand and what the heads do together.
fn salvage(g: &mut Pen) {
    g.legend(0, Legend::push("LEFT\nHEAD"));
    g.legend(1, Legend::push("LEFT\nMOD"));
    g.rail(0, 1);
    g.step_pair([2, 3], "SPACING", false);
    g.legend(4, Legend::push("HEAD\nAIM"));
    g.legend(14, Legend::push("RIGHT\nHEAD"));
    g.legend(13, Legend::push("RIGHT\nMOD"));
    g.rail(14, 13);
    g.legend(12, Legend::push("FRACTURE"));
    g.legend(11, Legend::push("DISINTEGRATE"));
    g.legend(10, Legend::push("STRUCT\nMOD"));
    g.rail(12, 10);
    g.legend(15, Legend::push("HEAD\nMOD"));
    g.legend(16, Legend::push("SPACING\nAXIS"));
}

pub fn draw(g: &mut Pen, seen: &Seen) {
    let c = &seen.ship.controls;
    // Every mode has these.
    switch(g, 18, "LIGHTS", c.lights);
    mode(g, c, false);
    g.legend(19, Legend::push("PING"));
    // Volatile cargo comes from mining, so salvage has the button, but only while the
    // ship is in that mode for certain.
    g.legend(
        9,
        match c.seat_mode {
            Some(SeatMode::Salvage) => Legend::push("ALL HEADS"),
            _ => Legend::hold("S-J"),
        },
    );
    bottom_row(g, seen);

    let tool = c.tool();
    match tool {
        Some(Tool::Mining) => mining(g),
        Some(Tool::Scan) => scanning(g, seen),
        Some(Tool::Salvage) => salvage(g),
        None => {}
    }
    if tool != Some(Tool::Salvage) {
        g.legend(16, Legend::switch("ORES", Some(!seen.trade.ores_hidden)));
        if seen.trade.works(TradeKey::Up(Panel::Ore)) {
            g.step_pair([14, 13], "LINE", false);
        }
        if seen.trade.works(TradeKey::OneOre { open: false }) {
            g.legend(15, Legend::page("DETAIL", false));
        }
        if !seen.trade.ores_hidden {
            return ores(g, seen);
        }
    }
    // Without the list the middle stays dark, but for which tools these are.
    let (word, y) = match tool {
        Some(Tool::Mining) => ("MINING", 340.0),
        Some(Tool::Scan) => ("SCANNING", 340.0),
        Some(Tool::Salvage) => ("SALVAGE", 300.0),
        None => {
            let help = ["PRESS MODE TO PICK", "MINE, SCAN OR SALV"];
            let none =
                Headline { name: "UTILITY", word: "NO TOOLS", size: 60.0, y: 340.0, help: &help };
            return headline(g, none);
        }
    };
    let help: &[&str] = match c.seat_mode {
        None => &["MODE NOT REPORTED"],
        Some(SeatMode::Turret) => &["KEPT WHILE IN A TURRET"],
        Some(_) => &[],
    };
    headline(g, Headline { name: "TOOLS", word, size: 60.0, y, help });
}
