//! What lies between the app and a design: all that a design may look at for one
//! MFD, and what an MFD can ask of the app.

use std::time::Duration;

use bevy::ecs::query::QueryData;
use bevy::prelude::*;

use crate::design::Designs;
use crate::f16::CurrentPage;
use crate::f16::formats::Formats;
use crate::futuristic;
use crate::input::{BoundJoystick, Held};
use crate::mfd_window::{MfdWindow, claim_slot};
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
    /// The time on the real-time clock, as in [`Held`]. It goes on in steps, so
    /// that what moves isn't drawn more often than it has to be.
    pub now: Duration,
}

impl<'a> Seen<'a> {
    pub fn new(
        mfd: &'a ShownItem,
        ship: &'a ShipState,
        in_use: usize,
        designs: &Designs,
        now: Duration,
    ) -> Self {
        Self {
            ship,
            page: *mfd.page,
            mfd: mfd.window.index,
            in_use,
            held: mfd.held,
            trade: mfd.trade,
            formats: mfd.formats,
            design_key: designs.choice(),
            now: in_steps(now),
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

/// `now` as [`Seen::now`] has it.
pub fn in_steps(now: Duration) -> Duration {
    let steps = now.as_nanos() * u128::from(STEPS) / 1_000_000_000;
    // Rounded up, or the same step would come out of its own time as the one before.
    Duration::from_nanos((steps * 1_000_000_000).div_ceil(u128::from(STEPS)) as u64)
}

/// The parts of an MFD window that [`Seen`] is made of.
#[derive(QueryData)]
pub struct Shown {
    pub window: &'static MfdWindow,
    pub page: Ref<'static, CurrentPage>,
    pub held: &'static Held,
    pub trade: &'static Trade,
    pub formats: &'static Formats,
    pub futuristic: Ref<'static, futuristic::State>,
    pub bound: Option<Ref<'static, BoundJoystick>>,
}

/// The parts of its MFD that a release may change.
pub struct Mine<'a> {
    pub page: Mut<'a, CurrentPage>,
    pub trade: Mut<'a, Trade>,
    /// Of Classic and Modern.
    pub formats: Mut<'a, Formats>,
    pub futuristic: Mut<'a, futuristic::State>,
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
