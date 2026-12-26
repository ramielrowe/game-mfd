//! The third design. It has pages and buttons of its own, and one table that says
//! both what a button looks like and what it does.
//!
//! - [`keys`]: that table. The keys of a page are in the file of that page, together
//!   with what stands between them.
//! - [`draw()`]: the picture of a page. `label` draws the keys, `holds` what the
//!   finger does to them, `alerts` the warnings above the bottom row, and `solids` what
//!   the pages have in common.
//! - [`pages`]: which pages there are, and which are the same as in [`crate::f16`].
//! - `look`: every colour, size and measure.

use crate::buttons::Slots;
use crate::f16::{CurrentPage, PageId};
use crate::seen::{Ask, Mine, Seen};
use crate::ship::{ShipState, Tool};
use crate::trade::{Panel, Trade, TradeKey};

mod alerts;
mod draw;
mod fight;
mod fly;
mod foot;
mod format;
mod holds;
pub mod keys;
mod label;
mod look;
mod ore;
pub mod pages;
mod pen;
#[cfg(test)]
mod says;
mod seat;
mod settings;
mod setup;
mod ship;
mod solids;
#[cfg(test)]
mod tests;
mod trade;
mod work;

pub use draw::draw;
#[cfg(feature = "lua")]
pub use draw::built_in;
pub use keys::Deed;
pub use look::Look;
pub use pages::{ALL_PAGES, enter, leave};

/// What one MFD keeps for this design.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    /// The page on the fifth button, if the pilot has picked one.
    pub fifth: Option<PageId>,
    pub look: Look,
    /// The page that was open last, of those that show the game.
    pub last: Option<PageId>,
    /// The switches of the test page that are on, one bit for each slot.
    pub on: u32,
    /// What the scripts have asked the app to keep.
    #[cfg(feature = "lua")]
    pub memory: crate::lua::Memory,
}

impl State {
    pub fn day(&mut self) {
        self.look = Look::Day;
    }

    pub fn night(&mut self) {
        self.look = Look::Night;
    }

    /// What goes along when two MFDs swap their pages.
    pub fn swap(&mut self, other: &mut Self) {
        std::mem::swap(&mut self.fifth, &mut other.fifth);
        std::mem::swap(&mut self.last, &mut other.last);
        #[cfg(feature = "lua")]
        std::mem::swap(&mut self.memory, &mut other.memory);
    }

    /// The page to go back to from All pages.
    pub fn last(&self) -> PageId {
        self.last.unwrap_or(pages::FLY)
    }

    /// Notes that `page` comes on the screen.
    fn opens(&mut self, page: PageId) {
        let main = pages::main_page(page);
        if pages::FIFTHS.contains(&main) {
            self.fifth = Some(main);
        }
        if pages::is_of_the_game(page) {
            self.last = Some(main);
        }
        if page == pages::TEST {
            self.on = 0;
        }
    }

    /// Whether the switch of `slot` on the test page is on.
    pub fn is_on(&self, slot: u8) -> bool {
        self.on & (1 << slot) != 0
    }

    /// Turns it.
    pub fn turn(&mut self, slot: u8) {
        self.on ^= 1 << slot;
    }
}

/// The keys, or those of a script if there is one for the page.
fn keys_now(seen: &Seen, my: &State) -> keys::Keys {
    let built_in = keys::keys(seen, my);
    #[cfg(feature = "lua")]
    if let Some(keys) = crate::lua::keys(seen, my, &built_in) {
        return keys;
    }
    built_in
}

/// What each slot does the moment it is pressed.
pub fn slots(seen: &Seen, my: &State) -> Slots {
    let mut slots = Slots::default();
    for (slot, key) in keys_now(seen, my).iter() {
        slots.outputs.extend(key.sends.map(|output| (slot, output)));
        slots.rests.extend(key.rests.then_some(slot));
    }
    // It has keys to press often, where Work and Fly have some that do something.
    slots.rest_after = seen.page == CurrentPage::Registered(pages::ORE);
    slots
}

/// Whether holding `slot` closes the app.
pub fn closes(seen: &Seen, my: &State, slot: u8) -> bool {
    keys_now(seen, my).get(slot).is_some_and(|key| key.closes_app)
}

/// What letting go of `slot` does in the app. `sent` is whether the press has
/// started a game action.
pub fn deed(seen: &Seen, my: &State, slot: u8, sent: bool) -> Option<Deed> {
    keys_now(seen, my).take(slot)?.deed_after(sent)
}

/// What GAIN does on a page with a script. The outer `None` is for a page without one.
#[cfg(feature = "lua")]
pub fn gain(seen: &Seen, my: &State, up: bool) -> Option<Option<Deed>> {
    crate::lua::gain(seen, my, &keys::keys(seen, my), up)
}

/// Does it.
pub fn act(deed: Deed, mfd: &mut Mine) -> Ask {
    match deed {
        Deed::Open(page) => {
            close_details(mfd);
            if page == pages::ORE {
                mfd.trade.press(TradeKey::OneOre { open: false });
            }
            mfd.futuristic.opens(page);
            *mfd.page = CurrentPage::Registered(page);
            Ask::Nothing
        }
        Deed::Trade(key) => {
            mfd.trade.press(key);
            Ask::Nothing
        }
        Deed::Test(slot) => {
            mfd.futuristic.turn(slot);
            Ask::Nothing
        }
        Deed::Ask(Ask::Swap) => {
            // The other MFD gets the page that was open here, not this list of them.
            close_details(mfd);
            *mfd.page = CurrentPage::Registered(mfd.futuristic.last());
            Ask::Swap
        }
        Deed::Ask(ask) => ask,
        #[cfg(feature = "lua")]
        Deed::Script(wish) => {
            wish.grant(mfd.trade, &mut mfd.futuristic.memory);
            Ask::Nothing
        }
    }
}

/// The details of one item don't stay open behind another page.
fn close_details(mfd: &mut Mine) {
    if mfd.trade.expanded {
        mfd.trade.press(TradeKey::Expand);
    }
}

/// The list that GAIN turns, and how many of its lines are on the screen at once.
pub fn list(page: PageId, ship: &ShipState, trade: &Trade) -> Option<(Panel, usize)> {
    let salvage = ship.controls.tool() == Some(Tool::Salvage);
    match page {
        pages::TRADE => Some((Panel::Goods, 11)),
        pages::WORK if !salvage && !trade.hides(Panel::Ore) => Some((Panel::Ore, 9)),
        pages::ORE => Some((Panel::OneOre, 1)),
        _ => None,
    }
}
