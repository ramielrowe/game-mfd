//! The third design. It has pages and buttons of its own, and one table that says
//! both what a button looks like and what it does.
//!
//! - [`keys`]: that table.
//! - [`pages`]: which pages there are, and which are the same as in [`crate::f16`].

use std::collections::HashMap;

use bevy::prelude::*;

use crate::buttons::GameOutput;
use crate::f16::{CurrentPage, PageId};
use crate::seen::{Ask, Mine, Seen};
use crate::ship::{ShipState, Tool};
use crate::trade::{Panel, Trade};

pub mod keys;
pub mod pages;

pub use keys::Deed;
pub use pages::{ALL_PAGES, enter, leave};

/// Light or dark, set with DAY and NIGHT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Look {
    #[default]
    Night,
    Day,
}

/// What one MFD keeps for this design.
#[derive(Component, Debug, Clone, PartialEq, Default)]
pub struct State {
    /// The page on the fifth button, if the pilot has picked one.
    pub fifth: Option<PageId>,
    pub look: Look,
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
    }
}

/// What each slot sends to the game.
pub fn outputs(seen: &Seen, my: &State) -> HashMap<u8, GameOutput> {
    keys::keys(seen, my).into_iter().filter_map(|(slot, key)| Some((slot, key.sends?))).collect()
}

/// What letting go of `slot` does in the app. `sent` is whether the press has
/// already sent something to the game.
pub fn deed(seen: &Seen, my: &State, slot: u8, sent: bool) -> Option<Deed> {
    let key = keys::keys(seen, my).remove(&slot)?;
    // Otherwise the key has changed under the finger, and wasn't pressed.
    let same = matches!(key.sends, Some(GameOutput::Action(_))) == sent;
    key.deed.filter(|_| same)
}

/// Does it.
pub fn act(deed: Deed, mfd: &mut Mine) -> Ask {
    match deed {
        Deed::Open(page) => {
            if pages::FIFTHS.contains(&page) {
                mfd.futuristic.fifth = Some(page);
            }
            *mfd.page = CurrentPage::Registered(page);
            Ask::Nothing
        }
        Deed::Trade(key) => {
            mfd.trade.press(key);
            Ask::Nothing
        }
        Deed::Ask(ask) => ask,
    }
}

/// The list that GAIN turns, and how many of its lines are on the screen at once.
pub fn list(page: PageId, ship: &ShipState, trade: &Trade) -> Option<(Panel, usize)> {
    let salvage = ship.controls.tool() == Some(Tool::Salvage);
    match page {
        pages::TRADE => Some((Panel::Goods, 11)),
        pages::WORK if !salvage && !trade.hides(Panel::Ore) => Some((Panel::Ore, 9)),
        _ => None,
    }
}
