//! What has to be seen on every page: the alerts, a hold and what came of it, and that
//! there is no data.

use std::time::Duration;

use crate::input::{Held, HoldPrompt, HoldStage, Holding};
use crate::ship::{ALERTS, Readouts, Warning};
use crate::telemetry::Outcome;

use super::look::*;
use super::pen::{Pen, figure, words};

/// The word of an alert that has become critical, which the gauges say too.
pub const CRITICAL: &str = "CRITICAL";

/// What an alert means, so that steady and flashing are told apart by reading too.
pub fn cause(name: &str, warning: Warning) -> &'static str {
    use Warning::*;
    match (name, warning) {
        ("PROX", Minor) => "CLOSING",
        ("PROX", Major) => "IMPACT",
        ("MISL", Minor) => "LOCKING",
        ("MISL", Major) => "LOCKED",
        ("MISL", MajorFlashing) => "INBOUND",
        ("HIT", MajorFlashing) => "FIRED AT",
        ("SHLD", MinorFlashing) => "MISFIRE",
        ("SHLD", Major) => "DOWN",
        ("SHLD", MajorFlashing) => "TOO HOT",
        ("FUEL", Minor) => "LOW",
        ("FUEL", MajorFlashing) => CRITICAL,
        // The game isn't known to report these. If it does, the light is as true as the
        // others, but nothing is known about the cause.
        (_, Minor | MinorFlashing) => "CAUTION",
        (_, Major | MajorFlashing) => "WARNING",
        (_, Nominal | Off) => "",
    }
}

pub fn is_major(warning: Warning) -> bool {
    matches!(warning, Warning::Major | Warning::MajorFlashing)
}

/// Whether this light is dark for now, as a flashing one is part of the time.
pub fn is_dark(g: &Pen, warning: Warning) -> bool {
    !g.lit && matches!(warning, Warning::MinorFlashing | Warning::MajorFlashing)
}

/// The alerts that are lit, each in its own place. They hide what is below them.
pub fn alerts(g: &mut Pen, readouts: &Readouts) {
    for (name, warning) in readouts.alerts() {
        let Some(place) = ALERTS.iter().position(|alert| *alert == name) else {
            continue;
        };
        let x = ALERT_X + place as f64 * (ALERT_W + ALERT_GAP);
        let block = [x, ALERT_Y, ALERT_W, ALERT_H];
        let dark = is_dark(g, warning);
        let ink = if is_major(warning) {
            let ground = if dark { Ink::Black } else { Ink::Warning };
            g.panel(block, ground, 3.0, Ink::Warning);
            if dark { Ink::Warning } else { Ink::Black }
        } else {
            g.panel(block, Ink::Black, 3.0, if dark { Ink::Black } else { Ink::Caution });
            Ink::Caution
        };
        let (first, second) = (words(20.0).ink(ink).center(), figure(22.0).ink(ink));
        let (middle, word) = ((x + ALERT_W / 2.0, ALERT_Y + 13.0), cause(name, warning));
        let second = second.fitting(word, ALERT_W - 7.0);
        g.lines(middle, (name, first), (word, second), 19.0);
    }
}

/// What a hold is for: its title, a note, and what letting go early does.
fn hold_words(what: Holding) -> (&'static str, Option<&'static str>, &'static str) {
    let Holding::Game { action, .. } = what else {
        return ("CLOSE APP", None, "CANCEL");
    };
    match action {
        "v_eject" => ("EJECT", None, "CANCEL"),
        "v_self_destruct" => ("SELF DESTRUCT", None, "CANCEL"),
        "v_emergency_exit" => ("SHIP SEAT EXIT", None, "CANCEL"),
        "v_jettison_volatile_cargo" => {
            ("JETTISON CARGO", Some("ONLY THE VOLATILE CARGO"), "CANCEL")
        }
        "v_power_set_off" => ("ALL POWER OFF", None, "TURN ALL ON"),
        "v_power_set_shields_off" => ("SHIELD POWER OFF", None, "TURN ON"),
        "v_power_set_thrusters_off" => ("ENGINE POWER OFF", None, "TURN ON"),
        "v_power_set_weapons_off" => ("WEAPON POWER OFF", None, "TURN ON"),
        // No button is without words (see the test), but the player has to know.
        other => (other, None, "CANCEL"),
    }
}

/// How much of a hold is over, from 0 to 1, if the button is still being held for it.
pub fn progress(prompt: &HoldPrompt, now: Duration) -> Option<f64> {
    let held = now.saturating_sub(prompt.since).as_secs_f64();
    let done = held / prompt.hold.as_secs_f64().max(0.001);
    (prompt.stage == HoldStage::Holding).then_some(done.min(1.0))
}

/// How much later the app can see a release than the thread that reads the panel, so that it
/// may have been a tap.
const TWO_CLOCKS: Duration = Duration::from_millis(100);

/// The hold that has the centre: the one that is going on or has just ended.
pub fn shown_hold(held: &Held) -> Option<&HoldPrompt> {
    // Letting go of a power switch soon enough turns it on, and whether that was sent isn't
    // known here. So nothing is said about it, and its legend shows what comes of it.
    let said = |prompt: &&HoldPrompt| {
        let (HoldStage::Due { at } | HoldStage::Ended { at, .. }) = prompt.stage else { return true };
        !prompt.can_tap(at.saturating_sub(TWO_CLOCKS))
    };
    let going_on = held.prompt.as_ref().filter(|it| !let_go_early(it) || said(it));
    going_on.or(held.cancelled.as_ref().filter(said))
}

/// The button was let go too soon. That it was cancelled is known only when it has been
/// confirmed, a moment later.
fn let_go_early(prompt: &HoldPrompt) -> bool {
    matches!(prompt.stage, HoldStage::Due { at } if at < prompt.since + prompt.hold)
}

/// Makes the places dark that [`hold`] draws in, whatever a script has painted there. They are
/// clear of the legends.
pub fn clear_for_hold(g: &mut Pen, prompt: &HoldPrompt) {
    let title = figure(52.0).width(hold_words(prompt.what).0) + 16.0;
    g.fill([384.0 - title / 2.0, 297.0, title, 42.0], Ink::Black);
    g.fill([230.0, 246.0, 308.0, 254.0], Ink::Black);
}

/// Draws a hold in the centre, between the legends of the two sides.
pub fn hold(g: &mut Pen, prompt: &HoldPrompt, now: Duration) {
    let cx = 384.0;
    let (title, note, let_go) = hold_words(prompt.what);
    if let Some(done) = progress(prompt, now) {
        let above = words(28.0).ink(Ink::Dim).center();
        g.lines((cx, 270.0), ("KEEP HOLDING", above), (title, figure(52.0)), 48.0);
        let (x, w) = (cx - 150.0, 300.0);
        g.frame([x, 362.0, w, 44.0], 3.0, Ink::Data);
        if done > 0.0 {
            g.fill([x + 6.0, 368.0, (w - 12.0) * done, 32.0], Ink::Data);
        }
        if let Some(note) = note {
            g.text(cx, 482.0, note, words(24.0).ink(Ink::Dim).center());
        }
        // With the bar full, letting go no longer changes anything.
        if done < 1.0 {
            let let_go = if prompt.tap.is_some() && !prompt.can_tap(now) { "CANCEL" } else { let_go };
            g.text(cx, 442.0, &format!("LET GO TO {let_go}"), words(28.0).center());
        }
        return;
    }
    g.text(cx, 282.0, title, figure(34.0).center());
    if let_go_early(prompt) {
        return;
    }
    let (result, why) = match prompt.stage {
        HoldStage::Holding | HoldStage::Due { .. } => ("STAND BY", ""),
        HoldStage::Ended { outcome, .. } => match outcome {
            Outcome::Accepted => ("SENT", "CHECK YOUR SHIP"),
            Outcome::Cancelled => ("CANCELLED", "NOTHING WAS SENT"),
            Outcome::NotConnected => ("NOT SENT", "NO CONNECTION"),
            Outcome::TooSoon => ("NOT SENT", "TOO SOON"),
            Outcome::Refused => ("NOT SENT", "GAME REFUSED"),
            Outcome::NoAnswer => ("NO ANSWER", "MAY HAVE BEEN SENT"),
        },
    };
    let style = figure(48.0).center();
    let wide = (style.width(result) + 40.0).max(260.0);
    let block = [cx - wide / 2.0, 318.0, wide, 88.0];
    let ink = match result {
        // White and not green. Green means that a press goes, and a command that was
        // sent proves nothing about the ship.
        "SENT" => {
            g.fill(block, Ink::Data);
            Ink::Black
        }
        "STAND BY" | "CANCELLED" => {
            g.frame(block, 4.0, Ink::Data);
            Ink::Data
        }
        _ => {
            g.frame(block, 4.0, Ink::Caution);
            Ink::Caution
        }
    };
    g.text(cx, 362.0, result, style.ink(ink));
    if !why.is_empty() {
        g.text(cx, 438.0, why, words(28.0).center());
    }
}

/// The game reports nothing for this page.
pub fn no_data(g: &mut Pen) {
    g.text(384.0, 350.0, "NO DATA", figure(56.0).center());
}
