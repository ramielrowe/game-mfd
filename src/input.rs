//! Joystick → MFD button event dispatch.
//!
//! WinWing MFDs appear as gamepads named `WINWING MFD1-L`, `WINWING MFD1-R`,
//! `WINWING MFD1-C`. Each Bevy MFD window claims one of these on its init page;
//! after that, only events from the bound device drive that window.

use std::collections::HashSet;

use bevy::input::gamepad::{Gamepad, GamepadButton, GamepadButtonChangedEvent, GamepadConnectionEvent};
use bevy::prelude::*;
use tracing::{debug, info};

use crate::buttons::{
    self, ButtonAction, ButtonEvent, ButtonKind, DAY_BUTTON, GAIN_DOWN_BUTTON, GAIN_UP_BUTTON,
    NIGHT_BUTTON, ROOT_BUTTON, slot_for_hid,
};
use crate::pages::{CurrentPage, InitPage, PageId, PageRegistry};
use crate::render::MfdWindow;
use crate::settings::MfdSettings;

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

/// Handles translated MFD events: dispatches to the correct window's page,
/// applies palette cycling, joystick-claim from init page, page transitions,
/// and exit requests.
pub fn handle_mfd_input(
    mut events: EventReader<MfdInput>,
    mut claims: ResMut<ClaimedJoysticks>,
    mut registry: ResMut<PageRegistry>,
    mut commands: Commands,
    mut app_exit: EventWriter<AppExit>,
    // No `With<Gamepad>` filter: WinWing devices come through as synthetic
    // entities that have a `Name` but no `Gamepad` component, and we still
    // need their names as stable claim keys.
    gamepads: Query<&Name>,
    mut windows: Query<(
        Entity,
        &MfdWindow,
        &mut CurrentPage,
        &mut MfdSettings,
        Option<&BoundJoystick>,
        &mut InitPage,
    )>,
) {
    for ev in events.read() {
        match *ev {
            MfdInput::SlotPressed { gamepad, slot } => {
                let device_claimed = gamepads
                    .get(gamepad)
                    .map(|n| claims.0.contains(n.as_str()))
                    .unwrap_or(false);
                for (_, _, current, _, bound, mut init) in windows.iter_mut() {
                    if !accepts_from(bound.as_deref(), gamepad, current.is_init(), device_claimed) { continue; }
                    if let Some(button) = button_at_mut(current.as_ref(), bound.as_deref(), &mut init.0, &mut registry, slot) {
                        on_press(button);
                    }
                }
            }
            MfdInput::SlotReleased { gamepad, slot } => {
                let gp_name = gamepads.get(gamepad).map(|n| n.as_str().to_string()).unwrap_or_default();
                let device_claimed = claims.0.contains(&gp_name);
                let mut transitions: Vec<(Entity, PageId)> = Vec::new();
                let mut exits = false;
                let mut claim_for: Option<(Entity, String)> = None;
                // Page-local actions are collected and applied after the loop:
                // the `button` borrow holds the page mutably during `on_release`,
                // so the page can't be re-borrowed to run the action until it ends.
                let mut actions: Vec<(PageId, ButtonAction)> = Vec::new();

                for (win_entity, _, current, _, bound, mut init) in windows.iter_mut() {
                    if !accepts_from(bound.as_deref(), gamepad, current.is_init(), device_claimed) { continue; }
                    let Some(button) = button_at_mut(current.as_ref(), bound.as_deref(), &mut init.0, &mut registry, slot) else { continue };
                    match on_release(button) {
                        ButtonEvent::None => {}
                        ButtonEvent::PageTransition(dest) => {
                            if bound.is_some() { transitions.push((win_entity, dest)); }
                        }
                        ButtonEvent::JoystickConfig(_) => {
                            if current.is_init() && !claims.0.contains(&gp_name) {
                                claim_for = Some((win_entity, gp_name.clone()));
                            }
                        }
                        ButtonEvent::Exit => { exits = true; }
                        ButtonEvent::Action(action) => {
                            // Actions live on registered pages (the per-window
                            // init page has none); apply to the shared page.
                            if let CurrentPage::Registered(id) = *current {
                                actions.push((id, action));
                            }
                        }
                    }
                }

                if exits {
                    app_exit.write(AppExit::Success);
                }
                for (id, action) in actions {
                    match action {
                        // Cross-page action: resets the commodity filter cycle
                        // buttons on all four commodity pages at once, so it
                        // needs the whole registry rather than a single page.
                        ButtonAction::ResetCommodityFilters => {
                            crate::pages::star_citizen::reset_commodity_filters(&mut registry);
                        }
                        action => {
                            if let Some(page) = registry.get_mut(id) {
                                page.apply_action(&action);
                            }
                        }
                    }
                }
                for (win, dest) in transitions {
                    if let Ok((_, _, mut current, _, _, _)) = windows.get_mut(win) {
                        *current = CurrentPage::Registered(dest);
                    }
                }
                if let Some((win, name)) = claim_for {
                    claims.0.insert(name.clone());
                    commands.entity(win).insert(BoundJoystick { gamepad, name });
                    if let Ok((_, _, mut current, _, _, _)) = windows.get_mut(win) {
                        *current = CurrentPage::Registered(PageId::ROOT);
                    }
                }
            }
            MfdInput::DayPressed { gamepad } => {
                for (_, _, _, mut settings, bound, _) in windows.iter_mut() {
                    if bound.map(|b| b.gamepad) == Some(gamepad) {
                        settings.next_palette();
                    }
                }
            }
            MfdInput::NightPressed { gamepad } => {
                for (_, _, _, mut settings, bound, _) in windows.iter_mut() {
                    if bound.map(|b| b.gamepad) == Some(gamepad) {
                        settings.previous_palette();
                    }
                }
            }
            MfdInput::RootPressed { gamepad } => {
                for (_, _, mut current, _, bound, _) in windows.iter_mut() {
                    if bound.map(|b| b.gamepad) == Some(gamepad) {
                        *current = CurrentPage::Registered(PageId::ROOT);
                    }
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

/// Runs the GAIN action bound on the current page of whichever window owns
/// `gamepad`. `up` selects `Page::gain_up` vs `Page::gain_down`. GAIN bindings
/// only exist on registered pages (the per-window init page has none).
fn dispatch_gain(
    gamepad: Entity,
    windows: &mut Query<(
        Entity,
        &MfdWindow,
        &mut CurrentPage,
        &mut MfdSettings,
        Option<&BoundJoystick>,
        &mut InitPage,
    )>,
    registry: &mut PageRegistry,
    up: bool,
) {
    for (_, _, current, _, bound, _) in windows.iter_mut() {
        if bound.map(|b| b.gamepad) != Some(gamepad) {
            continue;
        }
        let CurrentPage::Registered(id) = *current else { continue };
        let Some(page) = registry.get_mut(id) else { continue };
        let action = if up { page.gain_up.clone() } else { page.gain_down.clone() };
        if let Some(action) = action {
            page.apply_action(&action);
        }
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

fn button_at_mut<'a>(
    current: &CurrentPage,
    _bound: Option<&BoundJoystick>,
    init: &'a mut crate::pages::Page,
    registry: &'a mut PageRegistry,
    slot: u8,
) -> Option<&'a mut ButtonKind> {
    match current {
        CurrentPage::Init => init.get_mut(slot),
        CurrentPage::Registered(id) => registry.get_mut(*id).and_then(|p| p.get_mut(slot)),
    }
}

/// Press-edge state changes. Momentary, vJoy and game-action buttons render as selected
/// only while physically held, so the press edge sets `selected = true`; the
/// matching `on_release` clears it.
///
/// Note this drives neither vJoy nor the game: `ButtonKind::VJoy` and
/// `ButtonKind::GameAction` presses are sent on the HID read thread's fast path (`winwing::run_device_thread`), decoupled
/// from this frame-bound system. Here it only updates the on-screen highlight,
/// which is allowed to lag. See
/// `docs/zzz_scratch/todo-11-decouple-input-from-render-loop.md`.
fn on_press(button: &mut ButtonKind) {
    match button {
        ButtonKind::Momentary { selected, .. } => *selected = true,
        ButtonKind::Action { selected, .. } => *selected = true,
        ButtonKind::VJoy { selected, .. } | ButtonKind::GameAction { selected, .. } => *selected = true,
        _ => {}
    }
}

fn on_release(button: &mut ButtonKind) -> ButtonEvent {
    match button {
        ButtonKind::Static { .. } => ButtonEvent::None,
        ButtonKind::Toggle { selected, .. } => { *selected = !*selected; ButtonEvent::None }
        ButtonKind::Momentary { selected, .. } => { *selected = false; ButtonEvent::None }
        ButtonKind::Cycle { states, current } => { *current = (*current + 1) % states.len(); ButtonEvent::None }
        ButtonKind::PageSelect { destination, .. } => ButtonEvent::PageTransition(*destination),
        ButtonKind::MfdConfig { .. } => ButtonEvent::JoystickConfig(String::new()),
        ButtonKind::Exit { .. } => ButtonEvent::Exit,
        // The release itself is handled on the HID fast path — see `on_press`.
        ButtonKind::VJoy { selected, .. } | ButtonKind::GameAction { selected, .. } => {
            *selected = false;
            ButtonEvent::None
        }
        ButtonKind::Action { selected, action, .. } => {
            *selected = false;
            ButtonEvent::Action(action.clone())
        }
    }
}

// Silence unused import if buttons module ever moves constants.
#[allow(unused_imports)]
use buttons as _buttons_keepalive;
