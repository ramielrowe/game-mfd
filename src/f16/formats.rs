//! The F-16's format row: three pages picked per MFD, one press away along the
//! bottom of the screen, with the rest behind the master menu.
//!
//! Pressing one of the three shows it. Pressing the highlighted one, which is
//! already showing, opens the menu to put another page in its place. SWAP trades
//! everything with the next MFD.
//!
//! The pages themselves are shared between MFDs, so each of these has a row of
//! its own.

use crate::f16::{CurrentPage, PageId};
use crate::f16::star_citizen::{
    PG_BINDS, PG_COMMODITY, PG_COMMODITY_CONTROL, PG_COMMODITY_PLANETS, PG_FLIGHT_CONTROLS,
    PG_NAV_OPS, PG_PLAYER_OPS, PG_ROOT, PG_SEAT_MODE, PG_SHIP_OPS, PG_UTIL_OPS,
    PG_UTIL_ORE, PG_UTIL_SEAT_MODE, PG_WEAPON_OPS, PG_WEAPON_SEAT_MODE,
};

/// How many formats the bottom row holds.
pub const FORMAT_COUNT: usize = 3;

/// A button that works on the [`Formats`] of the MFD it is pressed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatKey {
    /// One of the three in the bottom row.
    Slot(usize),
    /// A master menu entry: shows this page and puts it in the row.
    Pick(PageId),
    /// Goes back to the format last shown, from outside the game's pages.
    Resume,
    /// Trades places with the next MFD.
    Swap,
}

/// The formats of one MFD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Formats {
    pages: [PageId; FORMAT_COUNT],
    /// Which of them is showing, or was before a page outside the row.
    active: usize,
}

impl Default for Formats {
    fn default() -> Self {
        Self { pages: [PG_NAV_OPS, PG_WEAPON_OPS, PG_SHIP_OPS], active: 0 }
    }
}

impl Formats {
    /// The row that MFD number `index`, counted from 1, starts with when there are
    /// `count` of them. Two share the pages out, so that those used together can be
    /// on different screens. More are up to the player.
    pub fn at_start(index: u32, count: u32) -> Self {
        let pages = match (index, count) {
            (1, 2) => [PG_NAV_OPS, PG_SHIP_OPS, PG_WEAPON_OPS],
            (2, 2) => [PG_PLAYER_OPS, PG_UTIL_OPS, PG_COMMODITY],
            _ => return Self::default(),
        };
        Self { pages, active: 0 }
    }
}

/// The page of the row that `page` is below, or else itself.
fn above(page: PageId) -> PageId {
    match page {
        PG_FLIGHT_CONTROLS | PG_SEAT_MODE => PG_NAV_OPS,
        PG_WEAPON_SEAT_MODE => PG_WEAPON_OPS,
        PG_UTIL_SEAT_MODE | PG_UTIL_ORE => PG_UTIL_OPS,
        PG_COMMODITY_CONTROL | PG_COMMODITY_PLANETS => PG_COMMODITY,
        _ => page,
    }
}

/// Those that can be in the row.
#[cfg(feature = "lua")]
pub const FORMATS: [PageId; 7] = [
    PG_NAV_OPS, PG_WEAPON_OPS, PG_SHIP_OPS, PG_UTIL_OPS, PG_PLAYER_OPS, PG_COMMODITY, PG_BINDS,
];

/// A page's name in the row and the menu.
fn name(page: PageId) -> &'static str {
    match page {
        PG_NAV_OPS => "NAV",
        PG_WEAPON_OPS => "WPN",
        PG_SHIP_OPS => "SHIP",
        PG_UTIL_OPS => "UTIL",
        PG_PLAYER_OPS => "PLYR",
        PG_COMMODITY => "TRDE",
        PG_BINDS => "BINDS",
        PageId(other) => other,
    }
}

impl Formats {
    pub fn current(&self) -> PageId {
        self.pages[self.active]
    }

    /// The three pages, each with whether it is the one that is showing.
    #[cfg(feature = "lua")]
    pub fn row(&self) -> impl Iterator<Item = (PageId, bool)> {
        self.pages.iter().enumerate().map(|(slot, page)| (*page, slot == self.active))
    }

    /// The page to show when it should be `page`, after a time without this row.
    /// Only a page in the row, or below one, can be: otherwise it is the one the
    /// row was on.
    pub fn come_back(&mut self, page: PageId) -> PageId {
        match self.pages.iter().position(|p| *p == above(page)) {
            Some(slot) => {
                self.active = slot;
                page
            }
            None => self.current(),
        }
    }

    /// The page that pressing `key` leads to, updating the row to match. `None`
    /// for SWAP, which takes two MFDs.
    pub fn press(&mut self, key: FormatKey, shown: CurrentPage) -> Option<PageId> {
        match key {
            FormatKey::Slot(slot) if slot != self.active => self.active = slot,
            FormatKey::Slot(_) if shown == CurrentPage::Registered(self.current()) => {
                return Some(PG_ROOT);
            }
            // The menu, or a page below this one: back to the format itself.
            FormatKey::Slot(_) | FormatKey::Resume => {}
            FormatKey::Pick(page) => {
                // A page is in the row only once, so the two trade places.
                if let Some(other) = self.pages.iter().position(|p| *p == page) {
                    self.pages[other] = self.current();
                }
                self.pages[self.active] = page;
            }
            FormatKey::Swap => return None,
        }
        Some(self.current())
    }

    /// The label of `key` and whether it is highlighted. `None` leaves the
    /// button blank.
    pub fn face(&self, key: FormatKey, can_swap: bool) -> Option<(&'static str, bool)> {
        match key {
            FormatKey::Slot(slot) => Some((name(self.pages[slot]), slot == self.active)),
            FormatKey::Pick(page) => Some((name(page), page == self.current())),
            FormatKey::Resume => Some(("STAR CITIZEN", false)),
            FormatKey::Swap => can_swap.then_some(("SWAP", false)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn on(page: PageId) -> CurrentPage {
        CurrentPage::Registered(page)
    }

    #[test]
    fn the_highlighted_format_opens_the_menu_and_the_menu_replaces_it() {
        let mut formats = Formats::default();
        assert_eq!(formats.press(FormatKey::Slot(1), on(PG_NAV_OPS)), Some(PG_WEAPON_OPS));
        assert_eq!(formats.press(FormatKey::Slot(1), on(PG_WEAPON_OPS)), Some(PG_ROOT));
        // Changing your mind: the same button goes back.
        assert_eq!(formats.press(FormatKey::Slot(1), on(PG_ROOT)), Some(PG_WEAPON_OPS));
        assert_eq!(formats.press(FormatKey::Pick(PG_UTIL_OPS), on(PG_ROOT)), Some(PG_UTIL_OPS));
        assert_eq!(formats.pages, [PG_NAV_OPS, PG_UTIL_OPS, PG_SHIP_OPS]);
        assert_eq!(formats.face(FormatKey::Slot(1), false), Some(("UTIL", true)));
        assert_eq!(formats.face(FormatKey::Slot(0), false), Some(("NAV", false)));
    }

    #[test]
    fn picking_a_page_already_in_the_row_trades_places() {
        let mut formats = Formats::default();
        assert_eq!(formats.press(FormatKey::Pick(PG_SHIP_OPS), on(PG_ROOT)), Some(PG_SHIP_OPS));
        assert_eq!(formats.pages, [PG_SHIP_OPS, PG_WEAPON_OPS, PG_NAV_OPS]);
        // Picking the current one changes nothing.
        assert_eq!(formats.press(FormatKey::Pick(PG_SHIP_OPS), on(PG_ROOT)), Some(PG_SHIP_OPS));
        assert_eq!(formats.pages, [PG_SHIP_OPS, PG_WEAPON_OPS, PG_NAV_OPS]);
    }

    #[test]
    fn two_mfds_start_with_six_different_pages() {
        let rows = [1, 2].map(|index| Formats::at_start(index, 2));
        let names: Vec<_> = rows.iter().flat_map(|row| row.pages.map(name)).collect();
        assert_eq!(names, ["NAV", "SHIP", "WPN", "PLYR", "UTIL", "TRDE"]);
        assert_eq!(rows.map(|row| row.current()), [PG_NAV_OPS, PG_PLAYER_OPS]);
        for (index, count) in [(1, 1), (1, 3), (3, 3)] {
            assert_eq!(Formats::at_start(index, count), Formats::default());
        }
    }

    #[test]
    fn a_page_below_a_format_goes_back_up_to_it() {
        let mut formats = Formats::default();
        let up = formats.press(FormatKey::Slot(0), on(PG_FLIGHT_CONTROLS));
        assert_eq!(up, Some(PG_NAV_OPS));
    }

    #[test]
    fn coming_back_lights_the_page_in_the_row_or_shows_the_rows_own() {
        let mut formats = Formats::default();
        assert_eq!(formats.come_back(PG_WEAPON_SEAT_MODE), PG_WEAPON_SEAT_MODE);
        assert_eq!(formats.current(), PG_WEAPON_OPS);
        assert_eq!(formats.come_back(PG_COMMODITY_PLANETS), PG_WEAPON_OPS);
        assert_eq!(formats.pages, Formats::default().pages);
    }
}
