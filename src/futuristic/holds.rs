//! What the screen shows of a button that is held: the colour that runs over its key,
//! the well that fills round what is about to happen, and what came of it.
//!
//! Nothing here decides anything. The hold is timed where it is sent, see
//! [`crate::telemetry`] and [`crate::input`], and this shows only what those have said.

use std::time::Duration;

use crate::actions;
use crate::buttons::GameOutput;
use crate::input::{HoldPrompt, HoldStage, Holding};
use crate::seen::Seen;
use crate::telemetry::Outcome;

use super::keys::Key;
use super::look::*;
use super::pen::{Pen, wide, words};
use super::solids::Well;

/// How long the colour takes to run back from the end of a key.
const RUNS_BACK: Duration = Duration::from_millis(250);

/// What the finger does to a key.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Finger {
    pub down: bool,
    /// How far the colour has run, from 0 to 1, on a key that is held.
    pub run: Option<f64>,
}

/// What the middle of the screen says instead of the page.
#[derive(Debug, Clone, PartialEq)]
pub enum Busy {
    /// It has been held for this part of its time.
    Holding { command: Command, part: f64 },
    Over { command: Command, result: Result },
}

/// What a hold does, in words.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Command {
    pub name: &'static str,
    /// While it is held, if that is said in another way.
    pub doing: &'static str,
    /// Can't be undone.
    pub danger: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Result {
    /// It is held to the end, and nothing more is known.
    StandBy,
    Told(Outcome),
}

const fn command(name: &'static str, doing: &'static str, danger: bool) -> Command {
    Command { name, doing, danger }
}

fn command_of(what: Holding) -> Command {
    let Holding::Game { action, .. } = what else {
        return command("Close app", "Close app", false);
    };
    let known = [
        (actions::EJECT, command("Eject", "Eject", true)),
        (actions::SELF_DESTRUCT, command("Self destruct", "Self destruct", true)),
        (actions::JETTISON_VOLATILE, command("Drop volatile", "Drop volatile", true)),
        (actions::LEAVE_SEAT, command("Leave seat", "Leave seat", false)),
        (actions::ENGINE_POWER, command("Engines off", "Turning engines off", false)),
        (actions::SHIELD_POWER, command("Shields off", "Turning shields off", false)),
        (actions::WEAPON_POWER, command("Weapons off", "Turning weapons off", false)),
        (actions::ALL_POWER, command("All power off", "Turning all power off", false)),
    ];
    let known = known.into_iter().find(|(known, _)| known.name == action);
    known.map_or(command(action, action, false), |(_, command)| command)
}

/// Whether the hold is that of the key at `slot`, which sends this or closes the app.
fn is_of(prompt: &HoldPrompt, slot: u8, sends: Option<GameOutput>, closes_app: bool) -> bool {
    prompt.slot == slot
        && match prompt.what {
            Holding::CloseApp => closes_app,
            Holding::Game { action, .. } => {
                matches!(sends, Some(GameOutput::Action(sent)) if sent.name == action)
            }
        }
}

/// How far it had come at `at`.
fn part(prompt: &HoldPrompt, at: Duration) -> f64 {
    (at.saturating_sub(prompt.since).as_secs_f64() / prompt.hold.as_secs_f64()).min(1.0)
}

/// Whether it was held to the end. What was let go before that waits for an answer too,
/// but it is over.
fn is_complete(prompt: &HoldPrompt) -> bool {
    match prompt.stage {
        HoldStage::Holding => false,
        HoldStage::Due { at } => at >= prompt.since + prompt.hold,
        HoldStage::Ended { outcome, .. } => outcome != Outcome::Cancelled,
    }
}

/// What to show of the finger on `key`.
pub fn finger(seen: &Seen, slot: u8, key: &Key) -> Finger {
    let run = if key.is_held() { run(seen, slot, key.sends, key.closes_app) } else { None };
    Finger { down: seen.held.is_held(slot, seen.page), run }
}

/// How far the hold of the key at `slot` is, from 0 to 1. It runs back when it is let go.
pub fn run(seen: &Seen, slot: u8, sends: Option<GameOutput>, closes_app: bool) -> Option<f64> {
    let down = seen.held.is_held(slot, seen.page);
    let prompt = seen.held.prompt.or(seen.held.cancelled);
    let prompt = prompt.filter(|prompt| is_of(prompt, slot, sends, closes_app))?;
    match prompt.stage {
        HoldStage::Holding => Some(part(&prompt, seen.now)),
        // At the end until the finger goes.
        _ if is_complete(&prompt) => down.then_some(1.0),
        HoldStage::Due { at } | HoldStage::Ended { at, .. } => {
            let back = seen.now.saturating_sub(at).as_secs_f64() / RUNS_BACK.as_secs_f64();
            Some(part(&prompt, at) - back).filter(|part| *part > 0.0)
        }
    }
}

/// What to show instead of the page.
pub fn busy(seen: &Seen) -> Option<Busy> {
    let prompt = seen.held.prompt?;
    let command = command_of(prompt.what);
    match prompt.stage {
        HoldStage::Holding => {
            // A short press of this key does something else, and may still be one.
            let short = seen.now.saturating_sub(prompt.since) <= actions::POWER_TAP;
            let unsure = prompt.tap.is_some() && short;
            (!unsure).then(|| Busy::Holding { command, part: part(&prompt, seen.now) })
        }
        HoldStage::Due { .. } if !is_complete(&prompt) => None,
        // The app closes without a word.
        HoldStage::Due { .. } if prompt.what == Holding::CloseApp => {
            Some(Busy::Holding { command, part: 1.0 })
        }
        HoldStage::Due { .. } => Some(Busy::Over { command, result: Result::StandBy }),
        HoldStage::Ended { outcome: Outcome::Cancelled, .. } => None,
        HoldStage::Ended { outcome, .. } => {
            Some(Busy::Over { command, result: Result::Told(outcome) })
        }
    }
}

impl Busy {
    /// `room` is how much is free between the keys on the left and the right.
    pub fn draw(&self, pen: &mut Pen, room: f64) {
        match self {
            Busy::Holding { command, part } => holding(pen, command, *part),
            Busy::Over { command, result } => over(pen, command, *result, room),
        }
    }
}

/// A solid that says what is about to happen, and the well that fills round it, so that
/// its edge never crosses a word.
fn holding(pen: &mut Pen, command: &Command, part: f64) {
    let (l, (cx, cy)) = (pen.l, WELL);
    Well { part: Some(part), from: CORE, rim: 0.0, danger: command.danger }.draw(pen);
    let (fill, on) = if command.danger { (l.bad, l.on_bad) } else { (l.ink, l.on_ink) };
    pen.circle(WELL, CORE, fill);
    let text = command.doing;
    // "Turning" stands alone, or else the last word does.
    let split = match text.strip_prefix("Turning ") {
        _ if text.chars().count() <= 10 => None,
        Some(rest) => Some(("Turning", rest)),
        None => text.rsplit_once(' '),
    };
    let lines = split.map_or(vec![text], |(first, last)| vec![first, last]);
    for (i, text) in lines.iter().enumerate() {
        let y = cy - 22.0 * lines.len() as f64 + i as f64 * 44.0;
        pen.put(words(cx, y, *text, COMMAND, on).center());
    }
}

/// One plate for all of them, with three lines: the command, what came of it, and what
/// that means. It is red only when nothing was sent. The app knows that something was
/// sent, never that it worked. The outcome can come on another page, with longer keys.
fn over(pen: &mut Pen, command: &Command, result: Result, room: f64) {
    let (l, (cx, cy)) = (pen.l, WELL);
    let (title, say, bad) = match result {
        Result::StandBy => ("Stand by", "Waiting for the game", false),
        Result::Told(Outcome::Accepted) => ("Sent", "Check your ship", false),
        Result::Told(Outcome::NoAnswer) => ("No answer", "It may still have worked", false),
        Result::Told(Outcome::NotConnected) => ("Not sent", "No connection to the game", true),
        Result::Told(Outcome::TooSoon) => ("Not sent", "Too soon, wait a moment", true),
        Result::Told(Outcome::Refused) => ("Not sent", "The game refused", true),
        Result::Told(Outcome::Cancelled) => ("Not sent", "Let go too early", true),
    };
    let (fill, on) = if bad { (l.bad, l.on_bad) } else { (l.plate, l.ink) };
    let w = (room - 16.0).min(380.0);
    pen.block([cx - w / 2.0, cy - 88.0, w, 176.0], CORNER, fill);
    pen.put(words(cx, cy - 68.0, command.name, LABEL, on).center());
    pen.put(words(cx, cy - 38.0, title, RESULT, on).center());
    let kind = if wide(say, SAY) < w - 20.0 { SAY } else { SMALL };
    pen.put(words(cx, cy + 34.0, say, kind, on).center());
}
