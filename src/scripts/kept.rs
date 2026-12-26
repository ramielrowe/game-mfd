//! What a page has given for an MFD, for as long as nothing that it can see is different.
//!
//! A script is asked only when something is new. It doesn't have to say what it needs: the app
//! compares all that a page gets to see, which is [`Sight`]. Only the time is always new. So a
//! page counts as looking at it when it reads `seen.seconds` or `seen.lit`, which [`Clock`]
//! notes.
//!
//! A script could still keep something itself, though it shouldn't. That is why each page is
//! asked again now and then though nothing is new, to see whether it gives the same.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use tracing::info;

use crate::buttons::Slots;
use crate::canvas;
use crate::classic;
use crate::classic::settings::MfdSettings;
use crate::design::Design;
use crate::f16::formats::Formats;
use crate::f16::{CurrentPage, PageId};
use crate::futuristic;
use crate::input::Scan;
use crate::modern::Light;
use crate::seen::Seen;
use crate::ship::ShipState;
use crate::trade::Trade;

use super::buttons::NAMES;
use super::run::run;
use super::{Button, Drawing, Memory, Own, Wish};

/// How often a page is asked again though nothing is new.
const AGAIN: Duration = Duration::from_secs(1);
/// At first that is as often as anything can move, so many times. It is then that a mistake is
/// noticed.
const AT_FIRST: u32 = 60;

/// The time for one run of a page, and whether the page has looked at it.
#[derive(Default)]
pub struct Clock {
    now: Duration,
    lit: bool,
    seconds_read: bool,
    lit_read: bool,
}

impl Clock {
    pub fn new(design: Design, now: Duration) -> Self {
        Self { now, lit: is_lit(design, now), ..Self::default() }
    }

    pub fn seconds(&mut self) -> f64 {
        self.seconds_read = true;
        self.now.as_secs_f64()
    }

    /// Whether what flashes is bright.
    pub fn lit(&mut self) -> bool {
        self.lit_read = true;
        self.lit
    }
}

/// Each design flashes in its own time.
fn is_lit(design: Design, now: Duration) -> bool {
    match design {
        Design::Classic => classic::flash_lit(now),
        Design::Modern | Design::Futuristic => canvas::flash_lit(now),
    }
}

/// What a page is asked with.
pub struct View<'a> {
    pub seen: &'a Seen<'a>,
    pub own: &'a Own<'a>,
    /// The names of all designs, and which one is on.
    pub designs: &'a [&'a str],
    pub on: usize,
}

impl View<'_> {
    fn memory(&self) -> &Memory {
        self.seen.memory.get(self.seen.scripts.which(self.own.design()))
    }

    fn scan(&self) -> Option<(Scan, Duration)> {
        self.seen.held.scan.map(|scan| (scan, self.seen.now))
    }
}

/// All that a page has seen in one run.
struct Sight {
    ship: ShipState,
    page: CurrentPage,
    in_use: usize,
    design_key: bool,
    formats: Formats,
    memory: Memory,
    trade: Trade,
    /// How far it is moves with the time.
    scan: Option<(Scan, Duration)>,
    own: Mine,
    designs: Vec<String>,
    on: usize,
    /// If it has looked at them.
    seconds: Option<Duration>,
    lit: Option<bool>,
}

/// [`Own`], to keep.
enum Mine {
    Classic(MfdSettings),
    Modern(Light),
    Futuristic(futuristic::State),
}

impl Mine {
    fn new(own: &Own) -> Self {
        match *own {
            Own::Classic(settings) => Self::Classic(settings.clone()),
            Own::Modern(light) => Self::Modern(light),
            Own::Futuristic(state) => Self::Futuristic(state.clone()),
        }
    }

    fn is(&self, own: &Own) -> bool {
        match (self, own) {
            (Self::Classic(known), Own::Classic(now)) => known == *now,
            (Self::Modern(known), Own::Modern(now)) => known == now,
            (Self::Futuristic(known), Own::Futuristic(now)) => known == *now,
            _ => false,
        }
    }
}

impl Sight {
    fn new(view: &View, clock: &Clock) -> Self {
        let seen = view.seen;
        Self {
            ship: seen.ship.clone(),
            page: seen.page,
            in_use: seen.in_use,
            design_key: seen.design_key,
            formats: *seen.formats,
            memory: view.memory().clone(),
            trade: seen.trade.clone(),
            scan: view.scan(),
            own: Mine::new(view.own),
            designs: view.designs.iter().map(|name| name.to_string()).collect(),
            on: view.on,
            seconds: clock.seconds_read.then_some(clock.now),
            lit: clock.lit_read.then_some(clock.lit),
        }
    }

    /// Whether the page would see the same now.
    fn is(&self, view: &View) -> bool {
        let View { seen, own, designs, on } = *view;
        // With every name, so that what is new in there can't be forgotten here. A script gets
        // `buttons` from nowhere, and `design` is the one of `own`. Each `mfd` has answers
        // of its own. What it can see of `held` are the scan, and what `Hands` compares.
        let Seen {
            ship, page, buttons: _, mfd: _, in_use, held: _, trade, formats, design_key, design: _, scripts: _, memory: _,
            now,
        } = *seen;
        self.page == page
            && (self.in_use, self.design_key) == (in_use, design_key)
            && self.seconds.is_none_or(|then| then == now)
            && self.lit.is_none_or(|then| then == is_lit(own.design(), now))
            && self.scan == view.scan()
            && self.own.is(own)
            && self.formats == *formats
            && self.on == on
            && self.designs == designs
            && self.memory == *view.memory()
            && self.ship == *ship
            && self.trade == *trade
    }
}

/// What the fingers do. Only the drawing shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Hands {
    /// The buttons that are down on this page.
    pub down: [bool; NAMES.len()],
    /// How far the hold of each one is.
    pub runs: [Option<f64>; NAMES.len()],
}

impl Hands {
    pub fn new(seen: &Seen, own: &Own, buttons: &[Option<Button>]) -> Self {
        let mut hands = Self { down: [false; NAMES.len()], runs: [None; NAMES.len()] };
        for (slot, button) in (0..).zip(buttons) {
            let place = usize::from(slot);
            hands.down[place] = seen.held.is_held(slot, seen.page);
            hands.runs[place] = button.as_ref().and_then(|button| run(seen, own, slot, button));
        }
        hands
    }
}

/// All that a page gives. Nothing in it is from Lua, or a script could still change it.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// What the slots send.
    pub slots: Slots,
    /// One for each slot.
    pub buttons: Vec<Option<Button>>,
    /// What the rocker does, up and down.
    pub gain: [Option<Wish>; 2],
    pub drawing: Drawing,
}

/// What comes of one run.
pub struct Given {
    pub answer: Answer,
    pub clock: Clock,
    pub hands: Hands,
}

struct Past {
    sight: Sight,
    hands: Hands,
    answer: Answer,
    at: Duration,
    /// Whether the page has given this twice.
    settled: bool,
}

/// What the pages of one design have given.
#[derive(Default)]
pub struct Pages {
    /// By the number of the MFD.
    past: HashMap<u32, Past>,
    /// Those that have given something else for the same. They are asked as
    /// often as anything can move.
    restless: HashSet<PageId>,
    /// How often each page was asked though nothing was new.
    asked_again: HashMap<PageId, u32>,
    /// Asks each time that the time has gone on, and stops the app if what was kept isn't what
    /// the page gives. The
    /// tests do so, and `GAME_MFD_LUA_CHECK` in a rehearsal.
    pub strict: bool,
    /// How often a page was asked.
    #[cfg(test)]
    pub runs: u32,
}

/// Whether a page has to be asked.
pub enum Need {
    /// [`Pages::last`] is what it gives.
    No,
    /// It should give this, if it is something.
    Yes(Option<Answer>),
}

impl Pages {
    pub fn new() -> Self {
        let checks = cfg!(feature = "rehearsal") && std::env::var_os("GAME_MFD_LUA_CHECK").is_some();
        Self { strict: cfg!(test) || checks, ..Self::default() }
    }

    #[cfg(test)]
    pub fn has_restless(&self) -> bool {
        !self.restless.is_empty()
    }

    /// Forgets all that the scripts have given, as they may be others now.
    pub fn clear(&mut self) {
        *self = Self { strict: self.strict, ..Self::default() };
    }

    /// Forgets the answers. What is known about the pages stays.
    pub fn forget(&mut self) {
        self.past.clear();
    }

    /// What the page has given, if it would see the same now. `drawing` is whether the drawing
    /// is wanted. It is another one with other fingers down, but the buttons are not.
    pub fn need(&mut self, page: PageId, view: &View, drawing: bool) -> Need {
        let View { seen, own, .. } = *view;
        let Some(past) = self.past.get(&seen.mfd).filter(|past| past.sight.is(view)) else {
            return Need::Yes(None);
        };
        let hands = past.hands == Hands::new(seen, own, &past.answer.buttons);
        let fits = hands || !drawing;
        let again = self.asked_again.entry(page).or_default();
        // Not twice for the same time.
        let is_due = seen.now != past.at
            // A script that keeps something may have changed it while it drew. Then the picture
            // is new and the buttons are not, which must be over at once.
            && (!past.settled
                || self.strict
                || self.restless.contains(&page)
                || seen.now.abs_diff(past.at) >= AGAIN
                || drawing && *again < AT_FIRST);
        if fits && !is_due {
            return Need::No;
        }
        *again += u32::from(fits);
        // With other fingers down, the drawing may well be another one.
        Need::Yes(self.past.remove(&seen.mfd).filter(|_| hands).map(|past| past.answer))
    }

    /// What was given for this MFD the last time.
    pub fn last(&self, view: &View) -> Option<&Answer> {
        self.past.get(&view.seen.mfd).map(|past| &past.answer)
    }

    /// Keeps what the page has given now. `before` is what [`Pages::need`] says it should be.
    /// `name` is the one of the design.
    pub fn keep(&mut self, (page, name): (PageId, &str), view: &View, given: Given, before: Option<Answer>) -> &Answer {
        let Given { answer, clock, hands } = given;
        let settled = before.is_some();
        if before.is_some_and(|before| before != answer) {
            assert!(!self.strict, "{name}: the page {} gives something else though nothing is new", page.0);
            if self.restless.insert(page) {
                info!("{name}: the script of the page {} keeps something itself, so it is asked all the time", page.0);
            }
        }
        #[cfg(test)]
        {
            self.runs += 1;
        }
        let past = Past { sight: Sight::new(view, &clock), hands, answer, at: view.seen.now, settled };
        &self.past.entry(view.seen.mfd).insert_entry(past).into_mut().answer
    }
}
