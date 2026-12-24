//! One screen: the page, or a hold in its centre, and the alerts on top.

use crate::canvas::{Picture, flash_lit};
use crate::f16::star_citizen as sc;
use crate::f16::{CurrentPage, PageId};
use crate::seen::Seen;

use super::Light;
use super::alerts::{alerts, hold, progress, shown_hold};
use super::pages::{app, menu, nav, player, prices, settings, ship, util, weapons};
use super::pen::Pen;

pub fn draw(seen: &Seen, light: Light) -> Picture {
    screen(seen, light).finish()
}

/// The same, with the pen, which knows the legends.
fn screen(seen: &Seen, light: Light) -> Pen {
    let mut g = Pen::new(light);
    let held = shown_hold(seen.held);
    g.lit = flash_lit(seen.now);
    g.down = std::array::from_fn(|slot| seen.held.is_held(slot as u8, seen.page));
    // While something is held, or has just been, that has the centre. The legends stay.
    g.centre_taken = held.is_some();
    g.holding = held.and_then(|prompt| Some((prompt.slot, progress(prompt, seen.now)?)));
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
        sc::PG_PLAYER_OPS => player::draw(g, seen),
        sc::PG_COMMODITY => prices::draw(g, seen),
        sc::PG_COMMODITY_CONTROL => prices::filters(g, seen),
        sc::PG_COMMODITY_PLANETS => prices::places(g, seen),
        // The blank page, for looking out of the window. Only the alerts show.
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::f16::PageId;
    use crate::f16::star_citizen as sc;
    use crate::ship::{SeatMode, ShipState};
    use crate::stand::Stand;

    #[test]
    fn every_page_draws_with_and_without_data() {
        let pages = [
            PageId::INIT,
            PageId::ROOT,
            PageId::GAMES,
            PageId::SYS,
            PageId::TEST,
            PageId::EMPTY,
            sc::PG_ROOT,
            sc::PG_NAV_OPS,
            sc::PG_FLIGHT_CONTROLS,
            sc::PG_SEAT_MODE,
            sc::PG_WEAPON_OPS,
            sc::PG_WEAPON_SEAT_MODE,
            sc::PG_SHIP_OPS,
            sc::PG_UTIL_OPS,
            sc::PG_UTIL_SEAT_MODE,
            sc::PG_COMMODITY,
            sc::PG_COMMODITY_CONTROL,
            sc::PG_COMMODITY_PLANETS,
            sc::PG_PLAYER_OPS,
            sc::PG_BINDS,
        ];
        for page in pages {
            for ship in [None, Some(ShipState::default())] {
                let stand = Stand::new(page, SeatMode::Flight);
                let stand = stand.ship(|it| *it = ship.unwrap_or(it.clone()));
                assert!(stand.seen().buttons.is_some(), "{page:?}");
                draw(&stand.seen(), Light::Standard);
            }
        }
    }

    #[test]
    fn each_light_looks_different() {
        let stand = Stand::new(sc::PG_NAV_OPS, SeatMode::Flight);
        let [night, standard, day] =
            [Light::Night, Light::Standard, Light::Day].map(|light| draw(&stand.seen(), light));
        assert!(night != standard && standard != day && day != night);
    }
}
