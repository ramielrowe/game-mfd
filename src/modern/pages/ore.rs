//! One ore of UTIL: everywhere to sell it and to refine it, in two lists that each have
//! their own line. The answer above says where these two are.

use crate::seen::Seen;
use crate::trade::{List, Offer, Panel, Refining, TradeKey};
use crate::uex::Refinery;

use super::super::answer::{self, Way};
use super::super::figures::money;
use super::super::legends::Legend;
use super::super::lines;
use super::super::lists::{Column, Row, footer, table};
use super::super::look::*;
use super::super::pen::{Pen, Type, words};
use super::prices::{amount, amount_name, best, terminal};
use super::util::{no_ores, refine_at};
use super::bottom_row;

/// Where the lists begin, clear of the legends on the left. There are none on the right.
const X: f64 = 136.0;
const W: f64 = 592.0;
const ENDS: [f64; 2] = [X + 8.0, X + W - 8.0];

/// The answer stands higher than on UTIL, as only one button at the top has a legend. So
/// there is as much air around it as there, with two lists below.
const NAME_AT: f64 = 103.0;
const SELL_AT: f64 = 186.0;
const REFINE_AT: f64 = 215.0;
/// The names of the columns of the first list, a line of either, and the gap between them.
const TOP: f64 = 262.0;
const PITCH: f64 = 27.0;
const APART: f64 = 24.0;
/// How many places to sell have room if there are no refineries.
const ONLY_SELLING: usize = 10;

/// The title of a list, with which line of how many it is. A single one has no number.
fn title<T>(name: &str, list: &List<T>) -> String {
    match list.len() {
        ..=1 => name.into(),
        all => format!("{name}  {}/{all}", list.line() + 1),
    }
}

/// The columns of both lists, so that they stand one above the other.
fn columns(title: String, amount: &str, figure: &str) -> [Column; 4] {
    let (left, right) = (ENDS[0], ENDS[1]);
    let small: Type = words(21.0).ink(Ink::Dim);
    [
        Column::new(title, left, 232.0, words(23.0)),
        Column::new("", left + 248.0, 96.0, small),
        Column::new(amount, left + 370.0, 74.0, small.right()),
        Column::new(figure, right - 120.0, 120.0, words(23.0).right()),
    ]
}

/// The places to sell, `count` at once. Gives where the list ends.
fn selling(g: &mut Pen, list: &List, count: usize) -> f64 {
    let columns = columns(title("SELL AT", list), amount_name(false), "PRICE");
    let row = |(offer, selected): (&Offer, bool)| Row {
        cells: vec![
            terminal(offer),
            offer.system.to_uppercase(),
            amount(offer),
            money(offer.price),
        ],
        marked: offer.scarce.then_some((2, Ink::Caution)).into_iter().collect(),
        selected,
    };
    let rows: Vec<_> = list.visible(count).map(row).collect();
    table(g, [X, TOP, W], PITCH, &columns, &rows);
    // Almost enough: a frame as well as a colour.
    let wanted = &columns[2];
    for (i, (offer, selected)) in list.visible(count).enumerate().filter(|(_, (o, _))| o.scarce) {
        let w = wanted.style.width(&amount(offer)) + 14.0;
        let y = TOP + 24.0 + PITCH * i as f64 + 2.0;
        let ink = if selected { Ink::Black } else { Ink::Caution };
        g.frame([wanted.x + wanted.w + 7.0 - w, y, w, PITCH - 4.0], 2.0, ink);
    }
    TOP + 24.0 + PITCH * rows.len() as f64
}

/// The refineries, from the best to the worst, and then those that nothing is known about.
/// Only the names of those that give more than usual are bright.
fn refining(g: &mut Pen, y: f64, list: &List<Refinery>) {
    let columns = columns(title("REFINE AT", list), "", "YIELD");
    let row = |(it, selected): (&Refinery, bool)| Row {
        cells: vec![
            it.place.to_uppercase(),
            it.system.to_uppercase(),
            String::new(),
            it.signed(),
        ],
        marked: [
            (0, if it.is_good() { Ink::Data } else { Ink::Dim }),
            (3, match it.bonus {
                None => Ink::Dim,
                Some(..0) => Ink::Caution,
                Some(_) => Ink::Data,
            }),
        ]
        .into(),
        selected,
    };
    let rows: Vec<_> = list.visible(lines(Panel::OneOre)).map(row).collect();
    table(g, [X, y, W], PITCH, &columns, &rows);
}

pub fn draw(g: &mut Pen, seen: &Seen) {
    let trade = seen.trade;
    g.legend(15, Legend::page("DETAIL", true));
    if trade.works(TradeKey::SellAt { up: true }) {
        g.step_pair([0, 1], "SELL", false);
    }
    if trade.works(TradeKey::RefineAt { up: true }) {
        g.step_pair([3, 4], "REFINE", false);
    }
    bottom_row(g, seen);

    let one = &trade.one_ore;
    let Some(on) = one.sell.selected() else {
        return no_ores(g, ENDS, trade);
    };
    best(g, NAME_AT, ENDS, on, false);
    let shop = Way { what: "SELL", place: terminal(on), system: &on.system, right: None };
    answer::way(g, ENDS, SELL_AT, shop);
    let there = trade.refining_one();
    let way = refine_at(there);
    let count = lines(Panel::OneOre);
    if let Refining::In(..) = there {
        answer::way(g, ENDS, REFINE_AT, way);
        selling(g, &one.sell, count);
        refining(g, TOP + 24.0 + PITCH * count as f64 + APART, &one.refine);
    } else {
        // The places to sell have the room, and one line says why there is nothing else.
        let end = selling(g, &one.sell, ONLY_SELLING);
        let y = end.max(TOP + 24.0 + PITCH * count as f64) + APART;
        g.text(ENDS[0], y, "REFINE AT", words(NAME).ink(Ink::Dim));
        g.text(ENDS[1], y, &way.place, words(NAME).right());
        answer::way(g, ENDS, REFINE_AT, way);
    }
    footer(g, ENDS, trade, "", "");
}
