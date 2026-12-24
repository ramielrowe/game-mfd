//! Flight settings: what the ship does for you, and the force you feel.

use crate::actions::{self, Switch};
use crate::seen::Seen;
use crate::ship::{Controls, Reading};

use super::format;
use super::keys::{Bar, Key, Keys};
use super::look::*;
use super::pages::*;
use super::pen::{Pen, words};
use super::solids::{self, figure};

/// How long the keys are. Their words are long.
pub const KEY: f64 = 212.0;

type Setting = (u8, &'static str, fn(&Controls) -> Reading<bool>, Switch);

/// The names are the game's own, so that a pilot finds them in its key settings.
const SETTINGS: [Setting; 11] = [
    (0, "Light\namplification", |c| c.light_amplification, actions::LIGHT_AMPLIFICATION),
    (1, "Wind\ncompensation", |c| c.wind_compensation, actions::WIND_COMPENSATION),
    (2, "Gravity\ncompensation", |c| c.gravity_compensation, actions::GRAVITY_COMPENSATION),
    (3, "Proximity\nassist", |c| c.proximity_assist, actions::PROXIMITY_ASSIST),
    (4, "Command\nbehavior", |c| c.command_behaviour, actions::COMMAND_BEHAVIOUR),
    (19, "ESP", |c| c.esp, actions::ESP),
    (18, "G-force\nsafety", |c| c.g_safe, actions::G_SAFE),
    (17, "Cruise\nmode", |c| c.cruise, actions::CRUISE),
    (16, "Coupled", |c| c.coupled, actions::COUPLED),
    (15, "Stability\nassist", |c| c.stability, actions::STABILITY),
    (12, "Speed\nlimiter", |c| c.speed_limiter, actions::SPEED_LIMITER),
];

pub fn keys(keys: &mut Keys, seen: &Seen) {
    for (slot, name, read, switch) in SETTINGS {
        let state = read(&seen.ship.controls);
        let (Some(bar), Some(action)) = (Bar::of(state), switch.press(state)) else { continue };
        let key = Key::toggle(name, bar).sends(action);
        keys.put(slot, if name == "ESP" { key.hint("Aim help") } else { key });
    }
    keys.put(14, Key::step("Limit\nup", true).sends(actions::SPEED_LIMIT_UP));
    keys.put(13, Key::step("Limit\ndown", false).sends(actions::SPEED_LIMIT_DOWN));
    keys.put(11, Key::open_page("Flight\nsettings", FLY));
    keys.put(10, Key::once("Reset\npeak").sends(actions::G_METER_RESET));
}

pub fn middle(pen: &mut Pen, seen: &Seen) {
    let (l, (cx, cy)) = (pen.l, WELL);
    let Some(flight) = &seen.ship.readouts.flight else { return solids::no_data(pen) };
    let speed = match flight.g {
        Some((now, peak)) => {
            solids::disc(pen, WELL, l.ink);
            solids::unsteady_in_disc(pen, WELL, &format::g(now), "g now", l.on_ink);
            figure(pen, 312.0, 450.0, (format::g(peak), "g"), "Peak", FIGURE);
            456.0
        }
        None => {
            pen.put(words(cx, cy - 14.0, "No g reading", SAY, l.quiet).center());
            cx
        }
    };
    figure(pen, speed, 450.0, format::speed(flight.speed), "Speed", FIGURE);
}
