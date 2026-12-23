//! WinWing MFD physical button layout.
//!
//! The MFD has 20 bezel buttons (5 per side) plus a handful of control buttons.
//! Slot indices 0..20 correspond to clockwise positions starting from the top-left
//! side (matching the Python implementation's `SIDE_BUTTONS` list).

use std::time::Duration;

use crate::formats::FormatKey;
use crate::pages::PageId;
use crate::ship::Controls;
use crate::trade::TradeKey;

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
    /// Works on the window's prices.
    Trade(TradeKey),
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
    /// Held in the game for this long from one press, however short, for a
    /// holdable action that builds up. The API can't end a hold early, so letting
    /// go does nothing.
    HoldFor(Duration),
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
    /// Text between this button and the next one down: what the pair changes.
    pub caption: Option<&'static str>,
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
    Static { label: String },
    /// Toggles `selected` on each release; renders an outline when selected.
    Toggle { label: String, selected: bool },
    /// Outlined while held, and nothing else.
    Momentary { label: String },
    /// Transitions to another page on release.
    PageSelect { label: String, destination: PageId },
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
    /// Works on this MFD's prices, on release. Its look depends on the window's
    /// [`Trade`](crate::trade::Trade).
    Trade(TradeKey),
    /// A [`Live`](Self::Live) button while the ship has a use for it, and a
    /// [`Trade`](Self::Trade) one otherwise.
    LiveOrTrade(fn(&Controls) -> Option<Face>, TradeKey),
}

impl ButtonKind {
    /// What pressing this button sends to the game, with the ship as it is now.
    pub fn output(&self, controls: &Controls) -> Option<GameOutput> {
        match self {
            ButtonKind::VJoy { vbutton, .. } => Some(GameOutput::VJoy(*vbutton)),
            ButtonKind::GameAction { action, .. } => Some(GameOutput::Action(*action)),
            ButtonKind::Live(face) | ButtonKind::LiveOrTrade(face, _) => {
                face(controls)?.action.map(GameOutput::Action)
            }
            _ => None,
        }
    }
}
