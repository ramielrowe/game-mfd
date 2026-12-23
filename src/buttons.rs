//! WinWing MFD physical button layout.
//!
//! The MFD has 20 bezel buttons (5 per side) plus a handful of control buttons.
//! Slot indices 0..20 correspond to clockwise positions starting from the top-left
//! side (matching the Python implementation's `SIDE_BUTTONS` list).

use std::time::Duration;

use crate::formats::FormatKey;
use crate::pages::PageId;
use crate::settings::ColorClass;
use crate::ship::Controls;

/// Number of bezel slots around the screen.
pub const SLOT_COUNT: usize = 20;

/// Raw HID bit positions (byte*8 + bit) within a WinWing MFD's report id 0x01
/// for each bezel slot 0..19. Verified empirically against a physical MFD.
/// Note these are offset by +8 from the pyglet/DirectInput button ids in the
/// Python implementation: byte 0 of the report carries the report id (`0x01`),
/// so the actual button bitfield starts at bit 8 of the raw report stream.
pub const SIDE_BUTTONS: [u8; SLOT_COUNT] = [
    8, 10, 12, 14, 16,   // left side, top-to-bottom
    19, 21, 23, 25, 27,  // bottom side, left-to-right
    30, 32, 34, 36, 38,  // right side, bottom-to-top
    41, 43, 45, 47, 49,  // top side, right-to-left
];

pub const DAY_BUTTON: u8 = 50;
pub const NIGHT_BUTTON: u8 = 51;
pub const GAIN_UP_BUTTON: u8 = 17;
pub const GAIN_DOWN_BUTTON: u8 = 18;
// Note: swapped from the Python table — empirical testing on a physical
// MFD showed CONT UP at byte 3 bit 5 (encoded 29) and CONT DOWN at byte 3
// bit 4 (encoded 28). Python had these inverted.
pub const CONT_UP_BUTTON: u8 = 29;
pub const CONT_DOWN_BUTTON: u8 = 28;
pub const ROOT_BUTTON: u8 = 55;

/// Translate a raw HID button id into a bezel slot index, if any.
pub fn slot_for_hid(hid: u8) -> Option<u8> {
    SIDE_BUTTONS.iter().position(|&b| b == hid).map(|i| i as u8)
}

/// A typed, page-local action a button triggers on release — the data-model
/// counterpart of Python's arbitrary `on_joybutton_release_callback` closures.
/// New page-local behaviours are added here as variants and interpreted by
/// `Page::apply_action`.
#[derive(Debug, Clone)]
pub enum ButtonAction {
    /// Scroll this page's table widget by `delta` pages (negative scrolls
    /// back). Mirrors the `Prev`/`Next` buttons calling `table.previous_page()`
    /// / `table.next_page()` in the Python `UtilOpsPage` / commodity pages.
    ScrollTable(i32),
    /// Reset every commodity filter cycle button — across all four commodity
    /// pages — to its first state. Mirrors the commodity page's "RESET" button
    /// calling `CommodityConfigButtons.reset()`. Unlike [`ScrollTable`] this is
    /// not page-local: the filter buttons live on several pages, so it is
    /// dispatched registry-wide by `input::handle_mfd_input` via
    /// `star_citizen::reset_commodity_filters`, not through `Page::apply_action`.
    ResetCommodityFilters,
}

/// Events produced when a button is released — these drive page transitions and
/// app-level actions.
#[derive(Debug, Clone)]
pub enum ButtonEvent {
    None,
    PageTransition(PageId),
    /// Works on the window's formats.
    Format(FormatKey),
    JoystickConfig(String),
    Exit,
    /// Run a page-local action against the page the button belongs to.
    Action(ButtonAction),
}

impl ButtonEvent {
    pub fn is_none(&self) -> bool {
        matches!(self, ButtonEvent::None)
    }
}

/// How a physical press turns into a [`GameAction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Sent once, on press.
    Tap,
    /// Sent only after the button has been held for `hold`, for actions a stray
    /// press must not start. Letting go sooner sends `tap` instead, if set. A
    /// hold that is cancelled, by unplugging the MFD or starting another one on
    /// it, sends nothing.
    Confirm {
        hold: Duration,
        /// Shown on the MFD while the button is held.
        prompt: Prompt,
        tap: Option<&'static str>,
    },
    /// Held in the game for a small step on press, then for as long as the button
    /// is down. Only for the few actions the API lists as holdable.
    Repeat,
}

/// What takes over the screen while a [`Press::Confirm`] button is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prompt {
    /// The F-16 page this stands in for, e.g. `E-J`.
    pub heading: &'static str,
    /// What will happen.
    pub title: &'static str,
    /// What letting go early does.
    pub let_go: &'static str,
}

/// A named action in the game's telemetry API — see [`crate::telemetry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameAction {
    /// The game's own action name, e.g. `v_lights`.
    pub name: &'static str,
    pub press: Press,
}

impl GameAction {
    pub const fn tap(name: &'static str) -> Self {
        Self { name, press: Press::Tap }
    }
}

/// How a [`ButtonKind::Live`] button looks and what it does, for one state of
/// the ship. As on the F-16, a state is shown one way only: `highlighted` for on
/// or selected, or a word on the label's second line for a named setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Face {
    pub label: String,
    /// Drawn in inverse video: black on a filled background.
    pub highlighted: bool,
    /// Sent on press.
    pub action: Option<GameAction>,
    /// Page to open on release.
    pub goes_to: Option<PageId>,
}

/// What a bezel press sends to the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameOutput {
    VJoy(u32),
    Action(GameAction),
}

/// Behaviour of a button at a slot. Pure data — interpreted by render + input systems.
///
/// Labels may hold a line break. Whether a button is physically held is not
/// here but in the window's [`Held`](crate::input::Held).
#[derive(Debug, Clone)]
pub enum ButtonKind {
    /// Static label, no behaviour.
    Static { label: String, color: Option<ColorClass> },
    /// Toggles `selected` on each release; renders an outline when selected.
    Toggle { label: String, selected: bool },
    /// Outlined while held, and nothing else.
    Momentary { label: String },
    /// Cycles through a list of states on each release.
    Cycle { states: Vec<CycleState>, current: usize },
    /// Transitions to another page on release.
    PageSelect { label: String, destination: PageId, color: Option<ColorClass> },
    /// Used on the init page to claim a physical MFD device for this window.
    MfdConfig { label: String },
    /// Exits the application.
    Exit { label: String },
    /// Sends a vJoy button press while held. Used for controls the game's
    /// telemetry API has no action for.
    VJoy { label: String, vbutton: u32 },
    /// Triggers a named game action on press, through the telemetry API. For
    /// commands the game reports no state for.
    GameAction { label: String, action: GameAction },
    /// A button that follows the ship: its [`Face`] is worked out afresh from
    /// the live state. `None` leaves the slot blank and dead, for equipment the
    /// ship doesn't have.
    Live(fn(&Controls) -> Option<Face>),
    /// Changes which page this MFD shows, on release. Its look depends on the
    /// window's [`Formats`](crate::formats::Formats).
    Format(FormatKey),
    /// Fires a page-local `ButtonAction` on release. Mirrors a
    /// `MomentaryTextButton` built with an `on_joybutton_release_callback`.
    Action { label: String, action: ButtonAction },
}

impl ButtonKind {
    /// What pressing this button sends to the game, with the ship as it is now.
    pub fn output(&self, controls: &Controls) -> Option<GameOutput> {
        match self {
            ButtonKind::VJoy { vbutton, .. } => Some(GameOutput::VJoy(*vbutton)),
            ButtonKind::GameAction { action, .. } => Some(GameOutput::Action(*action)),
            ButtonKind::Live(face) => face(controls)?.action.map(GameOutput::Action),
            _ => None,
        }
    }
}

/// The typed value carried by a [`CycleState`] — read by pages that interpret a
/// cycle button as a filter or setting. Replaces Python's untyped
/// `CycleButtonState.value: Any`; the commodity config (todo-10) is the only
/// consumer, so this models exactly the value shapes it uses.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum CycleValue {
    /// No value — an unset tri-state filter, or an "all"/"any" selection.
    #[default]
    None,
    /// A tri-state filter's include (`true`) / exclude (`false`) branch.
    Flag(bool),
    /// An integer choice (e.g. a cargo size in SCU).
    Int(i64),
    /// A named choice (e.g. a star-system name, or an aggregation-mode id).
    Text(&'static str),
}

#[derive(Debug, Clone)]
pub struct CycleState {
    pub label: String,
    /// The value this state selects — see [`CycleValue`].
    pub value: CycleValue,
    pub outline: bool,
    pub cross: bool,
    pub label_color: ColorClass,
    pub outline_color: ColorClass,
}

impl CycleState {
    pub fn simple(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: CycleValue::None,
            outline: false,
            cross: false,
            label_color: ColorClass::Primary,
            outline_color: ColorClass::Primary,
        }
    }

    /// Sets the value this state selects.
    pub fn with_value(mut self, value: CycleValue) -> Self {
        self.value = value;
        self
    }

    /// Draws an outline around the button in this state, in `color`.
    pub fn with_outline(mut self, color: ColorClass) -> Self {
        self.outline = true;
        self.outline_color = color;
        self
    }

    /// Draws a diagonal cross over the button in this state. Implies an outline
    /// (Python only ever crosses an outlined state).
    pub fn with_cross(mut self) -> Self {
        self.outline = true;
        self.cross = true;
        self
    }

    /// Sets the label colour.
    pub fn with_label_color(mut self, color: ColorClass) -> Self {
        self.label_color = color;
        self
    }
}
