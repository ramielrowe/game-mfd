//! Designs as scripts in Luau.
//!
//! A design is a folder with a file for each page, and perhaps more files that they share.
//! What all designs share is in the folder `common`: `require("common/lists")`.
//! A page gives back a table:
//!
//! - `buttons(seen)`: what each button is, by its name: `L1` to `L5` and `R1` to `R5` down
//!   the sides, `T1` to `T5` and `B1` to `B5` from left to right, and `gain_up` and
//!   `gain_down` for the rocker. [`Button`] says what one can do.
//! - `draw(g, seen, buttons)`: the page. `g` is the pen, and `buttons` are those from above.
//!   For each the app adds `down`, `hold` if it has to be held, and `run`, how far that is.
//! - `center(g, seen, buttons)`: the part that gives way while a button is held.
//! - `keys`: how far the labels come in from the left and the right, if not as usual. Or a
//!   function that says so, given `seen`.
//! - `ground`: the colour of the empty screen, if not as usual.
//! - `rest_after`: whether what sends something rests for a moment once the page is left.
//!
//! What a script can't decide stays in the app: how long something dangerous has to be held,
//! what is on the screen meanwhile, and the alerts.
//!
//! A script must keep nothing itself, though nothing stops it. All MFDs would share it, it
//! would be lost when the file changes, and the buttons could do something else than the
//! screen says. A button says what to `remember`, and the app hands it back in
//! `seen.memory`.
//!
//! Until all pages are scripts, `GAME_MFD_LUA` names the folder with the designs in it. A
//! page without a script, or with a broken one, is the one that is built in.

use std::collections::BTreeMap;

use crate::buttons::GameOutput;
#[cfg(not(feature = "lua"))]
use crate::buttons::Slots;
use crate::canvas::{Rgb, Shape};
use crate::classic::settings::MfdSettings;
use crate::design::Design;
use crate::f16::formats::FormatKey;
use crate::f16::{CurrentPage, PageId, star_citizen as sc};
use crate::futuristic::{self, Deed};
use crate::modern::Light;
use crate::seen::{Ask, Mine};
#[cfg(not(feature = "lua"))]
use crate::seen::Seen;
use crate::trade::{Listed, TradeKey};

#[cfg(feature = "lua")]
mod buttons;
#[cfg(feature = "lua")]
mod host;
#[cfg(feature = "lua")]
mod pages;
#[cfg(feature = "lua")]
mod pen;
#[cfg(feature = "lua")]
mod run;
#[cfg(feature = "lua")]
mod seen;
#[cfg(all(test, feature = "lua"))]
pub(crate) mod tests;

/// The scripts of all designs.
#[derive(Default)]
pub struct Scripts {
    /// In the order of [`index`].
    #[cfg(feature = "lua")]
    hosts: [Option<std::sync::Mutex<host::Host>>; 3],
}

fn index(design: Design) -> usize {
    match design {
        Design::Classic => 0,
        Design::Modern => 1,
        Design::Futuristic => 2,
    }
}

/// What an MFD keeps for the design that is on.
#[derive(Clone, Copy)]
pub enum Own<'a> {
    Classic(&'a MfdSettings),
    Modern(Light),
    Futuristic(&'a futuristic::State),
}

impl Own<'_> {
    pub fn design(&self) -> Design {
        match self {
            Own::Classic(_) => Design::Classic,
            Own::Modern(_) => Design::Modern,
            Own::Futuristic(_) => Design::Futuristic,
        }
    }
}

/// What a script draws.
pub struct Drawing {
    pub page: Vec<Shape>,
    /// Gives way while a button is held.
    pub center: Vec<Shape>,
    /// How far the labels come in from the left and the right.
    pub keys: Option<[f64; 2]>,
    /// The colour of the empty screen, if not as usual.
    pub ground: Option<Rgb>,
}

/// What a script says a button does.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Button {
    /// The press sends this.
    pub sends: Option<GameOutput>,
    /// Holding it closes the app.
    pub closes_app: bool,
    /// Whether it rests after it is let go: see [`crate::buttons::Slots::rests`].
    pub rests: bool,
    /// Letting go does this.
    pub wish: Wish,
}

impl Button {
    /// What letting go does, after a press that has started a game action or not. If this
    /// button would have done the other, it has only just come under the finger, and nothing
    /// happens.
    pub fn wish_after(self, sent: bool) -> Option<Wish> {
        let sends = matches!(self.sends, Some(GameOutput::Action(_)));
        Some(self.wish).filter(|wish| sends == sent && *wish != Wish::default())
    }
}

/// What a script asks for when a button is let go. It happens in this order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wish {
    /// Puts the line of this list on what has this id, or on the best.
    pub choose: Option<(Listed, Option<String>)>,
    /// Does what this key for the prices does.
    pub prices: Option<TradeKey>,
    pub remember: Vec<(String, Kept)>,
    pub page: Option<PageId>,
    /// The bottom row of Classic, which is still up to the app.
    pub row: Option<FormatKey>,
    pub app: Option<Ask>,
}

impl Wish {
    /// Does it.
    pub fn grant(self, design: Design, mfd: &mut Mine) -> Ask {
        if let Some((list, id)) = self.choose {
            mfd.trade.choose(list, id.as_deref());
        }
        if let Some(key) = self.prices {
            mfd.trade.press(key);
        }
        mfd.memory.of(design).keep(self.remember);
        let page = self.page.or_else(|| mfd.formats.press(self.row?, *mfd.page));
        match design {
            Design::Classic | Design::Modern => {
                // The start screen is left only by claiming a panel.
                if let Some(page) = page.filter(|_| !mfd.page.is_init()) {
                    // Its lists begin at their best.
                    if page == sc::PG_UTIL_ORE {
                        mfd.trade.press(TradeKey::OneOre { open: false });
                    }
                    *mfd.page = CurrentPage::Registered(page);
                }
                self.app.unwrap_or(Ask::Nothing)
            }
            Design::Futuristic => {
                if let Some(page) = page {
                    futuristic::act(Deed::Open(page), mfd);
                }
                self.app.map_or(Ask::Nothing, |ask| futuristic::act(Deed::Ask(ask), mfd))
            }
        }
    }
}

/// A value that a script keeps from one press to the next. Only plain ones.
#[derive(Debug, Clone, PartialEq)]
pub enum Kept {
    Yes(bool),
    Number(f64),
    Text(String),
}

/// What the scripts of one design keep, for one MFD.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Memory(BTreeMap<String, Kept>);

impl Memory {
    /// How many values there may be, and how many letters in one.
    pub const VALUES: usize = 100;
    pub const LETTERS: usize = 1000;

    /// Too many are left out, but one that is there can always be changed.
    pub fn keep(&mut self, values: Vec<(String, Kept)>) {
        for (name, value) in values {
            if self.0.len() < Self::VALUES || self.0.contains_key(&name) {
                self.0.insert(name, value);
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Kept)> {
        self.0.iter().map(|(name, value)| (name.as_str(), value))
    }
}

/// What the scripts of all designs keep, for one MFD.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Memories([Memory; 3]);

impl Memories {
    pub fn of(&mut self, design: Design) -> &mut Memory {
        &mut self.0[index(design)]
    }

    pub fn get(&self, design: Design) -> &Memory {
        &self.0[index(design)]
    }
}

/// Without scripts, every page is the one that is built in.
#[cfg(not(feature = "lua"))]
impl Scripts {
    pub fn from_env() -> Self {
        Self::default()
    }

    pub fn load(&self, _: Design, _: CurrentPage) -> u64 {
        0
    }

    pub fn refresh(&self) {}

    pub fn painted(&self, _: Design, _: CurrentPage, _: std::time::Duration) {}

    pub fn slots(&self, _: &Seen, _: &Own) -> Option<Slots> {
        None
    }

    pub fn button(&self, _: &Seen, _: &Own, _: u8) -> Option<Option<Button>> {
        None
    }

    pub fn gain(&self, _: &Seen, _: &Own, _up: bool) -> Option<Option<Wish>> {
        None
    }

    pub fn draw(&self, _: &Seen, _: &Own) -> Option<Drawing> {
        None
    }
}

/// Those that `GAME_MFD_LUA` names, for whoever has no program.
pub fn shared() -> &'static Scripts {
    static SHARED: std::sync::OnceLock<Scripts> = std::sync::OnceLock::new();
    SHARED.get_or_init(Scripts::from_env)
}
