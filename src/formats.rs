//! The F-16's format row: three pages picked per MFD, one press away along the
//! bottom of the screen, with the rest behind the master menu.
//!
//! Pressing one of the three shows it. Pressing the highlighted one, which is
//! already showing, opens the menu to put another page in its place. SWAP trades
//! everything with the next MFD.
//!
//! The pages themselves are shared between MFDs, so this per-screen state lives
//! on the window.

use bevy::prelude::*;

use crate::pages::star_citizen::{
    PG_BINDS, PG_COMMODITY, PG_HULL_OPS, PG_NAV_OPS, PG_PLAYER_OPS, PG_POWER_OPS, PG_ROOT,
    PG_UTIL_OPS, PG_WEAPON_OPS,
};
use crate::pages::{CurrentPage, PageId};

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

/// The formats of one MFD window.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Formats {
    pages: [PageId; FORMAT_COUNT],
    /// Which of them is showing, or was before a page outside the row.
    active: usize,
}

impl Default for Formats {
    fn default() -> Self {
        Self { pages: [PG_NAV_OPS, PG_WEAPON_OPS, PG_POWER_OPS], active: 0 }
    }
}

/// A page's name in the row and the menu.
fn name(page: PageId) -> &'static str {
    match page {
        PG_NAV_OPS => "NAV",
        PG_WEAPON_OPS => "WPN",
        PG_POWER_OPS => "PWR",
        PG_HULL_OPS => "HULL",
        PG_UTIL_OPS => "UTIL",
        PG_PLAYER_OPS => "PLYR",
        PG_COMMODITY => "COMM",
        PG_BINDS => "BINDS",
        PageId(other) => other,
    }
}

impl Formats {
    pub fn current(&self) -> PageId {
        self.pages[self.active]
    }

    /// The page that pressing `key` leads to, updating the row to match. `None`
    /// for SWAP, which takes two windows.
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
        assert_eq!(formats.press(FormatKey::Pick(PG_HULL_OPS), on(PG_ROOT)), Some(PG_HULL_OPS));
        assert_eq!(formats.pages, [PG_NAV_OPS, PG_HULL_OPS, PG_POWER_OPS]);
        assert_eq!(formats.face(FormatKey::Slot(1), false), Some(("HULL", true)));
        assert_eq!(formats.face(FormatKey::Slot(0), false), Some(("NAV", false)));
    }

    #[test]
    fn picking_a_page_already_in_the_row_trades_places() {
        let mut formats = Formats::default();
        assert_eq!(formats.press(FormatKey::Pick(PG_POWER_OPS), on(PG_ROOT)), Some(PG_POWER_OPS));
        assert_eq!(formats.pages, [PG_POWER_OPS, PG_WEAPON_OPS, PG_NAV_OPS]);
        // Picking the current one changes nothing.
        assert_eq!(formats.press(FormatKey::Pick(PG_POWER_OPS), on(PG_ROOT)), Some(PG_POWER_OPS));
        assert_eq!(formats.pages, [PG_POWER_OPS, PG_WEAPON_OPS, PG_NAV_OPS]);
    }

    #[test]
    fn a_page_below_a_format_goes_back_up_to_it() {
        use crate::pages::star_citizen::PG_FLIGHT_CONTROLS;
        let mut formats = Formats::default();
        let up = formats.press(FormatKey::Slot(0), on(PG_FLIGHT_CONTROLS));
        assert_eq!(up, Some(PG_NAV_OPS));
    }
}
