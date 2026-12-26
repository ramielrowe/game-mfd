//! What a script says its buttons do.
//!
//! | Field | When | What it does |
//! |---|---|---|
//! | `control`, `action`, `vjoy` | Press | Sends to the game. Only one of them |
//! | `choose` | Release | `{ list = ..., id = ... }` puts the line of a list there |
//! | `prices` | Release | Works on a filter, the details, or whether ores are shown |
//! | `planet` | Release | The next setting for this planet |
//! | `remember` | Release | Keeps values for this MFD and this design |
//! | `page` | Release | Opens a page |
//! | `row` | Release | Opens this one of the pages at the bottom, in Classic and Modern. From there, the menu |
//! | `pick` | Release | Opens this page, and puts it in the row |
//! | `app` | Release | `swap` or `next_design`. `close` is a hold |
//!
//! The fields of the release can go with each other, and with one of the press. All others
//! are for the script itself.

use mlua::{Table, Value};

use crate::actions::{self, ACTIONS, SWITCHES, VBUTTONS};
use crate::buttons::{GameAction, GameOutput, Press};
use crate::design::Design;
use crate::f16::formats::{FORMAT_COUNT, FORMATS, FormatKey};
use crate::seen::{Ask, Seen};
use crate::ship::Controls;
use crate::trade::{Listed, SYSTEMS, TradeKey};

use super::about::About;
use super::host::{said, wrong};
use super::seen::CONTROLS;
use super::{Button, Kept, Memory, Wish};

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
    result.map_err(|e| wrong(format!("{name}: {}", said(&e))))
}

pub fn of_slot(slot: u8, b: &Table, about: &About, seen: &Seen) -> mlua::Result<Button> {
    named(NAMES[usize::from(slot)], read(b, about, seen))
}

/// The rocker is none of the slots that can send something.
pub fn of_gain(up: bool, table: &Table, about: &About, seen: &Seen) -> mlua::Result<Option<Wish>> {
    let name = GAIN[usize::from(!up)];
    let Some(b) = table.raw_get::<Option<Table>>(name)? else { return Ok(None) };
    named(name, read(&b, about, seen).and_then(|button| match button {
        Button { sends: None, closes_app: false, rests: false, wish } if !sends(&b) && wish.app.is_none() => {
            Ok(Some(wish))
        }
        _ => Err(wrong("the rocker can only choose, remember, or open a page")),
    }))
}

/// Whether it is for the game, even if there is nothing to send now.
fn sends(b: &Table) -> bool {
    ["control", "action", "vjoy"].iter().any(|field| b.contains_key(*field).unwrap_or(true))
}

fn read(b: &Table, about: &About, seen: &Seen) -> mlua::Result<Button> {
    let control: Option<String> = b.get("control")?;
    let action: Option<String> = b.get("action")?;
    let vjoy: Option<u32> = b.get("vjoy")?;
    let output = match (control, action, vjoy) {
        (None, None, None) => None,
        (Some(name), None, None) => control_now(&name, &seen.ship.controls)?.map(GameOutput::Action),
        (None, Some(name), None) => Some(GameOutput::Action(action_called(&name)?)),
        (None, None, Some(button)) if VBUTTONS.contains(&button) => Some(GameOutput::VJoy(button)),
        (None, None, Some(button)) => return Err(wrong(format!("there is no vJoy button {button}"))),
        _ => return Err(wrong("only one of `control`, `action` and `vjoy` can be sent")),
    };
    let app: Option<String> = b.get("app")?;
    let closes_app = app.as_deref() == Some("close");
    let wish = Wish {
        choose: choose(b)?,
        prices: prices(b, seen.trade.planets())?,
        remember: remember(b)?,
        page: match b.get::<Option<String>>("page")? {
            None => None,
            Some(name) => Some(
                about.called(&name)
                    .ok_or_else(|| wrong(format!("there is no page {name}")))?,
            ),
        },
        row: row(b, about)?,
        app: match app.as_deref() {
            None | Some("close") => None,
            Some("swap") => Some(Ask::Swap),
            Some("next_design") => Some(Ask::NextDesign),
            Some(other) => return Err(wrong(format!("the app can't {other}"))),
        },
    };
    if wish.page.is_some() && wish.row.is_some() {
        return Err(wrong("a button can open only one page"));
    }
    if closes_app && (sends(b) || wish != Wish::default()) {
        return Err(wrong("what closes the app can't do anything else"));
    }
    // The same action starts a trip and ends it.
    let go = matches!(output, Some(GameOutput::Action(a)) if a.name == actions::QUANTUM_GO.name);
    let rests = b.get::<Option<bool>>("rests")?.unwrap_or(false) || go;
    Ok(Button { sends: output, closes_app, rests, wish })
}

fn choose(b: &Table) -> mlua::Result<Option<(Listed, Option<String>)>> {
    let Some(choose) = b.get::<Option<Table>>("choose")? else { return Ok(None) };
    let list: String = choose.get("list")?;
    let list = match list.as_str() {
        "goods" => Listed::Goods,
        "ores" => Listed::Ores,
        "sell_at" => Listed::SellAt,
        "refine_at" => Listed::RefineAt,
        _ => return Err(wrong(format!("there is no list {list}"))),
    };
    Ok(Some((list, choose.get("id")?)))
}

fn prices(b: &Table, planets: &[&str]) -> mlua::Result<Option<TradeKey>> {
    let key = b.get::<Option<String>>("prices")?.as_deref().map(prices_key).transpose()?;
    let Some(name) = b.get::<Option<String>>("planet")? else { return Ok(key) };
    if key.is_some() {
        return Err(wrong("only one of `prices` and `planet` can be set"));
    }
    if !SYSTEMS.iter().any(|(_, planets)| planets.contains(&name.as_str())) {
        return Err(wrong(format!("there is no planet {name}")));
    }
    let place = planets.iter().position(|planet| **planet == *name);
    let place = place.ok_or_else(|| wrong(format!("{name} is in another star system")))?;
    Ok(Some(TradeKey::Place(place)))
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

/// What it does to the bottom row of Classic and Modern.
fn row(b: &Table, about: &About) -> mlua::Result<Option<FormatKey>> {
    let key = match (b.get::<Option<usize>>("row")?, b.get::<Option<String>>("pick")?) {
        (None, None) => return Ok(None),
        _ if about.looks == Design::Futuristic || about.below.is_none() => return Err(wrong("this design has no row of pages")),
        (Some(i @ 1..=FORMAT_COUNT), None) => FormatKey::Slot(i - 1),
        (Some(i), None) => return Err(wrong(format!("the row has no {i}"))),
        (None, Some(name)) => {
            let page = about.called(&name).filter(|page| FORMATS.contains(page));
            FormatKey::Pick(page.ok_or_else(|| wrong(format!("{name} can't be in the row")))?)
        }
        (Some(_), Some(_)) => return Err(wrong("only one of `row` and `pick` can be set")),
    };
    Ok(Some(key))
}

fn prices_key(name: &str) -> mlua::Result<TradeKey> {
    Ok(match name {
        "system" => TradeKey::System,
        "price" => TradeKey::Price,
        "reset" => TradeKey::Reset,
        "mineral" => TradeKey::Mineral,
        "refined" => TradeKey::Refined,
        "raw" => TradeKey::Raw,
        "harvested" => TradeKey::Harvest,
        "illegal" => TradeKey::Illegal,
        "in_shops" => TradeKey::Buyable,
        "box_size" => TradeKey::Size,
        "expand" => TradeKey::Expand,
        "ores" => TradeKey::Ores,
        _ => return Err(wrong(format!("the prices have no {name}"))),
    })
}

/// Whether this turns the power off. Only a control does that, as it knows what is on.
pub(super) fn is_power_off(name: &str) -> bool {
    let groups = [actions::ENGINE_POWER, actions::SHIELD_POWER, actions::WEAPON_POWER, actions::ALL_POWER];
    groups.iter().any(|group| group.name == name)
}

/// The action with this name. One that has to be held is as strict as it can be: any other
/// button ends the hold.
fn action_called(name: &str) -> mlua::Result<GameAction> {
    if is_power_off(name) {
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
