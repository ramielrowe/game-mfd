//! The five alerts. Each has its own place above the row of pages, on every page, and
//! only its colour and its words change.

use crate::seen::Seen;
use crate::ship::{ALERTS, Warning};

use super::look::*;
use super::pen::{Pen, words};

/// What an alert says. The game has more levels than it uses for some of them; those
/// say the same as the nearest one, so that no alert is ever left out.
fn say(alert: usize, warning: Warning) -> &'static str {
    use Warning::{Major, MajorFlashing};
    match (alert, warning) {
        (0, Major | MajorFlashing) => "Crash close",
        (0, _) => "Crash risk",
        (1, MajorFlashing) => "Incoming",
        (1, Major) => "Locked on",
        (1, _) => "Locking on",
        (2, _) => "Under fire",
        (3, MajorFlashing) => "Shields hot",
        (3, Major) => "No shields",
        (3, _) => "Shield fault",
        (_, Major | MajorFlashing) => "Fuel critical",
        (_, _) => "Fuel low",
    }
}

pub fn alerts(pen: &mut Pen, seen: &Seen) {
    let l = pen.l;
    let lit = seen.ship.readouts.alerts();
    for (i, name) in ALERTS.iter().enumerate() {
        let Some((_, warning)) = lit.iter().find(|(lit, _)| lit == name) else { continue };
        let major = matches!(warning, Warning::Major | Warning::MajorFlashing);
        // The game reports a crash that is close as steady, but there are only seconds
        // left. Amber never flashes.
        let flashes = *warning == Warning::MajorFlashing || i == 0 && major;
        let color = match major {
            true if flashes => pen.flash(l.bad, l.bad_dim),
            true => l.bad,
            false => l.warn,
        };
        let x = ALERT_LEFT + i as f64 * (ALERT_WIDE + ALERT_GAP);
        pen.block([x, ALERT_TOP, ALERT_WIDE, ALERT_HIGH], 8.0, color);
        let on = if major { l.on_bad } else { l.on_warn };
        let text = words(x + ALERT_WIDE / 2.0, ALERT_TOP + 4.0, say(i, *warning), ALERT, on);
        pen.put(text.center());
    }
}
