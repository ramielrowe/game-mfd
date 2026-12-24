//! Joystick → MFD button event dispatch.
//!
//! WinWing MFDs appear as gamepads named `WINWING MFD1-L`, `WINWING MFD1-R`,
//! `WINWING MFD1-C`. Each Bevy MFD window claims one of these on its init page;
//! after that, only events from the bound device drive that window.

use std::collections::HashSet;
use std::time::Duration;

use bevy::ecs::query::QueryData;
use bevy::input::gamepad::{Gamepad, GamepadButton, GamepadButtonChangedEvent, GamepadConnectionEvent};
use bevy::prelude::*;
use tracing::{debug, info};

use crate::buttons::{
    DAY_BUTTON, GAIN_DOWN_BUTTON, GAIN_UP_BUTTON, GameAction, NIGHT_BUTTON, Press, ROOT_BUTTON,
    slot_for_hid,
};
use crate::actions::{self, CONFIRM_HOLD};
use crate::classic::settings::MfdSettings;
use crate::classic::trade_text::LINES;
use crate::design::{Design, Designs};
use crate::f16::{self, CurrentPage, InitPage, PageId, PageRegistry};
use crate::f16::formats::Formats;
use crate::futuristic;
use crate::mfd_window::MfdWindow;
use crate::modern;
use crate::seen::{self, Ask, Common, Mine, Seen, in_steps};
use crate::ship::{SeatMode, ShipState};
use crate::telemetry::{CONFIRM_SETTLE, ConfirmResult, Outcome, PressId, Ship};
use crate::trade::{Panel, Trade};
use crate::winwing::{PanelId, SentAction, is_button};

/// Tracks which panel names are already bound to an MFD window, so a second
/// window can't accidentally claim the same physical device.
#[derive(Resource, Default, Debug)]
pub struct ClaimedJoysticks(pub HashSet<String>);

/// Records the panel bound to an MFD window once the user has configured it
/// from the init page.
#[derive(Component, Debug, Clone)]
pub struct BoundJoystick {
    pub panel: PanelId,
    pub name: String,
}

/// Translated MFD button event — emitted after we've mapped raw HID button ids
/// to a bezel slot (or to one of the special control buttons).
#[derive(Event, Debug, Clone, Copy)]
pub enum MfdInput {
    /// A bezel-slot button was just released. `panel` lets the handler
    /// identify which physical MFD it came from.
    SlotReleased { panel: PanelId, slot: u8 },
    /// A bezel-slot button was just pressed. (Press-vs-release distinction
    /// matters for momentary buttons and vJoy passthrough.) `sent` is the game
    /// action it has already started, if any. `page` is the one the button
    /// worked from, if the sender knows it. `alone` is whether no other button of
    /// this MFD is down.
    SlotPressed {
        panel: PanelId,
        slot: u8,
        alone: bool,
        page: Option<PageId>,
        sent: Option<SentAction>,
    },
    /// A bezel-slot button was just pressed while it rests, so neither this nor its
    /// release starts anything.
    SlotRested { panel: PanelId, slot: u8 },
    /// One of the other buttons went down, those for the contrast included. What
    /// they do comes with the release.
    ControlPressed { panel: PanelId },
    /// Special control buttons, let go.
    DayPressed { panel: PanelId },
    NightPressed { panel: PanelId },
    RootPressed { panel: PanelId },
    /// GAIN up/down controls, on release like DAY/NIGHT/ROOT. They turn the
    /// pages of the list on screen, or go to the next commodity.
    GainUpPressed { panel: PanelId },
    GainDownPressed { panel: PanelId },
    /// The device is gone. Picking it up again takes a restart.
    Unplugged { panel: PanelId },
}

/// Returns true if a gamepad name looks like a WinWing MFD. Matches loosely so
/// that small backend-name differences (case, spacing) don't break detection.
fn is_winwing_mfd(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.contains("WINWING") && upper.contains("MFD")
}

/// Logs every gamepad connect/disconnect so we can see exactly what names the
/// gilrs backend reports for WinWing devices.
pub fn log_gamepad_connections(mut events: EventReader<GamepadConnectionEvent>) {
    use bevy::input::gamepad::GamepadConnection;
    for ev in events.read() {
        match &ev.connection {
            GamepadConnection::Connected { name, vendor_id, product_id } => {
                info!(
                    "Gamepad connected: entity={:?} name={:?} vendor={:?} product={:?} winwing_match={}",
                    ev.gamepad, name, vendor_id, product_id, is_winwing_mfd(name)
                );
            }
            GamepadConnection::Disconnected => {
                info!("Gamepad disconnected: entity={:?}", ev.gamepad);
            }
        }
    }
}

/// Reads raw gamepad events and translates them to `MfdInput` events. Logs
/// every event we see so misrouted inputs are visible in the trace output.
pub fn translate_gamepad_events(
    mut events: EventReader<GamepadButtonChangedEvent>,
    mut out: EventWriter<MfdInput>,
    gamepads: Query<(&Name, &Gamepad)>,
) {
    for ev in events.read() {
        let entity = ev.entity;
        let gamepad = gamepads.get(entity);
        let name = gamepad.map_or("<unknown>", |(name, _)| name.as_str());
        debug!(
            "gamepad button event: name={:?} button={:?} state={:?} value={}",
            name, ev.button, ev.state, ev.value
        );

        if !is_winwing_mfd(name) {
            continue;
        }

        let raw = match ev.button {
            GamepadButton::Other(b) => b,
            _ => {
                // Bevy already mapped this button to a known gamepad button.
                // Log so we can see whether MFD buttons are being captured by
                // the standard mapping (in which case we need to look them up
                // a different way).
                debug!("MFD reported mapped button {:?} — not handled yet", ev.button);
                continue;
            }
        };

        let pressed = ev.state.is_pressed();

        if let Some(slot) = slot_for_hid(raw) {
            if pressed {
                let another = |down: &GamepadButton| *down != ev.button;
                let alone = gamepad.is_ok_and(|(_, buttons)| !buttons.get_pressed().any(another));
                let (page, sent) = (None, None);
                out.write(MfdInput::SlotPressed { panel: entity, slot, alone, page, sent });
            } else {
                out.write(MfdInput::SlotReleased { panel: entity, slot });
            }
            continue;
        }
        // Python dispatches DAY/NIGHT/ROOT on release only.
        if pressed {
            if is_button(raw) {
                out.write(MfdInput::ControlPressed { panel: entity });
            }
            continue;
        }
        match raw {
            DAY_BUTTON => { out.write(MfdInput::DayPressed { panel: entity }); }
            NIGHT_BUTTON => { out.write(MfdInput::NightPressed { panel: entity }); }
            ROOT_BUTTON => { out.write(MfdInput::RootPressed { panel: entity }); }
            GAIN_UP_BUTTON => { out.write(MfdInput::GainUpPressed { panel: entity }); }
            GAIN_DOWN_BUTTON => { out.write(MfdInput::GainDownPressed { panel: entity }); }
            other => {
                debug!("Unmapped raw MFD button id {other}");
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct HeldSlot {
    slot: u8,
    /// The page it was pressed on, or `None` if that press no longer belongs to
    /// any button.
    page: Option<CurrentPage>,
    /// Whether the press has sent a game action.
    sent: bool,
}

/// The buttons physically held on one MFD, and the prompt of a
/// [`Press::Confirm`] hold. Lives on the MFD window.
///
/// The commands to the game are sent from the HID threads ([`crate::winwing`]). For
/// those, this only drives what the screen shows. [`Holding::CloseApp`] is timed by
/// [`update_prompts`], with nothing behind it.
#[derive(Component, Debug, Default)]
pub struct Held {
    slots: Vec<HeldSlot>,
    pub prompt: Option<HoldPrompt>,
    /// A hold that ended early, for [`CANCELLED_SHOWN`]. Its stage is `Ended` at
    /// the time it was let go. One with a [`HoldPrompt::tap`] may have sent that
    /// instead. Whether it did can't be told from here: it depends on the hold's
    /// `tap_within`, which the read thread judges by a clock of its own.
    pub cancelled: Option<HoldPrompt>,
    /// The scan that the game is holding, on whichever MFD it was started.
    pub scan: Option<Scan>,
}

/// A press of [`actions::SCAN`]: when it began, and when the game lets go. It is over
/// sooner if the seat goes to another mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scan {
    pub since: Duration,
    pub until: Duration,
}

/// The screen shown while a [`Press::Confirm`] button is held, and shortly after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldPrompt {
    pub slot: u8,
    pub what: Holding,
    /// What letting go early sends instead, if anything.
    pub tap: Option<&'static str>,
    /// How long until letting go no longer cancels.
    pub hold: Duration,
    /// When the hold began, on the real-time clock.
    pub since: Duration,
    pub stage: HoldStage,
}

impl HoldPrompt {
    /// A hold that begins at `since`, if `action` has to be held.
    pub fn game(slot: u8, press: PressId, action: &GameAction, since: Duration) -> Option<Self> {
        let Press::Confirm { hold, tap, .. } = action.press else { return None };
        let what = Holding::Game { press, action: action.name };
        let hold = hold + CONFIRM_SETTLE;
        Some(Self { slot, what, tap, hold, since, stage: HoldStage::Holding })
    }

    /// The one that closes the app.
    pub fn close_app(slot: u8, since: Duration) -> Self {
        let hold = CONFIRM_HOLD + CONFIRM_SETTLE;
        let what = Holding::CloseApp;
        Self { slot, what, tap: None, hold, since, stage: HoldStage::Holding }
    }
}

/// What happens at the end of a hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holding {
    /// This action is sent. The telemetry thread times it.
    Game { press: PressId, action: &'static str },
    /// The app closes. It is timed here, as the game has nothing to do with it.
    CloseApp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldStage {
    /// The button is down.
    Holding,
    /// The hold is over or the button was let go. Which came first is known when
    /// the telemetry thread, which times the hold, reports the outcome.
    Due { at: Duration },
    /// The outcome, shown for [`RESULT_SHOWN`].
    Ended { at: Duration, outcome: Outcome },
}

/// How long the outcome of a confirmed hold stays on screen.
pub const RESULT_SHOWN: Duration = Duration::from_secs(2);

/// How long a hold that ended early is kept in [`Held::cancelled`].
pub const CANCELLED_SHOWN: Duration = Duration::from_secs(1);

/// The most that one frame adds to the hold that closes the app. Half of
/// [`CONFIRM_SETTLE`], as a release can take two frames to get here: after a stall
/// the frames before it can't end the hold. Below 40 frames a second it takes longer
/// to close, and the picture of the hold goes on as slowly.
const HOLD_STEP: Duration = Duration::from_millis(25);

/// Give up waiting for the outcome after this. Longer than the SDK's own call
/// timeout, so this only matters if the telemetry thread is gone.
const RESULT_TIMEOUT: Duration = Duration::from_secs(15);

/// An outcome can arrive before the press it belongs to has been handled here,
/// after a stall. It is kept this long for the prompt to turn up.
const RESULT_KEPT: Duration = Duration::from_secs(1);

impl Held {
    /// Whether `slot` has been held since it was pressed on `page`. A button
    /// that takes the slot when the page changes was not itself pressed.
    pub fn is_held(&self, slot: u8, page: CurrentPage) -> bool {
        self.slots.iter().any(|held| held.slot == slot && held.page == Some(page))
    }

    /// Whether pressing `slot`, which is still held, has sent a game action.
    fn has_sent(&self, slot: u8) -> bool {
        self.slots.iter().any(|held| held.slot == slot && held.sent)
    }

    /// Notes that `slot` is down, on `page`. `sent` is whether that has sent a game
    /// action.
    pub fn press(&mut self, slot: u8, page: CurrentPage, sent: bool) {
        self.slots.retain(|held| held.slot != slot);
        self.slots.push(HeldSlot { slot, page: Some(page), sent });
    }

    /// Notes that `slot` is down, but does nothing when it is let go.
    fn press_nothing(&mut self, slot: u8) {
        self.slots.retain(|held| held.slot != slot);
        self.slots.push(HeldSlot { slot, page: None, sent: false });
    }

    /// Starts the hold that closes the app.
    fn start_closing(&mut self, slot: u8, now: Duration) {
        self.cancelled = None;
        self.prompt = Some(HoldPrompt::close_app(slot, now));
    }

    fn is_closing(&self) -> bool {
        self.prompt.is_some_and(|prompt| {
            prompt.what == Holding::CloseApp && prompt.stage == HoldStage::Holding
        })
    }

    /// Another button was used, or this one was let go: the app stays open.
    fn stop_closing(&mut self, now: Duration) {
        if self.is_closing() {
            self.cancel(now);
        }
    }

    /// Ends the hold, which came to nothing at `now`.
    fn cancel(&mut self, now: Duration) {
        self.cancelled = self.prompt.take().map(|prompt| {
            let at = match prompt.stage {
                HoldStage::Due { at } => at,
                _ => now,
            };
            let stage = HoldStage::Ended { at, outcome: Outcome::Cancelled };
            HoldPrompt { stage, ..prompt }
        });
    }

    /// Clears `slot`. Returns whether the release belongs to the button now
    /// shown there. A release whose press was never seen is let through: the
    /// first HID report is only a baseline, so it can swallow a press.
    fn release(&mut self, slot: u8, page: CurrentPage, now: Duration) -> bool {
        self.stop_closing(now);
        if let Some(prompt) = self.prompt
            && prompt.slot == slot
            && prompt.stage == HoldStage::Holding
        {
            self.prompt = Some(HoldPrompt { stage: HoldStage::Due { at: now }, ..prompt });
        }
        match self.slots.iter().position(|held| held.slot == slot) {
            Some(i) => self.slots.swap_remove(i).page == Some(page),
            None => true,
        }
    }

    /// Makes the buttons that are down do nothing on release: the screen now
    /// shows another MFD's, which can differ even if the page is the same.
    fn disown(&mut self) {
        for held in &mut self.slots {
            held.page = None;
        }
    }
}

/// Moves hold prompts on: the game's answer arrives, or their time is up. At the end
/// of [`Holding::CloseApp`] it closes the app.
pub fn update_prompts(
    time: Res<Time<Real>>,
    ship: Res<Ship>,
    mut results: EventReader<ConfirmResult>,
    mut windows: Query<(&mut Held, &CurrentPage)>,
    mut app_exit: EventWriter<AppExit>,
    mut recent: Local<Vec<(Duration, ConfirmResult)>>,
    mut last: Local<Duration>,
) {
    let now = time.elapsed();
    let stall = now.saturating_sub(std::mem::replace(&mut *last, now)).saturating_sub(HOLD_STEP);
    recent.retain(|(at, _)| now.saturating_sub(*at) < RESULT_KEPT);
    recent.extend(results.read().map(|result| (now, *result)));
    let other_mode = ship.0.controls.seat_mode.is_some_and(|mode| mode != SeatMode::Scan);
    for (mut held, page) in &mut windows {
        if held.scan.is_some_and(|scan| now >= scan.until || other_mode) {
            held.scan = None;
        }
        if let Some(HoldPrompt { stage: HoldStage::Ended { at, .. }, .. }) = held.cancelled
            && now.saturating_sub(at) > CANCELLED_SHOWN
        {
            held.cancelled = None;
        }
        let Some(mut prompt) = held.prompt else { continue };
        if held.is_closing() {
            // Another page has come under the finger.
            if !held.is_held(prompt.slot, *page) {
                held.cancel(now);
                continue;
            }
            if stall > Duration::ZERO {
                prompt.since = (prompt.since + stall).min(now);
                held.prompt = Some(prompt);
            }
            if now.saturating_sub(prompt.since) >= prompt.hold {
                app_exit.write(AppExit::Success);
            }
        }
        let mut next = Some(prompt);
        if prompt.stage == HoldStage::Holding && now.saturating_sub(prompt.since) >= prompt.hold {
            next = Some(HoldPrompt { stage: HoldStage::Due { at: now }, ..prompt });
        }
        if let HoldStage::Holding | HoldStage::Due { .. } = prompt.stage
            && let Holding::Game { press, .. } = prompt.what
            && let Some(result) = recent.iter().map(|(_, r)| r).find(|r| r.press == press)
        {
            if result.outcome == Outcome::Cancelled {
                held.cancel(now);
                continue;
            }
            let stage = HoldStage::Ended { at: now, outcome: result.outcome };
            next = Some(HoldPrompt { stage, ..prompt });
        }
        let expired = match prompt.stage {
            HoldStage::Holding => false,
            HoldStage::Due { at } => now.saturating_sub(at) > RESULT_TIMEOUT,
            HoldStage::Ended { at, .. } => now.saturating_sub(at) > RESULT_SHOWN,
        };
        if expired {
            next = None;
        }
        if next != Some(prompt) {
            held.prompt = next;
        }
    }
}

/// Everything about one MFD window that input can read or change.
#[derive(QueryData)]
#[query_data(mutable)]
pub struct Mfd {
    entity: Entity,
    window: &'static MfdWindow,
    page: &'static mut CurrentPage,
    formats: &'static mut Formats,
    settings: &'static mut MfdSettings,
    light: &'static mut modern::Light,
    futuristic: &'static mut futuristic::State,
    bound: Option<&'static BoundJoystick>,
    init: &'static mut InitPage,
    held: &'static mut Held,
    trade: &'static mut Trade,
}

impl MfdItem<'_> {
    fn seen<'a>(&'a self, common: Common<'a>) -> Seen<'a> {
        Seen {
            ship: common.ship,
            page: *self.page,
            buttons: seen::buttons(*self.page, Some(&*self.init), common.registry),
            mfd: self.window.index,
            in_use: common.in_use,
            held: &self.held,
            trade: &self.trade,
            formats: &self.formats,
            design_key: common.design_key,
            now: in_steps(common.now),
        }
    }

    /// What a release can change, and the start screen's buttons beside it.
    fn mine(&mut self) -> (Mine<'_>, Mut<'_, InitPage>) {
        let mine = Mine {
            page: self.page.reborrow(),
            trade: self.trade.reborrow(),
            formats: self.formats.reborrow(),
            futuristic: self.futuristic.reborrow(),
        };
        (mine, self.init.reborrow())
    }

    fn day(&mut self, design: Design) {
        match design {
            Design::Classic => self.settings.next_palette(),
            Design::Modern => self.light.day(),
            Design::Futuristic => self.futuristic.day(),
        }
    }

    fn night(&mut self, design: Design) {
        match design {
            Design::Classic => self.settings.previous_palette(),
            Design::Modern => self.light.night(),
            Design::Futuristic => self.futuristic.night(),
        }
    }
}

/// Handles translated MFD events: dispatches to the correct window's page,
/// applies palette cycling, joystick-claim from init page, page transitions,
/// and exit requests.
pub fn handle_mfd_input(
    mut events: EventReader<MfdInput>,
    time: Res<Time<Real>>,
    ship: Res<Ship>,
    mut design: ResMut<Design>,
    designs: Res<Designs>,
    mut claims: ResMut<ClaimedJoysticks>,
    mut registry: ResMut<PageRegistry>,
    mut commands: Commands,
    mut app_exit: EventWriter<AppExit>,
    // No `With<Gamepad>` filter: WinWing devices come through as synthetic
    // entities that have a `Name` but no `Gamepad` component, and we still
    // need their names as stable claim keys.
    panels: Query<&Name>,
    mut windows: Query<Mfd>,
) {
    let now = time.elapsed();
    for ev in events.read() {
        match *ev {
            MfdInput::SlotPressed { panel, slot, alone, page, sent } => {
                let device_claimed = panels
                    .get(panel)
                    .map(|n| claims.0.contains(n.as_str()))
                    .unwrap_or(false);
                let in_use = windows.iter().filter(|mfd| mfd.bound.is_some()).count();
                let common = Common {
                    ship: &ship.0,
                    registry: &registry,
                    in_use,
                    design_key: designs.choice(),
                    now,
                };
                for mut mfd in &mut windows {
                    if !accepts_from(mfd.bound, panel, mfd.page.is_init(), device_claimed) {
                        continue;
                    }
                    let page = page.map_or(*mfd.page, CurrentPage::Registered);
                    mfd.held.stop_closing(now);
                    mfd.held.press(slot, page, sent.is_some());
                    if *design == Design::Futuristic
                        && alone
                        && page == *mfd.page
                        && futuristic::closes(&mfd.seen(common), &mfd.futuristic, slot)
                    {
                        mfd.held.start_closing(slot, now);
                    }
                    // The press can be older than this frame.
                    if let Some(SentAction { press, action, at }) = sent
                        && let since = now.saturating_sub(at.elapsed())
                        && let Some(prompt) = HoldPrompt::game(slot, press, &action, since)
                    {
                        mfd.held.cancelled = None;
                        mfd.held.prompt = Some(prompt);
                    }
                }
                // Without a connection nothing was sent, so nothing is running.
                if let Some(SentAction { action: actions::SCAN, at, .. }) = sent
                    && ship.0.linked
                {
                    let since = now.saturating_sub(at.elapsed());
                    let scan = Scan { since, until: since + actions::SCAN_HOLD };
                    for mut mfd in &mut windows {
                        mfd.held.scan = Some(scan);
                    }
                }
            }
            MfdInput::SlotRested { panel, slot } => {
                if let Some(mut mfd) = bound_to(&mut windows, panel) {
                    mfd.held.stop_closing(now);
                    mfd.held.press_nothing(slot);
                }
            }
            MfdInput::ControlPressed { panel } => {
                stay_open(&mut windows, panel, &panels, &claims, now);
            }
            MfdInput::SlotReleased { panel, slot } => {
                let gp_name = panels.get(panel).map(|n| n.as_str().to_string()).unwrap_or_default();
                let device_claimed = claims.0.contains(&gp_name);
                let (mut swap, mut switch) = (None, None);
                let in_use = windows.iter().filter(|mfd| mfd.bound.is_some()).count();
                for mut mfd in &mut windows {
                    if !accepts_from(mfd.bound, panel, mfd.page.is_init(), device_claimed) {
                        continue;
                    }
                    let page = *mfd.page;
                    let sent = mfd.held.has_sent(slot);
                    if !mfd.held.release(slot, page, now) {
                        continue;
                    }
                    let ask = match *design {
                        Design::Classic | Design::Modern => {
                            let (mut mine, mut init) = mfd.mine();
                            let button = match page {
                                CurrentPage::Init => init.0.get_mut(slot),
                                CurrentPage::Registered(id) => {
                                    registry.get_mut(id).and_then(|p| p.get_mut(slot))
                                }
                            };
                            let Some(button) = button else { continue };
                            f16::release(button, sent, &ship.0.controls, &mut mine)
                        }
                        Design::Futuristic => {
                            let common = Common {
                                ship: &ship.0,
                                registry: &registry,
                                in_use,
                                design_key: designs.choice(),
                                now,
                            };
                            let deed = futuristic::deed(&mfd.seen(common), &mfd.futuristic, slot, sent);
                            let Some(deed) = deed else { continue };
                            futuristic::act(deed, &mut mfd.mine().0)
                        }
                    };
                    match ask {
                        Ask::Nothing => {}
                        Ask::Claim => {
                            if page.is_init() && claims.0.insert(gp_name.clone()) {
                                let name = gp_name.clone();
                                commands.entity(mfd.entity).insert(BoundJoystick { panel, name });
                                *mfd.page = CurrentPage::Registered(design.home());
                            }
                        }
                        Ask::Swap => swap = Some(mfd.entity),
                        Ask::Exit => {
                            app_exit.write(AppExit::Success);
                        }
                        Ask::NextDesign => switch = Some(mfd.entity),
                    }
                }
                if let Some(window) = swap {
                    swap_with_next(&mut windows, window, *design);
                }
                if let Some(window) = switch
                    && designs.next(*design) != *design
                {
                    let from = *design;
                    *design = designs.next(from);
                    change_pages(&mut windows, window, from, *design);
                    designs.save(*design);
                }
            }
            MfdInput::DayPressed { panel } => {
                if let Some(mut mfd) = bound_to(&mut windows, panel) {
                    mfd.held.stop_closing(now);
                    mfd.day(*design);
                }
            }
            MfdInput::NightPressed { panel } => {
                if let Some(mut mfd) = bound_to(&mut windows, panel) {
                    mfd.held.stop_closing(now);
                    mfd.night(*design);
                }
            }
            MfdInput::RootPressed { panel } => {
                if let Some(mut mfd) = bound_to(&mut windows, panel) {
                    mfd.held.stop_closing(now);
                    *mfd.page = CurrentPage::Registered(design.home());
                }
            }
            MfdInput::GainUpPressed { panel } => {
                turn_page(panel, &mut windows, &registry, &ship.0, *design, -1, now);
            }
            MfdInput::GainDownPressed { panel } => {
                turn_page(panel, &mut windows, &registry, &ship.0, *design, 1, now);
            }
            MfdInput::Unplugged { panel } => {
                stay_open(&mut windows, panel, &panels, &claims, now);
                if let Some(mut mfd) = bound_to(&mut windows, panel) {
                    // No longer an MFD to swap with. A hold's prompt ends by
                    // itself, as the read thread has cancelled the hold.
                    mfd.held.slots.clear();
                    commands.entity(mfd.entity).remove::<BoundJoystick>();
                }
            }
        }
    }
}

/// Ends the hold that closes the app on every window that listens to `panel`: the one
/// it drives, or the start screens if it has none yet.
fn stay_open(
    windows: &mut Query<Mfd>,
    panel: PanelId,
    panels: &Query<&Name>,
    claims: &ClaimedJoysticks,
    now: Duration,
) {
    let claimed = panels.get(panel).is_ok_and(|name| claims.0.contains(name.as_str()));
    for mut mfd in windows {
        if mfd.held.is_closing() && accepts_from(mfd.bound, panel, mfd.page.is_init(), claimed) {
            mfd.held.stop_closing(now);
        }
    }
}

/// The window that `panel` drives. A device is claimed by at most one.
fn bound_to<'a>(
    windows: &'a mut Query<Mfd>,
    panel: PanelId,
) -> Option<MfdItem<'a>> {
    windows.iter_mut().find(|mfd| mfd.bound.is_some_and(|b| b.panel == panel))
}

/// Trades what `window` shows with the next MFD in use: the page, the row or the fifth
/// button, and the prices. What each MFD's buttons are holding stays with its own
/// buttons.
fn swap_with_next(windows: &mut Query<Mfd>, window: Entity, design: Design) {
    let mut in_use: Vec<(u32, Entity)> = windows
        .iter()
        .filter(|mfd| mfd.bound.is_some())
        .map(|mfd| (mfd.window.index, mfd.entity))
        .collect();
    in_use.sort();
    let Some(position) = in_use.iter().position(|(_, e)| *e == window) else { return };
    let (_, next) = in_use[(position + 1) % in_use.len()];
    // Fails only when both are the same window: nothing to swap with.
    if let Ok([mut a, mut b]) = windows.get_many_mut([window, next]) {
        std::mem::swap(&mut *a.page, &mut *b.page);
        match design {
            Design::Classic | Design::Modern => std::mem::swap(&mut *a.formats, &mut *b.formats),
            Design::Futuristic => a.futuristic.swap(&mut b.futuristic),
        }
        std::mem::swap(&mut *a.trade, &mut *b.trade);
        a.held.disown();
        b.held.disown();
    }
}

/// Shows the pages of another design, on every MFD that is in use. `window` is the
/// one whose key was pressed. As with a swap, the buttons that are down do nothing
/// when they are let go, but what they sent to the game still ends. The start screens
/// stay, but their buttons aren't the same ones any more.
fn change_pages(windows: &mut Query<Mfd>, window: Entity, from: Design, to: Design) {
    for mut mfd in windows {
        mfd.held.disown();
        let CurrentPage::Registered(page) = *mfd.page else { continue };
        let there = |design| design == Design::Futuristic;
        let page = match (there(from), there(to)) {
            (false, true) => futuristic::enter(&mut mfd.futuristic, page),
            (true, false) => {
                let page = futuristic::leave(page, mfd.entity == window);
                // Those outside the game have no row.
                if page == PageId::SYS || page == PageId::ROOT {
                    page
                } else {
                    mfd.formats.come_back(page)
                }
            }
            _ => page,
        };
        mfd.page.set_if_neq(CurrentPage::Registered(page));
    }
}

/// Turns the page of the list on the MFD that `panel` belongs to. A list that
/// isn't on screen stays where it is.
fn turn_page(
    panel: PanelId,
    windows: &mut Query<Mfd>,
    registry: &PageRegistry,
    ship: &ShipState,
    design: Design,
    pages: i32,
    now: Duration,
) {
    let Some(mut mfd) = bound_to(windows, panel) else { return };
    if mfd.held.is_closing() {
        mfd.held.stop_closing(now);
    }
    let CurrentPage::Registered(id) = *mfd.page else { return };
    let f16 = |lines: fn(Panel) -> usize| {
        let panel = registry.get(id)?.shown_panel(&ship.controls)?;
        Some((panel, lines(panel)))
    };
    let list = match design {
        Design::Classic => f16(|_| LINES),
        Design::Modern => f16(modern::lines),
        Design::Futuristic => futuristic::list(id, ship, &mfd.trade),
    };
    if let Some((panel, lines)) = list {
        mfd.trade.turn(panel, pages, lines);
    }
}

fn accepts_from(
    bound: Option<&BoundJoystick>,
    panel: PanelId,
    is_init: bool,
    device_claimed: bool,
) -> bool {
    if is_init {
        // The init page accepts events only from devices not yet claimed by any
        // window — the claim itself happens on release. Rejecting already-claimed
        // devices stops a press on a claimed MFD from also driving other windows'
        // init pages (e.g. their slot-9 EXIT button).
        return !device_claimed;
    }
    bound.map(|b| b.panel) == Some(panel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::{self, MfdId, Part, device};
    use crate::buttons::{ButtonKind, GameAction};
    use crate::f16::Page;
    use crate::design::tests::{ALL_READY, Folder};
    use crate::f16::formats::FormatKey;
    use crate::f16::star_citizen::{
        PG_COMMODITY, PG_FLIGHT_CONTROLS, PG_NAV_OPS, PG_PLAYER_OPS, PG_SHIP_OPS, PG_WEAPON_OPS,
    };
    use crate::futuristic::pages;
    use crate::telemetry::TelemetryHandle;
    use crate::trade::Age;

    use std::time::Instant;

    const PAGE: PageId = PageId("test_page");
    const OTHER: PageId = PageId("test_other");
    const HOLD: Duration = Duration::from_secs(1);

    /// One window bound to one MFD, showing `PAGE`: slot 0 is a hold-to-confirm
    /// action, slot 1 opens `OTHER`, whose slot 1 goes back.
    struct Bench {
        app: bench::Bench,
        window: MfdId,
        panel: PanelId,
        telemetry: TelemetryHandle,
        sent: Option<SentAction>,
        /// The slots that are down.
        down: HashSet<u8>,
    }

    fn add_mfd(app: &mut bench::Bench, index: u32, page: PageId) -> (MfdId, PanelId) {
        let panel = app.add_panel(device(&format!("mfd{index}")));
        let page = CurrentPage::Registered(page);
        let window = app.add_mfd(index, page, Page::new(), Formats::default(), Some(panel));
        (window, panel)
    }

    impl Bench {
        fn new() -> Self {
            let select = |destination| ButtonKind::PageSelect {
                label: "GO".into(),
                destination,
            };
            let mut registry = PageRegistry::default();
            let swap = ButtonKind::Format(FormatKey::Swap);
            registry.register(PAGE, Page::new().with(1, select(OTHER)).with(5, swap));
            registry.register(OTHER, Page::new().with(1, select(PAGE)));

            let mut app = bench::Bench::new(registry, &[Part::Prompts, Part::Input]);
            let (window, panel) = add_mfd(&mut app, 1, PAGE);
            let telemetry = TelemetryHandle::recording().0;
            Self { app, window, panel, telemetry, sent: None, down: HashSet::new() }
        }

        fn at(&mut self, millis: u64) -> &mut Self {
            self.app.at(millis);
            self
        }

        fn press(&mut self, slot: u8) -> &mut Self {
            let panel = self.panel;
            let sent = (slot == 0).then(|| {
                let press = Press::Confirm { hold: HOLD, tap: None, tap_within: None, alone: false };
                let action = GameAction { name: "v_test", press };
                SentAction { press: self.telemetry.press(action), action, at: Instant::now() }
            });
            self.sent = sent.or(self.sent);
            let alone = self.down.iter().all(|down| *down == slot);
            self.down.insert(slot);
            self.app.send(MfdInput::SlotPressed {
                panel,
                slot,
                alone,
                page: None,
                sent,
            });
            self
        }

        fn release(&mut self, slot: u8) -> &mut Self {
            let panel = self.panel;
            self.down.remove(&slot);
            self.app.send(MfdInput::SlotReleased { panel, slot });
            self
        }

        /// Reports the outcome of the last press of slot 0.
        fn end(&mut self, outcome: Outcome) -> &mut Self {
            let press = self.sent.expect("slot 0 was pressed").press;
            self.app.answer(ConfirmResult { press, outcome });
            self
        }

        fn stage(&self) -> Option<HoldStage> {
            self.app.held(self.window).prompt.map(|p| p.stage)
        }

        fn page(&self) -> CurrentPage {
            self.app.page(self.window)
        }
    }

    #[test]
    fn letting_go_early_ends_the_prompt() {
        let mut bench = Bench::new();
        assert_eq!(bench.press(0).at(100).stage(), Some(HoldStage::Holding));
        let due = HoldStage::Due { at: Duration::from_millis(600) };
        assert_eq!(bench.release(0).at(600).stage(), Some(due));
        assert_eq!(bench.end(Outcome::Cancelled).at(620).stage(), None);
    }

    #[test]
    fn a_full_hold_shows_the_answer_then_clears() {
        let mut bench = Bench::new();
        bench.press(0).at(100);
        // The answer can come while the button is still down.
        let answered = HoldStage::Ended { at: Duration::from_millis(1200), outcome: Outcome::Accepted };
        assert_eq!(bench.end(Outcome::Accepted).at(1200).stage(), Some(answered));
        assert_eq!(bench.release(0).at(1300).stage(), Some(answered));
        assert_eq!(bench.at(3300).stage(), None);
    }

    #[test]
    fn a_release_at_the_end_of_the_hold_waits_for_the_answer() {
        let mut bench = Bench::new();
        bench.press(0).at(100);
        let released = HoldStage::Due { at: Duration::from_millis(1150) };
        assert_eq!(bench.release(0).at(1150).stage(), Some(released));
        assert!(matches!(
            bench.end(Outcome::NoAnswer).at(1200).stage(),
            Some(HoldStage::Ended { outcome: Outcome::NoAnswer, .. })
        ));
    }

    /// Past this point letting go no longer cancels, so the screen may not say so.
    #[test]
    fn a_finished_hold_stops_offering_to_cancel() {
        let mut bench = Bench::new();
        bench.press(0).at(100);
        assert_eq!(bench.at(1100).stage(), Some(HoldStage::Holding));
        let due = HoldStage::Due { at: Duration::from_millis(1150) };
        assert_eq!(bench.at(1150).stage(), Some(due));
        assert_eq!(bench.release(0).at(1500).stage(), Some(due));
    }

    #[test]
    fn a_release_just_short_of_the_end_clears_when_reported() {
        let mut bench = Bench::new();
        bench.press(0).at(100);
        bench.release(0).at(1080);
        assert_eq!(bench.end(Outcome::Cancelled).at(1100).stage(), None);
    }

    /// After a stall the press, the release and the outcome come in together.
    #[test]
    fn an_outcome_that_overtakes_its_press_still_shows() {
        let mut bench = Bench::new();
        bench.press(0).end(Outcome::Accepted).release(0).at(3000);
        assert!(matches!(
            bench.at(3016).stage(),
            Some(HoldStage::Ended { outcome: Outcome::Accepted, .. })
        ));
    }

    #[test]
    fn a_press_on_the_page_before_acts_there_and_not_here() {
        let mut bench = Bench::new();
        let (panel, slot) = (bench.panel, 1);
        let press = MfdInput::SlotPressed { panel, slot, alone: true, page: Some(OTHER), sent: None };
        bench.app.send(press);
        assert_eq!(bench.release(1).at(100).page(), CurrentPage::Registered(PAGE));
    }

    #[test]
    fn a_live_button_opens_its_page() {
        use crate::buttons::Face;
        let mut bench = Bench::new();
        let live = ButtonKind::Live(|_| {
            let goes_to = Some(OTHER);
            Some(Face { label: "GO".into(), highlighted: false, action: None, goes_to, caption: None })
        });
        bench.app.registry().get_mut(PAGE).unwrap().insert(2, live);
        assert_eq!(bench.press(2).at(100).page(), CurrentPage::Registered(PAGE));
        assert_eq!(bench.release(2).at(200).page(), CurrentPage::Registered(OTHER));
    }

    /// The same action held on another MFD, or an earlier hold's late outcome.
    #[test]
    fn a_prompt_ignores_the_outcome_of_another_press() {
        let mut bench = Bench::new();
        bench.press(0).at(100);
        let earlier = bench.sent;
        bench.release(0).press(0).at(300);
        assert_ne!(bench.sent, earlier);
        let press = earlier.unwrap().press;
        let late = ConfirmResult { press, outcome: Outcome::Accepted };
        bench.app.answer(late);
        assert_eq!(bench.at(400).stage(), Some(HoldStage::Holding));
    }

    #[test]
    fn a_release_acts_only_on_the_page_it_was_pressed_on() {
        let mut bench = Bench::new();
        bench.press(1).at(100);
        // The page changes under the finger; the new page's button wasn't pressed.
        bench.app.set_page(bench.window, CurrentPage::Registered(OTHER));
        assert_eq!(bench.release(1).at(200).page(), CurrentPage::Registered(OTHER));
        assert_eq!(bench.press(1).release(1).at(300).page(), CurrentPage::Registered(PAGE));
    }

    #[test]
    fn swap_trades_the_page_and_formats_with_the_next_mfd() {
        let mut bench = Bench::new();
        let get = |bench: &Bench, window| (bench.app.page(window), *bench.app.formats(window));
        let first = bench.window;
        let before = get(&bench, first);
        // Alone, there is nothing to swap with.
        bench.press(5).release(5).at(100);
        assert_eq!(get(&bench, first), before);

        let (second, _) = add_mfd(&mut bench.app, 2, OTHER);
        // Neither the one after that nor one not in use yet takes part.
        let (third, _) = add_mfd(&mut bench.app, 4, PageId::SYS);
        let (idle, _) = add_mfd(&mut bench.app, 0, PageId::SYS);
        bench.app.unbind(idle);
        let mut formats = Formats::default();
        formats.press(FormatKey::Slot(2), CurrentPage::Registered(OTHER));
        *bench.app.formats_mut(second) = formats;
        bench.press(5).release(5).at(200);
        assert_eq!(get(&bench, first), (CurrentPage::Registered(OTHER), formats));
        assert_eq!(get(&bench, second), before);
        for other in [third, idle] {
            assert_eq!(get(&bench, other).0, CurrentPage::Registered(PageId::SYS));
        }
    }

    #[test]
    fn swap_skips_an_unplugged_mfd() {
        let mut bench = Bench::new();
        let (second, panel) = add_mfd(&mut bench.app, 2, OTHER);
        let (third, _) = add_mfd(&mut bench.app, 3, PageId::SYS);
        bench.app.send(MfdInput::Unplugged { panel });
        bench.press(5).at(100).release(5).at(200);
        assert_eq!(bench.page(), CurrentPage::Registered(PageId::SYS));
        let page = |window| bench.app.page(window);
        assert_eq!(page(second), CurrentPage::Registered(OTHER));
        assert_eq!(page(third), CurrentPage::Registered(PAGE));
    }

    /// Both show the same page, but a format button there can be another one.
    #[test]
    fn a_button_held_while_the_mfds_swap_does_nothing() {
        let mut bench = Bench::new();
        let (_, other) = add_mfd(&mut bench.app, 2, PAGE);
        bench.press(1).at(100);
        let swap = MfdInput::SlotReleased { panel: other, slot: 5 };
        bench.app.send(swap);
        assert_eq!(bench.at(200).release(1).at(300).page(), CurrentPage::Registered(PAGE));
        assert_eq!(bench.press(1).release(1).at(400).page(), CurrentPage::Registered(OTHER));
    }

    #[test]
    fn gain_pages_only_the_list_on_this_screen() {
        use crate::ship::Reading;
        use crate::trade::tests::offers;
        use crate::trade::Panel;
        let mut bench = Bench::new();
        let (other, _) = add_mfd(&mut bench.app, 2, PAGE);
        let page = Page::new()
            .with_panel(Panel::Goods)
            .with_panel_when(|c| c.lights == Reading::Is(true));
        bench.app.registry().register(PAGE, page);
        for window in [bench.window, other] {
            let trade = bench.app.trade_mut(window);
            trade.list_mut(Panel::Goods).unwrap().refill(offers(0..99), false);
        }
        let (panel, first) = (bench.panel, bench.window);
        let mut after_gain = |on| {
            bench.app.ship().controls.lights = Reading::Is(on);
            bench.app.send(MfdInput::GainDownPressed { panel });
            bench.app.update();
            [first, other].map(|window| {
                let trade = bench.app.trade(window);
                trade.list(Panel::Goods).unwrap().page(LINES)
            })
        };
        assert_eq!([after_gain(false), after_gain(true)], [[0, 0], [1, 0]]);
    }

    #[test]
    fn each_mfd_has_its_own_filters_and_swap_hands_them_over() {
        use crate::trade::TradeKey;
        let mut bench = Bench::new();
        let (other, _) = add_mfd(&mut bench.app, 2, PAGE);
        let raw = ButtonKind::Trade(TradeKey::Raw);
        bench.app.registry().get_mut(PAGE).unwrap().insert(2, raw);
        let set = |bench: &Bench| {
            [bench.window, other].map(|window| {
                let trade = bench.app.trade(window);
                crate::classic::trade_text::face(trade, TradeKey::Raw).unwrap().label
            })
        };
        bench.press(2).release(2).at(100);
        assert_eq!(set(&bench), ["RAW\nONLY", "RAW\nANY"]);
        bench.press(5).release(5).at(200);
        assert_eq!(set(&bench), ["RAW\nANY", "RAW\nONLY"]);
    }

    /// Two MFDs with the real pages and all three designs to choose from: the first
    /// on SYS, where the key is, the second on `page`. Returns the second one's
    /// window and panel too.
    fn designs(page: PageId) -> (Bench, MfdId, PanelId) {
        let mut bench = Bench::new();
        let mut registry = PageRegistry::default();
        f16::builtin::register_all(&mut registry);
        *bench.app.registry() = registry;
        bench.app.set_designs(Designs::of(ALL_READY));
        bench.app.set_page(bench.window, CurrentPage::Registered(PageId::SYS));
        let (other, panel) = add_mfd(&mut bench.app, 2, page);
        (bench, other, panel)
    }

    impl Bench {
        fn design(&self) -> Design {
            self.app.design()
        }

        fn next_design(&mut self) -> &mut Self {
            self.press(Design::SLOT).release(Design::SLOT).at(10_000)
        }

        fn send(&mut self, event: MfdInput) -> &mut Self {
            self.app.send(event);
            self.app.update();
            self
        }
    }

    #[test]
    fn the_design_key_goes_round_and_keeps_every_mfd_on_its_page() {
        let (mut bench, other, _) = designs(PG_FLIGHT_CONTROLS);
        let mut seen = Vec::new();
        for _ in 0..2 {
            for _ in ALL_READY {
                bench.next_design();
                seen.push((bench.design(), bench.page(), bench.app.page(other)));
            }
        }
        let on = CurrentPage::Registered;
        let round = [
            (Design::Modern, on(PageId::SYS), on(PG_FLIGHT_CONTROLS)),
            (Design::Futuristic, on(futuristic::ALL_PAGES), on(pages::FLIGHT_SETTINGS)),
            (Design::Classic, on(PageId::SYS), on(PG_FLIGHT_CONTROLS)),
        ];
        assert_eq!(seen, [round, round].concat());
    }

    #[test]
    fn without_a_choice_the_place_of_the_design_key_does_nothing() {
        let (mut bench, _, _) = designs(PG_NAV_OPS);
        bench.app.set_designs(Designs::of(&[Design::Classic]));
        bench.next_design();
        assert_eq!((bench.design(), bench.page()), (Design::Classic, CurrentPage::Registered(PageId::SYS)));
    }

    #[test]
    fn a_page_that_is_not_in_the_row_gives_way_to_one_that_is() {
        let (mut bench, other, _) = designs(PG_NAV_OPS);
        bench.next_design().next_design();
        assert_eq!(bench.app.page(other), CurrentPage::Registered(pages::FLY));
        for (page, back) in [
            (pages::FIGHT, PG_WEAPON_OPS),
            // The row has no TRDE, and was on WPN last.
            (pages::TRADE, PG_WEAPON_OPS),
            (pages::BLANK, PageId::ROOT),
        ] {
            bench.app.set_page(other, CurrentPage::Registered(page));
            bench.next_design();
            assert_eq!(bench.app.page(other), CurrentPage::Registered(back), "{page:?}");
            bench.next_design().next_design();
        }
    }

    #[test]
    fn what_is_down_when_the_design_changes_does_nothing_but_its_hold_goes_on() {
        let (mut bench, other, panel) = designs(PG_WEAPON_OPS);
        // On the other MFD, slot 7 opens another page, and 9 is being held.
        let down = |bench: &mut Bench, slot, sent| {
            bench.send(MfdInput::SlotPressed { panel, slot, alone: true, page: None, sent });
        };
        let press = Press::Confirm { hold: HOLD, tap: None, tap_within: None, alone: false };
        let action = GameAction { name: "v_test", press };
        let sent = SentAction { press: bench.telemetry.press(action), action, at: Instant::now() };
        down(&mut bench, 6, None);
        down(&mut bench, 9, Some(sent));
        bench.press(Design::SLOT).release(Design::SLOT).at(100);
        assert_eq!(bench.design(), Design::Modern);
        bench.send(MfdInput::SlotReleased { panel, slot: 6 });
        assert_eq!(bench.app.page(other), CurrentPage::Registered(PG_WEAPON_OPS));
        let stage = |bench: &Bench| bench.app.held(other).prompt.map(|p| p.stage);
        assert_eq!(stage(&bench), Some(HoldStage::Holding));
        // Into the third, with the hold still going, and let go of there.
        bench.press(Design::SLOT).release(Design::SLOT).at(200);
        assert_eq!(bench.design(), Design::Futuristic);
        assert_eq!(stage(&bench), Some(HoldStage::Holding));
        bench.send(MfdInput::SlotReleased { panel, slot: 9 });
        assert!(matches!(stage(&bench), Some(HoldStage::Due { .. })));
        assert_eq!(bench.app.page(other), CurrentPage::Registered(pages::FIGHT));
    }

    /// The pictures and the buttons look at an MFD in two ways, and have to agree.
    #[test]
    fn a_design_sees_the_buttons_of_its_page_when_it_draws_and_when_it_acts() {
        use crate::seen::Shown;
        use bevy::ecs::system::RunSystemOnce;
        fn common<'a>(ship: &'a Ship, registry: &'a PageRegistry) -> Common<'a> {
            Common { ship: &ship.0, registry, in_use: 1, design_key: true, now: Duration::ZERO }
        }
        let (mut bench, _, _) = designs(PG_NAV_OPS);
        let world = bench.app.world();
        let draws = |mfds: Query<Shown>, ship: Res<Ship>, registry: Res<PageRegistry>| {
            mfds.iter().filter(|mfd| Seen::new(mfd, common(&ship, &registry)).buttons.is_some()).count()
        };
        assert_eq!(world.run_system_once(draws).unwrap(), 2);
        let acts = |mut mfds: Query<Mfd>, ship: Res<Ship>, registry: Res<PageRegistry>| {
            mfds.iter_mut().filter(|mfd| mfd.seen(common(&ship, &registry)).buttons.is_some()).count()
        };
        assert_eq!(world.run_system_once(acts).unwrap(), 2);
    }

    #[test]
    fn day_night_and_the_knob_belong_to_the_design() {
        let (mut bench, _, _) = designs(PG_NAV_OPS);
        let (window, panel) = (bench.window, bench.panel);
        let looks = |bench: &Bench| {
            let colour = bench.app.settings(window).palette_idx;
            (colour, bench.app.light(window), bench.app.futuristic(window).look)
        };
        use futuristic::Look;
        use modern::Light;
        let mut seen = Vec::new();
        for _ in ALL_READY {
            bench.send(MfdInput::DayPressed { panel });
            seen.push(looks(&bench));
            bench.next_design();
        }
        assert_eq!(seen, [
            (1, Light::Standard, Look::Night),
            (1, Light::Day, Look::Night),
            (1, Light::Day, Look::Day),
        ]);
        bench.next_design().send(MfdInput::NightPressed { panel });
        assert_eq!(looks(&bench), (1, Light::Standard, Look::Day));

        bench.send(MfdInput::RootPressed { panel });
        assert_eq!(bench.page(), CurrentPage::Registered(PageId::ROOT));
        bench.app.set_page(window, CurrentPage::Registered(PageId::SYS));
        bench.next_design().press(5).release(5).at(20_000);
        assert_eq!(bench.page(), CurrentPage::Registered(pages::FLY));
        bench.send(MfdInput::RootPressed { panel });
        assert_eq!(bench.page(), CurrentPage::Registered(futuristic::ALL_PAGES));
    }

    #[test]
    fn gain_turns_as_many_lines_as_the_design_shows() {
        use crate::trade::tests::offers;
        let (mut bench, other, panel) = designs(PG_COMMODITY);
        let trade = bench.app.trade_mut(other);
        trade.list_mut(Panel::Goods).unwrap().refill(offers(0..99), false);
        let mut lines = Vec::new();
        for _ in ALL_READY {
            let line = |bench: &Bench| {
                bench.app.trade(other).list(Panel::Goods).unwrap().line()
            };
            let before = line(&bench);
            bench.send(MfdInput::GainDownPressed { panel });
            lines.push(line(&bench) - before);
            bench.send(MfdInput::GainUpPressed { panel });
            bench.next_design();
        }
        assert_eq!(lines, [LINES, 10, 11]);
        assert_eq!(modern::lines(Panel::Ore), 10);
    }

    #[test]
    fn a_swap_in_the_third_design_takes_the_fifth_button_along_and_not_the_row() {
        let (mut bench, other, _) = designs(PG_PLAYER_OPS);
        let first = bench.window;
        bench.app.formats_mut(other).come_back(PG_SHIP_OPS);
        bench.next_design().next_design();
        let rows = |bench: &Bench| [first, other].map(|w| *bench.app.formats(w));
        let before = rows(&bench);
        bench.press(10).release(10).at(20_000);
        assert_eq!(bench.page(), CurrentPage::Registered(pages::ON_FOOT));
        let fifths = [first, other].map(|w| bench.app.futuristic(w).fifth);
        assert_eq!(fifths, [Some(pages::ON_FOOT), None]);
        assert_eq!(rows(&bench), before);
    }

    #[test]
    fn a_panel_is_claimed_in_every_design() {
        for (design, home) in [
            (Design::Classic, PageId::ROOT),
            (Design::Modern, PageId::ROOT),
            (Design::Futuristic, futuristic::ALL_PAGES),
        ] {
            let mut bench = Bench::new();
            let claim = ButtonKind::MfdConfig { label: "MFD1".into() };
            bench.app.unbind(bench.window);
            bench.app.set_page(bench.window, CurrentPage::Init);
            bench.app.set_init(bench.window, Page::new().with(19, claim));
            bench.app.set_design(design);
            bench.press(3).release(3).at(100);
            assert_eq!(bench.page(), CurrentPage::Init);
            bench.press(19).release(19).at(200);
            assert_eq!(bench.page(), CurrentPage::Registered(home));
            assert_eq!(bench.app.bound(bench.window), Some(bench.panel));
        }
    }

    #[test]
    fn the_design_is_kept_for_the_next_start() {
        let folder = Folder::new("pressed");
        let (mut bench, _, _) = designs(PG_NAV_OPS);
        bench.app.set_designs(Designs::of(ALL_READY).kept_in(folder.files()));
        bench.next_design();
        assert_eq!(bench.app.designs().load(), Design::Modern);
    }

    #[test]
    fn a_hold_let_go_early_is_kept_apart_for_a_second() {
        let mut bench = Bench::new();
        let window = bench.window;
        let cancelled = |bench: &Bench| bench.app.held(window).cancelled;
        bench.press(0).at(100).release(0).at(600).end(Outcome::Cancelled).at(620);
        let ended = cancelled(&bench).expect("it is there to be drawn");
        assert_eq!((ended.slot, ended.since), (0, cancelled(&bench).unwrap().since));
        let at = Duration::from_millis(600);
        assert_eq!(ended.stage, HoldStage::Ended { at, outcome: Outcome::Cancelled });
        assert_eq!(bench.stage(), None, "Classic goes by this one");
        bench.at(1600);
        assert!(cancelled(&bench).is_some());
        bench.at(1610);
        assert_eq!(cancelled(&bench), None);
        // The next hold takes its place at once.
        bench.press(0).at(2000).release(0).at(2100).end(Outcome::Cancelled).at(2120);
        assert!(cancelled(&bench).is_some());
        bench.press(0).at(2200);
        assert_eq!(cancelled(&bench), None);
        // One that went out was not cancelled.
        bench.end(Outcome::Accepted).at(3500);
        assert_eq!(cancelled(&bench), None);
    }

    /// The third design on All pages, where slot 4 closes the app. The clock has
    /// run for a while.
    fn closing() -> Bench {
        let (mut bench, _, _) = designs(PG_NAV_OPS);
        bench.next_design().next_design().at(20_000);
        bench
    }

    impl Bench {
        /// Lets time go by as it does, a frame every 16 ms, up to and with `to`.
        fn frames(&mut self, from: u64, to: u64) -> &mut Self {
            for millis in (from..to).step_by(16) {
                self.at(millis);
            }
            self.at(to)
        }

        fn closed(&self) -> bool {
            self.app.closed()
        }
    }

    #[test]
    fn the_app_closes_at_the_end_of_a_hold_and_not_before() {
        let mut bench = closing();
        let hold = (CONFIRM_HOLD + CONFIRM_SETTLE).as_millis() as u64;
        bench.press(4).frames(20_016, 20_016 + hold - 5);
        assert_eq!(bench.stage(), Some(HoldStage::Holding));
        assert_eq!(bench.app.held(bench.window).prompt.unwrap().what, Holding::CloseApp);
        assert!(!bench.closed());
        bench.at(20_016 + hold);
        assert!(bench.closed());
    }

    #[test]
    fn letting_go_or_any_other_button_keeps_the_app_open() {
        let (window, panel) = {
            let bench = closing();
            (bench.window, bench.panel)
        };
        type Disturb = fn(&mut Bench, PanelId, MfdId);
        let disturb: [(&str, Disturb); 11] = [
            ("let go", |b, _, _| { b.release(4); }),
            ("another slot let go", |b, _, _| { b.release(12); }),
            ("another slot", |b, _, _| { b.press(12); }),
            ("a resting slot", |b, panel, _| { b.send(MfdInput::SlotRested { panel, slot: 10 }); }),
            ("a control going down", |b, panel, _| { b.send(MfdInput::ControlPressed { panel }); }),
            ("the knob", |b, panel, _| { b.send(MfdInput::RootPressed { panel }); }),
            ("day", |b, panel, _| { b.send(MfdInput::DayPressed { panel }); }),
            ("night", |b, panel, _| { b.send(MfdInput::NightPressed { panel }); }),
            ("gain", |b, panel, _| { b.send(MfdInput::GainUpPressed { panel }); }),
            ("unplugged", |b, panel, _| { b.send(MfdInput::Unplugged { panel }); }),
            ("another page", |b, _, window| {
                b.app.set_page(window, CurrentPage::Registered(pages::FLY));
            }),
        ];
        for (what, disturb) in disturb {
            let mut bench = closing();
            assert_eq!((bench.window, bench.panel), (window, panel));
            bench.press(4).frames(20_016, 21_500);
            assert_eq!(bench.stage(), Some(HoldStage::Holding));
            disturb(&mut bench, panel, window);
            bench.frames(21_510, 24_000);
            assert!(!bench.closed(), "{what}");
            assert_eq!(bench.stage(), None, "{what}");
        }
    }

    #[test]
    fn closing_the_app_does_not_start_while_another_button_is_down() {
        let mut bench = closing();
        bench.press(12).at(20_010).press(4).frames(20_016, 24_000);
        assert!(!bench.closed());
        // Nor when that one is let go: it has to be pressed again.
        bench.release(12).frames(24_010, 28_000);
        assert!(!bench.closed());
        bench.release(4).at(28_010).press(4).frames(28_020, 30_000);
        assert!(bench.closed());
    }

    /// The panel can be faster than the screen: the button was another one when it went down.
    #[test]
    fn a_press_on_the_page_before_does_not_close_the_app() {
        for (page, closes) in [(pages::FLY, false), (futuristic::ALL_PAGES, true)] {
            let mut bench = closing();
            let (panel, page) = (bench.panel, Some(page));
            bench.send(MfdInput::SlotPressed { panel, slot: 4, alone: true, page, sent: None });
            assert_eq!(bench.stage().is_some(), closes, "nor is there a bar for it");
            bench.frames(20_016, 24_000);
            assert_eq!(bench.closed(), closes);
        }
    }

    #[test]
    fn a_stall_does_not_close_the_app() {
        let mut bench = closing();
        bench.press(4).at(20_016);
        // The release waits in the queue while nothing is drawn for ten seconds. It
        // can still take a frame more than the clock to get here.
        bench.at(30_016).at(30_032);
        assert!(!bench.closed());
        bench.release(4).frames(30_048, 33_000);
        assert!(!bench.closed());
    }

    /// However slow the frames are, each one counts for little.
    #[test]
    fn slow_frames_close_the_app_later_and_not_sooner() {
        for (frame, closes) in [(16, 1_550), (25, 1_550), (50, 3_100), (100, 6_200)] {
            let mut bench = closing();
            bench.press(4).at(20_000);
            let mut now = 20_000;
            while !bench.closed() {
                now += frame;
                bench.at(now);
                assert!(now < 30_000, "it closes");
            }
            assert!((closes..closes + 2 * frame).contains(&(now - 20_000)), "{frame}: {now}");
        }
    }

    /// Two start screens and two panels that nobody has claimed yet.
    fn start_screens() -> (Bench, MfdId, PanelId) {
        let mut bench = Bench::new();
        let (other, second) = add_mfd(&mut bench.app, 2, OTHER);
        for (window, index) in [(bench.window, 1), (other, 2)] {
            bench.app.unbind(window);
            bench.app.set_page(window, CurrentPage::Init);
            bench.app.set_init(window, crate::mfd_window::init_page_for(index));
        }
        bench.app.set_design(Design::Futuristic);
        bench.app.set_designs(Designs::of(ALL_READY));
        bench.at(20_000);
        (bench, other, second)
    }

    #[test]
    fn on_the_start_screen_too_anything_keeps_the_app_open() {
        type Event = fn(PanelId) -> MfdInput;
        let events: [Event; 3] = [
            |panel| MfdInput::ControlPressed { panel },
            |panel| MfdInput::Unplugged { panel },
            |panel| MfdInput::SlotReleased { panel, slot: 9 },
        ];
        for event in events {
            let (mut bench, other, _) = start_screens();
            let panel = bench.panel;
            bench.press(9).frames(20_016, 21_000);
            for window in [bench.window, other] {
                assert_eq!(bench.app.held(window).prompt.unwrap().what, Holding::CloseApp);
            }
            bench.send(event(panel)).frames(21_010, 24_000);
            assert!(!bench.closed());
        }
        let (mut bench, ..) = start_screens();
        bench.press(9).frames(20_016, 22_000);
        assert!(bench.closed(), "nothing came in between");
    }

    #[test]
    fn a_control_of_another_mfd_does_not_keep_the_app_open() {
        let mut bench = closing();
        let mfds = bench.app.mfds();
        let mut others = mfds.into_iter().filter_map(|mfd| bench.app.bound(mfd));
        let other = others.find(|panel| *panel != bench.panel).unwrap();
        bench.press(4).frames(20_016, 20_500);
        bench.send(MfdInput::ControlPressed { panel: other }).frames(20_516, 22_000);
        assert!(bench.closed());
    }

    /// The way for a panel that Bevy takes for a gamepad.
    #[test]
    fn a_gamepad_tells_the_same_as_a_panel() {
        use bevy::input::ButtonState::{Pressed, Released};
        let mut app = App::new();
        app.add_event::<GamepadButtonChangedEvent>()
            .add_event::<MfdInput>()
            .add_systems(Update, translate_gamepad_events);
        let panel = (Name::new("WINWING MFD1"), Gamepad::default());
        let panel = app.world_mut().spawn(panel).id();
        let mut change = |raw, state| {
            let button = GamepadButton::Other(raw);
            let mut gamepad = app.world_mut().get_mut::<Gamepad>(panel).unwrap();
            match state {
                Pressed => gamepad.digital_mut().press(button),
                Released => gamepad.digital_mut().release(button),
            }
            app.world_mut().send_event(GamepadButtonChangedEvent::new(panel, button, state, 1.0));
            app.update();
            app.world_mut().resource_mut::<Events<MfdInput>>().drain().collect::<Vec<_>>()
        };
        let first = change(crate::buttons::SIDE_BUTTONS[3], Pressed);
        assert!(matches!(first[..], [MfdInput::SlotPressed { slot: 3, alone: true, .. }]));
        let second = change(crate::buttons::SIDE_BUTTONS[4], Pressed);
        assert!(matches!(second[..], [MfdInput::SlotPressed { slot: 4, alone: false, .. }]));
        assert!(matches!(change(DAY_BUTTON, Pressed)[..], [MfdInput::ControlPressed { .. }]));
        assert!(matches!(change(DAY_BUTTON, Released)[..], [MfdInput::DayPressed { .. }]));
        assert!(change(63, Pressed).is_empty());
    }

    /// Each start screen hears both panels until they are claimed, and never of what is
    /// let go after that. Nothing of it may stay behind.
    #[test]
    fn panels_claimed_at_the_same_time_can_both_close_the_app() {
        for first in [true, false] {
            let (mut bench, other, second) = start_screens();
            bench.press(19);
            bench.send(MfdInput::SlotPressed { panel: second, slot: 18, alone: true, page: None, sent: None });
            bench.release(19).at(20_100);
            bench.send(MfdInput::SlotReleased { panel: second, slot: 18 }).at(20_200);
            let home = CurrentPage::Registered(futuristic::ALL_PAGES);
            for (window, panel) in [(bench.window, bench.panel), (other, second)] {
                assert_eq!(bench.app.page(window), home);
                assert_eq!(bench.app.bound(window), Some(panel));
            }
            let panel = if first { bench.panel } else { second };
            bench.send(MfdInput::SlotPressed { panel, slot: 4, alone: true, page: None, sent: None });
            bench.frames(20_216, 22_000);
            assert!(bench.closed(), "first: {first}");
        }
    }

    #[test]
    fn a_new_design_does_not_find_a_finger_on_the_start_screen() {
        // The second MFD changes the design while Close app is held on the first.
        let (mut bench, other, second) = start_screens();
        bench.app.bind(other, second);
        bench.app.set_page(other, CurrentPage::Registered(futuristic::ALL_PAGES));
        bench.app.claim(second);
        bench.press(9).frames(20_016, 20_500);
        assert!(bench.stage().is_some());
        let slot = Design::SLOT;
        bench.send(MfdInput::SlotPressed { panel: second, slot, alone: true, page: None, sent: None });
        bench.send(MfdInput::SlotReleased { panel: second, slot }).frames(20_516, 20_800);
        assert_eq!((bench.design(), bench.stage()), (Design::Classic, None));
        // There, letting go of this button would close the app at once.
        bench.release(9).frames(20_810, 24_000);
        assert!(!bench.closed());
        bench.press(9).release(9).at(24_100);
        assert!(bench.closed());
    }

    #[test]
    fn only_the_third_design_holds_to_close() {
        let mut bench = Bench::new();
        let exit = ButtonKind::Exit { label: "EXIT".into() };
        bench.app.registry().get_mut(PAGE).unwrap().insert(4, exit);
        bench.press(4).frames(100, 5000);
        assert!(!bench.closed() && bench.stage().is_none());
        bench.release(4).at(5010);
        assert!(bench.closed());

        // On the start screen, where the third design has that hold as well.
        for (design, holds) in [(Design::Classic, false), (Design::Modern, false), (Design::Futuristic, true)] {
            let mut bench = Bench::new();
            let window = bench.window;
            bench.app.unbind(window);
            bench.app.set_page(window, CurrentPage::Init);
            bench.app.set_design(design);
            bench.press(9).frames(100, 1000);
            assert_eq!(bench.stage().is_some(), holds, "{design:?}");
        }
    }

    #[test]
    fn a_scan_is_known_on_every_mfd_until_the_game_lets_go() {
        let mut bench = Bench::new();
        let (other, _) = add_mfd(&mut bench.app, 2, OTHER);
        let panel = bench.panel;
        let press = bench.telemetry.press(actions::SCAN);
        let scan = |bench: &mut Bench| {
            let sent = Some(SentAction { press, action: actions::SCAN, at: Instant::now() });
            bench.send(MfdInput::SlotPressed { panel, slot: 2, alone: true, page: None, sent });
        };
        let running = |bench: &Bench| {
            [bench.window, other].map(|window| bench.app.held(window).scan.is_some())
        };
        bench.at(1000);
        scan(&mut bench);
        assert_eq!(running(&bench), [false; 2], "nothing goes out without a connection");
        bench.app.ship().linked = true;
        scan(&mut bench);
        assert_eq!(running(&bench), [true; 2]);
        bench.release(2).at(5900);
        assert_eq!(running(&bench), [true; 2], "letting go doesn't end it");
        bench.at(6000);
        assert_eq!(running(&bench), [false; 2]);

        // Another seat mode ends it. No news of the mode doesn't.
        let mode = |bench: &mut Bench, mode| {
            bench.app.ship().controls.seat_mode = mode;
        };
        mode(&mut bench, Some(SeatMode::Scan));
        scan(&mut bench);
        bench.at(6100);
        assert_eq!(running(&bench), [true; 2]);
        mode(&mut bench, None);
        bench.at(6200);
        assert_eq!(running(&bench), [true; 2]);
        mode(&mut bench, Some(SeatMode::Mining));
        bench.at(6300);
        assert_eq!(running(&bench), [false; 2]);
        mode(&mut bench, Some(SeatMode::Scan));
        bench.at(6400);
        assert_eq!(running(&bench), [false; 2]);
    }

    #[test]
    fn a_press_of_a_resting_button_does_nothing_when_let_go() {
        let mut bench = Bench::new();
        let panel = bench.panel;
        bench.send(MfdInput::SlotRested { panel, slot: 1 }).release(1).at(100);
        assert_eq!(bench.page(), CurrentPage::Registered(PAGE));
        bench.press(1).release(1).at(200);
        assert_eq!(bench.page(), CurrentPage::Registered(OTHER));
    }

    /// A press that has started a hold, so long ago.
    fn hold(ago: Duration) -> SentAction {
        let press = Press::Confirm { hold: HOLD, tap: None, tap_within: None, alone: false };
        let action = GameAction { name: "v_test", press };
        let press = TelemetryHandle::recording().0.press(action);
        SentAction { press, action, at: Instant::now().checked_sub(ago).unwrap() }
    }

    /// The first MFD on SHIP, and the second on its start screen.
    fn one_claimed(design: Design, parts: &[Part]) -> (bench::Bench, [MfdId; 2], PanelId) {
        let mut registry = PageRegistry::default();
        f16::builtin::register_all(&mut registry);
        let mut app = bench::Bench::new(registry, parts);
        app.set_design(design);
        app.set_designs(Designs::of(ALL_READY));
        let (first, panel) = add_mfd(&mut app, 1, PG_SHIP_OPS);
        app.claim(panel);
        let init = crate::mfd_window::init_page_for(2);
        let second = app.add_mfd(2, CurrentPage::Init, init, Formats::default(), None);
        (app, [first, second], panel)
    }

    #[test]
    fn the_answer_of_the_game_gets_to_the_prompt() {
        let parts = [Part::Ship, Part::Prompts, Part::Input];
        let (mut app, [mfd, _], panel) = one_claimed(Design::Classic, &parts);
        let sent = hold(Duration::ZERO);
        app.send(MfdInput::SlotPressed { panel, slot: 9, alone: true, page: None, sent: Some(sent) });
        app.at(100);
        app.answers.send(ConfirmResult { press: sent.press, outcome: Outcome::Refused }).unwrap();
        let stage = app.at(200).held(mfd).prompt.unwrap().stage;
        let at = Duration::from_millis(200);
        assert_eq!(stage, HoldStage::Ended { at, outcome: Outcome::Refused });
    }

    #[test]
    fn a_start_screen_shows_nothing_of_a_panel_that_has_another_mfd() {
        for design in ALL_READY {
            let parts = [Part::Prompts, Part::Input, Part::Draw];
            let (mut app, [first, start], panel) = one_claimed(*design, &parts);
            let before = app.at(100).picture(start).clone();
            let sent = Some(hold(Duration::ZERO));
            // Its EXIT is on this slot.
            app.send(MfdInput::SlotPressed { panel, slot: 9, alone: true, page: None, sent });
            app.at(200).at(700);
            assert!(app.held(first).prompt.is_some());
            assert_eq!(app.held(start).prompt, None, "{design:?}");
            assert!(*app.picture(start) == before, "{design:?}");
        }
    }

    /// Picking it up again takes a restart, and until then its number stays taken.
    #[test]
    fn an_unplugged_panel_claims_no_other_screen() {
        let (mut app, [first, start], panel) =
            one_claimed(Design::Classic, &[Part::Prompts, Part::Input]);
        app.send(MfdInput::Unplugged { panel }).at(100);
        assert_eq!(app.bound(first), None);
        let slot = crate::mfd_window::claim_slot(2);
        app.send(MfdInput::SlotPressed { panel, slot, alone: true, page: None, sent: None });
        app.send(MfdInput::SlotReleased { panel, slot }).at(200);
        assert_eq!((app.page(start), app.bound(start)), (CurrentPage::Init, None));
    }

    /// After a stall, a press can be older than the frame that hears of it.
    #[test]
    fn a_hold_counts_from_the_press_and_not_from_the_frame() {
        let (mut app, [mfd, _], panel) =
            one_claimed(Design::Classic, &[Part::Prompts, Part::Input]);
        let sent = Some(hold(Duration::from_millis(400)));
        app.send(MfdInput::SlotPressed { panel, slot: 9, alone: true, page: None, sent }).at(1000);
        assert!(app.held(mfd).prompt.unwrap().since <= Duration::from_millis(600));
    }

    /// The last frame is a whole one, for the MFDs after the one that closes the app too.
    #[test]
    fn the_other_mfds_go_on_in_the_frame_that_closes_the_app() {
        let mut bench = closing();
        let other = *bench.app.mfds().last().unwrap();
        let panel = bench.app.bound(other).unwrap();
        let sent = hold(Duration::ZERO);
        let closes = 20_016 + (CONFIRM_HOLD + CONFIRM_SETTLE).as_millis() as u64;
        bench.press(4).at(20_016);
        bench.send(MfdInput::SlotPressed { panel, slot: 9, alone: true, page: None, sent: Some(sent) });
        bench.frames(20_032, closes - 5);
        assert!(!bench.closed());
        bench.app.answer(ConfirmResult { press: sent.press, outcome: Outcome::Accepted });
        bench.at(closes);
        assert!(bench.closed());
        let stage = bench.app.held(other).prompt.unwrap().stage;
        let at = Duration::from_millis(closes);
        assert_eq!(stage, HoldStage::Ended { at, outcome: Outcome::Accepted });
    }

    /// Which MFDs are in use changes between two frames, not within one. So what comes in
    /// one batch after a stall meets the MFDs that were on the screens.
    #[test]
    fn a_claim_and_an_unplugging_count_from_the_next_frame_on() {
        for (design, page, swap, open) in [
            (Design::Classic, PG_SHIP_OPS, 5, 9),
            (Design::Futuristic, futuristic::ALL_PAGES, 10, 5),
        ] {
            let (mut app, [first, second], panel) =
                one_claimed(design, &[Part::Prompts, Part::Input]);
            let other = app.add_panel(device("other"));
            let push = |app: &mut bench::Bench, panel, slot| {
                // Only this page has SWAP.
                app.set_page(first, CurrentPage::Registered(page));
                app.send(MfdInput::SlotPressed { panel, slot, alone: true, page: None, sent: None });
                app.send(MfdInput::SlotReleased { panel, slot });
            };
            // The prices go along with a swap, in each design.
            app.trade_mut(first).age = Some(Age::Unknown);
            let marked = |app: &bench::Bench| [first, second].map(|mfd| app.trade(mfd).age.is_some());

            // The claim, a button of the page that comes with it, and SWAP on the first.
            push(&mut app, other, crate::mfd_window::claim_slot(2));
            push(&mut app, other, open);
            push(&mut app, panel, swap);
            app.at(100);
            let home = CurrentPage::Registered(design.home());
            assert_eq!((app.page(second), app.bound(second)), (home, Some(other)));
            assert_eq!(marked(&app), [true, false], "{design:?}");
            push(&mut app, panel, swap);
            assert_eq!(marked(app.at(200)), [false, true], "{design:?}");
            app.set_page(second, home);
            push(&mut app, other, open);
            assert_ne!(app.at(300).page(second), home, "{design:?}");

            // The picture still has SWAP, so it still works.
            app.send(MfdInput::Unplugged { panel: other });
            push(&mut app, panel, swap);
            assert_eq!(marked(app.at(400)), [true, false], "{design:?}");
            push(&mut app, panel, swap);
            assert_eq!(marked(app.at(500)), [true, false], "{design:?}");
        }
    }
}
