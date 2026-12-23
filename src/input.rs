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
    ButtonAction, ButtonEvent, ButtonKind, DAY_BUTTON, GAIN_DOWN_BUTTON, GAIN_UP_BUTTON,
    GameOutput, NIGHT_BUTTON, Press, Prompt, ROOT_BUTTON, slot_for_hid,
};
use crate::pages::{CurrentPage, InitPage, PageId, PageRegistry};
use crate::render::MfdWindow;
use crate::settings::MfdSettings;
use crate::telemetry::{ConfirmResult, Ship};

/// Tracks which gamepad names are already bound to an MFD window, so a second
/// window can't accidentally claim the same physical device.
#[derive(Resource, Default, Debug)]
pub struct ClaimedJoysticks(pub HashSet<String>);

/// Records the gamepad bound to an MFD window once the user has configured it
/// from the init page.
#[derive(Component, Debug, Clone)]
pub struct BoundJoystick {
    pub gamepad: Entity,
    pub name: String,
}

/// Translated MFD button event — emitted after we've mapped raw HID button ids
/// to a bezel slot (or to one of the special control buttons).
#[derive(Event, Debug, Clone, Copy)]
pub enum MfdInput {
    /// A bezel-slot button was just released. `gamepad` lets the handler
    /// identify which physical MFD it came from.
    SlotReleased { gamepad: Entity, slot: u8 },
    /// A bezel-slot button was just pressed. (Press-vs-release distinction
    /// matters for momentary buttons and vJoy passthrough.)
    SlotPressed { gamepad: Entity, slot: u8 },
    /// Special control buttons.
    DayPressed { gamepad: Entity },
    NightPressed { gamepad: Entity },
    RootPressed { gamepad: Entity },
    /// GAIN up/down controls. Not bezel slots and not rendered — they fire
    /// (on release, like DAY/NIGHT/ROOT) a page-local action bound on the
    /// current page. Used in Python for table pagination.
    GainUpPressed { gamepad: Entity },
    GainDownPressed { gamepad: Entity },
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
    gamepads: Query<&Name, With<Gamepad>>,
) {
    for ev in events.read() {
        let entity = ev.entity;
        let name_owned;
        let name: &str = match gamepads.get(entity) {
            Ok(n) => { name_owned = n.as_str(); name_owned }
            Err(_) => "<unknown>",
        };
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
                out.write(MfdInput::SlotPressed { gamepad: entity, slot });
            } else {
                out.write(MfdInput::SlotReleased { gamepad: entity, slot });
            }
            continue;
        }
        // Python dispatches DAY/NIGHT/ROOT on release only.
        if pressed {
            continue;
        }
        match raw {
            DAY_BUTTON => { out.write(MfdInput::DayPressed { gamepad: entity }); }
            NIGHT_BUTTON => { out.write(MfdInput::NightPressed { gamepad: entity }); }
            ROOT_BUTTON => { out.write(MfdInput::RootPressed { gamepad: entity }); }
            GAIN_UP_BUTTON => { out.write(MfdInput::GainUpPressed { gamepad: entity }); }
            GAIN_DOWN_BUTTON => { out.write(MfdInput::GainDownPressed { gamepad: entity }); }
            other => {
                debug!("Unmapped raw MFD button id {other}");
            }
        }
    }
}

/// The buttons physically held on one MFD, and the prompt of a
/// [`Press::Confirm`] hold. Lives on the MFD window.
///
/// The commands themselves are sent from the HID threads
/// ([`crate::winwing`]); this only drives what the screen shows.
#[derive(Component, Debug, Default)]
pub struct Held {
    /// Each held slot, with the page it was pressed on.
    slots: Vec<(u8, CurrentPage)>,
    pub prompt: Option<HoldPrompt>,
}

/// The screen shown while a [`Press::Confirm`] button is held, and shortly after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldPrompt {
    slot: u8,
    action: &'static str,
    pub prompt: Prompt,
    pub hold: Duration,
    /// When the hold began, on the real-time clock.
    pub since: Duration,
    pub stage: HoldStage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldStage {
    /// The button is down.
    Holding,
    /// Let go at the end of the hold, or later. The game's answer is due.
    Released { at: Duration },
    /// The game's answer, shown for [`RESULT_SHOWN`].
    Answered { at: Duration, accepted: bool },
}

/// How long the outcome of a confirmed hold stays on screen.
const RESULT_SHOWN: Duration = Duration::from_secs(2);

/// Give up waiting for the game's answer after this. Longer than the SDK's own
/// call timeout, which produces an answer.
const RESULT_TIMEOUT: Duration = Duration::from_secs(15);

/// The hold is timed on the telemetry thread and shown on this one. A release
/// this close to the end may still have fired.
const HOLD_SLACK: Duration = Duration::from_millis(100);

impl Held {
    /// Whether `slot` has been held since it was pressed on `page`. A button
    /// that takes the slot when the page changes was not itself pressed.
    pub fn is_held(&self, slot: u8, page: CurrentPage) -> bool {
        self.slots.contains(&(slot, page))
    }

    fn press(&mut self, slot: u8, page: CurrentPage) {
        self.slots.retain(|(s, _)| *s != slot);
        self.slots.push((slot, page));
    }

    /// Clears `slot`. Returns whether the release belongs to the button now
    /// shown there. A release whose press was never seen is let through: the
    /// first HID report is only a baseline, so it can swallow a press.
    fn release(&mut self, slot: u8, page: CurrentPage, now: Duration) -> bool {
        if let Some(prompt) = self.prompt
            && prompt.slot == slot
            && prompt.stage == HoldStage::Holding
        {
            if now.saturating_sub(prompt.since) + HOLD_SLACK < prompt.hold {
                self.prompt = None;
            } else {
                self.prompt = Some(HoldPrompt { stage: HoldStage::Released { at: now }, ..prompt });
            }
        }
        match self.slots.iter().position(|(s, _)| *s == slot) {
            Some(i) => self.slots.swap_remove(i).1 == page,
            None => true,
        }
    }
}

/// Moves hold prompts on: the game's answer arrives, or their time is up.
pub fn update_prompts(
    time: Res<Time<Real>>,
    mut results: EventReader<ConfirmResult>,
    mut windows: Query<&mut Held>,
) {
    let now = time.elapsed();
    let results: Vec<ConfirmResult> = results.read().copied().collect();
    for mut held in &mut windows {
        let Some(prompt) = held.prompt else { continue };
        let mut next = Some(prompt);
        if let HoldStage::Holding | HoldStage::Released { .. } = prompt.stage
            && let Some(result) = results.iter().find(|r| r.action == prompt.action)
        {
            let stage = HoldStage::Answered { at: now, accepted: result.accepted };
            next = Some(HoldPrompt { stage, ..prompt });
        }
        let expired = match prompt.stage {
            HoldStage::Holding => false,
            HoldStage::Released { at } => now.saturating_sub(at) > RESULT_TIMEOUT,
            HoldStage::Answered { at, .. } => now.saturating_sub(at) > RESULT_SHOWN,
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
    page: &'static mut CurrentPage,
    settings: &'static mut MfdSettings,
    bound: Option<&'static BoundJoystick>,
    init: &'static mut InitPage,
    held: &'static mut Held,
}

/// Handles translated MFD events: dispatches to the correct window's page,
/// applies palette cycling, joystick-claim from init page, page transitions,
/// and exit requests.
pub fn handle_mfd_input(
    mut events: EventReader<MfdInput>,
    time: Res<Time<Real>>,
    ship: Res<Ship>,
    mut claims: ResMut<ClaimedJoysticks>,
    mut registry: ResMut<PageRegistry>,
    mut commands: Commands,
    mut app_exit: EventWriter<AppExit>,
    // No `With<Gamepad>` filter: WinWing devices come through as synthetic
    // entities that have a `Name` but no `Gamepad` component, and we still
    // need their names as stable claim keys.
    gamepads: Query<&Name>,
    mut windows: Query<Mfd, With<MfdWindow>>,
) {
    let now = time.elapsed();
    for ev in events.read() {
        match *ev {
            MfdInput::SlotPressed { gamepad, slot } => {
                let device_claimed = gamepads
                    .get(gamepad)
                    .map(|n| claims.0.contains(n.as_str()))
                    .unwrap_or(false);
                for mut mfd in &mut windows {
                    if !accepts_from(mfd.bound, gamepad, mfd.page.is_init(), device_claimed) {
                        continue;
                    }
                    let page = *mfd.page;
                    mfd.held.press(slot, page);
                    let CurrentPage::Registered(id) = page else { continue };
                    let Some(button) = registry.get(id).and_then(|p| p.get(slot)) else { continue };
                    if let Some(GameOutput::Action(action)) = button.output(&ship.0.controls)
                        && let Press::Confirm { hold, prompt, .. } = action.press
                    {
                        mfd.held.prompt = Some(HoldPrompt {
                            slot,
                            action: action.name,
                            prompt,
                            hold,
                            since: now,
                            stage: HoldStage::Holding,
                        });
                    }
                }
            }
            MfdInput::SlotReleased { gamepad, slot } => {
                let gp_name = gamepads.get(gamepad).map(|n| n.as_str().to_string()).unwrap_or_default();
                let device_claimed = claims.0.contains(&gp_name);
                for mut mfd in &mut windows {
                    if !accepts_from(mfd.bound, gamepad, mfd.page.is_init(), device_claimed) {
                        continue;
                    }
                    let page = *mfd.page;
                    if !mfd.held.release(slot, page, now) {
                        continue;
                    }
                    let button = match page {
                        CurrentPage::Init => mfd.init.0.get_mut(slot),
                        CurrentPage::Registered(id) => {
                            registry.get_mut(id).and_then(|p| p.get_mut(slot))
                        }
                    };
                    let Some(button) = button else { continue };
                    match on_release(button) {
                        ButtonEvent::None => {}
                        ButtonEvent::PageTransition(dest) => {
                            if mfd.bound.is_some() {
                                *mfd.page = CurrentPage::Registered(dest);
                            }
                        }
                        ButtonEvent::JoystickConfig(_) => {
                            if page.is_init() && claims.0.insert(gp_name.clone()) {
                                let name = gp_name.clone();
                                commands.entity(mfd.entity).insert(BoundJoystick { gamepad, name });
                                *mfd.page = CurrentPage::Registered(PageId::ROOT);
                            }
                        }
                        ButtonEvent::Exit => {
                            app_exit.write(AppExit::Success);
                        }
                        // Cross-page action: resets the commodity filter cycle
                        // buttons on all four commodity pages at once, so it
                        // needs the whole registry rather than a single page.
                        ButtonEvent::Action(ButtonAction::ResetCommodityFilters) => {
                            crate::pages::star_citizen::reset_commodity_filters(&mut registry);
                        }
                        ButtonEvent::Action(action) => {
                            // Actions live on registered pages; the per-window
                            // init page has none.
                            if let CurrentPage::Registered(id) = page
                                && let Some(page) = registry.get_mut(id)
                            {
                                page.apply_action(&action);
                            }
                        }
                    }
                }
            }
            MfdInput::DayPressed { gamepad } => {
                if let Some(mut mfd) = bound_to(&mut windows, gamepad) {
                    mfd.settings.next_palette();
                }
            }
            MfdInput::NightPressed { gamepad } => {
                if let Some(mut mfd) = bound_to(&mut windows, gamepad) {
                    mfd.settings.previous_palette();
                }
            }
            MfdInput::RootPressed { gamepad } => {
                if let Some(mut mfd) = bound_to(&mut windows, gamepad) {
                    *mfd.page = CurrentPage::Registered(PageId::ROOT);
                }
            }
            MfdInput::GainUpPressed { gamepad } => {
                dispatch_gain(gamepad, &mut windows, &mut registry, true);
            }
            MfdInput::GainDownPressed { gamepad } => {
                dispatch_gain(gamepad, &mut windows, &mut registry, false);
            }
        }
    }
}

/// The window that `gamepad` drives. A device is claimed by at most one.
fn bound_to<'a>(
    windows: &'a mut Query<Mfd, With<MfdWindow>>,
    gamepad: Entity,
) -> Option<MfdItem<'a>> {
    windows.iter_mut().find(|mfd| mfd.bound.is_some_and(|b| b.gamepad == gamepad))
}

/// Runs the GAIN action bound on the current page of whichever window owns
/// `gamepad`. `up` selects `Page::gain_up` vs `Page::gain_down`. GAIN bindings
/// only exist on registered pages (the per-window init page has none).
fn dispatch_gain(
    gamepad: Entity,
    windows: &mut Query<Mfd, With<MfdWindow>>,
    registry: &mut PageRegistry,
    up: bool,
) {
    let Some(mfd) = bound_to(windows, gamepad) else { return };
    let CurrentPage::Registered(id) = *mfd.page else { return };
    let Some(page) = registry.get_mut(id) else { return };
    let action = if up { page.gain_up.clone() } else { page.gain_down.clone() };
    if let Some(action) = action {
        page.apply_action(&action);
    }
}

fn accepts_from(
    bound: Option<&BoundJoystick>,
    gamepad: Entity,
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
    bound.map(|b| b.gamepad) == Some(gamepad)
}

/// Release-edge behaviour. vJoy and game-action buttons do nothing here: both
/// edges are sent from the HID read thread's fast path
/// (`winwing::run_device_thread`), decoupled from this frame-bound system.
fn on_release(button: &mut ButtonKind) -> ButtonEvent {
    match button {
        ButtonKind::Toggle { selected, .. } => { *selected = !*selected; ButtonEvent::None }
        ButtonKind::Cycle { states, current } => { *current = (*current + 1) % states.len(); ButtonEvent::None }
        ButtonKind::PageSelect { destination, .. } => ButtonEvent::PageTransition(*destination),
        ButtonKind::MfdConfig { .. } => ButtonEvent::JoystickConfig(String::new()),
        ButtonKind::Exit { .. } => ButtonEvent::Exit,
        ButtonKind::Action { action, .. } => ButtonEvent::Action(action.clone()),
        ButtonKind::Static { .. }
        | ButtonKind::Momentary { .. }
        | ButtonKind::VJoy { .. }
        | ButtonKind::GameAction { .. }
        | ButtonKind::Live(_) => ButtonEvent::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buttons::GameAction;
    use crate::pages::Page;

    const PAGE: PageId = PageId("test_page");
    const OTHER: PageId = PageId("test_other");
    const HOLD: Duration = Duration::from_secs(1);

    /// One window bound to one MFD, showing `PAGE`: slot 0 is a hold-to-confirm
    /// action, slot 1 opens `OTHER`, whose slot 1 goes back.
    struct Bench {
        app: App,
        window: Entity,
        gamepad: Entity,
    }

    impl Bench {
        fn new() -> Self {
            let prompt = Prompt { heading: "E-J", title: "TEST", let_go: "CANCEL" };
            let press = Press::Confirm { hold: HOLD, prompt, tap: None };
            let action = GameAction { name: "v_test", press };
            let select = |destination| ButtonKind::PageSelect {
                label: "GO".into(),
                destination,
                color: None,
            };
            let mut registry = PageRegistry::default();
            let page = Page::new()
                .with(0, ButtonKind::GameAction { label: "X".into(), action })
                .with(1, select(OTHER));
            registry.register(PAGE, page);
            registry.register(OTHER, Page::new().with(1, select(PAGE)));

            let mut app = App::new();
            app.insert_resource(registry)
                .init_resource::<Ship>()
                .init_resource::<ClaimedJoysticks>()
                .init_resource::<Time<Real>>()
                .add_event::<MfdInput>()
                .add_event::<ConfirmResult>()
                .add_event::<AppExit>()
                .add_systems(Update, (update_prompts, handle_mfd_input).chain());
            let gamepad = app.world_mut().spawn(Name::new("mfd")).id();
            let window = app
                .world_mut()
                .spawn((
                    MfdWindow { index: 1 },
                    MfdSettings::default(),
                    CurrentPage::Registered(PAGE),
                    InitPage(Page::new()),
                    BoundJoystick { gamepad, name: "mfd".into() },
                    Held::default(),
                ))
                .id();
            Self { app, window, gamepad }
        }

        fn at(&mut self, millis: u64) -> &mut Self {
            let mut time = Time::<Real>::default();
            time.advance_to(Duration::from_millis(millis));
            self.app.insert_resource(time);
            self.app.update();
            self
        }

        fn press(&mut self, slot: u8) -> &mut Self {
            let gamepad = self.gamepad;
            self.app.world_mut().send_event(MfdInput::SlotPressed { gamepad, slot });
            self
        }

        fn release(&mut self, slot: u8) -> &mut Self {
            let gamepad = self.gamepad;
            self.app.world_mut().send_event(MfdInput::SlotReleased { gamepad, slot });
            self
        }

        fn answer(&mut self, accepted: bool) -> &mut Self {
            self.app.world_mut().send_event(ConfirmResult { action: "v_test", accepted });
            self
        }

        fn stage(&self) -> Option<HoldStage> {
            self.app.world().get::<Held>(self.window).unwrap().prompt.map(|p| p.stage)
        }

        fn page(&self) -> CurrentPage {
            *self.app.world().get::<CurrentPage>(self.window).unwrap()
        }
    }

    #[test]
    fn letting_go_early_ends_the_prompt() {
        let mut bench = Bench::new();
        assert_eq!(bench.press(0).at(100).stage(), Some(HoldStage::Holding));
        assert_eq!(bench.release(0).at(600).stage(), None);
    }

    #[test]
    fn a_full_hold_shows_the_answer_then_clears() {
        let mut bench = Bench::new();
        bench.press(0).at(100);
        // The answer can come while the button is still down.
        let answered = HoldStage::Answered { at: Duration::from_millis(1200), accepted: true };
        assert_eq!(bench.answer(true).at(1200).stage(), Some(answered));
        assert_eq!(bench.release(0).at(1300).stage(), Some(answered));
        assert_eq!(bench.at(3300).stage(), None);
    }

    #[test]
    fn a_release_at_the_end_of_the_hold_waits_for_the_answer() {
        let mut bench = Bench::new();
        bench.press(0).at(100);
        let released = HoldStage::Released { at: Duration::from_millis(1150) };
        assert_eq!(bench.release(0).at(1150).stage(), Some(released));
        assert!(matches!(
            bench.answer(false).at(1200).stage(),
            Some(HoldStage::Answered { accepted: false, .. })
        ));
    }

    #[test]
    fn a_release_acts_only_on_the_page_it_was_pressed_on() {
        let mut bench = Bench::new();
        bench.press(1).at(100);
        // The page changes under the finger; the new page's button wasn't pressed.
        *bench.app.world_mut().get_mut::<CurrentPage>(bench.window).unwrap() =
            CurrentPage::Registered(OTHER);
        assert_eq!(bench.release(1).at(200).page(), CurrentPage::Registered(OTHER));
        assert_eq!(bench.press(1).release(1).at(300).page(), CurrentPage::Registered(PAGE));
    }
}
