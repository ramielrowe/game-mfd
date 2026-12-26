//! What lies between the app and a design: all that a design may look at for one
//! MFD, and what an MFD can ask of the app.

use std::time::Duration;

use crate::buttons::AppKey;
use crate::design::Design;
use crate::f16::{CurrentPage, Page, PageRegistry};
use crate::f16::formats::Formats;
use crate::futuristic;
use crate::input::Held;
use crate::mfd_window::claim_slot;
use crate::program::Mfd;
use crate::scripts::{Memories, Scripts};
use crate::ship::ShipState;
use crate::trade::Trade;

/// How often a picture that moves is drawn anew, in a second.
const STEPS: u32 = 30;

/// What a design looks at to draw one MFD, and to know what its buttons do. Made
/// afresh each time.
#[derive(Clone, Copy)]
pub struct Seen<'a> {
    pub ship: &'a ShipState,
    /// [`CurrentPage::Init`] is the start screen, in every design.
    pub page: CurrentPage,
    /// What the buttons are, on a page of Classic and Modern. The test page has its
    /// switches here.
    pub buttons: Option<&'a Page>,
    /// The number of the MFD, from 1.
    pub mfd: u32,
    /// How many MFDs have a panel.
    pub in_use: usize,
    pub held: &'a Held,
    pub trade: &'a Trade,
    /// The bottom row of Classic and Modern.
    pub formats: &'a Formats,
    /// Whether there is more than one design, and so a key for it.
    pub design_key: bool,
    /// The design of the app that is on, or whose looks are. [`Scripts`] has the one of a person.
    pub design: Design,
    pub scripts: &'a Scripts,
    /// What the scripts keep for this MFD.
    pub memory: &'a Memories,
    /// The time on the real-time clock, as in [`Held`]. It goes on in steps, so
    /// that what moves isn't drawn more often than it has to be.
    pub now: Duration,
}

/// What [`Seen`] has that is the same for every MFD.
#[derive(Clone, Copy)]
pub struct Common<'a> {
    pub ship: &'a ShipState,
    pub registry: &'a PageRegistry,
    pub in_use: usize,
    pub design_key: bool,
    pub design: Design,
    pub scripts: &'a Scripts,
    pub now: Duration,
}

impl<'a> Seen<'a> {
    pub fn new(mfd: &'a Mfd, common: Common<'a>) -> Self {
        Self {
            ship: common.ship,
            page: mfd.page,
            buttons: buttons(mfd.page, &mfd.init, common.registry),
            mfd: mfd.index,
            in_use: common.in_use,
            held: &mfd.held,
            trade: &mfd.trade,
            formats: &mfd.formats,
            design_key: common.design_key,
            design: common.design,
            scripts: common.scripts,
            memory: &mfd.memory,
            now: in_steps(common.now),
        }
    }

    /// Whether there is another MFD to swap with.
    pub fn can_swap(&self) -> bool {
        self.in_use > 1
    }

    /// The slot on the start screen that claims a panel for this screen.
    pub fn claim_slot(&self) -> u8 {
        claim_slot(self.mfd)
    }
}

/// `buttons` as [`Seen::buttons`] has it. `init` is the start screen of the MFD.
pub fn buttons<'a>(
    page: CurrentPage,
    init: &'a Page,
    registry: &'a PageRegistry,
) -> Option<&'a Page> {
    match page {
        CurrentPage::Init => Some(init),
        CurrentPage::Registered(id) => registry.get(id),
    }
}

/// `now` as [`Seen::now`] has it.
pub fn in_steps(now: Duration) -> Duration {
    let steps = now.as_nanos() * u128::from(STEPS) / 1_000_000_000;
    // Rounded up, or the same step would come out of its own time as the one before.
    Duration::from_nanos((steps * 1_000_000_000).div_ceil(u128::from(STEPS)) as u64)
}

/// The parts of its MFD that a release may change.
pub struct Mine<'a> {
    pub page: &'a mut CurrentPage,
    pub trade: &'a mut Trade,
    /// Of Classic and Modern.
    pub formats: &'a mut Formats,
    pub futuristic: &'a mut futuristic::State,
    pub memory: &'a mut Memories,
}

/// What a release asks of the app, beyond its own MFD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Nothing,
    /// On the start screen: this panel is for this screen.
    Claim,
    /// Trade places with the next MFD.
    Swap,
    /// Close the app.
    Exit,
    NextDesign,
    /// What this button on the page of the app does.
    App(AppKey),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::f16::PageId;
    use crate::scripts;

    #[test]
    fn the_buttons_are_those_of_the_page() {
        let mut registry = PageRegistry::default();
        crate::f16::builtin::register_all(&mut registry);
        let init = crate::mfd_window::init_page_for(2);
        let slots = |page| {
            let mut slots: Vec<u8> =
                buttons(page, &init, &registry).unwrap().buttons.keys().copied().collect();
            slots.sort();
            slots
        };
        assert_eq!(slots(CurrentPage::Init), [9, 18]);
        assert_eq!(slots(CurrentPage::Registered(PageId::GAMES)), [0, 7]);
        let unknown = CurrentPage::Registered(futuristic::ALL_PAGES);
        assert!(buttons(unknown, &init, &registry).is_none());
    }

    #[test]
    fn time_goes_on_in_steps() {
        let at = |micros| in_steps(Duration::from_micros(micros));
        assert_eq!(at(0), Duration::ZERO);
        assert_eq!(at(33_333), Duration::ZERO);
        assert_eq!(at(33_334), at(66_000));
        assert_ne!(at(66_000), at(66_667));
        assert_eq!(at(5_000_000), Duration::from_secs(5));
        for millis in 0..200 {
            let step = in_steps(Duration::from_millis(millis));
            assert_eq!(in_steps(step), step);
        }
    }

    #[test]
    fn a_design_sees_the_time_go_on_in_steps() {
        let (mfd, ship, registry) = (Mfd::new(1, 1), ShipState::default(), PageRegistry::default());
        let at = |millis| {
            let now = Duration::from_millis(millis);
            let common =
                Common {
                ship: &ship,
                registry: &registry,
                in_use: 1,
                design_key: true,
                design: Design::Classic,
                scripts: scripts::shared(),
                now,
            };
            Seen::new(&mfd, common).now
        };
        assert_eq!(at(1_010), at(1_020));
        assert_ne!(at(1_020), at(1_040));
    }
}
