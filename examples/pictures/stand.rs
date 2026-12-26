//! One MFD set up by hand, with all that a design looks at. The scenes of every
//! design are made of it. The tests of the app have it too, as `crate::stand`.

use std::time::Duration;

use game_mfd::actions;
use game_mfd::buttons::GameAction;
use game_mfd::design::Design;
use game_mfd::f16::formats::Formats;
use game_mfd::f16::{self, CurrentPage, Page, PageId, PageRegistry};
use game_mfd::input::{CANCELLED_SHOWN, Held, HoldPrompt, HoldStage, RESULT_SHOWN, Scan};
use game_mfd::mfd_window::init_page_for;
use game_mfd::scripts::{self, Memories};
use game_mfd::seen::{self, Seen, in_steps};
use game_mfd::ship::{SeatMode, ShipState};
use game_mfd::telemetry::{Outcome, PressId};
use game_mfd::trade::{Trade, TradeKey};
use game_mfd::uex::UexData;

use crate::samples;

/// Begins as one of two MFDs, with the sample ship and prices. It is the first, unless
/// the page is one that the second starts with in its bottom row. Whatever has no method
/// here can be set in its field.
pub struct Stand {
    pub ship: ShipState,
    pub page: CurrentPage,
    /// The number of the MFD, from 1, and how many there are.
    pub mfd: u32,
    pub in_use: usize,
    pub held: Held,
    pub trade: Trade,
    pub formats: Formats,
    pub design_key: bool,
    /// Whose name is on the page of the app itself.
    pub design: Design,
    /// What the scripts keep.
    pub memory: Memories,
    /// Lights that flash are lit at first.
    pub now: Duration,
    /// The pages of Classic and Modern. The test page has its switches in here.
    pub registry: PageRegistry,
    /// The start screen of Classic and Modern.
    pub start: Page,
}

impl Stand {
    /// `PageId::INIT` is the start screen.
    pub fn new(page: PageId, mode: SeatMode) -> Self {
        let mut registry = PageRegistry::default();
        f16::builtin::register_all(&mut registry);
        let stand = Self {
            ship: samples::ship(mode),
            page: match page {
                PageId::INIT => CurrentPage::Init,
                page => CurrentPage::Registered(page),
            },
            mfd: 1,
            in_use: 2,
            held: Held::default(),
            trade: Trade::default(),
            formats: Formats::default(),
            design_key: true,
            design: Design::default(),
            memory: Memories::default(),
            now: Duration::from_secs(60),
            registry,
            start: init_page_for(1),
        };
        let of_second = Formats::at_start(2, 2).come_back(page) == page;
        stand.mfd(if of_second { 2 } else { 1 }, 2).prices(|_| (), &[])
    }

    /// Changes the ship.
    pub fn ship(mut self, change: impl FnOnce(&mut ShipState)) -> Self {
        change(&mut self.ship);
        self
    }

    /// Makes it number `mfd` of `in_use`, with the row that this one starts with. If the
    /// page is in it, or below one that is, it is lit.
    pub fn mfd(mut self, mfd: u32, in_use: u32) -> Self {
        (self.mfd, self.in_use) = (mfd, in_use as usize);
        self.formats = Formats::at_start(mfd, in_use);
        if let CurrentPage::Registered(page) = self.page {
            self.formats.come_back(page);
        }
        self.start = init_page_for(mfd);
        self
    }

    /// Starts again with the sample prices, changes them, and presses these keys one
    /// after the other.
    pub fn prices(mut self, change: impl FnOnce(&mut UexData), keys: &[TradeKey]) -> Self {
        let mut uex = samples::prices();
        change(&mut uex);
        self.trade = Trade::default();
        self.trade.catch_up(&uex);
        for key in keys {
            self.trade.press(*key);
            self.trade.catch_up(&uex);
        }
        self
    }

    /// The button at `slot` is down, which has sent nothing to the game.
    pub fn down(mut self, slot: u8) -> Self {
        self.held.press(slot, self.page, false);
        self
    }

    /// `action`, on the button at `slot`, has been held for so long. Once that is long
    /// enough, it waits for the game.
    pub fn hold(mut self, slot: u8, action: GameAction, held: Duration) -> Self {
        let since = self.now - held;
        let mut prompt = HoldPrompt::game(slot, PressId::NONE, &action, since)
            .unwrap_or_else(|| panic!("{} takes no hold", action.name));
        if held >= prompt.hold {
            prompt.stage = HoldStage::Due { at: since + prompt.hold };
        }
        self.held.press(slot, self.page, true);
        self.held.prompt = Some(prompt);
        self
    }

    /// The button that closes the app has been held for so long.
    pub fn hold_to_close(mut self, slot: u8, held: Duration) -> Self {
        self.held.press(slot, self.page, false);
        self.held.prompt = Some(HoldPrompt::close_app(slot, self.now - held));
        self
    }

    /// The hold was over so long ago. No button is down any more, and if the outcome is
    /// `Cancelled`, the hold is in `Held::cancelled`. As in the app, nothing is left of it
    /// after a while.
    pub fn ended(mut self, outcome: Outcome, ago: Duration) -> Self {
        let prompt = self.held.prompt.expect("something has been held");
        let stage = HoldStage::Ended { at: self.now - ago, outcome };
        let prompt = Some(HoldPrompt { stage, since: prompt.since - ago, ..prompt });
        self.held = Held::default();
        match outcome {
            Outcome::Cancelled if ago <= CANCELLED_SHOWN => self.held.cancelled = prompt,
            Outcome::Cancelled => {}
            _ if ago <= RESULT_SHOWN => self.held.prompt = prompt,
            _ => {}
        }
        self
    }

    /// A scan has been running for so long.
    pub fn scan(mut self, running: Duration) -> Self {
        let since = self.now - running;
        self.held.scan = Some(Scan { since, until: since + actions::SCAN_HOLD });
        self
    }

    pub fn seen(&self) -> Seen<'_> {
        Seen {
            ship: &self.ship,
            page: self.page,
            buttons: seen::buttons(self.page, &self.start, &self.registry),
            mfd: self.mfd,
            in_use: self.in_use,
            held: &self.held,
            trade: &self.trade,
            formats: &self.formats,
            design_key: self.design_key,
            design: self.design,
            scripts: scripts::shared(),
            memory: &self.memory,
            now: in_steps(self.now),
        }
    }
}
