//! The threads that the program has running beside it: one for each panel, one for the
//! game and one for the prices.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
#[cfg(test)]
use crossbeam_channel::{Sender, unbounded};
#[cfg(test)]
use tokio::sync::watch;
use tracing::{info, warn};

#[cfg(test)]
use crate::ship::ShipState;
#[cfg(test)]
use crate::telemetry::ConfirmResult;
use crate::telemetry::{self, Telemetry};
use crate::uex::{self, feed};
use crate::vjoy::VJoyHandle;
use crate::winwing::{self, FastPathSnapshots, GameOutputs, Panels, WinwingEvent};

/// How long the threads get to end. Windows gives a console that is closed 5 seconds.
const PATIENCE: Duration = Duration::from_secs(1);

/// What the threads send. When this is dropped, they end and let go of all that is held.
pub(crate) struct Links {
    pub(crate) events: Receiver<WinwingEvent>,
    pub(crate) telemetry: Telemetry,
    pub(crate) uex: Receiver<feed::Update>,
    /// Tells the threads of the panels to end.
    stop: Arc<AtomicBool>,
    /// Those that end with the program: the ones of the panels and the one of the game. The
    /// one of the prices holds nothing, and can sleep for half an hour.
    threads: Vec<JoinHandle<()>>,
    /// Keeps the device of vJoy for as long as the program runs, with or without panels. It
    /// is given back once the threads have let go of it too.
    _vjoy: VJoyHandle,
}

impl Links {
    /// Starts them all, and adds the panels that there are to `panels`.
    pub(crate) fn start(panels: &mut Panels, snapshots: &FastPathSnapshots) -> Self {
        let vjoy = VJoyHandle::acquire();
        let (telemetry, game) = telemetry::start();
        let uex = uex::start();
        let outputs = GameOutputs { vjoy: vjoy.clone(), telemetry: telemetry.handle() };
        let stop = Arc::new(AtomicBool::new(false));
        let (events, mut threads) =
            winwing::start(panels, outputs, snapshots.clone(), stop.clone());
        threads.push(game);
        Self { events, telemetry, uex, stop, threads, _vjoy: vjoy }
    }
}

impl Drop for Links {
    fn drop(&mut self) {
        // The game first. A hold can't come to its end while the panels take their time.
        self.telemetry.close();
        self.stop.store(true, Ordering::Relaxed);
        let start = Instant::now();
        for thread in self.threads.drain(..) {
            let name = thread.thread().name().unwrap_or("without a name").to_string();
            while !thread.is_finished() && start.elapsed() < PATIENCE {
                thread::sleep(Duration::from_millis(5));
            }
            if !thread.is_finished() {
                warn!("The thread {name} doesn't end, so what it holds may stay held.");
            } else if thread.join().is_err() {
                warn!("The thread {name} had failed before.");
            } else {
                info!("The thread {name} has ended.");
            }
        }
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
        let (stop, threads) = (Arc::default(), Vec::new());
        let vjoy = VJoyHandle::unavailable();
        let links = Self { events, telemetry, uex, stop, threads, _vjoy: vjoy };
        (links, Ends { presses, prices, game, answers })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::{Bench, Part};
    use crate::buttons::{ButtonKind, Face, GameAction, Press};
    use crate::f16::formats::Formats;
    use crate::f16::{CurrentPage, Page, PageId, PageRegistry};
    use crate::telemetry::{Command, TelemetryHandle};
    use crate::winwing::{WinwingDeviceId, rehearsal};

    const DESTRUCT: GameAction = GameAction {
        name: "v_self_destruct",
        press: Press::Confirm {
            hold: Duration::from_secs(60),
            tap: Some("v_tap"),
            tap_within: None,
            alone: false,
        },
    };

    /// Two panels with a page of a button for vJoy and one that takes a hold, in use as
    /// `script` says.
    fn played(
        script: &str,
    ) -> (Links, Receiver<(u32, bool)>, tokio::sync::mpsc::UnboundedReceiver<Command>) {
        const PAGE: PageId = PageId("page");
        let vjoy = ButtonKind::VJoy { label: "V".into(), vbutton: 7 };
        let hold = ButtonKind::Live(|_| {
            let label = "HOLD".into();
            let action = Some(DESTRUCT);
            Some(Face { label, highlighted: false, action, goes_to: None, caption: None })
        });
        let mut registry = PageRegistry::default();
        registry.register(PAGE, Page::new().with(0, vjoy).with(1, hold));
        let mut app = Bench::new(registry, &[Part::Snapshots]);
        let mut panels = Panels::default();
        let scripts = rehearsal::read_scripts(script).unwrap();
        for i in 0..scripts.len() {
            let path = format!("rehearsal {i}");
            let panel = app.add_panel(WinwingDeviceId { vendor_id: 0x4098, product_id: 0, path });
            let page = CurrentPage::Registered(PAGE);
            app.add_mfd(i as u32 + 1, page, Page::new(), Formats::default(), Some(panel));
        }
        app.at(0);
        let (vjoy, sets) = VJoyHandle::recording();
        let (handle, commands) = TelemetryHandle::recording();
        let outputs = GameOutputs { vjoy: vjoy.clone(), telemetry: handle.clone() };
        let stop = Arc::new(AtomicBool::new(false));
        let (events, threads) =
            winwing::rehearse(scripts, &mut panels, outputs, app.snapshots().clone(), stop.clone());
        let (telemetry, ..) = telemetry::tests::connection_with(handle);
        let (_, uex) = unbounded();
        (Links { events, telemetry, uex, stop, threads, _vjoy: vjoy }, sets, commands)
    }

    #[test]
    fn closing_lets_go_of_all_that_is_held_and_ends_the_threads() {
        let script = "0 0 down 8\n0 0 down 10\n0 1 down 8\n0 1 down 10\n99 0 up 8\n99 1 up 10";
        let (links, sets, mut commands) = played(script);
        for _ in 0..4 {
            links.events.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        assert_eq!([sets.recv().unwrap(), sets.recv().unwrap()], [(7, true); 2]);
        let mut presses = Vec::new();
        for _ in 0..2 {
            let Ok(Command::Press(id, DESTRUCT)) = commands.try_recv() else { panic!("no hold") };
            presses.push(id);
        }

        let start = Instant::now();
        let events = links.events.clone();
        drop(links);
        assert!(start.elapsed() < PATIENCE, "{:?}", start.elapsed());
        // Not one of the threads is left, and nobody holds the device any more.
        assert_eq!(sets.iter().collect::<Vec<_>>(), [(7, false); 2]);
        assert_eq!(events.iter().count(), 0, "letting go is not a press");
        assert_eq!(commands.try_recv(), Ok(Command::Close), "the game is the first to know");
        let mut ends = Vec::new();
        while let Ok(command) = commands.try_recv() {
            let Command::Release { id, tap: false } = command else { panic!("{command:?}") };
            ends.push(id);
        }
        presses.sort_by_key(|id| ends.iter().position(|end| end == id));
        assert_eq!(ends, presses);
        assert!(commands.is_closed());
    }

    /// Windows ends a program that takes too long to close.
    #[test]
    fn a_thread_that_hangs_does_not_keep_the_program_open() {
        let (mut links, _) = Links::loose();
        links.threads.push(thread::spawn(|| thread::sleep(PATIENCE * 10)));
        links.threads.push(thread::spawn(|| panic!("a thread that fails, on purpose")));
        let start = Instant::now();
        drop(links);
        assert!((PATIENCE..PATIENCE * 2).contains(&start.elapsed()), "{:?}", start.elapsed());
    }
}
