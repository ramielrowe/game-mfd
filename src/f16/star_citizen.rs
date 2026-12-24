//! Star Citizen pages — the Rust port of `mfd_pages/star_citizen/`. The pages
//! that control the game are in `ops.rs`; the page ids, the root page and the
//! commodity pages are here.
//!
//! The prices on the UTIL and commodity pages, and the filters that the commodity
//! pages set, are in [`crate::trade`].

use crate::buttons::ButtonKind;
use crate::f16::{Page, PageId, PageRegistry, ops};
use crate::f16::formats::FormatKey;
use crate::trade::{Panel, TradeKey};

// Star Citizen page ids — mirrors the `PG_*` strings in `const.py`.
pub const PG_ROOT: PageId = PageId("star_citizen");
pub const PG_NAV_OPS: PageId = PageId("star_citizen_nav_ops");
pub const PG_SHIP_OPS: PageId = PageId("star_citizen_ship_ops");
pub const PG_UTIL_OPS: PageId = PageId("star_citizen_util_ops");
pub const PG_PLAYER_OPS: PageId = PageId("star_citizen_player_ops");
pub const PG_WEAPON_OPS: PageId = PageId("star_citizen_weapon_ops");
/// Flight control settings, one level below NAV.
pub const PG_FLIGHT_CONTROLS: PageId = PageId("star_citizen_flight_controls");
/// The seat mode menu, one level below NAV.
pub const PG_SEAT_MODE: PageId = PageId("star_citizen_seat_mode");
/// The same menu, one level below WPN.
pub const PG_WEAPON_SEAT_MODE: PageId = PageId("star_citizen_weapon_seat_mode");
/// The same menu, one level below UTIL.
pub const PG_UTIL_SEAT_MODE: PageId = PageId("star_citizen_util_seat_mode");
/// Where to sell and to refine one ore, one level below UTIL.
pub const PG_UTIL_ORE: PageId = PageId("star_citizen_util_ore");
/// Every vJoy button on one page, for binding them in the game.
pub const PG_BINDS: PageId = PageId("star_citizen_binds");
/// Commodity prices: the best place to sell or buy each, or everything about one.
pub const PG_COMMODITY: PageId = PageId("star_citizen_commodity");
/// The filters by kind of commodity, one level below [`PG_COMMODITY`].
pub const PG_COMMODITY_CONTROL: PageId = PageId("star_citizen_commodity_control");
/// The planets of the chosen star system, one level below [`PG_COMMODITY`].
pub const PG_COMMODITY_PLANETS: PageId = PageId("star_citizen_commodity_planets");

/// Registers every Star Citizen page.
pub fn register(reg: &mut PageRegistry) {
    reg.register(PG_ROOT, root_page());
    reg.register(PG_NAV_OPS, ops::nav_page());
    reg.register(PG_FLIGHT_CONTROLS, ops::flight_controls_page());
    reg.register(PG_SEAT_MODE, ops::seat_mode_page::<ops::Nav>());
    reg.register(PG_WEAPON_SEAT_MODE, ops::seat_mode_page::<ops::Weapons>());
    reg.register(PG_UTIL_SEAT_MODE, ops::seat_mode_page::<ops::Util>());
    reg.register(PG_SHIP_OPS, ops::ship_page());
    reg.register(PG_UTIL_OPS, ops::util_page());
    reg.register(PG_UTIL_ORE, ore_page());
    reg.register(PG_PLAYER_OPS, ops::player_page());
    reg.register(PG_WEAPON_OPS, ops::weapon_page());
    reg.register(PG_BINDS, ops::binds_page());
    reg.register(PG_COMMODITY, commodity_page());
    reg.register(PG_COMMODITY_CONTROL, commodity_control_page());
    reg.register(PG_COMMODITY_PLANETS, commodity_planets_page());
}

pub(super) fn page_select(label: &str, dest: PageId) -> ButtonKind {
    ButtonKind::PageSelect { label: label.into(), destination: dest }
}

/// The master menu: every page that can go in the format row, plus the way out.
fn root_page() -> Page {
    let pick = |page| ButtonKind::Format(FormatKey::Pick(page));
    format_row(Page::new())
        .with(0, pick(PG_NAV_OPS))
        .with(1, pick(PG_SHIP_OPS))
        .with(2, pick(PG_PLAYER_OPS))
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

/// Adds the row shared by the menu and every page below it: SWAP
/// at the bottom left and the three formats in the middle, as on the F-16.
pub(super) fn format_row(page: Page) -> Page {
    swap(page)
        .with(6, ButtonKind::Format(FormatKey::Slot(0)))
        .with(7, ButtonKind::Format(FormatKey::Slot(1)))
        .with(8, ButtonKind::Format(FormatKey::Slot(2)))
}

/// What the commodity pages share: buying or selling, where, and RST, with the
/// two pages below the prices at the top right.
fn trade_page(planets_open: bool) -> Page {
    format_row(Page::new())
        .with(9, ButtonKind::Trade(TradeKey::Reset))
        .with(15, page_select("CNTL", PG_COMMODITY_CONTROL))
        .with(16, ButtonKind::Trade(TradeKey::Planets { open: planets_open }))
        .with(18, ButtonKind::Trade(TradeKey::System))
        .with(19, ButtonKind::Trade(TradeKey::Price))
}

/// The page that a key for the prices opens, if any.
pub fn opened_by(key: TradeKey) -> Option<PageId> {
    match key {
        TradeKey::Planets { open: false } => Some(PG_COMMODITY_PLANETS),
        TradeKey::Planets { open: true } => Some(PG_COMMODITY),
        TradeKey::OneOre { open: false } => Some(PG_UTIL_ORE),
        TradeKey::OneOre { open: true } => Some(PG_UTIL_OPS),
        _ => None,
    }
}

/// The prices, with their selected line moved where the F-16 radar has its range
/// scale and expanded where it has its expanded view. GAIN turns pages.
fn commodity_page() -> Page {
    trade_page(false)
        .with(0, ButtonKind::Trade(TradeKey::Up(Panel::Goods)))
        .with(1, ButtonKind::Trade(TradeKey::Down(Panel::Goods)))
        .with(2, ButtonKind::Trade(TradeKey::Size))
        .with(17, ButtonKind::Trade(TradeKey::Expand))
        .with_panel(Panel::Goods)
}

/// The selected ore of UTIL. Nothing here goes to the game. Two of its lists have a line to
/// move, each with its keys beside it, and GAIN goes to the next ore. Some of these keys are
/// where UTIL has the mining head and its modules, so those rest once this page is left.
fn ore_page() -> Page {
    format_row(Page::new())
        .with(0, ButtonKind::Trade(TradeKey::SellAt { up: true }))
        .with(1, ButtonKind::Trade(TradeKey::SellAt { up: false }))
        .with(3, ButtonKind::Trade(TradeKey::RefineAt { up: true }))
        .with(4, ButtonKind::Trade(TradeKey::RefineAt { up: false }))
        .with(15, ButtonKind::Trade(TradeKey::OneOre { open: true }))
        .with_panel(Panel::OneOre)
        .with_rest_after()
}

/// The filters by kind. CNTL, highlighted, goes back, as it does from NAV's.
fn commodity_control_page() -> Page {
    trade_page(false)
        .with(0, ButtonKind::Trade(TradeKey::Mineral))
        .with(1, ButtonKind::Trade(TradeKey::Refined))
        .with(2, ButtonKind::Trade(TradeKey::Raw))
        .with(3, ButtonKind::Trade(TradeKey::Harvest))
        .with(4, ButtonKind::Trade(TradeKey::Illegal))
        .with(14, ButtonKind::Trade(TradeKey::Buyable))
        .with(15, ButtonKind::Live(|_| ops::link("CNTL", true, PG_COMMODITY)))
        .with_panel(Panel::Summary)
}

/// The planets of the star system that SYS is set to: down the left side, and
/// the sixth at the top right.
fn commodity_planets_page() -> Page {
    [0, 1, 2, 3, 4, 14].into_iter().enumerate().fold(trade_page(true), |page, (place, slot)| {
        page.with(slot, ButtonKind::Trade(TradeKey::Place(place)))
    })
    .with_panel(Panel::Planets)
}
