//! One screen: the page, or a hold in its centre, and the alerts on top.

use crate::canvas::{Picture, flash_lit};
use crate::f16::star_citizen as sc;
use crate::f16::{CurrentPage, PageId};
use crate::scripts::{Drawing, Own};
use crate::seen::Seen;

use super::Light;
use super::alerts::{alerts, clear_for_hold, hold, progress, shown_hold};
use super::pages::{app, menu, nav, ore, player, prices, settings, ship, util, weapons};
use super::pen::Pen;

pub fn draw(seen: &Seen, light: Light) -> Picture {
    let screen = match seen.scripts.draw(seen, &Own::Modern(light)) {
        Some(drawing) => scripted(seen, light, drawing),
        None => screen(seen, light),
    };
    screen.finish()
}

/// The same without any script, to compare with.
#[cfg(all(test, feature = "lua"))]
pub fn built_in(seen: &Seen, light: Light) -> Picture {
    screen(seen, light).finish()
}

/// The page as a script has it. A hold and the alerts are not up to the script, and they are
/// always on top.
fn scripted(seen: &Seen, light: Light, drawing: Drawing) -> Pen {
    let mut g = Pen::new(light);
    g.lit = flash_lit(seen.now);
    if let Some(ground) = drawing.ground {
        g.ground(ground);
    }
    g.add(drawing.page);
    match shown_hold(seen.held) {
        Some(prompt) => {
            clear_for_hold(&mut g, prompt);
            hold(&mut g, prompt, seen.now);
        }
        None => g.add(drawing.center),
    }
    alerts(&mut g, &seen.ship.readouts);
    g
}

/// The button that is being held for something that takes a hold, and how much of that time is
/// over. A page can change during a hold, and then this button does something else.
fn holding(seen: &Seen) -> Option<(u8, f64)> {
    let prompt = shown_hold(seen.held)?;
    let down = seen.held.is_held(prompt.slot, seen.page);
    down.then(|| progress(prompt, seen.now)).flatten().map(|done| (prompt.slot, done))
}

/// How much of a hold of the button at this slot is over, from 0 to 1.
#[cfg(feature = "lua")]
pub fn run(seen: &Seen, slot: u8) -> Option<f64> {
    holding(seen).filter(|(held, _)| *held == slot).map(|(_, done)| done)
}

/// The same, with the pen, which knows the legends.
fn screen(seen: &Seen, light: Light) -> Pen {
    let mut g = Pen::new(light);
    let held = shown_hold(seen.held);
    g.lit = flash_lit(seen.now);
    g.down = std::array::from_fn(|slot| seen.held.is_held(slot as u8, seen.page));
    // While something is held, or has just been, that has the centre. The legends stay.
    g.centre_taken = held.is_some();
    g.holding = holding(seen);
    page(&mut g, seen);
    g.centre_taken = false;
    if let Some(prompt) = held {
        hold(&mut g, prompt, seen.now);
    }
    alerts(&mut g, &seen.ship.readouts);
    g
}

fn page(g: &mut Pen, seen: &Seen) {
    let CurrentPage::Registered(page) = seen.page else {
        return app::start(g, seen);
    };
    match page {
        PageId::ROOT => app::root(g, seen),
        PageId::GAMES => app::games(g, seen),
        PageId::SYS => app::system(g, seen),
        PageId::TEST => app::test(g, seen),
        sc::PG_ROOT => menu::menu(g, seen),
        sc::PG_BINDS => menu::binds(g, seen),
        sc::PG_NAV_OPS => nav::draw(g, seen),
        sc::PG_FLIGHT_CONTROLS => settings::flight(g, seen),
        sc::PG_SEAT_MODE | sc::PG_WEAPON_SEAT_MODE | sc::PG_UTIL_SEAT_MODE => {
            settings::modes(g, seen);
        }
        sc::PG_WEAPON_OPS => weapons::draw(g, seen),
        sc::PG_SHIP_OPS => ship::draw(g, seen),
        sc::PG_UTIL_OPS => util::draw(g, seen),
        sc::PG_UTIL_ORE => ore::draw(g, seen),
        sc::PG_PLAYER_OPS => player::draw(g, seen),
        sc::PG_COMMODITY => prices::draw(g, seen),
        sc::PG_COMMODITY_CONTROL => prices::filters(g, seen),
        sc::PG_COMMODITY_PLANETS => prices::places(g, seen),
        // The blank page, for looking out of the window. Only the alerts show.
        _ => {}
    }
}

#[cfg(test)]
pub(crate) mod tests;
