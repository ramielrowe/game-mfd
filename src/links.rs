//! The threads that the program has running beside it: one for each panel, one for the
//! game and one for the prices.

use crossbeam_channel::Receiver;
#[cfg(test)]
use crossbeam_channel::{Sender, unbounded};
#[cfg(test)]
use tokio::sync::watch;

#[cfg(test)]
use crate::ship::ShipState;
#[cfg(test)]
use crate::telemetry::ConfirmResult;
use crate::telemetry::{self, Telemetry};
use crate::uex::{self, feed};
use crate::vjoy::VJoyHandle;
use crate::winwing::{self, FastPathSnapshots, GameOutputs, Panels, WinwingEvent};

/// What the threads send.
pub(crate) struct Links {
    pub(crate) events: Receiver<WinwingEvent>,
    pub(crate) telemetry: Telemetry,
    pub(crate) uex: Receiver<feed::Update>,
    /// Keeps the device of vJoy for as long as the program runs, with or without panels.
    pub(crate) _vjoy: VJoyHandle,
}

impl Links {
    /// Starts them all, and adds the panels that there are to `panels`.
    pub(crate) fn start(panels: &mut Panels, snapshots: &FastPathSnapshots) -> Self {
        let vjoy = VJoyHandle::acquire();
        let telemetry = telemetry::start();
        let uex = uex::start();
        let outputs = GameOutputs { vjoy: vjoy.clone(), telemetry: telemetry.handle() };
        let events = winwing::start(panels, outputs, snapshots.clone());
        Self { events, telemetry, uex, _vjoy: vjoy }
    }
}

/// What stands at the other end of [`Links`] in a test, in place of the threads.
#[cfg(test)]
pub(crate) struct Ends {
    pub(crate) presses: Sender<WinwingEvent>,
    pub(crate) prices: Sender<feed::Update>,
    pub(crate) game: watch::Sender<ShipState>,
    pub(crate) answers: Sender<ConfirmResult>,
}

#[cfg(test)]
impl Links {
    /// Starts nothing. The ship is not connected, and nothing comes but what is sent.
    pub(crate) fn loose() -> (Self, Ends) {
        let (presses, events) = unbounded();
        let (prices, uex) = unbounded();
        let (telemetry, game, answers) = telemetry::tests::connection();
        let links = Self { events, telemetry, uex, _vjoy: VJoyHandle::unavailable() };
        (links, Ends { presses, prices, game, answers })
    }
}
