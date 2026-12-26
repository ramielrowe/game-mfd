//! One screen: the labels at the buttons, the alerts, and the middle.

use crate::buttons::ButtonKind;
use crate::canvas::{Align, Picture};
use crate::design::Design;
use crate::f16::{CurrentPage, PageId};
use crate::scripts::{Drawing, Own};
use crate::seen::Seen;
use crate::ship::Controls;
use crate::trade::TradeKey;

use super::{app, centre};
use super::dials::{TRIANGLE, triangle};
use super::layout::{Horizontal, Vertical, slot_position};
use super::pen::{BLACK, FRAME, INSIDE, LINE, Pen, text_width};
use super::settings::{ColorClass, MfdSettings};
use super::trade_text::{self, Shown, TradeFace};

pub fn draw(seen: &Seen, settings: &MfdSettings) -> Picture {
    let mut g = Pen::new(settings);
    match seen.scripts.draw(seen, &Own::Classic(settings)) {
        Some(drawing) => scripted(&mut g, seen, drawing),
        None => page(&mut g, seen),
    }
    g.finish()
}

/// The same without any script, to compare with.
pub fn built_in(seen: &Seen, settings: &MfdSettings) -> Picture {
    let mut g = Pen::new(settings);
    page(&mut g, seen);
    g.finish()
}

/// The page as a script has it. The warnings and what is said during a hold are not up to
/// the script, and they are always on top.
fn scripted(g: &mut Pen, seen: &Seen, drawing: Drawing) {
    if let Some(ground) = drawing.ground {
        g.ground(ground);
    }
    g.add(drawing.page);
    match &seen.held.prompt {
        Some(prompt) => {
            centre::blank(g, prompt.stage);
            centre::prompt(g, prompt, seen.now);
        }
        None => g.add(drawing.center),
    }
    let alerts = seen.ship.readouts.alerts();
    centre::blank_alerts(g, &alerts);
    centre::alerts(g, &alerts, centre::flash_lit(seen.now));
}

fn page(g: &mut Pen, seen: &Seen) {
    // A page that this design doesn't have stays black.
    let Some(page) = seen.buttons else { return };
    let controls = &seen.ship.controls;
    let lit = centre::flash_lit(seen.now);
    g.frame();
    let mut slots: Vec<_> = page.buttons.iter().collect();
    slots.sort_unstable_by_key(|(slot, _)| **slot);
    for (slot, button) in slots {
        let Some(face) = face(seen, *slot, button) else { continue };
        if let Some(text) = face.caption {
            caption(g, *slot, text);
        }
        label(g, *slot, &face);
    }
    if let Some((above, text)) = page.caption {
        caption(g, above, text);
    }
    if !seen.page.is_init() {
        centre::alerts(g, &seen.ship.readouts.alerts(), lit);
    }
    // The prompt takes over the centre, as the F-16's jettison page does.
    if let Some(prompt) = &seen.held.prompt {
        return centre::prompt(g, prompt, seen.now);
    }
    if let Some(panel) = page.shown_panel(controls)
        && !seen.trade.hides(panel)
    {
        match trade_text::show(seen.trade, panel) {
            Shown::Sheet(sheet) => centre::sheet(g, &sheet),
            Shown::Lines(lines) => centre::lines(g, &lines, lit),
        }
    }
    if seen.page == CurrentPage::Registered(PageId::APP) {
        centre::lines(g, &app::lines(seen), lit);
    }
    if let Some(readout) = page.readout {
        centre::lines(g, &readout(seen.ship), lit);
    }
}

/// How a button looks.
struct Face {
    label: String,
    /// Black text on a filled background: on, or selected.
    highlighted: bool,
    /// Whether to draw the 1px border: held, or selected.
    outlined: bool,
    /// What this button and the next one down change, written between them.
    caption: Option<&'static str>,
}

/// How `button` looks, or `None` to leave its slot blank.
fn face(seen: &Seen, slot: u8, button: &ButtonKind) -> Option<Face> {
    let held = seen.held.is_held(slot, seen.page);
    let with = |label: &str, highlighted, outlined| {
        Some(Face { label: label.to_string(), highlighted, outlined, caption: None })
    };
    let plain = |label: &str, outlined| with(label, false, outlined);
    match button {
        ButtonKind::Static { label }
        | ButtonKind::PageSelect { label, .. }
        | ButtonKind::MfdConfig { label }
        | ButtonKind::Exit { label } => plain(label, false),
        ButtonKind::Toggle { label, selected } => plain(label, *selected),
        ButtonKind::Momentary { label }
        | ButtonKind::VJoy { label, .. }
        | ButtonKind::GameAction { label, .. } => plain(label, held),
        ButtonKind::Live(face) => live(*face, &seen.ship.controls, held),
        ButtonKind::Trade(key) => prices(seen, *key, held),
        ButtonKind::LiveOrTrade(face, key) => {
            live(*face, &seen.ship.controls, held).or_else(|| prices(seen, *key, held))
        }
        ButtonKind::Format(key) => {
            let (label, on) = seen.formats.face(*key, seen.can_swap())?;
            with(label, on, held)
        }
        ButtonKind::Design if seen.design_key => {
            let (names, on) = seen.scripts.names(Design::Classic);
            with(&format!("DESIGN\n{}", names.get(on)?.to_uppercase()), false, held)
        }
        ButtonKind::Design => None,
        ButtonKind::App(key) => {
            let (label, on) = app::label(seen, *key)?;
            with(&label, on, held)
        }
    }
}

/// A button that follows the ship.
fn live(
    face: fn(&Controls) -> Option<crate::buttons::Face>,
    controls: &Controls,
    outlined: bool,
) -> Option<Face> {
    let crate::buttons::Face { label, highlighted, caption, .. } = face(controls)?;
    Some(Face { label, highlighted, outlined, caption })
}

/// A button for the prices.
fn prices(seen: &Seen, key: TradeKey, outlined: bool) -> Option<Face> {
    let TradeFace { label, highlighted, caption } = trade_text::face(seen.trade, key)?;
    Some(Face { label, highlighted, outlined, caption })
}

/// The room between a label and its border, at the sides and above and below, together
/// with the border.
const BESIDE: f32 = 8.0;
const ABOVE: f32 = 5.0;

fn label(g: &mut Pen, slot: u8, face: &Face) {
    let pos = slot_position(slot);
    let up = match face.label.as_str() {
        "▲" => Some(true),
        "▼" => Some(false),
        _ => None,
    };
    let lines = face.label.lines().count().max(1) as f32;
    // A triangle is as tall as a line of text, so that the button is too.
    let (wide, high) = match up {
        Some(_) => (TRIANGLE.0, LINE),
        None => {
            let widths = face.label.lines().map(text_width);
            (widths.fold(0.0, f32::max), (lines * LINE).ceil())
        }
    };
    let (w, h) = (wide + 2.0 * BESIDE, high + 2.0 * ABOVE);
    let (x, align) = match pos.anchor.horizontal {
        Horizontal::Left => (pos.x, Align::Left),
        // Rounded as in a room of 100 pixels about the middle.
        Horizontal::Center => (pos.x - 50.0 + (50.0 - w / 2.0).round(), Align::Center),
        Horizontal::Right => (pos.x - w - 2.0, Align::Right),
    };
    // Beside the screen, a longer label grows both ways, so that it stays level with its
    // button. The page ends two lines of the frame earlier than its area.
    let y = match pos.anchor.vertical {
        Vertical::Top => pos.y,
        Vertical::Bottom => {
            let grows = match pos.anchor.horizontal {
                Horizontal::Center => 0.0,
                _ => (lines - 1.0) * LINE / 2.0,
            };
            (pos.y + grows - 2.0 - h).round()
        }
    };
    let (x, y) = (INSIDE + x, INSIDE + y);

    let primary = g.primary();
    // A primary outline would vanish against the primary fill.
    let (color, fill, line) = match face.highlighted {
        true => (BLACK, Some(primary), g.color(ColorClass::Highlight)),
        false => (primary, None, primary),
    };
    g.framed([x, y, w, h.round()], fill, face.outlined.then_some(line));
    match up {
        Some(up) => {
            let gap = (ABOVE + (LINE - TRIANGLE.1) / 2.0).round();
            g.shape(triangle((x + BESIDE, y + gap), TRIANGLE, up), color);
        }
        None => g.lines(x + BESIDE, y + ABOVE, &face.label, align, color),
    }
}

/// What an increment/decrement pair changes, between the slot `above` and the
/// next one down the same side.
fn caption(g: &mut Pen, above: u8, text: &str) {
    // The slots run down the left side and up the right.
    let on_left = above < 5;
    let below = if on_left { above + 1 } else { above - 1 };
    let (upper, lower) = (slot_position(above), slot_position(below));
    // In line with the text of the labels above and below, past their padding.
    let x = match on_left {
        true => FRAME + 1.0 + upper.x + BESIDE,
        false => FRAME - 1.0 + upper.x - BESIDE - text_width(text),
    };
    let height = LINE.ceil();
    let y = ((upper.y + lower.y) / 2.0 - 5.0 - 2.0 - height).round();
    g.text(x, INSIDE + y, text, g.primary());
}
