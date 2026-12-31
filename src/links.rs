//! The threads that the program has running beside it: one for each panel, one for the
//! game, one for the prices, and one for the icon beside the clock.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
#[cfg(test)]
use crossbeam_channel::{Sender, unbounded};
#[cfg(test)]
use tokio::sync::{mpsc::UnboundedReceiver, watch};
use tracing::{info, warn};

use crate::settings::Store;
#[cfg(test)]
use crate::ship::ShipState;
#[cfg(test)]
use crate::telemetry::{Command, ConfirmResult, TelemetryHandle};
use crate::telemetry::{self, Telemetry};
use crate::tray::{self, Tray};
use crate::uex::{self, feed};
use crate::vjoy::VJoyHandle;
use crate::winwing::{self, FastPathSnapshots, GameOutputs, Panels, Started, WinwingEvent};

/// How long the threads get to end. There is only so much time after the console was closed.
const PATIENCE: Duration = Duration::from_secs(1);

/// What the threads send. When this is dropped, they end and let go of all that is held.
pub(crate) struct Links {
    pub(crate) events: Receiver<WinwingEvent>,
    pub(crate) telemetry: Telemetry,
    pub(crate) uex: Receiver<feed::Update>,
    pub(crate) tray: Tray,
    /// Tells the threads of the panels to end.
    stop: Arc<AtomicBool>,
    /// Those that end with the program: the ones of the panels, the one of the game and the one
    /// of the icon. The one of the prices holds nothing, and can sleep for half an hour.
    threads: Vec<JoinHandle<()>>,
    /// Keeps the device of vJoy for as long as the program runs, with or without panels. It
    /// is given back once the threads have let go of it too.
    _vjoy: VJoyHandle,
}

impl Links {
    /// Starts them all, and adds the panels that there are to `panels`.
    pub(crate) fn start(panels: &mut Panels, snapshots: &FastPathSnapshots) -> Self {
        let store = Store::of_this_person();
        store.take_over();
        let game = telemetry::start(store.follow(|keys| keys.passphrase));
        let uex = uex::start(store.follow(|keys| keys.uex));
        let mut links = Self::with(VJoyHandle::acquire(), game, uex, |outputs, stop| {
            winwing::start(panels, outputs, snapshots.clone(), stop)
        });
        // The last one, as nothing is held there.
        let (tray, thread) = tray::start(store);
        links.tray = tray;
        links.threads.extend(thread);
        links
    }

    /// With these ways out to the game. `start_panels` gets them too, as the panels send to
    /// the game themselves.
    fn with(
        vjoy: VJoyHandle,
        (telemetry, game): (Telemetry, JoinHandle<()>),
        uex: Receiver<feed::Update>,
        start_panels: impl FnOnce(GameOutputs, Arc<AtomicBool>) -> Started,
    ) -> Self {
        let outputs = GameOutputs { vjoy: vjoy.clone(), telemetry: telemetry.handle() };
        let stop = Arc::new(AtomicBool::new(false));
        let (events, mut threads) = start_panels(outputs, stop.clone());
        threads.push(game);
        Self { events, telemetry, uex, tray: Tray::default(), stop, threads, _vjoy: vjoy }
    }
}

impl Drop for Links {
    fn drop(&mut self) {
        // The game first. A hold can't come to its end while the panels take their time.
        self.telemetry.close();
        self.stop.store(true, Ordering::Relaxed);
        self.tray.close();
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
        let tray = Tray::default();
        let links = Self { events, telemetry, uex, tray, stop, threads, _vjoy: vjoy };
        (links, Ends { presses, prices, game, answers })
    }

    /// Starts a thread for each panel of a rehearsal, as [`start`](Self::start) does it for
    /// real ones. What they send to vJoy and to the game goes to the test.
    pub(crate) fn rehearsed(
        script: &str,
        panels: &mut Panels,
        snapshots: &FastPathSnapshots,
    ) -> (Self, Receiver<(u32, bool)>, UnboundedReceiver<Command>) {
        let (vjoy, sets) = VJoyHandle::recording();
        let (handle, commands) = TelemetryHandle::recording();
        let (telemetry, ..) = telemetry::tests::connection_with(handle);
        let game = (telemetry, thread::spawn(|| ()));
        let scripts = winwing::rehearsal::read_scripts(script).unwrap();
        let links = Self::with(vjoy, game, unbounded().1, |outputs, stop| {
            winwing::rehearse(scripts, panels, outputs, snapshots.clone(), stop)
        });
        (links, sets, commands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::{Bench, Part};
    use crate::buttons::{ButtonKind, Face, GameAction, Press};
    use crate::f16::formats::Formats;
    use crate::f16::{CurrentPage, Page, PageId, PageRegistry};
    use crate::winwing::WinwingDeviceId;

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
    fn played(script: &str) -> (Links, Receiver<(u32, bool)>, UnboundedReceiver<Command>) {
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
        for i in 0..2 {
            let path = format!("rehearsal {i}");
            let panel = app.add_panel(WinwingDeviceId { vendor_id: 0x4098, product_id: 0, path });
            let page = CurrentPage::Registered(PAGE);
            app.add_mfd(i + 1, page, Page::new(), Formats::default(), Some(panel));
        }
        app.at(0);
        Links::rehearsed(script, &mut Panels::default(), app.snapshots())
    }

    #[test]
    fn closing_lets_go_of_all_that_is_held_and_ends_the_threads() {
        let script = "0 0 down 8\n0 0 down 10\n0 1 down 8\n0 1 down 10\n99 0 up 8\n99 1 up 10";
        let (links, sets, mut commands) = played(script);
        for _ in 0..4 {
            links.events.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        let set = || sets.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!([set(), set()], [(7, true); 2]);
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

    /// A thread looks now and then whether the program closes. That holds up no press.
    #[test]
    fn a_press_goes_to_the_game_as_soon_as_it_comes() {
        let at = [0.03, 0.17, 0.35, 0.36, 0.49, 0.6];
        let script: String =
            at.iter().map(|at| format!("{at} 0 down 10\n{at} 0 up 10\n")).collect();
        // How much later the slowest press went out than the fastest one. When the script began
        // isn't known here, as a busy computer takes a while for all that comes before.
        let spread = || {
            let start = Instant::now();
            let (links, _, _commands) = played(&script);
            let late = at.map(|at| {
                let mut sent = None;
                for _ in 0..2 {
                    let event = links.events.recv_timeout(Duration::from_secs(5)).unwrap();
                    let WinwingEvent::Button(event) = event else { panic!("it is there") };
                    sent = sent.or(event.sent);
                }
                (sent.unwrap().at - start).as_secs_f64() - at
            });
            late.iter().copied().fold(0.0, f64::max) - late.iter().copied().fold(f64::MAX, f64::min)
        };
        // A busy computer can also hold up a single press, but not each time.
        let spreads: Vec<_> = (0..5).map(|_| spread()).collect();
        let most = winwing::TURN.as_secs_f64() / 4.0;
        assert!(spreads.iter().any(|spread| *spread < most), "{spreads:?}");
    }

    /// Windows ends a program that takes too long to close.
    #[test]
    fn threads_that_hang_do_not_keep_the_program_open() {
        let (mut links, _) = Links::loose();
        for _ in 0..3 {
            links.threads.push(thread::spawn(|| thread::sleep(PATIENCE * 10)));
        }
        links.threads.push(thread::spawn(|| panic!("a thread that fails, on purpose")));
        let start = Instant::now();
        drop(links);
        assert!((PATIENCE..PATIENCE * 2).contains(&start.elapsed()), "{:?}", start.elapsed());
    }

    /// The windows close first and the device of vJoy comes last, and both take a moment too.
    #[test]
    fn closing_takes_less_time_than_windows_gives() {
        let windows = Duration::from_secs(5);
        assert!(PATIENCE * 2 <= crate::console::TIME_TO_CLOSE);
        assert!(crate::console::TIME_TO_CLOSE < windows);
    }
}
