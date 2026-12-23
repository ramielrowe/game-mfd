//! Star Citizen pages — the Rust port of `mfd_pages/star_citizen/`. The pages
//! that control the game are in [`ops`]; the page ids, the root page and the
//! commodity pages are here.
//!
//! The price tables on the UTIL and commodity pages, and the filters that the
//! commodity pages set, are in [`crate::trade`].

use crate::buttons::ButtonKind;
use crate::formats::FormatKey;
use crate::pages::{Page, PageId, PageRegistry};
use crate::settings::ColorClass;
use crate::trade::{FilterKey, TableId};

mod ops;

// Star Citizen page ids — mirrors the `PG_*` strings in `const.py`.
pub const PG_ROOT: PageId = PageId("star_citizen");
pub const PG_NAV_OPS: PageId = PageId("star_citizen_nav_ops");
pub const PG_HULL_OPS: PageId = PageId("star_citizen_hull_ops");
pub const PG_POWER_OPS: PageId = PageId("star_citizen_power_ops");
pub const PG_UTIL_OPS: PageId = PageId("star_citizen_util_ops");
pub const PG_PLAYER_OPS: PageId = PageId("star_citizen_player_ops");
pub const PG_WEAPON_OPS: PageId = PageId("star_citizen_weapon_ops");
/// Flight control settings, one level below NAV.
pub const PG_FLIGHT_CONTROLS: PageId = PageId("star_citizen_flight_controls");
/// The seat mode menu, one level below NAV.
pub const PG_SEAT_MODE: PageId = PageId("star_citizen_seat_mode");
/// Every vJoy button on one page, for binding them in the game.
pub const PG_BINDS: PageId = PageId("star_citizen_binds");
/// The commodity browser — a filtered, paginated price table.
pub const PG_COMMODITY: PageId = PageId("star_citizen_commodity");
/// The commodity filter-configuration page (size / system / buy or sell).
pub const PG_COMMODITY_CONFIG: PageId = PageId("star_citizen_commodity_config");
/// Per-system planet filter pages reached from [`PG_COMMODITY_CONFIG`].
pub const PG_COMMODITY_CONFIG_PLANET_STANTON: PageId =
    PageId("star_citizen_commodity_config_planet_stanton");
pub const PG_COMMODITY_CONFIG_PLANET_PYRO: PageId =
    PageId("star_citizen_commodity_config_planet_pyro");
pub const PG_COMMODITY_CONFIG_PLANET_NYX: PageId =
    PageId("star_citizen_commodity_config_planet_nyx");

/// Registers every Star Citizen page.
pub fn register(reg: &mut PageRegistry) {
    reg.register(PG_ROOT, root_page());
    reg.register(PG_NAV_OPS, ops::nav_page());
    reg.register(PG_FLIGHT_CONTROLS, ops::flight_controls_page());
    reg.register(PG_SEAT_MODE, ops::seat_mode_page());
    reg.register(PG_HULL_OPS, ops::hull_page());
    reg.register(PG_POWER_OPS, ops::power_page());
    reg.register(PG_UTIL_OPS, ops::util_page());
    reg.register(PG_PLAYER_OPS, ops::player_page());
    reg.register(PG_WEAPON_OPS, ops::weapon_page());
    reg.register(PG_BINDS, ops::binds_page());
    reg.register(PG_COMMODITY, commodity_page());
    reg.register(PG_COMMODITY_CONFIG, commodity_config_page());
    // The names are UEX's own, to the letter.
    let stanton = [(0, "ArcCorp"), (1, "Crusader"), (2, "Hurston"), (3, "MicroTech")];
    let pyro = [(0, "Pyro I"), (1, "Monox"), (2, "Bloom"), (3, "Pyro IV"), (13, "Pyro V"), (14, "Terminus")];
    // UEX has terminals at none of Nyx's planets, only on Delamar.
    let nyx = [(0, "Delamar")];
    let (to_stanton, to_pyro, to_nyx) = (
        PG_COMMODITY_CONFIG_PLANET_STANTON,
        PG_COMMODITY_CONFIG_PLANET_PYRO,
        PG_COMMODITY_CONFIG_PLANET_NYX,
    );
    reg.register(to_stanton, planet_page("STANTON", to_pyro, &stanton));
    reg.register(to_pyro, planet_page("PYRO", to_nyx, &pyro));
    reg.register(to_nyx, planet_page("NYX", to_stanton, &nyx));
}

fn page_select(label: &str, dest: PageId) -> ButtonKind {
    ButtonKind::PageSelect { label: label.into(), destination: dest, color: None }
}

/// The master menu: every page that can go in the format row, plus the way out.
fn root_page() -> Page {
    let pick = |page| ButtonKind::Format(FormatKey::Pick(page));
    format_row(Page::new())
        .with(0, pick(PG_NAV_OPS))
        .with(1, pick(PG_POWER_OPS))
        .with(2, pick(PG_HULL_OPS))
        .with(3, pick(PG_PLAYER_OPS))
        .with(4, pick(PG_BINDS))
        .with(10, page_select("GAMES", PageId::GAMES))
        .with(12, pick(PG_COMMODITY))
        .with(13, pick(PG_UTIL_OPS))
        .with(14, pick(PG_WEAPON_OPS))
}

/// SWAP, on every game page in the same place: pressing it twice must swap back,
/// not press something else on the page that has just arrived.
fn swap(page: Page) -> Page {
    page.with(5, ButtonKind::Format(FormatKey::Swap))
}

/// Adds the row shared by the menu and every page that controls the game: SWAP
/// at the bottom left and the three formats in the middle, as on the F-16. The
/// commodity pages need the room, so they have BACK instead of the formats.
fn format_row(page: Page) -> Page {
    swap(page)
        .with(6, ButtonKind::Format(FormatKey::Slot(0)))
        .with(7, ButtonKind::Format(FormatKey::Slot(1)))
        .with(8, ButtonKind::Format(FormatKey::Slot(2)))
}

/// `CommodityPage` — the filtered price table plus the five commodity-type
/// filter buttons, RESET, and navigation. GAIN up/down page the table.
fn commodity_page() -> Page {
    swap(Page::new())
        .with(6, page_select("CFG", PG_COMMODITY_CONFIG))
        .with(7, page_select("BACK", PG_ROOT))
        .with(9, ButtonKind::Filter(FilterKey::Reset))
        .with(15, ButtonKind::Filter(FilterKey::Illegal))
        .with(16, ButtonKind::Filter(FilterKey::Harvest))
        .with(17, ButtonKind::Filter(FilterKey::Raw))
        .with(18, ButtonKind::Filter(FilterKey::Refined))
        .with(19, ButtonKind::Filter(FilterKey::Mineral))
        .with_table(TableId::Goods)
}

/// `CommodityConfigPage` — box size, star system, buying or selling, and a link
/// into the per-system planet filter pages.
fn commodity_config_page() -> Page {
    swap(Page::new())
        .with(0, ButtonKind::Filter(FilterKey::Size))
        .with(2, page_select_c("PLANETS", PG_COMMODITY_CONFIG_PLANET_STANTON, ColorClass::Secondary))
        .with(3, ButtonKind::Filter(FilterKey::System))
        .with(4, ButtonKind::Filter(FilterKey::Price))
        .with(7, page_select("BACK", PG_COMMODITY))
        .with(19, ButtonKind::Filter(FilterKey::Buyable))
}

/// The planet filters of one star system. Slot 17 goes round the systems; as in
/// the Python version, its label is the page being left.
fn planet_page(system: &str, next: PageId, places: &[(u8, &'static str)]) -> Page {
    let page = swap(Page::new())
        .with(7, page_select("BACK", PG_COMMODITY_CONFIG))
        .with(9, page_select("COMMODITY", PG_COMMODITY))
        .with(17, page_select_c(system, next, ColorClass::Secondary));
    places.iter().fold(page, |page, (slot, place)| {
        page.with(*slot, ButtonKind::Filter(FilterKey::Place(place)))
    })
}

/// A `PageSelect` button rendered in an explicit colour — the colour-carrying
/// counterpart of [`page_select`].
fn page_select_c(label: &str, dest: PageId, color: ColorClass) -> ButtonKind {
    ButtonKind::PageSelect { label: label.into(), destination: dest, color: Some(color) }
}
