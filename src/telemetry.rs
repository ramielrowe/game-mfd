//! Star Citizen game-telemetry client, built on CIG's official SDK crates.
//!
//! The game hosts a local gRPC service (off by default) that accepts named game
//! actions and streams ship state. [`ButtonKind::GameAction`] buttons go through
//! here instead of vJoy, so they need no in-game keybind. The service has no
//! actions for some controls (targeting, power max, seat exit, ...); those stay
//! on [`crate::vjoy`].
//!
//! One background thread owns a tokio runtime, the SDK's connection task (which
//! streams and reconnects) and the action queue. The HID threads hold a
//! [`TelemetryHandle`]; the Bevy side reads [`Ship`] and [`ConfirmResult`].
//!
//! Setup: turn on *Game Telemetry* and *Game Telemetry Actions* under Options >
//! Comms, FOIP, VR & Head Tracking, then paste the *Game Telemetry Passphrase*
//! into `sc_passphrase.txt` (see [`PASSPHRASE_FILE_CANDIDATES`]). The file is
//! re-read while running, so a regenerated passphrase needs no restart.
//!
//! CIG's licence requires the player to deliberately start every action: only a
//! physical button press may call [`TelemetryHandle::press`], never a telemetry
//! update.

use std::collections::HashMap;
use std::thread;
use std::time::Duration;

use bevy::prelude::*;
use sc_telemetry_client::{ConnectionStatus, Passphrase, stream, trigger_game_action};
use sc_telemetry_proto::v1::{TelemetryStreamResponse, TriggerGameActionStatus};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior};
use tracing::{debug, info, warn};

use crate::buttons::{ButtonKind, GameAction, Press};
use crate::pages::PageRegistry;
use crate::ship::ShipState;

/// The game's default telemetry address.
const GAME_ADDR: &str = "127.0.0.1:2942";

/// Where the passphrase is read from — same search order as `uexkeys.txt`.
const PASSPHRASE_FILE_CANDIDATES: &[&str] = &["sc_passphrase.txt", "../sc_passphrase.txt"];

/// How often the passphrase file is checked for a change.
const PASSPHRASE_POLL: Duration = Duration::from_secs(2);

/// Length of each hold sent for a [`Press::Repeat`] action. The API can't end a
/// hold early, so this is also the most it can overrun the player's release.
const REPEAT_HOLD_MS: u32 = 250;

/// Pause between the holds of a [`Press::Repeat`] action. Longer than the hold,
/// since the game refuses an action whose last hold is still running.
const REPEAT_EVERY: Duration = Duration::from_millis(300);

/// A [`Press::Repeat`] stops here even if no release arrives.
const REPEAT_LIMIT: Duration = Duration::from_secs(10);

/// With no new frame for this long, the ship state is unknown rather than old.
const STALE_AFTER: Duration = Duration::from_secs(5);

/// Shortest time between redraws caused only by a changed figure, such as speed.
/// A changed button state is never delayed.
const READOUT_INTERVAL: Duration = Duration::from_millis(200);

enum Command {
    Press(GameAction),
    Release(GameAction),
}

/// Cheaply-cloneable, thread-safe handle for triggering game actions. The
/// WinWing HID read threads each hold one, like `VJoyHandle`.
#[derive(Clone)]
pub struct TelemetryHandle {
    commands: mpsc::UnboundedSender<Command>,
}

impl TelemetryHandle {
    /// Reports a physical press; [`Press`] decides when the action is sent.
    /// Never blocks.
    pub fn press(&self, action: GameAction) {
        let _ = self.commands.send(Command::Press(action));
    }

    /// Reports the matching release, which ends a [`Press::Repeat`] and cancels
    /// an unfinished [`Press::Confirm`].
    pub fn release(&self, action: GameAction) {
        let _ = self.commands.send(Command::Release(action));
    }
}

/// Bevy resource exposing the telemetry connection. Always present; while the
/// game is unreachable, presses are dropped with a logged reason.
#[derive(Resource)]
pub struct Telemetry {
    handle: TelemetryHandle,
    ship: watch::Receiver<ShipState>,
    results: crossbeam_channel::Receiver<ConfirmResult>,
}

/// The ship state the pages currently show.
#[derive(Resource, Debug, Default)]
pub struct Ship(pub ShipState);

/// What became of a completed [`Press::Confirm`] hold.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmResult {
    pub action: &'static str,
    /// The game accepted the command. It doesn't say whether the ship obeyed.
    pub accepted: bool,
}

impl Telemetry {
    /// A cloneable handle for threads outside the Bevy schedule.
    pub fn handle(&self) -> TelemetryHandle {
        self.handle.clone()
    }
}

/// Starts the telemetry thread and inserts the [`Telemetry`] resource.
pub struct TelemetryPlugin;

impl Plugin for TelemetryPlugin {
    fn build(&self, app: &mut App) {
        let (commands, command_rx) = mpsc::unbounded_channel();
        let (ship_tx, ship) = watch::channel(ShipState::default());
        let (results_tx, results) = crossbeam_channel::unbounded();
        thread::Builder::new()
            .name("sc-telemetry".into())
            .spawn(move || {
                match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                    Ok(rt) => rt.block_on(run(GAME_ADDR, read_passphrase, command_rx, ship_tx, results_tx)),
                    Err(e) => warn!("SC telemetry: runtime failed to start: {e}"),
                }
            })
            .expect("spawn sc-telemetry thread");
        app.insert_resource(Telemetry { handle: TelemetryHandle { commands }, ship, results })
            .init_resource::<Ship>()
            .add_event::<ConfirmResult>();
    }
}

/// Brings [`Ship`] up to date and forwards [`ConfirmResult`]s. `Ship` is marked
/// changed (and so redrawn) only when there is something new to show.
pub fn update_ship(
    telemetry: Res<Telemetry>,
    time: Res<Time<Real>>,
    mut ship: ResMut<Ship>,
    mut results: EventWriter<ConfirmResult>,
    mut last_readout: Local<Duration>,
) {
    results.write_batch(telemetry.results.try_iter());

    let latest = telemetry.ship.borrow();
    if *latest == ship.0 {
        return;
    }
    let due = time.elapsed().saturating_sub(*last_readout) >= READOUT_INTERVAL;
    if due || latest.controls != ship.0.controls {
        *last_readout = time.elapsed();
        ship.0 = latest.clone();
    }
}

/// Lights every indicator button from the live ship state.
pub fn update_indicators(ship: Res<Ship>, mut registry: ResMut<PageRegistry>) {
    if !ship.is_changed() {
        return;
    }
    for page in registry.pages_mut() {
        for button in page.buttons.values_mut() {
            if let ButtonKind::GameAction { indicator: Some(indicator), lit, .. } = button {
                *lit = indicator.is_lit(&ship.0.controls);
            }
        }
    }
}

/// First non-empty passphrase file's first line, if any.
fn read_passphrase() -> Option<String> {
    PASSPHRASE_FILE_CANDIDATES.iter().find_map(|path| {
        let contents = std::fs::read_to_string(path).ok()?;
        let line = contents.lines().next()?.trim();
        (!line.is_empty()).then(|| line.to_string())
    })
}

/// One SDK connection task, for one passphrase.
struct Session {
    task: stream::GameTask,
    receivers: stream::Receivers,
}

impl Session {
    fn open(
        addr: &str,
        passphrase: &str,
        after_rejection: bool,
        ship: &watch::Sender<ShipState>,
    ) -> Option<Self> {
        let passphrase = match Passphrase::parse(passphrase) {
            Ok(passphrase) => passphrase,
            Err(e) => {
                warn!("SC telemetry: unusable passphrase file: {e}");
                return None;
            }
        };
        let (senders, receivers) = stream::channels();
        let dial = stream::Dial {
            addr: addr.to_string(),
            passphrase,
            after_rejection,
            fast_until: None,
        };
        let task = stream::spawn(dial, senders);
        tokio::spawn(watch_ship(receivers.frames.clone(), ship.clone()));
        Some(Self { task, receivers })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Dropping the SDK's `GameTask` alone would leave it running.
        self.task.abort();
    }
}

/// The telemetry thread's main loop: keeps a session open for the current
/// passphrase and turns button presses into game actions. Ends when every
/// [`TelemetryHandle`] is gone.
async fn run(
    addr: &str,
    passphrase_source: impl Fn() -> Option<String>,
    mut commands: mpsc::UnboundedReceiver<Command>,
    ship: watch::Sender<ShipState>,
    results: crossbeam_channel::Sender<ConfirmResult>,
) {
    let mut poll = tokio::time::interval(PASSPHRASE_POLL);
    poll.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut passphrase: Option<String> = None;
    let mut session: Option<Session> = None;
    // Tasks that a release must stop, by action name.
    let mut held: HashMap<&'static str, JoinHandle<()>> = HashMap::new();

    if passphrase_source().is_none() {
        info!("SC telemetry: no sc_passphrase.txt found — game-action buttons disabled.");
    }

    loop {
        tokio::select! {
            _ = poll.tick() => {
                let latest = passphrase_source();
                if latest == passphrase {
                    continue;
                }
                let rejected = session.as_ref().is_some_and(|s| {
                    *s.receivers.status.borrow() == ConnectionStatus::Unauthenticated
                });
                session = latest.as_deref().and_then(|p| Session::open(addr, p, rejected, &ship));
                passphrase = latest;
            }
            command = commands.recv() => match command {
                None => return,
                Some(Command::Press(action)) => {
                    let Some(receivers) = session.as_ref().map(|s| s.receivers.clone()) else {
                        warn!("SC telemetry: {} dropped — no passphrase set.", action.name);
                        if let Press::Confirm { .. } = action.press {
                            let _ = results.send(ConfirmResult { action: action.name, accepted: false });
                        }
                        continue;
                    };
                    // Each is spawned, so a slow reply never delays the next press.
                    let task = match action.press {
                        Press::Tap => {
                            tokio::spawn(trigger(receivers, action.name, None));
                            continue;
                        }
                        Press::Confirm { hold, .. } => {
                            let results = results.clone();
                            tokio::spawn(async move {
                                tokio::time::sleep(hold).await;
                                // Its own task: a release now must not cut the call short.
                                tokio::spawn(async move {
                                    let accepted = trigger(receivers, action.name, None).await;
                                    let _ = results.send(ConfirmResult { action: action.name, accepted });
                                });
                            })
                        }
                        Press::Repeat => tokio::spawn(repeat(receivers, action.name)),
                    };
                    if let Some(previous) = held.insert(action.name, task) {
                        previous.abort();
                    }
                }
                Some(Command::Release(action)) => {
                    let Some(task) = held.remove(action.name) else { continue };
                    let finished = task.is_finished();
                    task.abort();
                    if let Press::Confirm { tap: Some(tap), .. } = action.press
                        && !finished
                        && let Some(session) = &session
                    {
                        tokio::spawn(trigger(session.receivers.clone(), tap, None));
                    }
                }
            }
        }
    }
}

/// Keeps `name` held in the game until aborted by the player's release. Every
/// hold it sends is short and starts while the button is physically down.
async fn repeat(receivers: stream::Receivers, name: &'static str) {
    let stop = Instant::now() + REPEAT_LIMIT;
    let mut tick = tokio::time::interval(REPEAT_EVERY);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    while Instant::now() < stop {
        tick.tick().await;
        // Its own task: a release must not cut a call short. If the game stops
        // accepting, give up rather than keep asking.
        let sent = tokio::spawn(trigger(receivers.clone(), name, Some(REPEAT_HOLD_MS)));
        if !sent.await.unwrap_or(false) {
            return;
        }
    }
}

/// Sends one action to the game. A press while disconnected is dropped, never
/// queued: firing it on a later reconnect would surprise the player.
/// Returns whether the game accepted it.
async fn trigger(receivers: stream::Receivers, name: &'static str, hold_ms: Option<u32>) -> bool {
    let link = receivers.channel.borrow().clone();
    let Some(link) = link else {
        warn!("SC telemetry: {name} dropped — not connected to the game.");
        return false;
    };
    match trigger_game_action(&link, name, hold_ms).await {
        Ok(TriggerGameActionStatus::Ok) => {
            debug!("SC telemetry: {name} triggered");
            return true;
        }
        Ok(TriggerGameActionStatus::Failed) => {
            warn!("SC telemetry: {name} failed — is Game Telemetry Actions on in the options?");
        }
        Ok(status) => warn!("SC telemetry: {name} refused: {}", status.as_str_name()),
        Err(e) => warn!("SC telemetry: {name} not sent: {e}"),
    }
    false
}

/// Publishes [`ShipState`] from the frame stream until the session ends.
///
/// The server re-sends its newest frame when the game stops producing them, so
/// freshness is judged by the frame's sequence number, not by arrival.
async fn watch_ship(mut frames: stream::FrameReceiver, ship: watch::Sender<ShipState>) {
    let publish = |next: ShipState| {
        ship.send_if_modified(|current| {
            let changed = *current != next;
            *current = next;
            changed
        });
    };
    let mut sequence = None;
    let mut stale_at: Option<Instant> = None;
    loop {
        let changed = match stale_at {
            Some(at) => tokio::time::timeout_at(at, frames.changed()).await,
            None => Ok(frames.changed().await),
        };
        match changed {
            Ok(Ok(())) => {
                let (latest, state) = match frames.borrow_and_update().as_ref() {
                    Some(frame) => {
                        (frame.header.as_ref().map(|h| h.sequence), ShipState::from_frame(frame))
                    }
                    None => (None, ShipState::default()),
                };
                if latest.is_some() && latest == sequence {
                    // Same frame again. If it is already stale, say so: resends
                    // can arrive back-to-back and keep the timeout from firing.
                    if stale_at.is_some_and(|at| at <= Instant::now()) {
                        stale_at = None;
                        publish(ShipState::default());
                    }
                    continue;
                }
                sequence = latest;
                stale_at = latest.map(|_| Instant::now() + STALE_AFTER);
                publish(state);
            }
            Ok(Err(_)) => {
                publish(ShipState::default());
                return;
            }
            Err(_) => {
                stale_at = None;
                publish(ShipState::default());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buttons::Prompt;
    use crate::ship::Reading;
    use sc_telemetry_mock::MockServer;
    use sc_telemetry_proto::v1::{FrameHeader, WeaponsFrame, WeaponsSettings};

    const WAIT: Duration = Duration::from_secs(5);
    const LIGHTS: GameAction = GameAction::tap("v_lights");
    const HOLD: Duration = Duration::from_millis(600);

    const fn confirm(name: &'static str, tap: Option<&'static str>) -> GameAction {
        let prompt = Prompt { heading: "", title: "", let_go: "" };
        GameAction { name, press: Press::Confirm { hold: HOLD, prompt, tap } }
    }

    /// A frame where the gimbals are locked or free, or with no weapons part.
    fn frame(sequence: u64, gimbals_locked: Option<bool>) -> TelemetryStreamResponse {
        TelemetryStreamResponse {
            header: Some(FrameHeader { sequence, ..Default::default() }),
            weapons: gimbals_locked.map(|gimbals_locked| WeaponsFrame {
                settings: Some(WeaponsSettings { gimbals_locked, ..Default::default() }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// The telemetry loop, running against a mock game.
    struct Loop {
        handle: TelemetryHandle,
        ship: watch::Receiver<ShipState>,
        results: crossbeam_channel::Receiver<ConfirmResult>,
        local: tokio::task::LocalSet,
    }

    fn start(addr: String, source: impl Fn() -> Option<String> + 'static) -> Loop {
        let (commands, command_rx) = mpsc::unbounded_channel();
        let (ship_tx, ship) = watch::channel(ShipState::default());
        let (results_tx, results) = crossbeam_channel::unbounded();
        let local = tokio::task::LocalSet::new();
        local.spawn_local(async move { run(&addr, source, command_rx, ship_tx, results_tx).await });
        Loop { handle: TelemetryHandle { commands }, ship, results, local }
    }

    async fn wait_for(ship: &mut watch::Receiver<ShipState>, gimbals_locked: Reading<bool>) {
        tokio::time::timeout(WAIT, ship.wait_for(|s| s.controls.gimbals_locked == gimbals_locked))
            .await
            .unwrap_or_else(|_| panic!("gimbals_locked never became {gimbals_locked:?}"))
            .expect("the telemetry loop is running");
    }

    #[tokio::test]
    async fn a_press_triggers_the_action_and_frames_set_the_state() {
        let mock = MockServer::builder()
            .passphrase("one-two-three")
            .frames([frame(1, Some(true))])
            .start()
            .await;
        let Loop { handle, mut ship, local, .. } =
            start(mock.addr().to_string(), || Some("one-two-three".into()));
        local
            .run_until(async {
                wait_for(&mut ship, Reading::Is(true)).await;
                handle.press(LIGHTS);
                handle.release(LIGHTS);
                assert_eq!(mock.wait_for_trigger_calls(1, WAIT).await, ["v_lights"]);
            })
            .await;
    }

    #[tokio::test]
    async fn a_guarded_action_fires_only_after_the_full_hold() {
        const DESTRUCT: GameAction = confirm("v_self_destruct", None);
        let mock = MockServer::builder().frames([frame(1, Some(true))]).start().await;
        let Loop { handle, mut ship, results, local } =
            start(mock.addr().to_string(), || Some("x".into()));
        local
            .run_until(async {
                wait_for(&mut ship, Reading::Is(true)).await;

                handle.press(DESTRUCT);
                tokio::time::sleep(HOLD / 2).await;
                handle.release(DESTRUCT);
                tokio::time::sleep(HOLD).await;
                assert!(mock.counters().trigger_calls.is_empty(), "a short press must not fire");
                assert!(results.is_empty());

                handle.press(DESTRUCT);
                assert_eq!(mock.wait_for_trigger_calls(1, WAIT).await, ["v_self_destruct"]);
                tokio::time::sleep(Duration::from_millis(100)).await;
                let sent = ConfirmResult { action: "v_self_destruct", accepted: true };
                assert_eq!(results.try_iter().collect::<Vec<_>>(), [sent]);
            })
            .await;
    }

    #[tokio::test]
    async fn letting_go_early_sends_the_tap_and_a_full_hold_does_not() {
        const POWER: GameAction = confirm("v_power_set_off", Some("v_power_set_on"));
        let mock = MockServer::builder().frames([frame(1, Some(true))]).start().await;
        let Loop { handle, mut ship, local, .. } =
            start(mock.addr().to_string(), || Some("x".into()));
        local
            .run_until(async {
                wait_for(&mut ship, Reading::Is(true)).await;
                handle.press(POWER);
                tokio::time::sleep(HOLD / 4).await;
                handle.release(POWER);
                assert_eq!(mock.wait_for_trigger_calls(1, WAIT).await, ["v_power_set_on"]);

                handle.press(POWER);
                tokio::time::sleep(HOLD + Duration::from_millis(200)).await;
                handle.release(POWER);
                tokio::time::sleep(Duration::from_millis(200)).await;
                assert_eq!(mock.counters().trigger_calls, ["v_power_set_on", "v_power_set_off"]);
            })
            .await;
    }

    #[tokio::test]
    async fn a_repeating_action_is_held_until_the_release() {
        const FASTER: GameAction =
            GameAction { name: "v_ifcs_speed_limiter_up", press: Press::Repeat };
        let mock = MockServer::builder().frames([frame(1, Some(true))]).start().await;
        let Loop { handle, mut ship, local, .. } =
            start(mock.addr().to_string(), || Some("x".into()));
        local
            .run_until(async {
                wait_for(&mut ship, Reading::Is(true)).await;
                handle.press(FASTER);
                mock.wait_for_trigger_calls(3, WAIT).await;
                handle.release(FASTER);
                tokio::time::sleep(REPEAT_EVERY).await;
                let sent = mock.counters().trigger_holds;
                assert!(sent.iter().all(|hold| *hold == Some(REPEAT_HOLD_MS)), "{sent:?}");
                tokio::time::sleep(REPEAT_EVERY * 3).await;
                assert_eq!(mock.counters().trigger_holds.len(), sent.len(), "still sending");
            })
            .await;
    }

    #[tokio::test]
    async fn a_press_while_disconnected_is_not_replayed_on_connect() {
        let mock = MockServer::builder()
            .passphrase("right")
            .frames([frame(1, Some(false))])
            .start()
            .await;
        // Wrong passphrase first, then the player fixes the file.
        let passphrase = std::rc::Rc::new(std::cell::RefCell::new("wrong".to_string()));
        let source = passphrase.clone();
        let Loop { handle, mut ship, results, local } =
            start(mock.addr().to_string(), move || Some(source.borrow().clone()));
        local
            .run_until(async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                handle.press(LIGHTS);
                handle.press(confirm("v_self_destruct", None));
                tokio::time::sleep(HOLD + Duration::from_millis(100)).await;
                let refused = ConfirmResult { action: "v_self_destruct", accepted: false };
                assert_eq!(results.try_iter().collect::<Vec<_>>(), [refused]);

                *passphrase.borrow_mut() = "right".into();
                wait_for(&mut ship, Reading::Is(false)).await;
                assert!(mock.counters().trigger_calls.is_empty());
            })
            .await;
    }

    #[test]
    fn a_button_state_shows_at_once_but_figures_are_throttled() {
        let (commands, _command_rx) = mpsc::unbounded_channel();
        let (ship_tx, ship) = watch::channel(ShipState::default());
        let (_results_tx, results) = crossbeam_channel::unbounded();
        let mut app = App::new();
        app.insert_resource(Telemetry { handle: TelemetryHandle { commands }, ship, results })
            .init_resource::<Ship>()
            .init_resource::<Time<Real>>()
            .add_event::<ConfirmResult>()
            .add_systems(Update, update_ship);
        let mut step = |millis, change: &dyn Fn(&mut ShipState)| {
            ship_tx.send_modify(|s| change(s));
            let now = app.world().resource::<Time<Real>>().elapsed() + Duration::from_millis(millis);
            let mut time = Time::<Real>::default();
            time.advance_to(now);
            app.insert_resource(time);
            app.update();
            app.world().resource::<Ship>().0.clone()
        };

        assert_eq!(step(1000, &|s| s.readouts.hull = Some(90)).readouts.hull, Some(90));
        assert_eq!(step(20, &|s| s.readouts.hull = Some(80)).readouts.hull, Some(90), "too soon");
        assert_eq!(step(200, &|_| ()).readouts.hull, Some(80), "the last figure isn't lost");
        let state = step(20, &|s| s.controls.lights = Reading::Is(true));
        assert_eq!(state.controls.lights, Reading::Is(true));
    }

    #[tokio::test(start_paused = true)]
    async fn resent_or_missing_frames_go_stale() {
        let (frame_tx, frame_rx) = watch::channel(None);
        let (ship_tx, mut ship) = watch::channel(ShipState::default());
        tokio::spawn(watch_ship(frame_rx, ship_tx));

        frame_tx.send_replace(Some(frame(1, Some(true))));
        wait_for(&mut ship, Reading::Is(true)).await;

        // The same frame keeps arriving, as when the game hangs.
        let resend = async {
            loop {
                tokio::time::sleep(Duration::from_millis(50)).await;
                frame_tx.send_replace(Some(frame(1, Some(true))));
            }
        };
        let stale = async {
            let gone = ship.wait_for(|s| *s == ShipState::default());
            tokio::time::timeout(STALE_AFTER * 2, gone)
                .await
                .expect("a repeated frame must go stale")
                .expect("the watcher is running");
        };
        tokio::select! { () = resend => {}, () = stale => {} }

        frame_tx.send_replace(Some(frame(2, Some(false))));
        wait_for(&mut ship, Reading::Is(false)).await;

        // On foot: frames flow, but there is no weapons part.
        frame_tx.send_replace(Some(frame(3, None)));
        wait_for(&mut ship, Reading::Unknown).await;
    }
}
