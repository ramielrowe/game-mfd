//! A long session with two MFDs, to notice if anything about it changes: from the reports
//! of the panels to the commands for the game and the pictures.
//!
//! Each line of `session.txt` is a tenth of a second. Before the bar is what happens, and
//! after it all that came of it:
//!
//! | Before the bar | |
//! |---|---|
//! | `start=Modern` | the app starts in this design |
//! | `0v49`, `0^49` | on the panel of the first MFD, the button 49 goes down, or up |
//! | `1x` | the second panel is unplugged |
//! | `ship=Mining` | the sample ship in this seat mode. `none` is no connection |
//! | `warnings`, `faults` | the ship gets them |
//! | `prices`, `buyers`, `limited` | new prices, others, or a pause that UEX asks for |
//!
//! | After the bar | |
//! |---|---|
//! | `0:nav_ops/1f2e3d4c` | the first MFD has another page or picture, which is this number |
//! | `0=5a6b7c8d` | its buttons send something else, or rest at other times |
//! | `+v_lights` | the game gets a press |
//! | `-tap`, `-cancel` | and its end |
//! | `EXIT` | the app closes. The session goes on all the same |
//!
//! What happens was made up at random, once. Whoever changes something on purpose writes
//! down anew what comes of it, with
//!
//! ```sh
//! KEEP=1 cargo test --lib a_long_session
//! ```

use std::fmt::Write;
use std::path::Path;

use tokio::sync::mpsc::UnboundedReceiver;

use super::*;
use crate::canvas::Canvas;
use crate::design::{draw_pictures, tests::ALL_READY};
use crate::f16::{InitPage, formats::Formats};
use crate::input::{ClaimedJoysticks, handle_mfd_input, update_prompts};
use crate::mfd_window::{MfdWindow, init_page_for};
use crate::modern::kept::hash;
use crate::samples;
use crate::ship::{SeatMode, ShipState};
use crate::telemetry::{Command, ConfirmResult, Outcome};
use crate::uex::{Failure, UexData, UexStatus};

/// So much time goes by in a line.
const STEP: Duration = Duration::from_millis(100);

/// The panel of one MFD, as its read thread has it.
struct Played {
    panel: Panel,
    id: WinwingDeviceId,
    report: [u8; 8],
}

struct Session {
    app: App,
    windows: [Entity; 2],
    panels: [Played; 2],
    outputs: GameOutputs,
    commands: UnboundedReceiver<Command>,
    events: Sender<WinwingEvent>,
    /// The session has a clock of its own, which begins here.
    start: Instant,
    now: Duration,
    /// When each press was that is still down, and for a hold, when it will be over.
    pressed: HashMap<PressId, Duration>,
    holds: Vec<(PressId, Duration)>,
    /// For each MFD, its page and picture, and what its buttons send, as last told.
    told: [[String; 2]; 2],
    left: [Option<Instant>; 2],
}

impl Session {
    fn new(design: Design) -> Self {
        let mut registry = PageRegistry::default();
        f16::builtin::register_all(&mut registry);
        let (events, rx) = unbounded();
        let mut app = App::new();
        app.insert_resource(registry)
            .insert_resource(design)
            .insert_resource(Designs::of(ALL_READY))
            .insert_resource(WinwingChannel(rx))
            .insert_resource(samples::prices())
            .init_resource::<FastPathSnapshots>()
            .init_resource::<ClaimedJoysticks>()
            .init_resource::<Ship>()
            .init_resource::<Time<Real>>()
            .add_event::<MfdInput>()
            .add_event::<ConfirmResult>()
            .add_event::<AppExit>()
            .add_systems(
                Update,
                (
                    drain_winwing_events,
                    update_prompts,
                    handle_mfd_input,
                    update_fast_path_snapshots,
                    crate::trade::fill_lists,
                    draw_pictures,
                )
                    .chain(),
            );
        app.world_mut().resource_mut::<Ship>().0 = samples::ship(SeatMode::Flight);
        let mut map = HashMap::new();
        let panels = [0, 1].map(|i| {
            let id = WinwingDeviceId { vendor_id: 1, product_id: 2, path: format!("{i}") };
            map.insert(id.clone(), app.world_mut().spawn(Name::new(format!("{i}"))).id());
            Played { panel: Panel::default(), id, report: [BUTTON_REPORT_ID, 0, 0, 0, 0, 0, 0, 0] }
        });
        app.insert_resource(WinwingEntities { map });
        let windows = [1, 2].map(|index| {
            let init = InitPage(init_page_for(index));
            let row = Formats::at_start(index, 2);
            app.world_mut().spawn((MfdWindow { index }, CurrentPage::Init, init, row)).id()
        });
        let (telemetry, commands) = TelemetryHandle::recording();
        let mut session = Self {
            app,
            windows,
            panels,
            outputs: GameOutputs { vjoy: VJoyHandle::unavailable(), telemetry },
            commands,
            events,
            start: Instant::now(),
            now: Duration::ZERO,
            pressed: HashMap::new(),
            holds: Vec::new(),
            told: Default::default(),
            left: [None; 2],
        };
        for i in [0, 1] {
            session.report(i);
        }
        session
    }

    fn snapshots(&self) -> &FastPathSnapshots {
        self.app.world().resource()
    }

    fn ship(&mut self) -> &mut ShipState {
        &mut self.app.world_mut().resource_mut::<Ship>().into_inner().0
    }

    /// Whether the app was told to close in the last frame.
    fn closed(&mut self) -> bool {
        self.app.world_mut().resource_mut::<Events<AppExit>>().drain().count() > 0
    }

    fn page(&self, mfd: usize) -> CurrentPage {
        *self.app.world().get(self.windows[mfd]).unwrap()
    }

    fn picture(&self, mfd: usize) -> &crate::canvas::Picture {
        &self.app.world().get::<Canvas>(self.windows[mfd]).unwrap().0
    }

    /// One frame of the app, with what the game has to say.
    fn frame(&mut self, answers: Vec<ConfirmResult>) {
        let mut time = Time::<Real>::default();
        time.advance_to(self.now);
        self.app.insert_resource(time);
        self.app.world_mut().send_event_batch(answers);
        self.app.update();
    }

    fn set_prices(&mut self, uex: UexData) {
        self.app.insert_resource(uex);
    }

    /// Reads the panel of an MFD.
    fn report(&mut self, mfd: usize) {
        let now = self.start + self.now;
        let snapshots = self.app.world().resource::<FastPathSnapshots>();
        let Played { panel, id, report } = &mut self.panels[mfd];
        // How long a button was down is judged by the real clock. A little less than it
        // was, so that it makes no difference how fast the test runs.
        for down in panel.down.0.values_mut() {
            if let Down::Action(sent) = down {
                let held = self.now - self.pressed[&sent.press];
                sent.at = Instant::now() - held.saturating_sub(STEP / 2);
            }
        }
        for mut event in panel.report(id, report, now, &self.outputs, snapshots) {
            if let Some(sent) = &mut event.sent {
                self.pressed.insert(sent.press, self.now);
                // The app takes it for a press of this frame.
                sent.at += Duration::from_secs(3600);
            }
            self.events.send(WinwingEvent::Button(event)).unwrap();
        }
    }

    fn happens(&mut self, what: &str) {
        let modes = [
            SeatMode::Flight, SeatMode::Guns, SeatMode::Scan, SeatMode::Mining, SeatMode::Quantum,
            SeatMode::Salvage,
        ];
        if let Some(mode) = what.strip_prefix("ship=") {
            let mode = modes.into_iter().find(|it| format!("{it:?}") == mode);
            *self.ship() = mode.map_or(ShipState::default(), samples::ship);
            return;
        }
        match what {
            "warnings" if self.ship().linked => return samples::all_warnings(self.ship()),
            "faults" if self.ship().linked => return samples::faults(self.ship()),
            "warnings" | "faults" => return,
            "prices" => return self.set_prices(samples::prices()),
            "buyers" => {
                let mut uex = samples::prices();
                samples::buyers(&mut uex, 5);
                return self.set_prices(uex);
            }
            "limited" => {
                self.app.world_mut().resource_mut::<UexData>().status =
                    UexStatus::Failed(Failure::RateLimited);
                return;
            }
            _ => {}
        }
        let (mfd, what) = what.split_at(1);
        let mfd: usize = mfd.parse().unwrap();
        if what == "x" {
            std::mem::take(&mut self.panels[mfd].panel).unplugged(&self.outputs);
            self.events.send(WinwingEvent::Gone(self.panels[mfd].id.clone())).unwrap();
            return;
        }
        let (way, raw) = what.split_at(1);
        let (down, raw) = (way == "v", raw.parse::<u8>().unwrap());
        assert!(down || way == "^", "{what}");
        let byte = &mut self.panels[mfd].report[usize::from(raw / 8)];
        *byte = *byte & !(1 << (raw % 8)) | u8::from(down) << (raw % 8);
        self.report(mfd);
    }

    /// Takes what the app has told the game. Gives the answers that are due.
    fn game(&mut self, out: &mut String) -> Vec<ConfirmResult> {
        let mut answers = Vec::new();
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::Press(press, action) => {
                    write!(out, " +{}", action.name).unwrap();
                    if let Press::Confirm { hold, .. } = action.press {
                        self.holds.push((press, self.now + hold));
                    }
                }
                Command::Release { id, tap } => {
                    out.push_str(if tap { " -tap" } else { " -cancel" });
                    if let Some(at) = self.holds.iter().position(|(press, _)| *press == id) {
                        self.holds.remove(at);
                        answers.push(ConfirmResult { press: id, outcome: Outcome::Cancelled });
                    }
                }
            }
        }
        for (press, _) in self.holds.extract_if(.., |(_, over)| *over <= self.now) {
            let outcomes =
                [Outcome::Accepted, Outcome::Refused, Outcome::NoAnswer, Outcome::NotConnected];
            let outcome = outcomes[hash(&format!("{press:?}")) as usize % outcomes.len()];
            answers.push(ConfirmResult { press, outcome });
        }
        answers
    }

    /// A tenth of a second goes by. Gives what has changed.
    fn step(&mut self) -> String {
        let mut out = String::new();
        self.now += STEP;
        let answers = self.game(&mut out);
        self.frame(answers);
        for mfd in [0, 1] {
            let page = match self.page(mfd) {
                CurrentPage::Init => "init",
                CurrentPage::Registered(page) => page.0.trim_start_matches("star_citizen_"),
            };
            let shown = format!("{page}/{:08x}", hash(&format!("{:?}", self.picture(mfd))) as u32);
            let slots = self.slots(mfd);
            for (now, told, mark) in [(shown, 0, ':'), (slots, 1, '=')] {
                if self.told[mfd][told] != now {
                    write!(out, " {mfd}{mark}{now}").unwrap();
                    self.told[mfd][told] = now;
                }
            }
        }
        if self.closed() {
            out.push_str(" EXIT");
        }
        out
    }

    /// What the buttons of an MFD send, in a number. If it has just left a page after which
    /// they rest, that is put on the clock of the session.
    fn slots(&mut self, mfd: usize) -> String {
        let now = self.start + self.now;
        let snapshots = self.snapshots().clone();
        let mut map = snapshots.map.write().unwrap();
        let Some(device) = map.get_mut(&self.panels[mfd].id) else { return "nothing".into() };
        if device.left != self.left[mfd] {
            (device.left, self.left[mfd]) = (Some(now), Some(now));
        }
        let mut all: Vec<_> = device.slots.outputs.iter().map(|it| format!("{it:?}")).collect();
        all.sort();
        let mut rests: Vec<_> = device.slots.rests.iter().collect();
        rests.sort();
        let all = format!("{all:?} {rests:?} {}", device.slots.rest_after);
        format!("{:08x}", hash(&all) as u32)
    }
}

#[test]
fn a_long_session_goes_as_it_was_kept() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/winwing/session.txt");
    let kept = std::fs::read_to_string(&file).unwrap().replace('\r', "");
    let keep = std::env::var_os("KEEP").is_some();
    let mut session = None;
    let mut now = String::new();
    for (i, line) in kept.lines().enumerate() {
        let (happens, _) = line.split_once('|').unwrap();
        for what in happens.split_whitespace() {
            if let Some(name) = what.strip_prefix("start=") {
                let design = ALL_READY.iter().find(|design| design.name() == name).unwrap();
                session = Some(Session::new(*design));
            } else {
                session.as_mut().unwrap().happens(what);
            }
        }
        let comes = session.as_mut().unwrap().step();
        let line_now = format!("{happens}|{comes}");
        assert!(
            keep || line_now == line,
            "line {} of session.txt says otherwise. If this is meant, see session.rs.\n\
             - {line}\n+ {line_now}",
            i + 1,
        );
        writeln!(now, "{line_now}").unwrap();
    }
    if keep {
        std::fs::write(&file, now).unwrap();
    }
}
