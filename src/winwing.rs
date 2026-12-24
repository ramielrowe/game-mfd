//! Raw HID input from WinWing MFDs.
//!
//! Bevy's gilrs integration drops `gilrs::Button::Unknown` (everything that
//! gilrs hasn't classified to a standard gamepad button), so WinWing's 47+ raw
//! HID button ids never reach our app through the gamepad path. We bypass that
//! by talking to the devices via `hidapi` directly:
//!
//! 1. Enumerate all HID devices with vendor id `0x4098` (WinWing).
//! 2. Mint one Bevy `Entity` per device with a stable `Name`, so the existing
//!    init-page "claim this controller" flow can bind a Bevy window to a
//!    WinWing device exactly like it would bind a gamepad.
//! 3. Open each device in a background thread, filter to HID report id `0x01`
//!    (the button report — id `0x02` is firmware telemetry we ignore), diff
//!    consecutive reports to extract per-button press/release transitions.
//! 4. Forward those transitions through a crossbeam channel into the Bevy
//!    world; a Bevy system drains it and emits `MfdInput` events that
//!    `crate::input::handle_mfd_input` already knows how to dispatch.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, PoisonError, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use crossbeam_channel::{Receiver, Sender, TryRecvError, unbounded};
use hidapi::HidApi;
use tracing::{debug, info, warn};

use crate::actions;
use crate::buttons::{
    CONT_DOWN_BUTTON, CONT_UP_BUTTON, DAY_BUTTON, GAIN_DOWN_BUTTON, GAIN_UP_BUTTON, GameAction,
    GameOutput, NIGHT_BUTTON, Press, ROOT_BUTTON, SIDE_BUTTONS, Slots, slot_for_hid,
};
use crate::design::{Design, Designs};
use crate::f16::{self, CurrentPage, PageId, PageRegistry};
use crate::futuristic;
use crate::input::MfdInput;
use crate::seen::{Common, Seen, Shown};
use crate::telemetry::{PressId, Ship, Telemetry, TelemetryHandle};
use crate::vjoy::{VJoyHandle, VJoyOutput};

#[cfg(any(test, feature = "rehearsal"))]
mod rehearsal;
#[cfg(test)]
mod session;

pub const WINWING_VENDOR_ID: u16 = 0x4098;

/// The single HID report id we expect to carry MFD bezel button state.
/// Verified empirically against the hardware — other report ids (`0x02`) are
/// firmware telemetry and never represent user input.
const BUTTON_REPORT_ID: u8 = 0x01;

/// How long a button of [`Slots::rests`] does nothing after it is let go.
const REST: Duration = Duration::from_millis(500);

/// Identifies a specific WinWing HID interface across thread boundaries.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WinwingDeviceId {
    pub vendor_id: u16,
    pub product_id: u16,
    /// HID device path — stable for the OS session and disambiguates multiple
    /// devices that share a vendor/product pair.
    pub path: String,
}

/// A press/release transition from a WinWing device's button report.
#[derive(Debug, Clone)]
pub struct WinwingButtonEvent {
    pub device: WinwingDeviceId,
    /// Bit position within the HID report (`byte * 8 + bit`), matching the
    /// constants in `crate::buttons` (SIDE_BUTTONS, DAY_BUTTON, ...).
    pub raw_button_id: u8,
    pub pressed: bool,
    /// Whether no other button of this MFD is down.
    pub alone: bool,
    /// The page this MFD's buttons worked from, which can be a frame behind the
    /// one on screen. `None` before the MFD is in use.
    pub page: Option<PageId>,
    /// The game action this press started, if any.
    pub sent: Option<SentAction>,
    /// The button was resting (see [`Slots::rests`]), so neither the press nor its
    /// release starts anything.
    pub resting: bool,
}

/// A game action that a press has started, as reported to the telemetry thread.
/// The display goes by this, not by its own idea of what the button does, since
/// the ship state can change in between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SentAction {
    pub press: PressId,
    pub action: GameAction,
    pub at: Instant,
}

/// What a read thread reports.
#[derive(Debug, Clone)]
pub enum WinwingEvent {
    Button(WinwingButtonEvent),
    /// The device can't be read any more, and its thread has ended.
    Gone(WinwingDeviceId),
}

/// Channel filled by background read threads, drained by Bevy each frame.
#[derive(Resource)]
pub struct WinwingChannel(pub Receiver<WinwingEvent>);

/// What a panel goes by in the app: the entity that stands in for its device.
pub type PanelId = Entity;

/// Bevy-side mapping from WinWing device → Bevy entity. The entity stands in
/// for a "gamepad" in `MfdInput` events so the existing input dispatch in
/// `crate::input` doesn't need to know about HID specifically.
#[derive(Resource, Default)]
pub struct WinwingEntities {
    map: HashMap<WinwingDeviceId, PanelId>,
}

impl WinwingEntities {
    pub fn entity_for(&self, id: &WinwingDeviceId) -> Option<PanelId> {
        self.map.get(id).copied()
    }

    /// Reverse lookup: the WinWing device a Bevy entity stands in for, if any.
    /// Used by [`update_fast_path_snapshots`] to map a window's `BoundJoystick`
    /// entity back to the HID device its read thread is keyed on.
    pub fn device_for(&self, entity: PanelId) -> Option<&WinwingDeviceId> {
        self.map.iter().find(|&(_, &e)| e == entity).map(|(id, _)| id)
    }
}

/// The two ways out to the game, as held by each HID read thread.
#[derive(Clone)]
struct GameOutputs {
    vjoy: VJoyHandle,
    telemetry: TelemetryHandle,
}

/// Something a held button must end when it is let go.
#[derive(Clone, Copy)]
enum Down {
    VJoy(u32),
    Action(SentAction),
}

impl GameOutputs {
    fn press(&self, output: GameOutput) -> Down {
        match output {
            GameOutput::VJoy(vbutton) => {
                self.vjoy.set_button(vbutton, true);
                Down::VJoy(vbutton)
            }
            GameOutput::Action(action) => {
                Down::Action(SentAction {
                    press: self.telemetry.press(action),
                    action,
                    at: Instant::now(),
                })
            }
        }
    }

    fn release(&self, down: Down) {
        match down {
            Down::VJoy(vbutton) => self.vjoy.set_button(vbutton, false),
            Down::Action(sent) => match sent.action.press {
                Press::Confirm { tap_within: Some(limit), .. } if sent.at.elapsed() > limit => {
                    self.telemetry.cancel(sent.press);
                }
                _ => self.telemetry.release(sent.press),
            },
        }
    }

    /// Ends a hold because the MFD is gone or another button came in between, not
    /// because the player let go.
    fn cancel(&self, down: Down) {
        match down {
            Down::VJoy(_) => self.release(down),
            Down::Action(sent) => self.telemetry.cancel(sent.press),
        }
    }
}

/// The buttons that are down on one MFD, with what each of them sent. A release
/// ends exactly that, even if the page or the ship has changed meanwhile, so
/// nothing is left held down: above all not a hold-to-confirm action, which
/// would then fire.
#[derive(Default)]
struct DownButtons(HashMap<u8, Down>);

impl DownButtons {
    /// Sends what a press or release of `slot` means to the game. `output` is
    /// what the slot does now. Returns the game action a press has started.
    fn change(
        &mut self,
        slot: u8,
        pressed: bool,
        output: Option<GameOutput>,
        outputs: &GameOutputs,
    ) -> Option<SentAction> {
        if let Some(down) = self.0.remove(&slot) {
            outputs.release(down);
        }
        let output = output.filter(|_| pressed)?;
        if is_confirm(output) {
            // The screen has room to warn about one of these, so a second one
            // ends the first instead of letting it fire unseen. That counts as
            // letting go of it, so quick presses of two power switches do both.
            self.0.retain(|_, down| match down {
                Down::Action(sent) if is_confirm(GameOutput::Action(sent.action)) => {
                    outputs.release(*down);
                    false
                }
                _ => true,
            });
        }
        let down = outputs.press(output);
        self.0.insert(slot, down);
        match down {
            Down::Action(sent) => Some(sent),
            Down::VJoy(_) => None,
        }
    }

    /// Another button was pressed: ends the hold that has to be alone, if one is
    /// running.
    fn cancel_alone(&mut self, outputs: &GameOutputs) {
        self.0.retain(|_, down| match down {
            Down::Action(sent) if must_be_alone(GameOutput::Action(sent.action)) => {
                outputs.cancel(*down);
                false
            }
            _ => true,
        });
    }

    /// The MFD is gone: none of this was let go by the player.
    fn cancel_all(self, outputs: &GameOutputs) {
        for down in self.0.into_values() {
            outputs.cancel(down);
        }
    }
}

fn is_confirm(output: GameOutput) -> bool {
    matches!(output, GameOutput::Action(GameAction { press: Press::Confirm { .. }, .. }))
}

fn must_be_alone(output: GameOutput) -> bool {
    matches!(output, GameOutput::Action(GameAction { press: Press::Confirm { alone: true, .. }, .. }))
}

/// Whether a raw button is one that a player presses, and not some other bit of the
/// report.
pub(crate) fn is_button(raw: u8) -> bool {
    const OTHERS: [u8; 7] = [
        DAY_BUTTON, NIGHT_BUTTON, GAIN_UP_BUTTON, GAIN_DOWN_BUTTON, CONT_UP_BUTTON,
        CONT_DOWN_BUTTON, ROOT_BUTTON,
    ];
    SIDE_BUTTONS.contains(&raw) || OTHERS.contains(&raw)
}

/// Whether `report` has any button down but `raw`.
fn another_button_down(report: &[u8], raw: u8) -> bool {
    let down = |raw: u8| report.get(usize::from(raw / 8)).is_some_and(|b| b & (1 << (raw % 8)) != 0);
    (0..=u8::MAX).any(|other| other != raw && is_button(other) && down(other))
}

/// What the read thread knows of its MFD's buttons.
#[derive(Default)]
struct Panel {
    /// The first report is only a baseline.
    last_report: Vec<u8>,
    down: DownButtons,
    /// Slots that are down and will rest when they are let go.
    will_rest: HashSet<u8>,
    /// Slots that rest, and since when.
    resting: HashMap<u8, Instant>,
}

impl Panel {
    /// Takes in one button report. Sends what its presses and releases mean to the
    /// game at once, and returns them for the screen. `now` is only for the rests.
    fn report(
        &mut self,
        id: &WinwingDeviceId,
        report: &[u8],
        now: Instant,
        outputs: &GameOutputs,
        snapshots: &FastPathSnapshots,
    ) -> Vec<WinwingButtonEvent> {
        let last = std::mem::replace(&mut self.last_report, report.to_vec());
        let mut events = Vec::new();
        if last.len() != report.len() {
            return events;
        }
        for byte in 1..report.len() {
            let (before, after) = (last[byte], report[byte]);
            for bit in (0..8u8).filter(|bit| (before ^ after) & (1 << bit) != 0) {
                let Ok(raw_button_id) = u8::try_from(byte * 8 + usize::from(bit)) else { continue };
                let pressed = after & (1 << bit) != 0;
                debug!(
                    "winwing button transition: product=0x{:04X} byte={} bit={} raw={} pressed={}",
                    id.product_id, byte, bit, raw_button_id, pressed
                );
                if pressed && is_button(raw_button_id) {
                    self.down.cancel_alone(outputs);
                }
                let mut event = WinwingButtonEvent {
                    device: id.clone(),
                    raw_button_id,
                    pressed,
                    alone: !another_button_down(report, raw_button_id),
                    page: None,
                    sent: None,
                    resting: false,
                };
                if let Some(slot) = slot_for_hid(raw_button_id) {
                    // Fast path: if this bezel slot maps to a game control on
                    // the device's current page, send it now rather than
                    // waiting for a Bevy frame to drain the channel. A
                    // poisoned lock just skips the fast path: input still
                    // reaches the screen, so a bad lock can't wedge the device.
                    let map = snapshots.map.read().ok();
                    let device = map.as_ref().and_then(|map| map.get(id));
                    event.page = device.map(|device| device.page);
                    let mut output =
                        device.and_then(|device| device.slots.outputs.get(&slot).copied());
                    let rests = device.is_some_and(|device| device.slots.rests.contains(&slot));
                    // Keys that only move about don't have to wait for this one.
                    let left = device.and_then(|device| device.left).filter(|_| output.is_some());
                    drop(map);
                    let rested = self.resting.get(&slot).copied();
                    event.resting = pressed
                        && [rested, left].into_iter().flatten().any(|since| {
                            now.saturating_duration_since(since) < REST
                        });
                    if event.resting {
                        output = None;
                    } else if pressed && rests {
                        self.will_rest.insert(slot);
                    }
                    if output.is_some_and(must_be_alone) && !event.alone {
                        output = None;
                    }
                    event.sent = self.down.change(slot, pressed, output, outputs);
                    if !pressed && self.will_rest.remove(&slot) {
                        self.resting.insert(slot, now);
                    }
                }
                events.push(event);
            }
        }
        events
    }

    /// The MFD can't be read any more: ends what is held down.
    fn unplugged(self, outputs: &GameOutputs) {
        self.down.cancel_all(outputs);
    }
}

/// For one WinWing device, what each bezel slot does on the page that device's
/// window currently shows, with the ship as it is now.
#[derive(PartialEq)]
struct DeviceFastPathMap {
    page: PageId,
    slots: Slots,
    /// When it last left a page with [`Slots::rest_after`]. What sends something rests
    /// from then on.
    left: Option<Instant>,
}

/// Shared snapshot handed to the WinWing HID read threads so a bezel press can
/// drive the game directly, decoupled from the Bevy frame rate.
///
/// Written by [`update_fast_path_snapshots`] when what a slot does has changed (a
/// few times a second at most); read by [`run_device_thread`] on every
/// bezel press. The read is a brief `RwLock` read of a tiny map, so it never
/// meaningfully blocks the latency-critical HID path. See
/// `docs/zzz_scratch/todo-11-decouple-input-from-render-loop.md`.
#[derive(Resource, Clone, Default)]
pub struct FastPathSnapshots {
    map: Arc<RwLock<HashMap<WinwingDeviceId, DeviceFastPathMap>>>,
}

pub struct WinwingPlugin;

impl Plugin for WinwingPlugin {
    fn build(&self, app: &mut App) {
        let (tx, rx) = unbounded::<WinwingEvent>();
        app.insert_resource(WinwingChannel(rx));
        app.init_resource::<WinwingEntities>();
        app.init_resource::<FastPathSnapshots>();
        app.add_systems(Startup, start_winwing_threads(tx));
        app.add_systems(Update, drain_winwing_events);
    }
}

/// Startup system: enumerate WinWing HID interfaces, mint a Bevy entity per
/// device (so each one acts as a "gamepad" for the init-page claim flow), and
/// spawn a background read thread per device.
fn start_winwing_threads(
    tx: Sender<WinwingEvent>,
) -> impl FnMut(
    Commands,
    ResMut<WinwingEntities>,
    Res<VJoyOutput>,
    Res<Telemetry>,
    Res<FastPathSnapshots>,
) {
    move |mut commands: Commands,
          mut entities: ResMut<WinwingEntities>,
          vjoy: Res<VJoyOutput>,
          telemetry: Res<Telemetry>,
          snapshots: Res<FastPathSnapshots>| {
        #[cfg(feature = "rehearsal")]
        if let Some(scripts) = rehearsal::scripts() {
            info!("Rehearsal with {} panel(s)", scripts.len());
            let start = Instant::now();
            for (i, script) in scripts.into_iter().enumerate() {
                let path = format!("rehearsal {i}");
                let id = WinwingDeviceId { vendor_id: WINWING_VENDOR_ID, product_id: 0, path };
                let entity = commands.spawn(Name::new(id.path.clone())).id();
                entities.map.insert(id.clone(), entity);
                let outputs = GameOutputs { vjoy: vjoy.handle(), telemetry: telemetry.handle() };
                let (tx, snapshots) = (tx.clone(), snapshots.clone());
                let read = rehearsal::reader(script, start);
                thread::spawn(move || read_loop(read, id, tx, outputs, snapshots));
            }
            return;
        }
        let api = match HidApi::new() {
            Ok(api) => api,
            Err(e) => {
                warn!("hidapi init failed, no WinWing input: {e}");
                return;
            }
        };
        let outputs = GameOutputs { vjoy: vjoy.handle(), telemetry: telemetry.handle() };
        let snapshots = (*snapshots).clone();

        let mut opened = 0;
        for info in api.device_list() {
            if info.vendor_id() != WINWING_VENDOR_ID {
                continue;
            }
            let id = WinwingDeviceId {
                vendor_id: info.vendor_id(),
                product_id: info.product_id(),
                path: info.path().to_string_lossy().to_string(),
            };
            let product_string = info.product_string().unwrap_or("?").to_string();
            let serial = info.serial_number().unwrap_or("?").to_string();
            let usage_page = info.usage_page();
            let usage = info.usage();
            info!(
                "WinWing HID: vendor=0x{:04X} product=0x{:04X} usage_page=0x{:04X} usage=0x{:04X} product_string={:?} serial={:?} path={:?}",
                id.vendor_id, id.product_id, usage_page, usage, product_string, serial, id.path
            );

            // One Bevy entity per device. Name is what `handle_mfd_input` uses
            // as the claim key, so it must be stable and unique per physical
            // device. (Two MFDs of the same product still have distinct paths.)
            let entity_name = format!(
                "WinWing {:04X}:{:04X} @{}",
                id.vendor_id, id.product_id, id.path
            );
            let entity = commands.spawn(Name::new(entity_name)).id();
            entities.map.insert(id.clone(), entity);

            let path = info.path().to_owned();
            let id_for_thread = id.clone();
            let tx = tx.clone();
            let outputs = outputs.clone();
            let snapshots = snapshots.clone();
            thread::Builder::new()
                .name(format!("winwing-{:04X}", id.product_id))
                .spawn(move || run_device_thread(path, id_for_thread, tx, outputs, snapshots))
                .expect("spawn winwing thread");
            opened += 1;
        }
        if opened == 0 {
            warn!("No WinWing HID devices found (vendor 0x{:04X}).", WINWING_VENDOR_ID);
        } else {
            info!("Started {opened} WinWing HID read thread(s).");
        }
    }
}

/// Opens a device and reads it until it is gone.
fn run_device_thread(
    path: std::ffi::CString,
    id: WinwingDeviceId,
    tx: Sender<WinwingEvent>,
    outputs: GameOutputs,
    snapshots: FastPathSnapshots,
) {
    let api = match HidApi::new() {
        Ok(api) => api,
        Err(e) => {
            warn!("hidapi reinit failed in thread for {:?}: {e}", id);
            return;
        }
    };
    let device = match api.open_path(&path) {
        Ok(d) => d,
        Err(e) => {
            warn!("Failed to open WinWing HID device {:?}: {e}", id);
            return;
        }
    };
    info!("WinWing HID opened: {:?}", id);
    read_loop(|buf| device.read(buf).map_err(|e| e.to_string()), id, tx, outputs, snapshots);
}

/// Per-device read loop. Blocks on `read`, filters to the MFD's button
/// report id (`0x01`), and diffs consecutive button reports to extract per-bit
/// press/release events. `read` puts one report into the buffer and gives its length.
///
/// For bezel slots that map to a vJoy or game-action button on the device's
/// current page (per `snapshots`), this drives the game *directly from this
/// thread* — so press latency is independent of the Bevy frame rate. The
/// event is still forwarded on `tx` for the (now cosmetic, allowed-to-lag)
/// on-screen highlight.
fn read_loop(
    mut read: impl FnMut(&mut [u8]) -> Result<usize, String>,
    id: WinwingDeviceId,
    tx: Sender<WinwingEvent>,
    outputs: GameOutputs,
    snapshots: FastPathSnapshots,
) {
    let mut buf = [0u8; 128];
    let mut panel = Panel::default();

    loop {
        let n = match read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                warn!("WinWing HID read error ({:?}): {e}", id);
                panel.unplugged(&outputs);
                let _ = tx.send(WinwingEvent::Gone(id));
                return;
            }
        };
        if n == 0 {
            continue;
        }
        let report = &buf[..n];
        if report[0] != BUTTON_REPORT_ID {
            // Firmware telemetry / other sub-reports. Ignore — only the
            // button report has user input.
            continue;
        }
        for event in panel.report(&id, report, Instant::now(), &outputs, &snapshots) {
            let _ = tx.send(WinwingEvent::Button(event));
        }
    }
}

/// Drains queued button transitions and turns them into `MfdInput` events.
/// Slot bezel buttons (HID raw ids in `SIDE_BUTTONS`) fire press AND release;
/// DAY/NIGHT/ROOT fire on release only, matching the Python behaviour.
pub fn drain_winwing_events(
    channel: Res<WinwingChannel>,
    entities: Res<WinwingEntities>,
    mut out: EventWriter<MfdInput>,
) {
    loop {
        let ev = match channel.0.try_recv() {
            Ok(WinwingEvent::Button(ev)) => ev,
            Ok(WinwingEvent::Gone(device)) => {
                if let Some(panel) = entities.entity_for(&device) {
                    out.write(MfdInput::Unplugged { panel });
                }
                continue;
            }
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => {
                warn!("WinWing event channel disconnected — HID threads died.");
                break;
            }
        };
        let Some(panel) = entities.entity_for(&ev.device) else {
            continue;
        };

        if let Some(slot) = slot_for_hid(ev.raw_button_id) {
            if ev.resting {
                out.write(MfdInput::SlotRested { panel, slot });
            } else if ev.pressed {
                let WinwingButtonEvent { alone, page, sent, .. } = ev;
                out.write(MfdInput::SlotPressed { panel, slot, alone, page, sent });
            } else {
                out.write(MfdInput::SlotReleased { panel, slot });
            }
            continue;
        }
        if ev.pressed {
            // DAY/NIGHT/ROOT only fire on release, like Python.
            if is_button(ev.raw_button_id) {
                out.write(MfdInput::ControlPressed { panel });
            }
            continue;
        }
        match ev.raw_button_id {
            DAY_BUTTON => {
                out.write(MfdInput::DayPressed { panel });
            }
            NIGHT_BUTTON => {
                out.write(MfdInput::NightPressed { panel });
            }
            ROOT_BUTTON => {
                out.write(MfdInput::RootPressed { panel });
            }
            GAIN_UP_BUTTON => {
                out.write(MfdInput::GainUpPressed { panel });
            }
            GAIN_DOWN_BUTTON => {
                out.write(MfdInput::GainDownPressed { panel });
            }
            _ => {}
        }
    }
}

/// Builds the [`FastPathSnapshots`] map that the HID read threads consult on the
/// fast path. Runs every frame, but writes the map only when it is another one, so
/// that the threads hardly ever have to wait.
///
/// The whole map is built each time: there are only a handful of windows and ~20
/// buttons each, which is cheaper than keeping track of all that a button can
/// depend on. Only `BoundJoystick` windows on a `Registered` page contribute —
/// the init page has no game controls, and an unbound device can't be keyed.
pub fn update_fast_path_snapshots(
    snapshots: Res<FastPathSnapshots>,
    entities: Res<WinwingEntities>,
    registry: Res<PageRegistry>,
    ship: Res<Ship>,
    design: Res<Design>,
    designs: Res<Designs>,
    time: Res<Time<Real>>,
    windows: Query<Shown>,
) {
    // Built before taking the lock, so a press never waits for more than a swap.
    let mut map = HashMap::new();
    let before = snapshots.map.read().unwrap_or_else(PoisonError::into_inner);
    let common = Common {
        ship: &ship.0,
        registry: &registry,
        in_use: windows.iter().filter(|mfd| mfd.bound.is_some()).count(),
        design_key: designs.choice(),
        now: time.elapsed(),
    };
    for mfd in &windows {
        let Some(bound) = &mfd.bound else { continue };
        let Some(device) = entities.device_for(bound.panel) else { continue };
        let CurrentPage::Registered(id) = *mfd.page else { continue };
        let mut slots = match *design {
            Design::Classic | Design::Modern => {
                let Some(page) = registry.get(id) else { continue };
                f16::slots(page, &ship.0.controls)
            }
            Design::Futuristic => {
                let seen = Seen::new(&mfd, common);
                futuristic::slots(&seen, &mfd.futuristic)
            }
        };
        if *design != Design::Classic && mfd.held.scan.is_some() {
            slots.outputs.retain(|_, output| *output != GameOutput::Action(actions::SCAN));
        }
        let last = before.get(device);
        // Another design has the same page under another name.
        let leaves = last.is_some_and(|last| last.slots.rest_after) && !slots.rest_after;
        let left = if leaves { Some(Instant::now()) } else { last.and_then(|last| last.left) };
        map.insert(device.clone(), DeviceFastPathMap { page: id, slots, left });
    }
    let same = *before == map;
    drop(before);
    if same && !snapshots.map.is_poisoned() {
        return;
    }
    // Whatever broke while it was locked, it is whole again after this.
    snapshots.map.clear_poison();
    match snapshots.map.write() {
        Ok(mut current) => *current = map,
        Err(_) => warn!("fast-path snapshot lock poisoned — skipping rebuild"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buttons::{ButtonKind, Face};
    use crate::f16::Page;
    use crate::input::BoundJoystick;
    use crate::mfd_window::MfdWindow;
    use crate::ship::Reading;
    use crate::telemetry::Command;
    use std::time::Duration;
    use tokio::sync::mpsc::UnboundedReceiver;

    const LIGHTS: GameAction = GameAction::tap("v_lights");

    const fn confirm(name: &'static str) -> GameAction {
        let hold = Duration::from_secs(1);
        GameAction { name, press: Press::Confirm { hold, tap: None, tap_within: None, alone: false } }
    }

    fn outputs() -> (GameOutputs, UnboundedReceiver<Command>) {
        let (telemetry, sent) = TelemetryHandle::recording();
        (GameOutputs { vjoy: VJoyHandle::unavailable(), telemetry }, sent)
    }

    #[test]
    fn a_release_ends_what_the_press_sent_even_if_the_button_has_changed() {
        let (outputs, mut commands) = outputs();
        let mut down = DownButtons::default();
        let destruct = confirm("v_self_destruct");
        let sent = down.change(10, true, Some(GameOutput::Action(destruct)), &outputs).unwrap();
        assert_eq!(sent.action, destruct);
        assert_eq!(commands.try_recv().unwrap(), Command::Press(sent.press, destruct));

        let none = down.change(10, false, Some(GameOutput::Action(LIGHTS)), &outputs);
        assert_eq!(none, None);
        assert_eq!(commands.try_recv().unwrap(), Command::Release { id: sent.press, tap: true });
        assert!(commands.try_recv().is_err(), "nothing else was sent");
    }

    #[test]
    fn a_second_confirm_on_the_same_mfd_lets_go_of_the_first() {
        let (outputs, mut commands) = outputs();
        let mut down = DownButtons::default();
        let mut press = |slot, action| {
            down.change(slot, true, Some(GameOutput::Action(action)), &outputs).unwrap().press
        };
        let first = press(10, confirm("v_self_destruct"));
        let lights = press(14, LIGHTS);
        let second = press(15, confirm("v_power_set_off"));
        let sent: Vec<_> = std::iter::from_fn(|| commands.try_recv().ok()).collect();
        assert_eq!(
            sent,
            [
                Command::Press(first, confirm("v_self_destruct")),
                Command::Press(lights, LIGHTS),
                Command::Release { id: first, tap: true },
                Command::Press(second, confirm("v_power_set_off")),
            ]
        );
        // Letting go of the first button later has nothing left to end.
        down.change(10, false, None, &outputs);
        assert!(commands.try_recv().is_err());
    }

    #[test]
    fn unplugging_cancels_without_a_tap() {
        let (outputs, mut commands) = outputs();
        let mut down = DownButtons::default();
        let power = GameOutput::Action(confirm("v_power_set_off"));
        let id = down.change(15, true, Some(power), &outputs).unwrap().press;
        down.cancel_all(&outputs);
        commands.try_recv().unwrap();
        assert_eq!(commands.try_recv().unwrap(), Command::Release { id, tap: false });
    }

    #[test]
    fn the_snapshot_follows_the_ship_and_the_page() {
        const PAGE: PageId = PageId("test_page");
        let mut registry = PageRegistry::default();
        let live = ButtonKind::Live(|c| {
            let name = if c.lights == Reading::Is(true) { "v_lights_off" } else { "v_lights_on" };
            let action = Some(GameAction::tap(name));
            Some(Face { label: String::new(), highlighted: false, action, goes_to: None, caption: None })
        });
        registry.register(PAGE, Page::new().with(3, live));
        registry.register(PageId::EMPTY, Page::new());
        let mut app = App::new();
        let device = WinwingDeviceId { vendor_id: 1, product_id: 2, path: "p".into() };
        let panel = app.world_mut().spawn_empty().id();
        app.insert_resource(registry)
            .insert_resource(WinwingEntities { map: HashMap::from([(device.clone(), panel)]) })
            .init_resource::<FastPathSnapshots>()
            .init_resource::<Ship>()
            .init_resource::<Design>()
            .init_resource::<Designs>()
            .init_resource::<Time<Real>>()
            .add_systems(Update, update_fast_path_snapshots);
        let bound = BoundJoystick { panel, name: "x".into() };
        let window = app.world_mut().spawn((MfdWindow { index: 1 }, CurrentPage::Registered(PAGE), bound)).id();
        let sends = |app: &mut App| {
            app.update();
            let map = app.world().resource::<FastPathSnapshots>().map.read().unwrap();
            map[&device].slots.outputs.get(&3).copied()
        };
        let tap = |name| Some(GameOutput::Action(GameAction::tap(name)));
        assert_eq!(sends(&mut app), tap("v_lights_on"));
        // Binding again starts it off without any other change.
        app.world().resource::<FastPathSnapshots>().map.write().unwrap().clear();
        app.world_mut().entity_mut(window).remove::<BoundJoystick>();
        app.update();
        app.world_mut().entity_mut(window).insert(BoundJoystick { panel, name: "x".into() });
        assert_eq!(sends(&mut app), tap("v_lights_on"));
        app.world_mut().resource_mut::<Ship>().0.controls.lights = Reading::Is(true);
        assert_eq!(sends(&mut app), tap("v_lights_off"));
        *app.world_mut().get_mut::<CurrentPage>(window).unwrap() =
            CurrentPage::Registered(PageId::EMPTY);
        assert_eq!(sends(&mut app), None);
    }

    const EJECT: GameAction = confirm("v_eject").alone();
    const POWER: GameAction = GameAction {
        name: "v_power_set_off",
        press: Press::Confirm {
            hold: Duration::from_secs(1),
            tap: Some("v_power_set_on"),
            tap_within: None,
            alone: false,
        },
    };
    const LIMIT: Duration = Duration::from_millis(300);
    const PANEL: PageId = PageId("test_panel");

    fn sent(commands: &mut UnboundedReceiver<Command>) -> Vec<Command> {
        std::iter::from_fn(|| commands.try_recv().ok()).collect()
    }

    /// One MFD as its read thread has it, with the slots of a page.
    struct Bench {
        panel: Panel,
        id: WinwingDeviceId,
        report: Vec<u8>,
        outputs: GameOutputs,
        commands: UnboundedReceiver<Command>,
        snapshots: FastPathSnapshots,
        start: Instant,
        /// How far the clock is from `start`, in milliseconds.
        now: u64,
    }

    impl Bench {
        fn new(slots: &[(u8, GameAction)], rests: &[u8]) -> Self {
            let (outputs, commands) = outputs();
            let id = WinwingDeviceId { vendor_id: 1, product_id: 2, path: "p".into() };
            let mut bench = Self {
                panel: Panel::default(),
                id,
                report: vec![BUTTON_REPORT_ID, 0, 0, 0, 0, 0, 0, 0],
                outputs,
                commands,
                snapshots: FastPathSnapshots::default(),
                start: Instant::now(),
                now: 0,
            };
            bench.page(slots, rests);
            bench.read();
            bench
        }

        fn page(&mut self, slots: &[(u8, GameAction)], rests: &[u8]) {
            let outputs = slots.iter().map(|(slot, action)| (*slot, GameOutput::Action(*action)));
            let map = DeviceFastPathMap {
                page: PANEL,
                slots: Slots {
                    outputs: outputs.collect(),
                    rests: rests.iter().copied().collect(),
                    rest_after: false,
                },
                left: None,
            };
            self.snapshots.map.write().unwrap().insert(self.id.clone(), map);
        }

        fn set(&mut self, raw: u8, down: bool) {
            let byte = &mut self.report[usize::from(raw / 8)];
            *byte = *byte & !(1 << (raw % 8)) | u8::from(down) << (raw % 8);
        }

        fn read(&mut self) -> Vec<WinwingButtonEvent> {
            let now = self.start + Duration::from_millis(self.now);
            self.panel.report(&self.id, &self.report, now, &self.outputs, &self.snapshots)
        }

        fn raw(&mut self, raw: u8, down: bool) -> WinwingButtonEvent {
            self.set(raw, down);
            let mut events = self.read();
            assert_eq!(events.len(), 1);
            events.remove(0)
        }

        fn press(&mut self, slot: u8) -> WinwingButtonEvent {
            self.raw(SIDE_BUTTONS[usize::from(slot)], true)
        }

        fn release(&mut self, slot: u8) -> WinwingButtonEvent {
            self.raw(SIDE_BUTTONS[usize::from(slot)], false)
        }

        fn at(&mut self, millis: u64) -> &mut Self {
            self.now = millis;
            self
        }

        /// The commands since the last call.
        fn sent(&mut self) -> Vec<Command> {
            sent(&mut self.commands)
        }
    }

    #[test]
    fn a_tap_that_comes_too_late_sends_nothing() {
        let after = |action: GameAction, held: Duration| {
            let (outputs, mut commands) = outputs();
            let mut down = DownButtons::default();
            down.change(3, true, Some(GameOutput::Action(action)), &outputs).unwrap();
            let Some(Down::Action(sent)) = down.0.get_mut(&3) else { panic!("it is down") };
            sent.at -= held;
            down.change(3, false, None, &outputs);
            let Some(Command::Release { tap, .. }) = commands.try_recv().ok().and_then(|_| commands.try_recv().ok())
            else {
                panic!("it was let go")
            };
            tap
        };
        let strict = POWER.tap_within(LIMIT);
        assert!(after(strict, LIMIT - Duration::from_millis(50)));
        assert!(!after(strict, LIMIT));
        assert!(!after(strict, LIMIT * 3));
        // Today's switches have no such limit.
        assert!(after(POWER, LIMIT * 3));
    }

    /// Two switches at once are both turned on, however strict they are.
    #[test]
    fn two_quick_power_switches_both_count_as_taps() {
        let shields = GameAction { name: "v_power_set_shields_off", ..POWER };
        for strict in [false, true] {
            let kind = |action: GameAction| if strict { action.tap_within(LIMIT) } else { action };
            let mut bench = Bench::new(&[(0, kind(POWER)), (1, kind(shields))], &[]);
            let first = bench.press(0).sent.unwrap().press;
            let second = bench.press(1).sent.unwrap().press;
            bench.release(0);
            bench.release(1);
            assert_eq!(
                bench.sent(),
                [
                    Command::Press(first, kind(POWER)),
                    Command::Release { id: first, tap: true },
                    Command::Press(second, kind(shields)),
                    Command::Release { id: second, tap: true },
                ]
            );
        }
    }

    #[test]
    fn a_hold_that_must_be_alone_does_not_start_beside_another_button() {
        // A button that does nothing counts as well.
        let mut bench = Bench::new(&[(11, EJECT)], &[]);
        bench.press(2);
        assert_eq!(bench.press(11).sent, None);
        // It doesn't start later either.
        bench.release(2);
        assert_eq!(bench.sent(), []);
        bench.release(11);
        assert!(bench.press(11).sent.is_some());

        // One that was down before the app could tell.
        let mut bench = Bench::new(&[(11, EJECT)], &[]);
        bench.panel = Panel::default();
        bench.set(SIDE_BUTTONS[19], true);
        assert!(bench.read().is_empty(), "the first report is only a baseline");
        assert_eq!(bench.press(11).sent, None);

        // Both in the same report, whichever comes first in it.
        for other in [0, 19] {
            let mut bench = Bench::new(&[(11, EJECT), (0, EJECT), (19, EJECT)], &[]);
            bench.set(SIDE_BUTTONS[11], true);
            bench.set(SIDE_BUTTONS[other], true);
            assert_eq!(bench.read().iter().map(|event| event.sent).collect::<Vec<_>>(), [None; 2]);
            assert_eq!(bench.sent(), []);
        }
    }

    const CONTROLS: [u8; 7] = [
        DAY_BUTTON, NIGHT_BUTTON, GAIN_UP_BUTTON, GAIN_DOWN_BUTTON, CONT_UP_BUTTON,
        CONT_DOWN_BUTTON, ROOT_BUTTON,
    ];

    /// The buttons that are no slots count too, before the hold and at the same time.
    #[test]
    fn a_hold_that_must_be_alone_does_not_start_beside_a_control() {
        for control in CONTROLS {
            for slot in [0, 11, 19] {
                let mut bench = Bench::new(&[(slot, EJECT)], &[]);
                bench.raw(control, true);
                let event = bench.press(slot);
                assert!(event.sent.is_none() && !event.alone, "{control}, {slot}");
                bench.raw(control, false);
                bench.release(slot);
                assert_eq!(bench.sent(), []);

                bench.set(control, true);
                bench.set(SIDE_BUTTONS[usize::from(slot)], true);
                assert!(bench.read().iter().all(|e| e.sent.is_none() && !e.alone));
                assert_eq!(bench.sent(), [], "{control}, {slot}");
                bench.raw(control, false);
                bench.release(slot);
                // A bit that is no button is nothing to wait for.
                bench.raw(63, true);
                let event = bench.press(slot);
                assert!(event.sent.is_some() && event.alone);
            }
        }
    }

    #[test]
    fn a_resting_button_ends_a_hold_that_must_be_alone() {
        let mut bench = Bench::new(&[(10, LIGHTS), (11, EJECT)], &[10]);
        bench.press(10);
        bench.release(10);
        let press = bench.at(100).press(11).sent.unwrap().press;
        bench.sent();
        assert!(bench.at(200).press(10).resting);
        assert_eq!(bench.sent(), [Command::Release { id: press, tap: false }]);
    }

    #[test]
    fn pulling_the_plug_turns_nothing_on_and_fires_nothing() {
        for action in [POWER, POWER.tap_within(LIMIT), EJECT] {
            let mut bench = Bench::new(&[(3, action)], &[]);
            let press = bench.press(3).sent.unwrap().press;
            bench.sent();
            std::mem::take(&mut bench.panel).unplugged(&bench.outputs);
            assert_eq!(bench.sent(), [Command::Release { id: press, tap: false }]);
        }
    }

    #[test]
    fn any_other_button_ends_a_hold_that_must_be_alone_and_sends_nothing_for_it() {
        let mut others: Vec<u8> = SIDE_BUTTONS.into_iter().filter(|raw| *raw != SIDE_BUTTONS[11]).collect();
        others.extend(CONTROLS);
        for raw in others {
            let mut bench = Bench::new(&[(11, EJECT)], &[]);
            let press = bench.press(11).sent.unwrap().press;
            bench.raw(raw, true);
            let cancelled = [Command::Press(press, EJECT), Command::Release { id: press, tap: false }];
            assert_eq!(bench.sent(), cancelled, "{raw}");
            // It stays cancelled until it is pressed again, by itself.
            bench.raw(raw, false);
            bench.release(11);
            assert_eq!(bench.sent(), []);
            assert!(bench.press(11).sent.is_some());
        }
    }

    #[test]
    fn a_hold_that_must_be_alone_goes_on_whatever_else_the_report_says() {
        let mut bench = Bench::new(&[(11, EJECT)], &[]);
        let press = bench.press(11).sent.unwrap().press;
        // A bit that is no button, and one that was let go.
        bench.raw(63, true);
        assert_eq!(bench.sent(), [Command::Press(press, EJECT)]);
        bench.release(11);
        assert_eq!(bench.sent(), [Command::Release { id: press, tap: true }]);
    }

    /// Classic and Modern: other buttons do nothing to a hold.
    #[test]
    fn an_ordinary_hold_starts_and_goes_on_beside_other_buttons() {
        let destruct = confirm("v_self_destruct");
        let mut bench = Bench::new(&[(4, destruct), (8, LIGHTS)], &[]);
        let lights = bench.press(8).sent.unwrap().press;
        let press = bench.press(4).sent.unwrap().press;
        bench.press(6);
        bench.raw(ROOT_BUTTON, true);
        assert_eq!(bench.sent(), [Command::Press(lights, LIGHTS), Command::Press(press, destruct)]);
    }

    #[test]
    fn a_button_rests_for_half_a_second_after_it_is_let_go() {
        let mut bench = Bench::new(&[(10, LIGHTS), (11, LIGHTS)], &[10]);
        assert!(bench.press(10).sent.is_some());
        // The page changes under the finger, and has another button there.
        bench.page(&[(10, EJECT), (11, LIGHTS)], &[]);
        // Counted from here, however long it was down.
        bench.at(5000).release(10);
        bench.sent();
        for (press, release) in [(5001, 5100), (5400, 5499)] {
            let event = bench.at(press).press(10);
            assert!(event.resting && event.sent.is_none());
            bench.at(release).release(10);
        }
        assert_eq!(bench.sent(), []);
        // Its neighbour doesn't rest.
        assert!(!bench.at(5499).press(11).resting);
        assert_eq!(bench.sent().len(), 1);
        bench.release(11);
        let event = bench.at(5500).press(10);
        assert!(!event.resting && event.sent.is_some());
    }

    #[test]
    fn a_press_while_resting_does_not_start_the_rest_anew() {
        let mut bench = Bench::new(&[(10, LIGHTS)], &[10]);
        bench.press(10);
        bench.at(100).release(10);
        assert!(bench.at(300).press(10).resting);
        bench.at(400).release(10);
        assert!(bench.at(600).press(10).sent.is_some());
    }

    #[test]
    fn a_press_says_on_which_page_it_was() {
        assert_eq!(Bench::new(&[], &[]).press(3).page, Some(PANEL));
    }

    #[test]
    fn a_button_that_sends_nothing_can_rest_too() {
        let mut bench = Bench::new(&[], &[10]);
        bench.press(10);
        bench.at(100).release(10);
        bench.page(&[(10, EJECT)], &[]);
        assert_eq!(bench.at(599).press(10).sent, None);
        bench.release(10);
        assert!(bench.at(600).press(10).sent.is_some());
    }

    #[test]
    fn a_running_scan_sends_nothing_in_the_new_designs() {
        use crate::f16::star_citizen::PG_UTIL_OPS;
        use crate::input::{Held, Scan};
        use crate::ship::SeatMode;
        let mut registry = PageRegistry::default();
        f16::builtin::register_all(&mut registry);
        let mut app = App::new();
        let device = WinwingDeviceId { vendor_id: 1, product_id: 2, path: "p".into() };
        let panel = app.world_mut().spawn_empty().id();
        app.insert_resource(registry)
            .insert_resource(WinwingEntities { map: HashMap::from([(device.clone(), panel)]) })
            .init_resource::<FastPathSnapshots>()
            .init_resource::<Ship>()
            .init_resource::<Design>()
            .init_resource::<Designs>()
            .init_resource::<Time<Real>>()
            .add_systems(Update, update_fast_path_snapshots);
        app.world_mut().resource_mut::<Ship>().0.controls.seat_mode = Some(SeatMode::Scan);
        let bound = BoundJoystick { panel, name: "x".into() };
        let page = CurrentPage::Registered(PG_UTIL_OPS);
        let window = app.world_mut().spawn((MfdWindow { index: 1 }, page, bound)).id();
        let scan = Scan { since: Duration::ZERO, until: actions::SCAN_HOLD };
        let mut scans = Vec::new();
        for design in [Design::Classic, Design::Modern] {
            for running in [None, Some(scan)] {
                app.insert_resource(design);
                app.world_mut().get_mut::<Held>(window).unwrap().scan = running;
                app.update();
                let map = app.world().resource::<FastPathSnapshots>().map.read().unwrap();
                let outputs = &map[&device].slots.outputs;
                assert!(outputs.contains_key(&0), "the others stay");
                scans.push(outputs.values().any(|o| *o == GameOutput::Action(actions::SCAN)));
            }
        }
        assert_eq!(scans, [true, true, true, false]);
    }

    #[test]
    fn the_snapshot_is_written_only_when_it_is_another_one() {
        let mut registry = PageRegistry::default();
        f16::builtin::register_all(&mut registry);
        let mut app = App::new();
        let device = WinwingDeviceId { vendor_id: 1, product_id: 2, path: "p".into() };
        let panel = app.world_mut().spawn_empty().id();
        app.insert_resource(registry)
            .insert_resource(WinwingEntities { map: HashMap::from([(device.clone(), panel)]) })
            .init_resource::<FastPathSnapshots>()
            .init_resource::<Ship>()
            .init_resource::<Design>()
            .init_resource::<Designs>()
            .init_resource::<Time<Real>>()
            .add_systems(Update, update_fast_path_snapshots);
        let bound = BoundJoystick { panel, name: "x".into() };
        let page = CurrentPage::Registered(crate::f16::star_citizen::PG_NAV_OPS);
        app.world_mut().spawn((MfdWindow { index: 1 }, page, bound));
        // A map that was replaced is somewhere else in memory.
        let place = |app: &mut App| {
            app.update();
            let map = app.world().resource::<FastPathSnapshots>().map.read().unwrap();
            std::ptr::from_ref(&map[&device]) as usize
        };
        let first = place(&mut app);
        assert_eq!([place(&mut app), place(&mut app)], [first; 2]);
        app.world_mut().resource_mut::<Ship>().0.controls.lights = Reading::Is(true);
        assert_ne!(place(&mut app), first);
    }

    /// Each part of it counts: the page, by which a release is judged, and the rests.
    #[test]
    fn a_change_of_anything_in_the_snapshot_is_passed_on() {
        let mut registry = PageRegistry::default();
        f16::builtin::register_all(&mut registry);
        let mut app = App::new();
        let device = WinwingDeviceId { vendor_id: 1, product_id: 2, path: "p".into() };
        let panels = [1, 2].map(|_| app.world_mut().spawn_empty().id());
        app.insert_resource(registry)
            .insert_resource(WinwingEntities { map: HashMap::from([(device.clone(), panels[0])]) })
            .init_resource::<FastPathSnapshots>()
            .init_resource::<Ship>()
            .init_resource::<Design>()
            .init_resource::<Designs>()
            .init_resource::<Time<Real>>()
            .add_systems(Update, update_fast_path_snapshots);
        let bound = |i: usize| BoundJoystick { panel: panels[i], name: format!("{i}") };
        let page = CurrentPage::Registered(PageId::ROOT);
        let window = app.world_mut().spawn((MfdWindow { index: 1 }, page, bound(0))).id();
        let now = |app: &mut App| {
            app.update();
            let map = app.world().resource::<FastPathSnapshots>().map.read().unwrap();
            (map[&device].page, map[&device].slots.rests.clone())
        };
        let show = |app: &mut App, page| {
            *app.world_mut().get_mut(window).unwrap() = CurrentPage::Registered(page);
        };
        assert_eq!(now(&mut app).0, PageId::ROOT);
        // Neither page sends anything.
        show(&mut app, PageId::SYS);
        assert_eq!(now(&mut app).0, PageId::SYS);

        // The key to swap rests, and comes with the second MFD.
        app.insert_resource(Design::Futuristic);
        show(&mut app, futuristic::ALL_PAGES);
        let (page_now, alone) = now(&mut app);
        assert!(page_now == futuristic::ALL_PAGES && !alone.contains(&10));
        app.world_mut().spawn((MfdWindow { index: 2 }, page, bound(1)));
        let with_swap = &alone | &HashSet::from([10]);
        assert_eq!(now(&mut app), (futuristic::ALL_PAGES, with_swap));
    }

    #[test]
    fn a_broken_lock_is_whole_again_after_the_next_change() {
        let mut bench = Bench::new(&[(3, LIGHTS)], &[]);
        let snapshots = bench.snapshots.clone();
        let broken = std::thread::spawn(move || {
            let _map = snapshots.map.write().unwrap();
            panic!("on purpose, to break the lock");
        });
        assert!(broken.join().is_err());
        assert_eq!(bench.press(3).sent, None);
        bench.release(3);

        let panel = Entity::PLACEHOLDER;
        let mut registry = PageRegistry::default();
        f16::builtin::register_all(&mut registry);
        let mut app = App::new();
        app.insert_resource(registry)
            .insert_resource(WinwingEntities { map: HashMap::from([(bench.id.clone(), panel)]) })
            .insert_resource(bench.snapshots.clone())
            .init_resource::<Ship>()
            .init_resource::<Design>()
            .init_resource::<Designs>()
            .init_resource::<Time<Real>>()
            .add_systems(Update, update_fast_path_snapshots);
        let bound = BoundJoystick { panel, name: "x".into() };
        let page = CurrentPage::Registered(crate::f16::star_citizen::PG_NAV_OPS);
        app.world_mut().spawn((MfdWindow { index: 1 }, page, bound));
        app.update();
        assert!((0..20).any(|slot| bench.press(slot).sent.is_some()));
    }

    #[test]
    fn the_screen_hears_of_a_press_that_was_resting() {
        let (tx, rx) = unbounded();
        let device = WinwingDeviceId { vendor_id: 1, product_id: 2, path: "p".into() };
        let mut app = App::new();
        let panel = app.world_mut().spawn_empty().id();
        app.insert_resource(WinwingChannel(rx))
            .insert_resource(WinwingEntities { map: HashMap::from([(device.clone(), panel)]) })
            .add_event::<MfdInput>()
            .add_systems(Update, drain_winwing_events);
        for (pressed, resting) in [(true, false), (true, true), (false, false)] {
            let raw_button_id = SIDE_BUTTONS[3];
            let (device, page, sent) = (device.clone(), None, None);
            let alone = true;
            let event = WinwingButtonEvent { device, raw_button_id, pressed, alone, page, sent, resting };
            tx.send(WinwingEvent::Button(event)).unwrap();
        }
        for raw_button_id in CONTROLS {
            let (device, page, sent) = (device.clone(), None, None);
            let (pressed, alone, resting) = (true, true, false);
            let event = WinwingButtonEvent { device, raw_button_id, pressed, alone, page, sent, resting };
            tx.send(WinwingEvent::Button(event)).unwrap();
        }
        for alone in [true, false] {
            let (device, page, sent) = (device.clone(), None, None);
            let (raw_button_id, pressed, resting) = (SIDE_BUTTONS[4], true, false);
            let event = WinwingButtonEvent { device, raw_button_id, pressed, alone, page, sent, resting };
            tx.send(WinwingEvent::Button(event)).unwrap();
        }
        app.update();
        let mut events: Vec<_> = app.world_mut().resource_mut::<Events<MfdInput>>().drain().collect();
        // Whether it is the only one that is down goes along.
        assert!(matches!(
            events.split_off(3 + CONTROLS.len())[..],
            [
                MfdInput::SlotPressed { slot: 4, alone: true, .. },
                MfdInput::SlotPressed { slot: 4, alone: false, .. },
            ]
        ));
        // The others too, the moment they go down.
        let controls = events.split_off(3);
        assert_eq!(controls.len(), CONTROLS.len());
        assert!(controls.iter().all(|event| matches!(event, MfdInput::ControlPressed { .. })));
        assert!(matches!(
            events[..],
            [
                MfdInput::SlotPressed { slot: 3, .. },
                MfdInput::SlotRested { slot: 3, .. },
                MfdInput::SlotReleased { slot: 3, .. },
            ]
        ));
    }

    /// Two MFDs in use as in the app: the read thread, the pages behind it, and the prices.
    struct Cockpit {
        app: App,
        windows: [Entity; 2],
        panels: [(Panel, WinwingDeviceId, Vec<u8>); 2],
        outputs: GameOutputs,
        commands: UnboundedReceiver<Command>,
        events: Sender<WinwingEvent>,
    }

    impl Cockpit {
        /// Both in Mining mode, the first on `page` and the second on the next.
        fn new(design: Design, pages: [PageId; 2]) -> Self {
            use crate::input::{ClaimedJoysticks, handle_mfd_input};
            use crate::telemetry::ConfirmResult;
            let mut registry = PageRegistry::default();
            f16::builtin::register_all(&mut registry);
            let (events, rx) = unbounded();
            let mut app = App::new();
            app.insert_resource(registry)
                .insert_resource(design)
                .insert_resource(Designs::of(crate::design::tests::ALL_READY))
                .insert_resource(WinwingChannel(rx))
                .insert_resource(crate::samples::prices())
                .init_resource::<FastPathSnapshots>()
                .init_resource::<ClaimedJoysticks>()
                .init_resource::<Ship>()
                .init_resource::<Time<Real>>()
                .add_event::<MfdInput>()
                .add_event::<ConfirmResult>()
                .add_event::<AppExit>()
                .add_systems(Update, (
                    drain_winwing_events,
                    handle_mfd_input,
                    update_fast_path_snapshots,
                    crate::trade::fill_lists,
                ).chain());
            app.world_mut().resource_mut::<Ship>().0 = crate::samples::ship(SeatMode::Mining);
            let mut map = HashMap::new();
            let mut panels = Vec::new();
            let windows = [0, 1].map(|i| {
                let path = format!("{i}");
                let device = WinwingDeviceId { vendor_id: 1, product_id: 2, path: path.clone() };
                let panel = app.world_mut().spawn(Name::new(path.clone())).id();
                map.insert(device.clone(), panel);
                panels.push((Panel::default(), device, vec![BUTTON_REPORT_ID, 0, 0, 0, 0, 0, 0, 0]));
                let bound = BoundJoystick { panel, name: path };
                let page = CurrentPage::Registered(pages[i as usize]);
                let init = f16::InitPage(Page::new());
                // WPN, UTIL and TRDE.
                let mut row = f16::formats::Formats::at_start(2, 2);
                row.come_back(pages[i as usize]);
                app.world_mut().spawn((MfdWindow { index: i + 1 }, page, bound, init, row)).id()
            });
            app.insert_resource(WinwingEntities { map });
            let (outputs, commands) = outputs();
            let Ok(panels) = panels.try_into() else { panic!("there are two") };
            let mut cockpit = Self { app, windows, panels, outputs, commands, events };
            for i in [0, 1] {
                cockpit.report(i, Duration::ZERO);
            }
            cockpit.app.update();
            cockpit
        }

        /// Reads the buttons of an MFD, `later` than now.
        fn report(&mut self, mfd: usize, later: Duration) {
            let (panel, device, report) = &mut self.panels[mfd];
            let snapshots = self.app.world().resource::<FastPathSnapshots>();
            let now = Instant::now() + later;
            for event in panel.report(device, report, now, &self.outputs, snapshots) {
                self.events.send(WinwingEvent::Button(event)).unwrap();
            }
        }

        /// Moves a button of the first MFD, `millis` from now. Gives what that sent.
        fn set(&mut self, raw: u8, down: bool, millis: u64) -> Vec<Command> {
            let byte = &mut self.panels[0].2[usize::from(raw / 8)];
            *byte = *byte & !(1 << (raw % 8)) | u8::from(down) << (raw % 8);
            self.report(0, Duration::from_millis(millis));
            self.app.update();
            sent(&mut self.commands)
        }

        fn slot(&mut self, slot: u8, down: bool, millis: u64) -> Vec<Command> {
            self.set(SIDE_BUTTONS[usize::from(slot)], down, millis)
        }

        fn tap(&mut self, slot: u8, millis: u64) -> Vec<Command> {
            let mut sent = self.slot(slot, true, millis);
            sent.extend(self.slot(slot, false, millis));
            sent
        }

        fn page(&self, mfd: usize) -> PageId {
            let page = self.app.world().get::<CurrentPage>(self.windows[mfd]).unwrap();
            let CurrentPage::Registered(page) = *page else { panic!("it has a page") };
            page
        }

        fn trade(&self, mfd: usize) -> &crate::trade::Trade {
            self.app.world().get(self.windows[mfd]).unwrap()
        }
    }

    use crate::f16::star_citizen as sc;
    use crate::futuristic::pages as fp;
    use crate::ship::SeatMode;

    /// The page of one ore with the list that it belongs to, in every design.
    const ORE_PAGES: [(Design, PageId, PageId); 3] = [
        (Design::Classic, sc::PG_UTIL_ORE, sc::PG_UTIL_OPS),
        (Design::Modern, sc::PG_UTIL_ORE, sc::PG_UTIL_OPS),
        (Design::Futuristic, fp::ORE, fp::WORK),
    ];

    /// Sends something in Mining mode on the list, where the page of one ore has a line to
    /// move: the third module of the head, or the fixed one.
    const TOOL: u8 = 3;

    #[test]
    fn the_page_of_one_ore_opens_and_closes_with_one_button_and_sends_nothing() {
        for (design, ore, list) in ORE_PAGES {
            let mut cockpit = Cockpit::new(design, [list; 2]);
            assert_eq!((cockpit.tap(15, 0), cockpit.page(0)), (vec![], ore), "{design:?}");
            // Nothing on it goes to the game, however long it is held.
            for slot in (0..5).chain(10..15).chain(16..20).chain([9, 15]) {
                if slot == 9 && design == Design::Futuristic {
                    continue; // A page of its own.
                }
                assert_eq!(cockpit.slot(slot, true, 5_000), [], "{design:?} {slot}");
                assert_eq!(cockpit.slot(slot, false, 9_000), [], "{design:?} {slot}");
                assert_eq!(cockpit.page(0), if slot == 15 { list } else { ore }, "{design:?} {slot}");
            }
            assert_eq!((cockpit.page(1), cockpit.trade(1).ore.chosen()), (list, None));
        }
    }

    /// The first and second key move one line, the fourth and fifth the other, and GAIN
    /// goes to the next ore, all in the same frame.
    #[test]
    fn the_page_of_one_ore_has_two_lines_and_gain_goes_to_the_next() {
        for (design, _, list) in ORE_PAGES {
            let mut cockpit = Cockpit::new(design, [list; 2]);
            cockpit.tap(15, 0);
            let state = |cockpit: &Cockpit| {
                let one = &cockpit.trade(0).one_ore;
                (one.name.clone(), one.sell.line(), one.refine.line())
            };
            let first = state(&cockpit).0;
            let mut seen = Vec::new();
            for slot in [1, 1, 4, 0, 4, 4, 3, 2, 10, 14] {
                cockpit.tap(slot, 0);
                let (name, sell, refine) = state(&cockpit);
                assert_eq!(name, first);
                seen.push((sell, refine));
            }
            let still = (1, 2);
            assert_eq!(
                seen,
                [(1, 0), (2, 0), (2, 1), (1, 1), (1, 2), (1, 3), still, still, still, still],
                "{design:?}",
            );
            cockpit.set(GAIN_DOWN_BUTTON, true, 0);
            cockpit.set(GAIN_DOWN_BUTTON, false, 0);
            let next = cockpit.trade(0).ore.offers()[1].name.clone();
            assert_eq!(state(&cockpit), (next.clone(), 0, 0));
            // Back on the list, that one is selected.
            cockpit.tap(15, 0);
            assert_eq!((cockpit.page(0), cockpit.trade(0).ore.line()), (list, 1));
            cockpit.tap(15, 0);
            assert_eq!(state(&cockpit), (next, 0, 0));
        }
    }

    #[test]
    fn what_sends_something_rests_after_the_page_of_one_ore() {
        for (design, _, list) in ORE_PAGES {
            let mut cockpit = Cockpit::new(design, [list; 2]);
            assert_eq!(cockpit.tap(TOOL, 0).len(), 2, "{design:?}: it works at first");
            cockpit.tap(15, 0);
            assert_eq!(cockpit.tap(TOOL, 0), [], "{design:?}: it moves a line");
            cockpit.tap(15, 0);
            assert_eq!(cockpit.page(0), list);
            assert_eq!(cockpit.tap(TOOL, 0), [], "{design:?}");
            // A press that begins within the rest does nothing, however long it lasts.
            assert_eq!(cockpit.slot(TOOL, true, 400), [], "{design:?}");
            assert_eq!(cockpit.slot(TOOL, false, 5_000), [], "{design:?}");
            // What only moves about doesn't have to wait.
            let (up, down) = if design == Design::Futuristic { (0, 1) } else { (14, 13) };
            let line = cockpit.trade(0).ore.line();
            cockpit.tap(down, 0);
            assert_eq!(cockpit.trade(0).ore.line(), line + 1, "{design:?}");
            cockpit.tap(up, 0);
            assert_eq!(cockpit.trade(0).ore.line(), line, "{design:?}");
            assert_eq!(cockpit.tap(TOOL, 510).len(), 2, "{design:?}: it is over");
        }
    }

    /// To jettison the cargo takes a hold. If that begins within the rest, it never comes to
    /// anything.
    #[test]
    fn a_hold_that_begins_within_the_rest_does_nothing() {
        for (design, _, list) in ORE_PAGES {
            let slot = if design == Design::Futuristic { 11 } else { 9 };
            let mut cockpit = Cockpit::new(design, [list; 2]);
            let held = |cockpit: &Cockpit| {
                cockpit.app.world().get::<crate::input::Held>(cockpit.windows[0]).unwrap().prompt
            };
            cockpit.tap(15, 0);
            cockpit.tap(15, 0);
            assert_eq!(cockpit.slot(slot, true, 450), [], "{design:?}");
            assert_eq!(held(&cockpit), None);
            assert_eq!(cockpit.slot(slot, false, 9_000), [], "{design:?}");
            assert_eq!(cockpit.slot(slot, true, 9_000).len(), 1, "{design:?}");
            assert!(held(&cockpit).is_some());
        }
    }

    /// Which way out it is makes no difference: the bottom row, the knob, or the other MFD.
    #[test]
    fn what_sends_something_rests_whichever_way_the_page_was_left() {
        /// A slot that sends something on `page`, but not on the way out.
        fn sender(cockpit: &Cockpit, not: u8) -> u8 {
            let map = cockpit.app.world().resource::<FastPathSnapshots>().map.read().unwrap();
            let outputs = &map[&cockpit.panels[0].1].slots.outputs;
            let sends = |slot: &u8| matches!(outputs.get(slot), Some(GameOutput::Action(_)));
            (0..20).find(|slot| sends(slot) && *slot != not).unwrap()
        }
        for (design, ore, list) in ORE_PAGES {
            // The second MFD shows a page with keys that send something.
            let other = if design == Design::Futuristic { fp::SHIP } else { sc::PG_SHIP_OPS };
            for way in 0..3 {
                let mut cockpit = Cockpit::new(design, [list, other]);
                cockpit.tap(15, 0);
                assert_eq!(cockpit.page(0), ore);
                let slots: &[u8] = match (way, design) {
                    // The first page of the row.
                    (0, Design::Futuristic) => &[5],
                    (0, _) => &[6],
                    (1, _) => {
                        cockpit.set(ROOT_BUTTON, true, 0);
                        cockpit.set(ROOT_BUTTON, false, 0);
                        assert_ne!(cockpit.page(0), ore);
                        // From there a tab, or GAMES and then STAR CITIZEN.
                        if design == Design::Futuristic { &[5] } else { &[5, 0] }
                    }
                    // The key to swap is on All pages there, so that page is left already.
                    (_, Design::Futuristic) => continue,
                    _ => &[5],
                };
                slots.iter().for_each(|slot| _ = cockpit.tap(*slot, 0));
                assert_ne!(cockpit.page(0), ore, "{design:?} {way}");
                if way == 2 {
                    assert_eq!([cockpit.page(0), cockpit.page(1)], [other, ore]);
                    assert_eq!(cockpit.trade(1).one_ore.name, "Quantainium");
                }
                let sender = sender(&cockpit, slots[slots.len() - 1]);
                assert_eq!(cockpit.tap(sender, 0), [], "{design:?} {way} {sender}");
                assert!(!cockpit.tap(sender, 510).is_empty(), "{design:?} {way} {sender}");
            }
        }
    }

    /// A key that is still down when the page goes was pressed for the page that is gone.
    #[test]
    fn a_key_held_while_the_page_of_one_ore_closes_does_nothing() {
        for (design, _, list) in ORE_PAGES {
            let mut cockpit = Cockpit::new(design, [list; 2]);
            cockpit.tap(15, 0);
            assert_eq!(cockpit.slot(TOOL, true, 0), []);
            cockpit.tap(15, 0);
            assert_eq!(cockpit.page(0), list);
            let line = cockpit.trade(0).ore.line();
            // Let go of after the rest.
            assert_eq!(cockpit.slot(TOOL, false, 2_000), [], "{design:?}");
            assert_eq!((cockpit.page(0), cockpit.trade(0).ore.line()), (list, line));
            // The other way round, what was pressed on the list moves no line of the ore.
            let sent = cockpit.slot(TOOL, true, 2_000);
            assert_eq!(sent.len(), 1, "{design:?}");
            cockpit.tap(15, 2_000);
            assert_eq!(cockpit.slot(TOOL, false, 2_000).len(), 1, "what it sent ends");
            assert_eq!(cockpit.trade(0).one_ore.refine.line(), 0, "{design:?}");
        }
    }

    #[test]
    fn the_page_of_one_ore_stays_through_a_change_of_mode_and_of_design() {
        let mut cockpit = Cockpit::new(Design::Classic, [PageId::SYS, sc::PG_UTIL_OPS]);
        let second = cockpit.windows[1];
        *cockpit.app.world_mut().get_mut(second).unwrap() = CurrentPage::Registered(sc::PG_UTIL_ORE);
        {
            let mut trade = cockpit.app.world_mut().get_mut::<crate::trade::Trade>(second).unwrap();
            for key in [
                crate::trade::TradeKey::OneOre { open: false },
                crate::trade::TradeKey::SellAt { up: false },
                crate::trade::TradeKey::RefineAt { up: false },
            ] {
                trade.press(key);
            }
        }
        let lines = |cockpit: &Cockpit| {
            let one = &cockpit.trade(1).one_ore;
            (one.name.clone(), one.sell.line(), one.refine.line())
        };
        let before = lines(&cockpit);
        assert_eq!(before, ("Quantainium".into(), 1, 1));
        cockpit.app.world_mut().resource_mut::<Ship>().0.controls.seat_mode = Some(SeatMode::Salvage);
        for page in [sc::PG_UTIL_ORE, fp::ORE, sc::PG_UTIL_ORE] {
            cockpit.tap(Design::SLOT, 0);
            assert_eq!((cockpit.page(1), lines(&cockpit)), (page, before.clone()));
            // In another design it is the same page, so nothing has been left.
            let map = cockpit.app.world().resource::<FastPathSnapshots>().map.read().unwrap();
            assert_eq!(map[&cockpit.panels[1].1].left, None);
        }
    }

    /// Salvage has the head there, and with the prices hidden there is nothing to open.
    #[test]
    fn the_page_of_one_ore_opens_only_from_a_list() {
        for (design, _, list) in ORE_PAGES {
            let mut cockpit = Cockpit::new(design, [list; 2]);
            // The key that hides the prices.
            cockpit.tap(16, 0);
            assert_eq!((cockpit.tap(15, 0), cockpit.page(0)), (vec![], list), "{design:?}");
            cockpit.tap(16, 0);
            cockpit.app.world_mut().resource_mut::<Ship>().0.controls.seat_mode =
                Some(SeatMode::Salvage);
            cockpit.app.update();
            assert_eq!(cockpit.tap(15, 0).len(), 2, "{design:?}: the head");
            assert_eq!(cockpit.page(0), list);
            cockpit.app.insert_resource(crate::uex::UexData::default());
            cockpit.app.world_mut().resource_mut::<Ship>().0.controls.seat_mode =
                Some(SeatMode::Mining);
            cockpit.app.update();
            assert_eq!((cockpit.tap(15, 0), cockpit.page(0)), (vec![], list), "{design:?}");
        }
    }
}
