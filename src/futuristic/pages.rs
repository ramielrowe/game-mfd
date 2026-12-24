//! The pages of this design. The names are only for the log and the tests.

use crate::f16::PageId;
use crate::f16::star_citizen as sc;

use super::State;

/// The plain list of all pages, where the knob leads.
pub const ALL_PAGES: PageId = PageId("all pages");
pub const FLY: PageId = PageId("fly");
pub const FLIGHT_SETTINGS: PageId = PageId("fly, flight settings");
pub const FLY_SEAT: PageId = PageId("fly, seat mode");
pub const FIGHT: PageId = PageId("fight");
pub const FIGHT_SEAT: PageId = PageId("fight, seat mode");
pub const SHIP: PageId = PageId("ship");
pub const WORK: PageId = PageId("work");
/// Where to sell and to refine one ore.
pub const ORE: PageId = PageId("work, one ore");
pub const WORK_SEAT: PageId = PageId("work, seat mode");
pub const TRADE: PageId = PageId("trade");
pub const FILTERS: PageId = PageId("trade, filters");
pub const PLANETS: PageId = PageId("trade, planets");
pub const ON_FOOT: PageId = PageId("on foot");
pub const SET_UP: PageId = PageId("set up");
/// In All pages: another game, a dark screen, and the page to try the buttons on.
pub const SWITCH_GAME: PageId = PageId("switch game");
pub const BLANK: PageId = PageId("blank screen");
pub const TEST: PageId = PageId("test buttons");

/// The three that share the fifth button.
pub const FIFTHS: [PageId; 3] = [TRADE, ON_FOOT, SET_UP];

/// The page that `page` is below, or `page` itself.
pub fn main_page(page: PageId) -> PageId {
    match page {
        FLIGHT_SETTINGS | FLY_SEAT => FLY,
        FIGHT_SEAT => FIGHT,
        ORE | WORK_SEAT => WORK,
        FILTERS | PLANETS => TRADE,
        page => page,
    }
}

/// Whether it is one of the seven with the ship, the prices or the pilot, or below one.
pub fn is_of_the_game(page: PageId) -> bool {
    [FLY, FIGHT, SHIP, WORK, TRADE, ON_FOOT, SET_UP].contains(&main_page(page))
}

/// Whether it is without the row of pages at the bottom.
pub fn is_bare(page: PageId) -> bool {
    [BLANK, TEST].contains(&page)
}

/// The pages that are kept when the design changes, those of [`crate::f16`] first.
/// From any other, both ways, it goes to the first page.
const SAME: [(PageId, PageId); 15] = [
    (PageId::SYS, ALL_PAGES),
    (sc::PG_NAV_OPS, FLY),
    (sc::PG_FLIGHT_CONTROLS, FLIGHT_SETTINGS),
    (sc::PG_SEAT_MODE, FLY_SEAT),
    (sc::PG_WEAPON_OPS, FIGHT),
    (sc::PG_WEAPON_SEAT_MODE, FIGHT_SEAT),
    (sc::PG_SHIP_OPS, SHIP),
    (sc::PG_UTIL_OPS, WORK),
    (sc::PG_UTIL_ORE, ORE),
    (sc::PG_UTIL_SEAT_MODE, WORK_SEAT),
    (sc::PG_COMMODITY, TRADE),
    (sc::PG_COMMODITY_CONTROL, FILTERS),
    (sc::PG_COMMODITY_PLANETS, PLANETS),
    (sc::PG_PLAYER_OPS, ON_FOOT),
    (sc::PG_BINDS, SET_UP),
];

/// The page to show when this design comes on, instead of `from`. If it is one for
/// the fifth button, it goes there.
pub fn enter(my: &mut State, from: PageId) -> PageId {
    let page = SAME.iter().find(|(f16, _)| *f16 == from).map_or(ALL_PAGES, |(_, page)| *page);
    my.opens(page);
    page
}

/// The page to show when another design comes on, instead of `from`. The MFD with
/// the DESIGN key is on All pages, and goes on to SYS, where the key is there.
pub fn leave(from: PageId, pressed: bool) -> PageId {
    match from {
        ALL_PAGES if pressed => PageId::SYS,
        ALL_PAGES => PageId::ROOT,
        _ => SAME.iter().find(|(_, page)| *page == from).map_or(PageId::ROOT, |(f16, _)| *f16),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_both_have_comes_back_as_it_was() {
        for (f16, page) in SAME {
            let mut my = State::default();
            assert_eq!(enter(&mut my, f16), page);
            assert_eq!(leave(page, true), f16);
        }
        for only_there in [PageId::ROOT, PageId::GAMES, PageId::TEST, PageId::EMPTY, sc::PG_ROOT] {
            assert_eq!(enter(&mut State::default(), only_there), ALL_PAGES);
        }
        for only_here in [ALL_PAGES, SWITCH_GAME, BLANK, TEST] {
            assert_eq!(leave(only_here, false), PageId::ROOT);
        }
    }

    #[test]
    fn the_fifth_button_follows_only_its_own_pages() {
        let mut my = State::default();
        enter(&mut my, sc::PG_NAV_OPS);
        assert_eq!(my.fifth, None);
        enter(&mut my, sc::PG_PLAYER_OPS);
        assert_eq!(my.fifth, Some(ON_FOOT));
        enter(&mut my, sc::PG_COMMODITY_PLANETS);
        assert_eq!(my.fifth, Some(TRADE));
    }
}
