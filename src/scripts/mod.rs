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
//! The app asks a page only when something is new that it can see. See `kept.rs`.
//!
//! A person can make a design in a folder of its own in `designs`, with a file `design.luau`
//! that says what it is: see `about.rs`. It can stand on one of the app. Then it has all pages
//! of that one, but for those that it has a file for. `require("futuristic/trade")` is always
//! the file of the app. Without the folder, a name is the file of the person first, and then
//! the one below it. See `files.rs`.
//!
//! `--copy-design futuristic mine` makes such a folder, with all files of a design of the app.
//!
//! A page without a script, or with a broken one, is the one that is built in. If there is
//! none, the page of the app itself takes its place, which says what is wrong.
//!
//! The files of the app are part of the program. Whoever works on them can have the app read
//! them from the folder, with `GAME_MFD_LUA=scripts`. A page that is saved then changes at
//! once. With `GAME_MFD_LUA=off` the pages are those in Rust, until those go.

use std::collections::BTreeMap;
use std::process::ExitCode;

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
mod about;
#[cfg(feature = "lua")]
mod buttons;
#[cfg(feature = "lua")]
mod copy;
#[cfg(feature = "lua")]
mod files;
#[cfg(feature = "lua")]
mod host;
#[cfg(feature = "lua")]
mod kept;
#[cfg(feature = "lua")]
mod pages;
#[cfg(feature = "lua")]
mod pen;
#[cfg(all(test, feature = "lua"))]
mod reference;
#[cfg(feature = "lua")]
mod run;
#[cfg(feature = "lua")]
mod seen;
#[cfg(all(test, feature = "lua"))]
pub(crate) mod tests;

/// The scripts of all designs: those of the app, and those that a person has made. One of a
/// person has the looks of one of the app. So [`Program::design`](crate::program::Program)
/// says whose looks are on, and this says whose scripts.
#[derive(Default)]
pub struct Scripts {
    /// Of the app, in the order of [`index`].
    #[cfg(feature = "lua")]
    hosts: [Option<std::sync::Mutex<host::Host>>; 3],
    /// Of persons. None is ever taken out, so that the place of each stays the same.
    #[cfg(feature = "lua")]
    own: Vec<std::sync::Mutex<host::Host>>,
    /// The place of the one of those that is on.
    #[cfg(feature = "lua")]
    on: Option<usize>,
    /// A folder with the files of the app, instead of those in the program.
    #[cfg(feature = "lua")]
    app: Option<std::path::PathBuf>,
    /// Where the folder with the designs of persons can be.
    #[cfg(feature = "lua")]
    folders: Vec<std::path::PathBuf>,
    /// The first of those that is there.
    #[cfg(feature = "lua")]
    folder: Option<std::path::PathBuf>,
    /// Folders in there that can't be a design, as the log has said.
    #[cfg(feature = "lua")]
    left_out: std::collections::BTreeSet<String>,
    /// The one of them that was on last time.
    #[cfg(feature = "lua")]
    wanted: Option<String>,
    /// A number that is another one for each list of designs.
    #[cfg(feature = "lua")]
    list_load: u64,
    /// When it was looked at.
    #[cfg(feature = "lua")]
    looked: Option<std::time::Instant>,
    /// What there is to choose of `own`.
    listed: Vec<OwnDesign>,
}

/// A design that a person has made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnDesign {
    /// It stays the same as long as the program runs.
    pub place: usize,
    pub name: String,
    pub folder: String,
    /// The design of the app whose alerts and hold screens it has.
    pub looks: Design,
}

/// Whose memory it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Which {
    App(usize),
    /// The place of the design of a person.
    Own(usize),
}

impl From<Design> for Which {
    fn from(design: Design) -> Self {
        Which::App(index(design))
    }
}

impl Scripts {
    /// The place of the design of a person that is on. `None` if it is one of the app.
    pub fn on(&self) -> Option<usize> {
        #[cfg(feature = "lua")]
        return self.on;
        #[cfg(not(feature = "lua"))]
        None
    }

    /// The designs of persons that there are now, in the order in which the app found them.
    pub fn own(&self) -> &[OwnDesign] {
        &self.listed
    }

    /// The names of all designs, and the place of the one that is on.
    pub fn names(&self, design: Design) -> (Vec<&str>, usize) {
        let on = match self.on() {
            None => Design::READY.iter().position(|ready| *ready == design),
            Some(on) => {
                self.listed.iter().position(|own| own.place == on).map(|i| Design::READY.len() + i)
            }
        };
        let of_app = Design::READY.iter().map(|design| design.name());
        let own = self.listed.iter().map(|own| own.name.as_str());
        (of_app.chain(own).collect(), on.unwrap_or_default())
    }

    /// Whose memory the design that is on has.
    pub fn which(&self, design: Design) -> Which {
        self.on().map_or(design.into(), Which::Own)
    }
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
#[derive(Debug, Clone, PartialEq)]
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
    pub fn grant(self, design: Design, scripts: &Scripts, mfd: &mut Mine) -> Ask {
        if let Some((list, id)) = self.choose {
            mfd.trade.choose(list, id.as_deref());
        }
        if let Some(key) = self.prices {
            mfd.trade.press(key);
        }
        if !self.remember.is_empty() {
            mfd.memory.of(scripts.which(design)).keep(self.remember);
        }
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
                match self.app {
                    None => Ask::Nothing,
                    // A page that the app doesn't know goes to the other MFD as it is.
                    Some(Ask::Swap) if !matches!(*mfd.page, CurrentPage::Registered(p) if scripts.is_of_app(p)) => {
                        Ask::Swap
                    }
                    Some(ask) => futuristic::act(Deed::Ask(ask), mfd),
                }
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
pub struct Memories(BTreeMap<Which, Memory>);

impl Memories {
    pub fn of(&mut self, which: impl Into<Which>) -> &mut Memory {
        self.0.entry(which.into()).or_default()
    }

    pub fn get(&self, which: impl Into<Which>) -> &Memory {
        static NONE: Memory = Memory(BTreeMap::new());
        self.0.get(&which.into()).unwrap_or(&NONE)
    }

    pub fn forget(&mut self, which: impl Into<Which>) {
        self.0.remove(&which.into());
    }
}

/// Does what the program was started for, if that isn't to show anything: `--copy-design`.
/// `args` are what came after its name.
pub fn command(args: impl IntoIterator<Item = String>) -> Option<ExitCode> {
    let mut args = args.into_iter().skip_while(|arg| arg != "--copy-design");
    args.next()?;
    crate::console::answer_there();
    #[cfg(feature = "lua")]
    let done = copy::copy(&args.collect::<Vec<_>>());
    #[cfg(not(feature = "lua"))]
    let done = Err::<String, _>("This version of the app has no scripts");
    match done {
        Ok(said) => println!("{said}"),
        Err(why) => {
            eprintln!("{why}");
            return Some(ExitCode::FAILURE);
        }
    }
    Some(ExitCode::SUCCESS)
}

/// Without scripts, every page is the one that is built in.
#[cfg(not(feature = "lua"))]
impl Scripts {
    pub fn from_env(_: &[std::path::PathBuf], _: Option<String>) -> Self {
        Self::default()
    }

    pub fn put_on(&mut self, _: Option<usize>) {}

    pub fn home(&self, design: Design) -> PageId {
        design.home()
    }

    pub fn stands_for(&self, page: PageId) -> Option<PageId> {
        Some(page)
    }

    pub fn looks(&self) -> Option<Design> {
        None
    }

    pub fn instead_of(&self, page: PageId) -> PageId {
        page
    }

    pub fn is_of_app(&self, _: PageId) -> bool {
        true
    }

    pub fn is_lost(&self, _: CurrentPage) -> bool {
        false
    }

    pub fn wrongs(&self, _: Design) -> Vec<String> {
        Vec::new()
    }

    pub fn load(&self, _: Design, _: CurrentPage) -> u64 {
        0
    }

    pub fn refresh(&mut self) -> bool {
        false
    }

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

/// Those of the app, for whoever has no program.
pub fn shared() -> &'static Scripts {
    static SHARED: std::sync::OnceLock<Scripts> = std::sync::OnceLock::new();
    SHARED.get_or_init(|| Scripts::from_env(&[], None))
}
