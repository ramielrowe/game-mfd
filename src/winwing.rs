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

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Instant;

use bevy::prelude::*;
use crossbeam_channel::{Receiver, Sender, TryRecvError, unbounded};
use hidapi::HidApi;
use tracing::{debug, info, warn};

use crate::buttons::{
    DAY_BUTTON, GAIN_DOWN_BUTTON, GAIN_UP_BUTTON, GameAction, GameOutput, NIGHT_BUTTON, Press,
    ROOT_BUTTON, slot_for_hid,
};
use crate::design::{Design, Designs};
use crate::f16::{self, CurrentPage, PageId, PageRegistry};
use crate::futuristic;
use crate::input::MfdInput;
use crate::seen::{Seen, Shown, in_steps};
use crate::telemetry::{PressId, Ship, Telemetry, TelemetryHandle};
use crate::vjoy::{VJoyHandle, VJoyOutput};

pub const WINWING_VENDOR_ID: u16 = 0x4098;

/// The single HID report id we expect to carry MFD bezel button state.
/// Verified empirically against the hardware — other report ids (`0x02`) are
/// firmware telemetry and never represent user input.
const BUTTON_REPORT_ID: u8 = 0x01;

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
    /// The page this MFD's buttons worked from, which can be a frame behind the
    /// one on screen. `None` before the MFD is in use.
    pub page: Option<PageId>,
    /// The game action this press started, if any.
    pub sent: Option<SentAction>,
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

/// Bevy-side mapping from WinWing device → Bevy entity. The entity stands in
/// for a "gamepad" in `MfdInput` events so the existing input dispatch in
/// `crate::input` doesn't need to know about HID specifically.
#[derive(Resource, Default)]
pub struct WinwingEntities {
    map: HashMap<WinwingDeviceId, Entity>,
}

impl WinwingEntities {
    pub fn entity_for(&self, id: &WinwingDeviceId) -> Option<Entity> {
        self.map.get(id).copied()
    }

    /// Reverse lookup: the WinWing device a Bevy entity stands in for, if any.
    /// Used by [`update_fast_path_snapshots`] to map a window's `BoundJoystick`
    /// entity back to the HID device its read thread is keyed on.
    pub fn device_for(&self, entity: Entity) -> Option<&WinwingDeviceId> {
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
            Down::Action(sent) => self.telemetry.release(sent.press),
        }
    }

    /// Ends a hold because the MFD is gone or another hold took over, not because
    /// the player let go.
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

    /// The MFD is gone.
    fn cancel_all(self, outputs: &GameOutputs) {
        for down in self.0.into_values() {
            outputs.cancel(down);
        }
    }
}

fn is_confirm(output: GameOutput) -> bool {
    matches!(output, GameOutput::Action(GameAction { press: Press::Confirm { .. }, .. }))
}

/// For one WinWing device, what each bezel slot sends on the page that device's
/// window currently shows, with the ship as it is now. A slot that isn't there
/// sends nothing to the game.
struct DeviceFastPathMap {
    page: PageId,
    outputs: HashMap<u8, GameOutput>,
}

/// Shared snapshot handed to the WinWing HID read threads so a bezel press can
/// drive the game directly, decoupled from the Bevy frame rate.
///
/// Written by [`update_fast_path_snapshots`] when a window's current page or the
/// ship state changes, or a device is bound (a few times a second
/// at most); read by [`run_device_thread`] on every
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

/// Per-device read loop. Blocks on `device.read`, filters to the MFD's button
/// report id (`0x01`), and diffs consecutive button reports to extract per-bit
/// press/release events.
///
/// For bezel slots that map to a vJoy or game-action button on the device's
/// current page (per `snapshots`), this drives the game *directly from this
/// thread* — so press latency is independent of the Bevy frame rate. The
/// event is still forwarded on `tx` for the (now cosmetic, allowed-to-lag)
/// on-screen highlight.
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

    let mut buf = [0u8; 128];
    let mut last_button_report: Vec<u8> = Vec::new();
    let mut down = DownButtons::default();

    loop {
        let n = match device.read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                warn!("WinWing HID read error ({:?}): {e}", id);
                down.cancel_all(&outputs);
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

        if !last_button_report.is_empty() && last_button_report.len() == report.len() {
            for byte_idx in 1..report.len() {
                let prev = last_button_report[byte_idx];
                let curr = report[byte_idx];
                if prev == curr {
                    continue;
                }
                let diff = prev ^ curr;
                for bit in 0..8u8 {
                    if diff & (1 << bit) == 0 {
                        continue;
                    }
                    let raw = byte_idx as u16 * 8 + bit as u16;
                    if raw > u8::MAX as u16 {
                        continue;
                    }
                    let pressed = curr & (1 << bit) != 0;
                    let raw_button_id = raw as u8;
                    debug!(
                        "winwing button transition: product=0x{:04X} byte={} bit={} raw={} pressed={}",
                        id.product_id, byte_idx, bit, raw_button_id, pressed
                    );
                    // Fast path: if this bezel slot maps to a game control on
                    // the device's current page, send it now rather than
                    // waiting for a Bevy frame to drain the channel below. A
                    // poisoned lock just skips the fast path — input still
                    // flows via `tx`, so a bad lock can't wedge the device.
                    let mut page = None;
                    let sent = slot_for_hid(raw_button_id).and_then(|slot| {
                        let map = snapshots.map.read().ok();
                        let output = map.and_then(|m| {
                            let device = m.get(&id)?;
                            page = Some(device.page);
                            device.outputs.get(&slot).copied()
                        });
                        down.change(slot, pressed, output, &outputs)
                    });
                    let _ = tx.send(WinwingEvent::Button(WinwingButtonEvent {
                        device: id.clone(),
                        raw_button_id,
                        pressed,
                        page,
                        sent,
                    }));
                }
            }
        }
        last_button_report = report.to_vec();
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
                if let Some(gamepad) = entities.entity_for(&device) {
                    out.write(MfdInput::Unplugged { gamepad });
                }
                continue;
            }
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => {
                warn!("WinWing event channel disconnected — HID threads died.");
                break;
            }
        };
        let Some(gamepad) = entities.entity_for(&ev.device) else {
            continue;
        };

        if let Some(slot) = slot_for_hid(ev.raw_button_id) {
            if ev.pressed {
                out.write(MfdInput::SlotPressed { gamepad, slot, page: ev.page, sent: ev.sent });
            } else {
                out.write(MfdInput::SlotReleased { gamepad, slot });
            }
            continue;
        }
        if ev.pressed {
            // DAY/NIGHT/ROOT only fire on release, like Python.
            continue;
        }
        match ev.raw_button_id {
            DAY_BUTTON => {
                out.write(MfdInput::DayPressed { gamepad });
            }
            NIGHT_BUTTON => {
                out.write(MfdInput::NightPressed { gamepad });
            }
            ROOT_BUTTON => {
                out.write(MfdInput::RootPressed { gamepad });
            }
            GAIN_UP_BUTTON => {
                out.write(MfdInput::GainUpPressed { gamepad });
            }
            GAIN_DOWN_BUTTON => {
                out.write(MfdInput::GainDownPressed { gamepad });
            }
            _ => {}
        }
    }
}

/// Rebuilds the [`FastPathSnapshots`] map the HID read threads consult on the
/// fast path. Runs every frame but does real work only when a window's current
/// page or the ship state changes, or a device is freshly bound — the only
/// things the `slot → output` mapping depends on.
///
/// The whole map is rebuilt on any change: there are only a handful of windows
/// and ~20 buttons each, so a full walk is cheaper than tracking per-device
/// deltas. Only `BoundJoystick` windows on a `Registered` page contribute —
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
    // A device is bound the same frame its `CurrentPage` is set to ROOT, but
    // the `BoundJoystick` insert is a deferred command — so it first appears
    // (as `is_added`) a frame later, when `CurrentPage` is no longer changed.
    // Both checks are needed to catch a bind.
    let dirty = ship.is_changed()
        || design.is_changed()
        || windows.iter().any(|mfd| {
            mfd.page.is_changed()
                || mfd.futuristic.is_changed()
                || mfd.bound.as_ref().is_some_and(|b| b.is_added())
        });
    if !dirty {
        return;
    }

    // Built before taking the lock, so a press never waits for more than a swap.
    let mut map = HashMap::new();
    let in_use = windows.iter().filter(|mfd| mfd.bound.is_some()).count();
    for mfd in &windows {
        let Some(bound) = &mfd.bound else { continue };
        let Some(device) = entities.device_for(bound.gamepad) else { continue };
        let CurrentPage::Registered(id) = *mfd.page else { continue };
        let outputs = match *design {
            Design::Classic | Design::Modern => {
                let Some(page) = registry.get(id) else { continue };
                f16::outputs(page, &ship.0.controls)
            }
            Design::Futuristic => {
                let seen = Seen::new(&mfd, &ship.0, in_use, &designs, in_steps(time.elapsed()));
                futuristic::outputs(&seen, &mfd.futuristic)
            }
        };
        map.insert(device.clone(), DeviceFastPathMap { page: id, outputs });
    }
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
        GameAction { name, press: Press::Confirm { hold, tap: None } }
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
        let gamepad = app.world_mut().spawn_empty().id();
        app.insert_resource(registry)
            .insert_resource(WinwingEntities { map: HashMap::from([(device.clone(), gamepad)]) })
            .init_resource::<FastPathSnapshots>()
            .init_resource::<Ship>()
            .init_resource::<Design>()
            .init_resource::<Designs>()
            .init_resource::<Time<Real>>()
            .add_systems(Update, update_fast_path_snapshots);
        let bound = BoundJoystick { gamepad, name: "x".into() };
        let window = app.world_mut().spawn((MfdWindow { index: 1 }, CurrentPage::Registered(PAGE), bound)).id();
        let sends = |app: &mut App| {
            app.update();
            let map = app.world().resource::<FastPathSnapshots>().map.read().unwrap();
            map[&device].outputs.get(&3).copied()
        };
        let tap = |name| Some(GameOutput::Action(GameAction::tap(name)));
        assert_eq!(sends(&mut app), tap("v_lights_on"));
        // Binding again starts it off without any other change.
        app.world().resource::<FastPathSnapshots>().map.write().unwrap().clear();
        app.world_mut().entity_mut(window).remove::<BoundJoystick>();
        app.update();
        app.world_mut().entity_mut(window).insert(BoundJoystick { gamepad, name: "x".into() });
        assert_eq!(sends(&mut app), tap("v_lights_on"));
        app.world_mut().resource_mut::<Ship>().0.controls.lights = Reading::Is(true);
        assert_eq!(sends(&mut app), tap("v_lights_off"));
        *app.world_mut().get_mut::<CurrentPage>(window).unwrap() =
            CurrentPage::Registered(PageId::EMPTY);
        assert_eq!(sends(&mut app), None);
    }
}
