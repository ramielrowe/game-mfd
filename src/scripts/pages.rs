//! The names of the pages, as the scripts have them. The file of a page is called the same.

use crate::design::Design;
use crate::f16::{CurrentPage, PageId, star_citizen as sc};
use crate::futuristic::pages as fp;

type Pages = &'static [(&'static str, PageId)];

const F16: Pages = &[
    ("root", PageId::ROOT),
    ("sys", PageId::SYS),
    ("test", PageId::TEST),
    ("empty", PageId::EMPTY),
    ("games", PageId::GAMES),
    ("menu", sc::PG_ROOT),
    ("nav", sc::PG_NAV_OPS),
    ("flight_controls", sc::PG_FLIGHT_CONTROLS),
    ("seat_mode", sc::PG_SEAT_MODE),
    ("weapons", sc::PG_WEAPON_OPS),
    ("weapons_seat_mode", sc::PG_WEAPON_SEAT_MODE),
    ("ship", sc::PG_SHIP_OPS),
    ("util", sc::PG_UTIL_OPS),
    ("util_seat_mode", sc::PG_UTIL_SEAT_MODE),
    ("ore", sc::PG_UTIL_ORE),
    ("player", sc::PG_PLAYER_OPS),
    ("trade", sc::PG_COMMODITY),
    ("filters", sc::PG_COMMODITY_CONTROL),
    ("planets", sc::PG_COMMODITY_PLANETS),
    ("binds", sc::PG_BINDS),
];

const FUTURISTIC: Pages = &[
    ("all_pages", fp::ALL_PAGES),
    ("fly", fp::FLY),
    ("flight_settings", fp::FLIGHT_SETTINGS),
    ("fly_seat", fp::FLY_SEAT),
    ("fight", fp::FIGHT),
    ("fight_seat", fp::FIGHT_SEAT),
    ("ship", fp::SHIP),
    ("work", fp::WORK),
    ("ore", fp::ORE),
    ("work_seat", fp::WORK_SEAT),
    ("trade", fp::TRADE),
    ("filters", fp::FILTERS),
    ("planets", fp::PLANETS),
    ("on_foot", fp::ON_FOOT),
    ("set_up", fp::SET_UP),
    ("switch_game", fp::SWITCH_GAME),
    ("blank", fp::BLANK),
    ("test", fp::TEST),
];

pub fn all(design: Design) -> Pages {
    match design {
        Design::Classic | Design::Modern => F16,
        Design::Futuristic => FUTURISTIC,
    }
}

pub fn called(design: Design, name: &str) -> Option<PageId> {
    all(design).iter().find_map(|(known, page)| (*known == name).then_some(*page))
}

pub fn name(design: Design, page: PageId) -> Option<&'static str> {
    all(design).iter().find_map(|(name, known)| (*known == page).then_some(*name))
}

/// The start screen is called `start`.
pub fn name_now(design: Design, page: CurrentPage) -> Option<&'static str> {
    match page {
        CurrentPage::Init => Some("start"),
        CurrentPage::Registered(page) => name(design, page),
    }
}
