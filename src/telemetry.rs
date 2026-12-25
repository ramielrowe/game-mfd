//! Star Citizen game-telemetry client, built on CIG's official SDK crates.
//!
//! The game hosts a local gRPC service (off by default) that accepts named game
//! actions and streams ship state. Buttons that name one go through
//! here instead of vJoy, so they need no in-game keybind. The service has no
//! actions for some controls (targeting, power max, respawning, ...); those stay
//! on [`crate::vjoy`].
//!
//! One background thread owns a tokio runtime, the SDK's connection task (which
//! streams and reconnects) and the action queue. The HID threads hold a
//! [`TelemetryHandle`]; each frame reads [`Telemetry`].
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
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use sc_telemetry_client::{ClientError, ConnectionStatus, Passphrase, stream, trigger_game_action};
use sc_telemetry_proto::v1::TriggerGameActionStatus;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior};
use tracing::{debug, info, warn};

use crate::buttons::{GameAction, Press};
use crate::ship::{Contract, ShipState, Warning};

/// The game's default telemetry address.
const GAME_ADDR: &str = "127.0.0.1:2942";

/// Where the passphrase is read from — same search order as `uexkeys.txt`.
const PASSPHRASE_FILE_CANDIDATES: &[&str] = &["sc_passphrase.txt", "../sc_passphrase.txt"];

/// How often the passphrase file is checked for a change.
const PASSPHRASE_POLL: Duration = Duration::from_secs(2);

/// Length of each hold sent for a [`Press::Repeat`] action. The API can't end a
/// hold early, so this is also the most it can overrun the player's release.
const REPEAT_HOLD_MS: u32 = 250;

/// Length of the first hold, all that a quick press sends: a small step. A tap
/// won't do, as the game presses and releases at once, which for a control that
/// moves with time is no change at all.
const REPEAT_STEP_MS: u32 = 50;

/// Pause between the game's answer to one hold of a [`Press::Repeat`] action and
/// the next hold. Longer than the hold, since the game refuses an action whose
/// last hold is still running.
const REPEAT_EVERY: Duration = Duration::from_millis(300);

/// A [`Press::Repeat`] stops here even if no release arrives.
const REPEAT_LIMIT: Duration = Duration::from_secs(10);

/// With no new frame for this long, the ship state is unknown rather than old.
const STALE_AFTER: Duration = Duration::from_secs(5);

/// Shortest time between redraws caused only by a changed figure, such as speed.
/// A changed button state is never delayed.
const READOUT_INTERVAL: Duration = Duration::from_millis(200);

/// HIT stays lit for at least this long, as a single hit is over in an instant.
const HIT_SHOWN: Duration = Duration::from_secs(1);

/// How long after a [`Press::Confirm`] hold ends its action is sent. If the
/// whole machine stalls, the end of the hold and a release from long before it
/// come up together; this lets the release arrive first.
pub const CONFIRM_SETTLE: Duration = Duration::from_millis(50);

/// Identifies one physical press, so that two MFDs holding the same action
/// don't end each other's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PressId(u64);

impl PressId {
    /// Of no press at all: for a picture of a hold that nobody makes.
    pub const NONE: PressId = PressId(0);
}

#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) enum Command {
    Press(PressId, GameAction),
    /// `tap` is whether an unfinished hold may send its tap action.
    Release { id: PressId, tap: bool },
    /// The program closes. Nothing that is still held is sent.
    Close,
}

/// Cheaply-cloneable, thread-safe handle for triggering game actions. The
/// WinWing HID read threads each hold one, like `VJoyHandle`.
#[derive(Clone)]
pub struct TelemetryHandle {
    commands: mpsc::UnboundedSender<Command>,
    next_id: Arc<AtomicU64>,
}

impl TelemetryHandle {
    fn new(commands: mpsc::UnboundedSender<Command>) -> Self {
        Self { commands, next_id: Arc::new(AtomicU64::new(PressId::NONE.0 + 1)) }
    }

    /// A handle whose commands go to the test.
    #[cfg(test)]
    pub(crate) fn recording() -> (Self, mpsc::UnboundedReceiver<Command>) {
        let (commands, sent) = mpsc::unbounded_channel();
        (Self::new(commands), sent)
    }

    /// Reports a physical press; [`Press`] decides when the action is sent.
    /// Never blocks.
    pub fn press(&self, action: GameAction) -> PressId {
        let id = PressId(self.next_id.fetch_add(1, Ordering::Relaxed));
        let _ = self.commands.send(Command::Press(id, action));
        id
    }

    /// Reports the release of a press, which ends a [`Press::Repeat`] and turns
    /// an unfinished [`Press::Confirm`] into its tap action, if it has one.
    pub fn release(&self, id: PressId) {
        let _ = self.commands.send(Command::Release { id, tap: true });
    }

    /// Ends a press that must not count as let go: the MFD was unplugged, another
    /// button came in between, or it was too late for a tap. Unlike a release, this
    /// never sends anything.
    pub fn cancel(&self, id: PressId) {
        let _ = self.commands.send(Command::Release { id, tap: false });
    }
}

/// The connection to the game, for as long as the program runs. While the game can't be
/// reached, presses are dropped, and the log says why.
pub struct Telemetry {
    handle: TelemetryHandle,
    ship: watch::Receiver<ShipState>,
    results: crossbeam_channel::Receiver<ConfirmResult>,
}

/// How a [`Press::Confirm`] ended. Every one that is pressed gets exactly one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmResult {
    pub press: PressId,
    pub outcome: Outcome,
}

/// What became of an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The game accepted it. That doesn't say whether the ship obeyed.
    Accepted,
    /// Let go before the end of the hold, so it wasn't sent.
    Cancelled,
    /// Not sent: there is no connection to the game.
    NotConnected,
    /// The game turned it down because the same action came just before.
    TooSoon,
    /// The game turned it down for another reason, which is in the log.
    Refused,
    /// Sent, but the game never answered. It may still have acted on it.
    NoAnswer,
}

impl Telemetry {
    /// A cloneable handle for threads outside the frames.
    pub fn handle(&self) -> TelemetryHandle {
        self.handle.clone()
    }

    /// Ends the thread, and every hold with it. What is pressed later is dropped.
    pub(crate) fn close(&self) {
        let _ = self.handle.commands.send(Command::Close);
    }

    /// The ship as the game had it last.
    pub(crate) fn ship(&self) -> ShipState {
        self.ship.borrow().clone()
    }

    /// The answers since they were last asked for.
    pub(crate) fn answers(&self) -> Vec<ConfirmResult> {
        self.results.try_iter().collect()
    }
}

/// Starts the telemetry thread.
pub(crate) fn start() -> (Telemetry, thread::JoinHandle<()>) {
    let (commands, command_rx) = mpsc::unbounded_channel();
    let (ship_tx, ship) = watch::channel(ShipState::default());
    let (results_tx, results) = crossbeam_channel::unbounded();
    let thread = thread::Builder::new()
        .name("sc-telemetry".into())
        .spawn(move || {
            match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt.block_on(run(GAME_ADDR, read_passphrase, command_rx, ship_tx, results_tx)),
                Err(e) => warn!("SC telemetry: runtime failed to start: {e}"),
            }
        })
        .expect("spawn sc-telemetry thread");
    (Telemetry { handle: TelemetryHandle::new(commands), ship, results }, thread)
}

/// When the ship on the pages was last brought up to date.
#[derive(Debug, Default)]
pub struct ReadoutClock {
    last_readout: Duration,
    last_hit: Option<(Duration, Warning)>,
}

impl ReadoutClock {
    /// Brings `ship` up to date with `latest`, only when something in it is new: buttons
    /// and alerts at once, figures every [`READOUT_INTERVAL`].
    pub(crate) fn update(&mut self, ship: &mut ShipState, mut latest: ShipState, now: Duration) {
        latest.controls.remember_tool(&ship.controls);
        latest.remember_trip(ship);
        if let Some(hit) = latest.readouts.hit_mut() {
            if hit.is_lit() {
                self.last_hit = Some((now, *hit));
            } else if let Some((at, warning)) = self.last_hit
                && now.saturating_sub(at) < HIT_SHOWN
            {
                *hit = warning;
            }
        }
        latest.readouts.steady_fuel(&ship.readouts);
        if latest == *ship {
            return;
        }
        let due = now.saturating_sub(self.last_readout) >= READOUT_INTERVAL;
        if due
            || latest.controls != ship.controls
            || latest.readouts.alerts() != ship.readouts.alerts()
        {
            self.last_readout = now;
            *ship = latest;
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
        tokio::spawn(watch_ship(receivers.frames.clone(), receivers.contract.clone(), ship.clone()));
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
/// passphrase and turns button presses into game actions. Ends with [`Command::Close`], or
/// when every [`TelemetryHandle`] is gone.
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
    // What a release must stop, for each button that is down.
    let mut held: HashMap<PressId, (Press, JoinHandle<()>)> = HashMap::new();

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
                Some(Command::Close) => {
                    for (_, task) in held.into_values() {
                        task.abort();
                    }
                    return;
                }
                Some(Command::Press(id, action)) => {
                    let receivers = session.as_ref().map(|s| s.receivers.clone());
                    // Sent from tasks of their own, so that a slow reply never
                    // delays the next press and a release never cuts a call short.
                    let task = match action.press {
                        Press::Tap => {
                            tokio::spawn(trigger(receivers, action.name, None));
                            continue;
                        }
                        Press::HoldFor(hold) => {
                            let hold_ms = u32::try_from(hold.as_millis()).ok();
                            tokio::spawn(trigger(receivers, action.name, hold_ms));
                            continue;
                        }
                        Press::Confirm { hold, .. } => {
                            let results = results.clone();
                            tokio::spawn(async move {
                                tokio::time::sleep(hold).await;
                                tokio::time::sleep(CONFIRM_SETTLE).await;
                                tokio::spawn(async move {
                                    let outcome = trigger(receivers, action.name, None).await;
                                    let _ = results.send(ConfirmResult { press: id, outcome });
                                });
                            })
                        }
                        Press::Repeat => {
                            let step = Some(REPEAT_STEP_MS);
                            let first = tokio::spawn(trigger(receivers.clone(), action.name, step));
                            tokio::spawn(repeat(receivers, action.name, first))
                        }
                    };
                    held.insert(id, (action.press, task));
                }
                Some(Command::Release { id, tap }) => {
                    let Some((press, task)) = held.remove(&id) else { continue };
                    let finished = task.is_finished();
                    task.abort();
                    let Press::Confirm { tap: tap_action, .. } = press else { continue };
                    if finished {
                        continue;
                    }
                    let _ = results.send(ConfirmResult { press: id, outcome: Outcome::Cancelled });
                    if let Some(name) = tap_action.filter(|_| tap) {
                        let receivers = session.as_ref().map(|s| s.receivers.clone());
                        tokio::spawn(trigger(receivers, name, None));
                    }
                }
            }
        }
    }
}

/// Keeps `name` held in the game until aborted by the player's release, after
/// the `first` step. Every hold is short and starts while the button is down.
async fn repeat(
    receivers: Option<stream::Receivers>,
    name: &'static str,
    first: JoinHandle<Outcome>,
) {
    let stop = Instant::now() + REPEAT_LIMIT;
    let mut sent = first;
    loop {
        match sent.await {
            // Too soon after an earlier press of this action: the next may do.
            Ok(Outcome::Accepted | Outcome::TooSoon) => {}
            _ => return,
        }
        tokio::time::sleep(REPEAT_EVERY).await;
        if Instant::now() >= stop {
            return;
        }
        sent = tokio::spawn(trigger(receivers.clone(), name, Some(REPEAT_HOLD_MS)));
    }
}

/// Sends one action to the game. A press while disconnected is dropped, never
/// queued: firing it on a later reconnect would surprise the player.
async fn trigger(
    receivers: Option<stream::Receivers>,
    name: &'static str,
    hold_ms: Option<u32>,
) -> Outcome {
    let Some(receivers) = receivers else {
        warn!("SC telemetry: {name} dropped — no passphrase set.");
        return Outcome::NotConnected;
    };
    let link = receivers.channel.borrow().clone();
    let Some(link) = link else {
        warn!("SC telemetry: {name} dropped — not connected to the game.");
        return Outcome::NotConnected;
    };
    match trigger_game_action(&link, name, hold_ms).await {
        Ok(TriggerGameActionStatus::Ok) => {
            debug!("SC telemetry: {name} triggered");
            Outcome::Accepted
        }
        Ok(TriggerGameActionStatus::RateLimited) => {
            debug!("SC telemetry: {name} refused: too soon after the last one");
            Outcome::TooSoon
        }
        Ok(TriggerGameActionStatus::Failed) => {
            warn!("SC telemetry: {name} failed — is Game Telemetry Actions on in the options?");
            Outcome::Refused
        }
        Ok(status) => {
            warn!("SC telemetry: {name} refused: {}", status.as_str_name());
            Outcome::Refused
        }
        Err(ClientError::Unauthenticated) => {
            warn!("SC telemetry: {name} refused: wrong passphrase");
            Outcome::Refused
        }
        Err(e) => {
            warn!("SC telemetry: no answer to {name}, which may or may not have worked: {e}");
            Outcome::NoAnswer
        }
    }
}

/// Publishes [`ShipState`] from the frame stream until the session ends.
///
/// The server re-sends its newest frame when the game stops producing them, so
/// freshness is judged by the frame's sequence number, not by arrival.
async fn watch_ship(
    mut frames: stream::FrameReceiver,
    contract: stream::ContractReceiver,
    ship: watch::Sender<ShipState>,
) {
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
                        let mut state = ShipState::from_frame(frame);
                        state.linked = true;
                        let now = frame.header.as_ref().map_or(0, |h| h.game_time_unix_ms);
                        state.readouts.contract = contract
                            .borrow()
                            .current()
                            // Until its details arrive, a new contract would
                            // go by those of the one before.
                            .filter(|contract| !contract.pending())
                            .and_then(|contract| contract.details.as_ref())
                            .map(|details| Contract::read(details, now));
                        (frame.header.as_ref().map(|h| h.sequence), state)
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
pub(crate) mod tests {
    use super::*;
    use crate::bench::{Bench, Part};
    use crate::f16::PageRegistry;
    use crate::ship::Reading;
    use sc_telemetry_mock::{AfterFrames, MockServer};
    use tonic::Code;
    use sc_telemetry_proto::v1::{
        FrameHeader, TelemetryStreamResponse, VehicleFlight, VehicleFlightInstruments, VehicleFrame,
        VehicleState, WeaponsFrame, WeaponsSettings,
    };

    /// The connection to a game that has the ship as it is set here, and gives the answers
    /// that are sent here.
    pub(crate) fn connection()
    -> (Telemetry, watch::Sender<ShipState>, crossbeam_channel::Sender<ConfirmResult>) {
        connection_with(TelemetryHandle::recording().0)
    }

    /// The same, for this handle.
    pub(crate) fn connection_with(handle: TelemetryHandle)
    -> (Telemetry, watch::Sender<ShipState>, crossbeam_channel::Sender<ConfirmResult>) {
        let (ship_tx, ship) = watch::channel(ShipState::default());
        let (results_tx, results) = crossbeam_channel::unbounded();
        (Telemetry { handle, ship, results }, ship_tx, results_tx)
    }

    const WAIT: Duration = Duration::from_secs(5);
    const LIGHTS: GameAction = GameAction::tap("v_lights");
    const HOLD: Duration = Duration::from_millis(600);

    const fn confirm(name: &'static str, tap: Option<&'static str>) -> GameAction {
        GameAction { name, press: Press::Confirm { hold: HOLD, tap, tap_within: None, alone: false } }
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
        Loop { handle: TelemetryHandle::new(commands), ship, results, local }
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
                let id = handle.press(LIGHTS);
                handle.release(id);
                assert_eq!(mock.wait_for_trigger_calls(1, WAIT).await, ["v_lights"]);
            })
            .await;
    }

    /// The game sends a contract's details in one frame only.
    #[tokio::test]
    async fn a_contract_stays_after_the_frame_that_describes_it() {
        use sc_telemetry_proto::v1::{ActorContract, ActorFrame, ActorState, ContractDetails};
        let tracked = |sequence, revision, details| {
            let tracked_contract = Some(ActorContract { revision, details });
            let state = Some(ActorState { tracked_contract, ..Default::default() });
            TelemetryStreamResponse {
                header: Some(FrameHeader { sequence, game_time_unix_ms: sequence as i64 * 1000 }),
                actor: Some(ActorFrame { state, ..Default::default() }),
                ..Default::default()
            }
        };
        let details = ContractDetails {
            title: "Cargo Haul".into(),
            ends_at_unix_ms: Some(100_000),
            ..Default::default()
        };
        let mock = MockServer::builder()
            // The third is another contract, whose details are still to come.
            .frames([tracked(1, 7, Some(details)), tracked(2, 7, None), tracked(3, 8, None)])
            .interval(Duration::from_millis(100))
            .start()
            .await;
        // The loop ends once nothing can send it a press.
        let Loop { handle: _handle, mut ship, local, .. } =
            start(mock.addr().to_string(), || Some("x".into()));
        local
            .run_until(async {
                for seconds_left in [Some(98), None] {
                    let title = "Cargo Haul".to_string();
                    let wanted = seconds_left.map(|_| Contract { title, seconds_left });
                    let seen = ship.wait_for(|s| s.readouts.contract == wanted);
                    tokio::time::timeout(WAIT, seen).await.expect("in time").unwrap();
                }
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

                let press = handle.press(DESTRUCT);
                tokio::time::sleep(HOLD / 2).await;
                handle.release(press);
                tokio::time::sleep(HOLD).await;
                assert!(mock.counters().trigger_calls.is_empty(), "a short press must not fire");
                let cancelled = ConfirmResult { press, outcome: Outcome::Cancelled };
                assert_eq!(results.try_iter().collect::<Vec<_>>(), [cancelled]);

                let press = handle.press(DESTRUCT);
                assert_eq!(mock.wait_for_trigger_calls(1, WAIT).await, ["v_self_destruct"]);
                tokio::time::sleep(Duration::from_millis(100)).await;
                handle.release(press);
                tokio::time::sleep(Duration::from_millis(100)).await;
                let sent = ConfirmResult { press, outcome: Outcome::Accepted };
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
                let press = handle.press(POWER);
                tokio::time::sleep(HOLD / 4).await;
                handle.release(press);
                assert_eq!(mock.wait_for_trigger_calls(1, WAIT).await, ["v_power_set_on"]);

                // Unplugging the MFD is not a tap.
                let press = handle.press(POWER);
                tokio::time::sleep(HOLD / 4).await;
                handle.cancel(press);

                let press = handle.press(POWER);
                tokio::time::sleep(HOLD + Duration::from_millis(200)).await;
                handle.release(press);
                tokio::time::sleep(Duration::from_millis(200)).await;
                assert_eq!(mock.counters().trigger_calls, ["v_power_set_on", "v_power_set_off"]);
            })
            .await;
    }

    #[tokio::test]
    async fn two_mfds_holding_the_same_action_dont_end_each_other() {
        const POWER: GameAction = confirm("v_power_set_off", Some("v_power_set_on"));
        let mock = MockServer::builder().frames([frame(1, Some(true))]).start().await;
        let Loop { handle, mut ship, results, local } =
            start(mock.addr().to_string(), || Some("x".into()));
        local
            .run_until(async {
                wait_for(&mut ship, Reading::Is(true)).await;
                let brushed = handle.press(POWER);
                let held = handle.press(POWER);
                tokio::time::sleep(HOLD / 4).await;
                handle.release(brushed);
                tokio::time::sleep(HOLD).await;
                handle.release(held);
                tokio::time::sleep(Duration::from_millis(100)).await;
                assert_eq!(mock.counters().trigger_calls, ["v_power_set_on", "v_power_set_off"]);
                let ends = [
                    ConfirmResult { press: brushed, outcome: Outcome::Cancelled },
                    ConfirmResult { press: held, outcome: Outcome::Accepted },
                ];
                assert_eq!(results.try_iter().collect::<Vec<_>>(), ends);
            })
            .await;
    }

    #[tokio::test]
    async fn an_action_that_did_not_go_through_says_why() {
        const DESTRUCT: GameAction = confirm("v_self_destruct", None);
        let mock = MockServer::builder()
            .frames([frame(1, Some(true))])
            .trigger_status(TriggerGameActionStatus::Filtered)
            .start()
            .await;
        let Loop { handle, mut ship, results, local } =
            start(mock.addr().to_string(), || Some("x".into()));
        let ended = async || {
            tokio::time::sleep(HOLD + Duration::from_millis(200)).await;
            results.try_iter().map(|r| r.outcome).collect::<Vec<_>>()
        };
        local
            .run_until(async {
                wait_for(&mut ship, Reading::Is(true)).await;
                handle.press(DESTRUCT);
                assert_eq!(ended().await, [Outcome::Refused]);
                // The game got the call and then failed to answer.
                mock.reconfigure(|b| {
                    b.triggers.error = Some((Code::DeadlineExceeded, "hitch".into()));
                });
                handle.press(DESTRUCT);
                assert_eq!(ended().await, [Outcome::NoAnswer]);
            })
            .await;
    }

    #[tokio::test]
    async fn a_hold_without_a_passphrase_ends_like_any_other() {
        const DESTRUCT: GameAction = confirm("v_self_destruct", None);
        let Loop { handle, results, local, .. } = start("127.0.0.1:1".into(), || None);
        local
            .run_until(async {
                let short = handle.press(DESTRUCT);
                tokio::time::sleep(HOLD / 4).await;
                assert!(results.is_empty(), "the hold isn't over");
                handle.release(short);
                let full = handle.press(DESTRUCT);
                tokio::time::sleep(HOLD + Duration::from_millis(100)).await;
                let ends = [
                    ConfirmResult { press: short, outcome: Outcome::Cancelled },
                    ConfirmResult { press: full, outcome: Outcome::NotConnected },
                ];
                assert_eq!(results.try_iter().collect::<Vec<_>>(), ends);
            })
            .await;
    }

    /// Neither what is still held nor its tap, even if the thread went on for longer.
    #[tokio::test]
    async fn closing_sends_nothing_that_is_held() {
        const POWER: GameAction = confirm("v_power_set_off", Some("v_power_set_on"));
        let mock = MockServer::builder().frames([frame(1, Some(true))]).start().await;
        let Loop { handle, mut ship, local, .. } =
            start(mock.addr().to_string(), || Some("x".into()));
        let results = crossbeam_channel::never();
        local
            .run_until(async {
                wait_for(&mut ship, Reading::Is(true)).await;
                let held = [handle.press(POWER), handle.press(FASTER)];
                assert_eq!(mock.wait_for_trigger_calls(1, WAIT).await, [FASTER.name]);
                tokio::time::sleep(HOLD / 4).await;
                Telemetry { handle: handle.clone(), ship, results }.close();
                // The thread is gone when the panels let go.
                tokio::time::timeout(WAIT, handle.commands.closed()).await.expect("it ends");
                for press in held {
                    handle.cancel(press);
                }
                handle.press(LIGHTS);
                tokio::time::sleep(HOLD + CONFIRM_SETTLE * 2).await;
                assert_eq!(mock.counters().trigger_calls, [FASTER.name]);
            })
            .await;
    }

    const FASTER: GameAction = GameAction { name: "v_ifcs_speed_limiter_up", press: Press::Repeat };

    #[tokio::test]
    async fn a_repeating_action_is_held_until_the_release() {
        let mock = MockServer::builder().frames([frame(1, Some(true))]).start().await;
        let Loop { handle, mut ship, local, .. } =
            start(mock.addr().to_string(), || Some("x".into()));
        local
            .run_until(async {
                wait_for(&mut ship, Reading::Is(true)).await;
                let start = Instant::now();
                let id = handle.press(FASTER);
                let sent = mock.wait_for_trigger_calls(4, WAIT).await.len() as u32;
                // Never while the game would still be holding the last one.
                let gap = Duration::from_millis(REPEAT_HOLD_MS.into());
                assert!(start.elapsed() > gap * (sent - 1), "{:?}", start.elapsed());
                handle.release(id);
                tokio::time::sleep(REPEAT_EVERY * 3).await;
                let hold = Some(REPEAT_HOLD_MS);
                assert_eq!(mock.counters().trigger_holds, [Some(REPEAT_STEP_MS), hold, hold, hold]);

                // Pressed and released before the loop gets to run: still one step.
                let id = handle.press(FASTER);
                handle.release(id);
                tokio::time::sleep(REPEAT_EVERY * 2).await;
                assert_eq!(mock.counters().trigger_calls.len(), 5);
            })
            .await;
    }

    #[tokio::test]
    async fn a_timed_hold_is_sent_once_with_its_length_and_outlasts_the_press() {
        let press = Press::HoldFor(Duration::from_millis(1200));
        let mock = MockServer::builder().frames([frame(1, Some(true))]).start().await;
        let Loop { handle, mut ship, local, .. } =
            start(mock.addr().to_string(), || Some("x".into()));
        local
            .run_until(async {
                wait_for(&mut ship, Reading::Is(true)).await;
                let id = handle.press(GameAction { name: "v_scanning_trigger_scan", press });
                handle.release(id);
                mock.wait_for_trigger_calls(1, WAIT).await;
                tokio::time::sleep(REPEAT_EVERY * 2).await;
                assert_eq!(mock.counters().trigger_holds, [Some(1200)]);
            })
            .await;
    }

    #[tokio::test]
    async fn repeating_survives_a_too_soon_but_not_a_refusal() {
        let mock = MockServer::builder()
            .frames([frame(1, Some(true))])
            .trigger_status(TriggerGameActionStatus::RateLimited)
            .start()
            .await;
        let Loop { handle, mut ship, local, .. } =
            start(mock.addr().to_string(), || Some("x".into()));
        local
            .run_until(async {
                wait_for(&mut ship, Reading::Is(true)).await;
                handle.press(FASTER);
                let sent = mock.wait_for_trigger_calls(2, WAIT).await.len();
                mock.reconfigure(|b| b.triggers.default = TriggerGameActionStatus::MapInactive);
                tokio::time::sleep(REPEAT_EVERY * 4).await;
                assert_eq!(mock.counters().trigger_calls.len(), sent + 1);
            })
            .await;
    }

    #[tokio::test]
    async fn a_press_while_disconnected_is_not_replayed_on_connect() {
        // Every session ends after its last frame, and the client dials again.
        let mock = MockServer::builder()
            .frames((1..10).map(|sequence| frame(sequence, Some(true))))
            .end_stream()
            .start()
            .await;
        let Loop { handle, mut ship, results, local } =
            start(mock.addr().to_string(), || Some("x".into()));
        local
            .run_until(async {
                wait_for(&mut ship, Reading::Is(true)).await;
                wait_for(&mut ship, Reading::Unknown).await;
                let opens = mock.counters().stream_opens;
                handle.press(LIGHTS);
                tokio::time::sleep(Duration::from_millis(50)).await;
                assert_eq!(mock.counters().stream_opens, opens, "it reconnected too soon to tell");
                mock.reconfigure(|b| b.after_frames = AfterFrames::Freeze);
                mock.wait_for_stream_opens(opens + 1, WAIT).await;
                wait_for(&mut ship, Reading::Is(true)).await;
                tokio::time::sleep(Duration::from_millis(200)).await;
                assert!(mock.counters().trigger_calls.is_empty());
                assert!(results.is_empty());
            })
            .await;
    }

    #[tokio::test]
    async fn a_corrected_passphrase_connects_without_a_restart() {
        let mock = MockServer::builder()
            .passphrase("right")
            .frames([frame(1, Some(false))])
            .start()
            .await;
        let passphrase = std::rc::Rc::new(std::cell::RefCell::new("wrong".to_string()));
        let source = passphrase.clone();
        let Loop { handle: _open, mut ship, local, .. } =
            start(mock.addr().to_string(), move || Some(source.borrow().clone()));
        local
            .run_until(async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                *passphrase.borrow_mut() = "right".into();
                wait_for(&mut ship, Reading::Is(false)).await;
            })
            .await;
    }

    #[test]
    fn a_button_state_shows_at_once_but_figures_are_throttled() {
        let mut app = Bench::new(PageRegistry::default(), &[Part::Ship]);
        let mut now = 0;
        let mut step = |millis, change: &dyn Fn(&mut ShipState)| {
            app.game.send_modify(|s| change(s));
            now += millis;
            app.at(now).ship().clone()
        };

        assert_eq!(step(1000, &|s| s.readouts.hull = Some(90)).readouts.hull, Some(90));
        assert_eq!(step(20, &|s| s.readouts.hull = Some(80)).readouts.hull, Some(90), "too soon");
        assert_eq!(step(200, &|_| ()).readouts.hull, Some(80), "the last figure isn't lost");
        let state = step(20, &|s| s.controls.lights = Reading::Is(true));
        assert_eq!(state.controls.lights, Reading::Is(true));

        // A missile lights up at once, and a hit stays long enough to be seen.
        let panel = |misl, hit| {
            move |s: &mut ShipState| s.readouts.warnings = vec![("HIT", hit), ("MISL", misl)]
        };
        let (off, lit) = (Warning::Nominal, Warning::MajorFlashing);
        step(200, &panel(off, off));
        let mut alerts = |millis, misl, hit| step(millis, &panel(misl, hit)).readouts.alerts();
        assert_eq!(alerts(20, Warning::Major, off), [("MISL", Warning::Major)]);
        assert_eq!(alerts(20, lit, off), [("MISL", lit)], "launched");
        assert_eq!(alerts(20, off, off), []);
        assert_eq!(alerts(20, off, lit), [("HIT", lit)]);
        assert_eq!(alerts(500, off, off), [("HIT", lit)]);
        assert_eq!(alerts(600, off, off), []);
        assert_eq!(alerts(20, off, lit), [("HIT", lit)]);

        // Fuel that hovers around a limit doesn't make its alert flicker.
        step(1000, &panel(off, off));
        let mut fuels = |hydrogen_fuel, quantum| {
            let instruments = VehicleFlightInstruments {
                hydrogen_fuel,
                quantum_fuel: Some(quantum),
                ..Default::default()
            };
            let flight = VehicleFlight { instruments: Some(instruments), ..Default::default() };
            let state = VehicleState { flight: Some(flight), ..Default::default() };
            let state = ShipState::from_frame(&TelemetryStreamResponse {
                vehicle: Some(VehicleFrame { state: Some(state), ..Default::default() }),
                ..Default::default()
            });
            step(20, &|s| s.readouts.flight = state.readouts.flight.clone()).readouts.alerts()
        };
        let (low, critical) = ([("FUEL", Warning::Minor)], [("FUEL", lit)]);
        for quantum in [false, true] {
            let mut fuel = |level| if quantum { fuels(1.0, level) } else { fuels(level, 1.0) };
            assert_eq!(fuel(0.31), []);
            assert_eq!(fuel(0.30), low, "at once");
            assert_eq!(fuel(0.31), low);
            assert_eq!(fuel(0.30), low);
            assert_eq!(fuel(0.15), critical);
            assert_eq!(fuel(0.16), critical);
            assert_eq!(fuel(0.17), low);
            assert_eq!(fuel(0.32), [], "refuelled");
        }

        use crate::ship::{SeatMode, Tool};
        step(20, &|s| s.controls.seat_mode = Some(SeatMode::Salvage));
        let state = step(20, &|s| *s = ShipState::default());
        assert_eq!(state.controls.last_tool, Tool::Salvage, "kept without a connection");
        assert_eq!(state.readouts.alerts(), [], "but nothing is claimed");
    }

    /// How long a trip is shows only at its start. Later there is what is left of it.
    #[test]
    fn the_length_of_a_trip_is_kept_until_it_ends() {
        use crate::ship::{Quantum, QuantumPhase, SeatMode};
        let mut app = Bench::new(PageRegistry::default(), &[Part::Ship]);
        let sample = crate::samples::ship(SeatMode::Quantum).readouts.quantum.unwrap();
        let mut trip = |millis, phase, metres| {
            app.game.send_modify(|ship| {
                ship.controls.quantum = Reading::Is(phase);
                ship.readouts.quantum = Some(Quantum { metres: Some(metres), ..sample.clone() });
            });
            app.at(millis).ship().trip_metres
        };
        assert_eq!(trip(1000, QuantumPhase::Traveling, 9e9), Some(9e9));
        assert_eq!(trip(2000, QuantumPhase::Traveling, 2e9), Some(9e9));
        assert_eq!(trip(3000, QuantumPhase::Ready, 2e9), None);
    }

    #[tokio::test(start_paused = true)]
    async fn resent_or_missing_frames_go_stale() {
        let (frame_tx, frame_rx) = watch::channel(None);
        let (ship_tx, mut ship) = watch::channel(ShipState::default());
        let (_, contract) = watch::channel(Default::default());
        tokio::spawn(watch_ship(frame_rx, contract, ship_tx));

        frame_tx.send_replace(Some(frame(1, Some(true))));
        wait_for(&mut ship, Reading::Is(true)).await;
        assert!(ship.borrow().linked);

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
        assert!(ship.borrow().linked);
    }
}
