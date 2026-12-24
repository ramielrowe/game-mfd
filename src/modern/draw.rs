//! What the screen shows. Only a sign so far, to stand in for the pages.

use crate::canvas::{Align, Font, Picture, Rgb, Run, Shape, baseline};
use crate::f16::CurrentPage;
use crate::seen::Seen;

use super::Light;

const GROUND: Rgb = Rgb::hex(0x000000);

pub fn draw(seen: &Seen, light: Light) -> Picture {
    let color = match light {
        Light::Night => Rgb::hex(0x808080),
        Light::Standard => Rgb::hex(0xC0C0C0),
        Light::Day => Rgb::hex(0xFFFFFF),
    };
    let page = match seen.page {
        CurrentPage::Init => "START",
        CurrentPage::Registered(page) => page.0,
    };
    let text = |top, size, text: String| {
        let font = Font::TitilliumSemiBold;
        Shape::Text {
            x: 384.0,
            base: baseline(font, size, top, size),
            align: Align::Center,
            runs: vec![Run { text, font, size, color, spacing: 0.0, equal_digits: false }],
        }
    };
    let mut picture = Picture::new(GROUND);
    picture.shapes.extend([
        text(320.0, 64.0, "NOT BUILT YET".into()),
        text(410.0, 36.0, format!("MODERN, MFD {}: {}", seen.mfd, page.to_uppercase())),
    ]);
    picture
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
