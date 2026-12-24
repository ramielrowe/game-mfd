//! What the screen shows. Only a sign so far, to stand in for the pages, and the names
//! from [`super::keys`] in a row for each side of the screen.

use crate::canvas::{Align, Font, Picture, Rgb, Run, Shape, baseline};
use crate::f16::CurrentPage;
use crate::seen::Seen;

use super::{Look, State, keys};

pub fn draw(seen: &Seen, my: &State) -> Picture {
    let (ground, color) = match my.look {
        Look::Night => (Rgb::hex(0x000000), Rgb::hex(0xFFFFFF)),
        Look::Day => (Rgb::hex(0xFFFFFF), Rgb::hex(0x000000)),
    };
    let page = match seen.page {
        CurrentPage::Init => "start",
        CurrentPage::Registered(page) => page.0,
    };
    let text = |top, size, text: String| {
        let font = Font::GeistMedium;
        Shape::Text {
            x: 384.0,
            base: baseline(font, size, top, size),
            align: Align::Center,
            runs: vec![Run { text, font, size, color, spacing: 0.0, equal_digits: false }],
        }
    };
    let mut picture = Picture::new(ground);
    picture.shapes.extend([
        text(320.0, 64.0, "Not built yet".into()),
        text(410.0, 36.0, format!("Futuristic, MFD {}: {page}", seen.mfd)),
    ]);
    let keys = keys::keys(seen, my);
    for (side, top) in [(0u8, 500.0), (1, 540.0), (2, 580.0), (3, 620.0)] {
        let names = (side * 5..side * 5 + 5).filter_map(|slot| keys.get(&slot).map(|k| k.name));
        picture.shapes.push(text(top, 26.0, names.collect::<Vec<_>>().join("  ")));
    }
    picture
}

#[cfg(test)]
mod tests {
    use super::super::pages::*;
    use super::*;
    use crate::f16::PageId;
    use crate::ship::{SeatMode, ShipState};
    use crate::stand::Stand;

    #[test]
    fn every_page_draws_with_and_without_data() {
        let pages = [
            PageId::INIT,
            ALL_PAGES,
            FLY,
            FLIGHT_SETTINGS,
            FLY_SEAT,
            FIGHT,
            FIGHT_SEAT,
            SHIP,
            WORK,
            WORK_SEAT,
            TRADE,
            FILTERS,
            PLANETS,
            ON_FOOT,
            SET_UP,
            SWITCH_GAME,
            BLANK,
            TEST,
        ];
        for page in pages {
            for ship in [None, Some(ShipState::default())] {
                let stand = Stand::new(page, SeatMode::Flight);
                let stand = stand.ship(|it| *it = ship.unwrap_or(it.clone()));
                draw(&stand.seen(), &State::default());
            }
        }
    }

    #[test]
    fn day_looks_different() {
        let stand = Stand::new(FLY, SeatMode::Flight);
        let [night, day] = [Look::Night, Look::Day]
            .map(|look| draw(&stand.seen(), &State { look, ..State::default() }));
        assert!(night != day);
    }
}
