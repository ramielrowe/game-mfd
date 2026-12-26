//! What a script says its buttons do.
//!
//! | Field | When | What it does |
//! |---|---|---|
//! | `control`, `action`, `vjoy` | Press | Sends to the game. Only one of them |
//! | `choose`, `prices`, `turn` | Release | Works on a list or a filter |
//! | `remember` | Release | Keeps values for this MFD and this design |
//! | `page` | Release | Opens a page |
//! | `app` | Release | `swap` or `next_design`. `close` is a hold |
//!
//! The fields of the release can go with each other, and with one of the press. All others
//! are for the script itself.

use mlua::{Table, Value};

use crate::actions::{self, ACTIONS, SWITCHES, VBUTTONS};
use crate::buttons::{GameAction, GameOutput, Press};
use crate::design::Design;
use crate::f16::formats::{FORMAT_COUNT, FormatKey};
use crate::seen::Ask;
use crate::ship::Controls;
use crate::trade::{Panel, TradeKey};

use super::host::wrong;
use super::seen::CONTROLS;
use super::{Button, Kept, Memory, Wish, pages};

/// The names of the buttons, by slot.
pub const NAMES: [&str; 20] = [
    "L1", "L2", "L3", "L4", "L5", //
    "B1", "B2", "B3", "B4", "B5", //
    "R5", "R4", "R3", "R2", "R1", //
    "T5", "T4", "T3", "T2", "T1",
];
pub const GAIN: [&str; 2] = ["gain_up", "gain_down"];

/// Every button in the table, by slot, with what the script has written about it.
pub fn all(table: &Table) -> mlua::Result<Vec<(u8, Table)>> {
    let mut all = Vec::new();
    for pair in table.pairs::<Value, Value>() {
        let (name, button) = pair?;
        let name = match &name {
            Value::String(name) => name.to_string_lossy(),
            other => return Err(wrong(format!("a button has a name like L1, not {}", other.to_string()?))),
        };
        let Value::Table(button) = button else {
            return Err(wrong(format!("{name} is no table")));
        };
        if let Some(slot) = NAMES.iter().position(|known| **known == *name) {
            all.push((slot as u8, button));
        } else if !GAIN.contains(&name.as_str()) {
            return Err(wrong(format!("there is no button {name}")));
        }
    }
    // The order of a table in Luau is none.
    all.sort_by_key(|(slot, _)| *slot);
    Ok(all)
}

fn named<T>(name: &str, result: mlua::Result<T>) -> mlua::Result<T> {
    result.map_err(|e| wrong(format!("{name}: {e}")))
}

pub fn of_slot(slot: u8, b: &Table, design: Design, controls: &Controls) -> mlua::Result<Button> {
    named(NAMES[usize::from(slot)], read(b, design, controls))
}

/// The rocker is none of the slots that can send something.
pub fn of_gain(up: bool, table: &Table, design: Design) -> mlua::Result<Option<Wish>> {
    let name = GAIN[usize::from(!up)];
    let Some(b) = table.get::<Option<Table>>(name)? else { return Ok(None) };
    named(name, read(&b, design, &Controls::default()).and_then(|button| match button {
        Button { sends: None, closes_app: false, rests: false, wish } => Ok(Some(wish)),
        _ => Err(wrong("the rocker can only do what a release does")),
    }))
}

fn read(b: &Table, design: Design, controls: &Controls) -> mlua::Result<Button> {
    let control: Option<String> = b.get("control")?;
    let action: Option<String> = b.get("action")?;
    let vjoy: Option<u32> = b.get("vjoy")?;
    let sends = match (control, action, vjoy) {
        (None, None, None) => None,
        (Some(name), None, None) => control_now(&name, controls)?.map(GameOutput::Action),
        (None, Some(name), None) => Some(GameOutput::Action(action_called(&name)?)),
        (None, None, Some(button)) if VBUTTONS.contains(&button) => Some(GameOutput::VJoy(button)),
        (None, None, Some(button)) => return Err(wrong(format!("there is no vJoy button {button}"))),
        _ => return Err(wrong("only one of `control`, `action` and `vjoy` can be sent")),
    };
    let app: Option<String> = b.get("app")?;
    let closes_app = app.as_deref() == Some("close");
    let wish = Wish {
        choose: b.get("choose")?,
        prices: b.get::<Option<String>>("prices")?.as_deref().map(prices_key).transpose()?,
        turn: turn(b)?,
        remember: remember(b)?,
        page: match b.get::<Option<String>>("page")? {
            None => None,
            Some(name) => Some(
                pages::called(design, &name)
                    .ok_or_else(|| wrong(format!("there is no page {name}")))?,
            ),
        },
        row: row(b, design)?,
        app: match app.as_deref() {
            None | Some("close") => None,
            Some("swap") => Some(Ask::Swap),
            Some("next_design") => Some(Ask::NextDesign),
            Some(other) => return Err(wrong(format!("the app can't {other}"))),
        },
    };
    let does_more = ["control", "action", "vjoy"].iter().any(|f| b.contains_key(*f).unwrap_or(true))
        || wish != Wish::default();
    if closes_app && does_more {
        return Err(wrong("what closes the app can't do anything else"));
    }
    // The same action starts a trip and ends it.
    let go = matches!(sends, Some(GameOutput::Action(a)) if a.name == actions::QUANTUM_GO.name);
    let rests = b.get::<Option<bool>>("rests")?.unwrap_or(false) || go;
    Ok(Button { sends, closes_app, rests, wish })
}

fn turn(b: &Table) -> mlua::Result<Option<(i32, usize)>> {
    let lines = b.get::<Option<usize>>("lines")?;
    match (b.get::<Option<i32>>("turn")?, lines) {
        (None, _) => Ok(None),
        (Some(pages @ -100..=100), Some(lines @ 1..=100)) => Ok(Some((pages, lines))),
        _ => Err(wrong("to `turn` a page, say how many `lines` it has")),
    }
}

fn remember(b: &Table) -> mlua::Result<Vec<(String, Kept)>> {
    let Some(all) = b.get::<Option<Table>>("remember")? else { return Ok(Vec::new()) };
    let fits = |text: &str| text.chars().count() <= Memory::LETTERS;
    let mut remember = Vec::new();
    for pair in all.pairs::<Value, Value>() {
        let (Value::String(name), value) = pair? else {
            return Err(wrong("what is to be remembered needs a name"));
        };
        let name = name.to_str()?.to_string();
        let value = match value {
            Value::Boolean(yes) => Kept::Yes(yes),
            Value::Integer(n) => Kept::Number(n as f64),
            Value::Number(n) if n.is_finite() => Kept::Number(n),
            Value::String(text) if fits(&text.to_str()?) => Kept::Text(text.to_str()?.to_string()),
            Value::String(_) => return Err(wrong(format!("{name} is too long to remember"))),
            other => return Err(wrong(format!("{name} can't be {}", other.type_name()))),
        };
        if !fits(&name) {
            return Err(wrong("the name of what is to be remembered is too long"));
        }
        remember.push((name, value));
    }
    remember.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(remember)
}

fn row(b: &Table, design: Design) -> mlua::Result<Option<FormatKey>> {
    let row = match b.get::<Option<usize>>("row")? {
        None => return Ok(None),
        Some(i @ 1..=FORMAT_COUNT) if design != Design::Futuristic => i,
        Some(i) => return Err(wrong(format!("the row has no {i}"))),
    };
    Ok(Some(FormatKey::Slot(row - 1)))
}

fn prices_key(name: &str) -> mlua::Result<TradeKey> {
    Ok(match name {
        "system" => TradeKey::System,
        "price" => TradeKey::Price,
        "reset" => TradeKey::Reset,
        "up" => TradeKey::Up(Panel::Goods),
        "down" => TradeKey::Down(Panel::Goods),
        "expand" => TradeKey::Expand,
        _ => return Err(wrong(format!("the prices have no {name}"))),
    })
}

/// The action with this name. One that has to be held is as strict as it can be: any other
/// button ends the hold.
fn action_called(name: &str) -> mlua::Result<GameAction> {
    let groups = [actions::ENGINE_POWER, actions::SHIELD_POWER, actions::WEAPON_POWER, actions::ALL_POWER];
    if groups.iter().any(|group| group.name == name) {
        return Err(wrong(format!(
            "{name} needs to know what is on: use the control engines, shields, weapons or all_power"
        )));
    }
    if let Some(action) = ACTIONS.iter().find(|a| a.name == name) {
        return Ok(match action.press {
            Press::Confirm { .. } => action.alone(),
            _ => *action,
        });
    }
    let known = SWITCHES.iter().flat_map(|s| [s.on, s.off, s.toggle]).find(|n| *n == name);
    known.map(GameAction::tap).ok_or_else(|| wrong(format!("there is no action {name}")))
}

/// What a press of this control sends now. `None` if the ship hasn't got it.
fn control_now(name: &str, controls: &Controls) -> mlua::Result<Option<GameAction>> {
    let control = CONTROLS.iter().find(|control| control.name == name);
    let control = control.ok_or_else(|| wrong(format!("there is no control {name}")))?;
    Ok((control.press)(controls))
}
