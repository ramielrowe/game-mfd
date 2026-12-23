//! Star Citizen game-telemetry client, built on CIG's official SDK crates.
//!
//! The game hosts a local gRPC service (off by default) that accepts named game
//! actions and streams ship state. [`ButtonKind::GameAction`] buttons go through
//! here instead of vJoy, so they need no in-game keybind. The service has no
//! actions for some controls (targeting, power max, seat exit, ...); those stay
//! on [`crate::vjoy`].
//!
//! One background thread owns a tokio runtime, the SDK's connection task (which
//! streams and reconnects) and the action queue. The rest of the app sees only
//! [`TelemetryHandle`] and [`ShipState`].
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

use crate::buttons::{ButtonKind, GameAction};
use crate::pages::PageRegistry;

/// The game's default telemetry address.
const GAME_ADDR: &str = "127.0.0.1:2942";

/// Where the passphrase is read from — same search order as `uexkeys.txt`.
const PASSPHRASE_FILE_CANDIDATES: &[&str] = &["sc_passphrase.txt", "../sc_passphrase.txt"];

/// How often the passphrase file is checked for a change.
const PASSPHRASE_POLL: Duration = Duration::from_secs(2);

/// How long a `hold_to_confirm` button must be held before its action fires.
pub const CONFIRM_HOLD: Duration = Duration::from_millis(1500);

/// With no new frame for this long, the ship state is unknown rather than old.
const STALE_AFTER: Duration = Duration::from_secs(5);

/// The parts of a telemetry frame the MFD pages display.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShipState {
    /// Whether the weapon gimbals are locked forward. `None` when unknown: not
    /// connected, stale data, or no weapon controls available.
    pub gimbals_locked: Option<bool>,
}

impl ShipState {
    fn from_frame(frame: &TelemetryStreamResponse) -> Self {
        let weapons = frame.weapons.as_ref().and_then(|w| w.settings.as_ref());
        Self { gimbals_locked: weapons.map(|s| s.gimbals_locked) }
    }
}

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
    /// Reports a physical press. Fires the action now, or after
    /// [`CONFIRM_HOLD`] if it is `hold_to_confirm`. Never blocks.
    pub fn press(&self, action: GameAction) {
        let _ = self.commands.send(Command::Press(action));
    }

    /// Reports the matching release, which cancels an unconfirmed hold.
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
        thread::Builder::new()
            .name("sc-telemetry".into())
            .spawn(move || {
                match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                    Ok(rt) => rt.block_on(run(GAME_ADDR, read_passphrase, command_rx, ship_tx)),
                    Err(e) => warn!("SC telemetry: runtime failed to start: {e}"),
                }
            })
            .expect("spawn sc-telemetry thread");
        app.insert_resource(Telemetry { handle: TelemetryHandle { commands }, ship });
    }
}

/// Lights every indicator button from the live ship state. Touches the registry
/// (and so triggers a re-render) only when that state changes.
pub fn update_indicators(mut telemetry: ResMut<Telemetry>, mut registry: ResMut<PageRegistry>) {
    let ship = &mut telemetry.bypass_change_detection().ship;
    if !ship.has_changed().unwrap_or(false) {
        return;
    }
    let state = *ship.borrow_and_update();
    for page in registry.pages_mut() {
        for button in page.buttons.values_mut() {
            if let ButtonKind::GameAction { indicator: Some(indicator), lit, .. } = button {
                *lit = indicator.is_lit(&state);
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
) {
    let mut poll = tokio::time::interval(PASSPHRASE_POLL);
    poll.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut passphrase: Option<String> = None;
    let mut session: Option<Session> = None;
    // Holds waiting out `CONFIRM_HOLD`, by action name.
    let mut confirming: HashMap<&'static str, JoinHandle<()>> = HashMap::new();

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
                        continue;
                    };
                    // Spawned so a slow reply never delays the next press.
                    let task = tokio::spawn(async move {
                        if action.hold_to_confirm {
                            tokio::time::sleep(CONFIRM_HOLD).await;
                        }
                        // Its own task: a release now must not cut the call short.
                        tokio::spawn(trigger(receivers, action.name));
                    });
                    if action.hold_to_confirm
                        && let Some(previous) = confirming.insert(action.name, task)
                    {
                        previous.abort();
                    }
                }
                Some(Command::Release(action)) => {
                    if let Some(task) = confirming.remove(action.name) {
                        task.abort();
                    }
                }
            }
        }
    }
}

/// Sends one action to the game. A press while disconnected is dropped, never
/// queued: firing it on a later reconnect would surprise the player.
async fn trigger(receivers: stream::Receivers, name: &'static str) {
    let link = receivers.channel.borrow().clone();
    let Some(link) = link else {
        warn!("SC telemetry: {name} dropped — not connected to the game.");
        return;
    };
    match trigger_game_action(&link, name, None).await {
        Ok(TriggerGameActionStatus::Ok) => debug!("SC telemetry: {name} triggered"),
        Ok(TriggerGameActionStatus::Failed) => {
            warn!("SC telemetry: {name} failed — is Game Telemetry Actions on in the options?");
        }
        Ok(status) => warn!("SC telemetry: {name} refused: {}", status.as_str_name()),
        Err(e) => warn!("SC telemetry: {name} not sent: {e}"),
    }
}

/// Publishes [`ShipState`] from the frame stream until the session ends.
///
/// The server re-sends its newest frame when the game stops producing them, so
/// freshness is judged by the frame's sequence number, not by arrival.
async fn watch_ship(mut frames: stream::FrameReceiver, ship: watch::Sender<ShipState>) {
    let publish = |next: ShipState| {
        ship.send_if_modified(|current| std::mem::replace(current, next) != next);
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
    use sc_telemetry_mock::MockServer;
    use sc_telemetry_proto::v1::{FrameHeader, WeaponsFrame, WeaponsSettings};

    const WAIT: Duration = Duration::from_secs(5);
    const LIGHTS: GameAction = GameAction { name: "v_lights", hold_to_confirm: false };
    const DESTRUCT: GameAction = GameAction { name: "v_self_destruct", hold_to_confirm: true };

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

    fn start(
        addr: String,
        source: impl Fn() -> Option<String> + 'static,
    ) -> (TelemetryHandle, watch::Receiver<ShipState>, tokio::task::LocalSet) {
        let (commands, command_rx) = mpsc::unbounded_channel();
        let (ship_tx, ship) = watch::channel(ShipState::default());
        let local = tokio::task::LocalSet::new();
        local.spawn_local(async move { run(&addr, source, command_rx, ship_tx).await });
        (TelemetryHandle { commands }, ship, local)
    }

    async fn wait_for(ship: &mut watch::Receiver<ShipState>, gimbals_locked: Option<bool>) {
        tokio::time::timeout(WAIT, ship.wait_for(|s| s.gimbals_locked == gimbals_locked))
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
        let (handle, mut ship, local) =
            start(mock.addr().to_string(), || Some("one-two-three".into()));
        local
            .run_until(async {
                wait_for(&mut ship, Some(true)).await;
                handle.press(LIGHTS);
                handle.release(LIGHTS);
                assert_eq!(mock.wait_for_trigger_calls(1, WAIT).await, ["v_lights"]);
            })
            .await;
    }

    #[tokio::test]
    async fn a_guarded_action_fires_only_after_the_full_hold() {
        let mock = MockServer::builder().frames([frame(1, Some(true))]).start().await;
        let (handle, mut ship, local) = start(mock.addr().to_string(), || Some("x".into()));
        local
            .run_until(async {
                wait_for(&mut ship, Some(true)).await;

                handle.press(DESTRUCT);
                tokio::time::sleep(CONFIRM_HOLD / 2).await;
                handle.release(DESTRUCT);
                tokio::time::sleep(CONFIRM_HOLD).await;
                assert!(mock.counters().trigger_calls.is_empty(), "a short press must not fire");

                handle.press(DESTRUCT);
                assert_eq!(mock.wait_for_trigger_calls(1, WAIT).await, ["v_self_destruct"]);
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
        let (handle, mut ship, local) =
            start(mock.addr().to_string(), move || Some(source.borrow().clone()));
        local
            .run_until(async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                handle.press(LIGHTS);
                tokio::time::sleep(Duration::from_millis(50)).await;

                *passphrase.borrow_mut() = "right".into();
                wait_for(&mut ship, Some(false)).await;
                assert!(mock.counters().trigger_calls.is_empty());
            })
            .await;
    }

    #[test]
    fn gimbal_buttons_light_from_the_ship_state() {
        use crate::pages::star_citizen::{self, PG_WEAPON_OPS};

        let mut registry = PageRegistry::default();
        star_citizen::register(&mut registry);
        let (commands, _command_rx) = mpsc::unbounded_channel();
        let (ship_tx, ship) = watch::channel(ShipState::default());
        let mut app = App::new();
        app.insert_resource(registry)
            .insert_resource(Telemetry { handle: TelemetryHandle { commands }, ship })
            .add_systems(Update, update_indicators);

        for (gimbals_locked, expected) in [
            (Some(true), vec!["GIMBAL FIXED"]),
            (Some(false), vec!["GIMBAL FREE"]),
            (None, vec![]),
        ] {
            ship_tx.send_replace(ShipState { gimbals_locked });
            app.update();
            let page = app.world().resource::<PageRegistry>().get(PG_WEAPON_OPS).unwrap();
            let lit: Vec<&str> = page
                .buttons
                .values()
                .filter_map(|b| match b {
                    ButtonKind::GameAction { label, lit: true, .. } => Some(label.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(lit, expected, "gimbals_locked = {gimbals_locked:?}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn resent_or_missing_frames_go_stale() {
        let (frame_tx, frame_rx) = watch::channel(None);
        let (ship_tx, mut ship) = watch::channel(ShipState::default());
        tokio::spawn(watch_ship(frame_rx, ship_tx));

        frame_tx.send_replace(Some(frame(1, Some(true))));
        wait_for(&mut ship, Some(true)).await;

        // The same frame keeps arriving, as when the game hangs.
        let resend = async {
            loop {
                tokio::time::sleep(Duration::from_millis(50)).await;
                frame_tx.send_replace(Some(frame(1, Some(true))));
            }
        };
        let stale = async {
            tokio::time::timeout(STALE_AFTER * 2, ship.wait_for(|s| s.gimbals_locked.is_none()))
                .await
                .expect("a repeated frame must go stale")
                .expect("the watcher is running");
        };
        tokio::select! { () = resend => {}, () = stale => {} }

        frame_tx.send_replace(Some(frame(2, Some(false))));
        wait_for(&mut ship, Some(false)).await;

        // On foot: frames flow, but there is no weapons part.
        frame_tx.send_replace(Some(frame(3, None)));
        wait_for(&mut ship, None).await;
    }
}
