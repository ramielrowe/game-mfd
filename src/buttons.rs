//! WinWing MFD physical button layout.
//!
//! The MFD has 20 bezel buttons (5 per side) plus a handful of control buttons.
//! Slot indices 0..20 correspond to clockwise positions starting from the top-left
//! side (matching the Python implementation's `SIDE_BUTTONS` list).

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::f16::PageId;
use crate::f16::formats::FormatKey;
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

/// How a physical press turns into a [`GameAction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Sent once, on press.
    Tap,
    /// Sent only after the button has been held for `hold`, for actions a stray
    /// press must not start. Letting go sooner sends `tap` instead, if set, and
    /// so does starting another one on the same MFD. Unplugging the MFD sends
    /// nothing.
    Confirm {
        hold: Duration,
        tap: Option<&'static str>,
        /// Letting go sends `tap` only up to this long after the press. Between
        /// that and the end of the hold it sends nothing. `None` for no limit.
        tap_within: Option<Duration>,
        /// Any other button of the same MFD ends it, and sends nothing for it. It
        /// doesn't even start while one is down.
        alone: bool,
    },
    /// Held in the game for a small step on press, then for as long as the button
    /// is down. Only for the few actions the API lists as holdable.
    Repeat,
    /// Held in the game for this long from one press, however short, for a
    /// holdable action that builds up. The API can't end a hold early, so letting
    /// go does nothing.
    HoldFor(Duration),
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

    /// The same hold, but only by itself: see [`Press::Confirm`].
    pub const fn alone(self) -> Self {
        let Press::Confirm { hold, tap, tap_within, .. } = self.press else {
            panic!("this is no hold")
        };
        Self { press: Press::Confirm { hold, tap, tap_within, alone: true }, ..self }
    }

    /// The same hold, but letting go sends its tap only up to `limit` after the
    /// press.
    pub const fn tap_within(self, limit: Duration) -> Self {
        let Press::Confirm { hold, tap, alone, .. } = self.press else {
            panic!("this is no hold")
        };
        Self { press: Press::Confirm { hold, tap, tap_within: Some(limit), alone }, ..self }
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

/// What the slots of one MFD do the moment they are pressed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Slots {
    /// What each sends to the game. One that isn't there sends nothing.
    pub outputs: HashMap<u8, GameOutput>,
    /// Those that rest for a moment once they are let go, because their press or
    /// release puts another button in their place. While one rests, pressing it
    /// does nothing at all.
    pub rests: HashSet<u8>,
    /// Whether every slot that sends something rests for a moment once this page is
    /// left. Its own buttons send nothing, and are pressed often: the last press can
    /// come after the page has gone.
    pub rest_after: bool,
}

/// Behaviour of a button at a slot. It is only data: the designs draw it, and the input
/// acts on it.
///
/// Labels may hold a line break. Whether a button is physically held is not
/// here but in the MFD's [`Held`](crate::input::Held).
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
    /// Used on the init page to claim a panel for this MFD.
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
    /// MFD's [`Formats`](crate::f16::formats::Formats).
    Format(FormatKey),
    /// Works on this MFD's prices, on release. Its look depends on the MFD's
    /// [`Trade`](crate::trade::Trade).
    Trade(TradeKey),
    /// A [`Live`](Self::Live) button while the ship has a use for it, and a
    /// [`Trade`](Self::Trade) one otherwise.
    LiveOrTrade(fn(&Controls) -> Option<Face>, TradeKey),
    /// Goes to the next design, on release. Blank while there is only one.
    Design,
    /// On the page of the app itself.
    App(AppKey),
}

/// A button on the page of the app itself, [`PageId::APP`](crate::f16::PageId::APP).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKey {
    /// Turns this one of the designs on, in the order of the DESIGN key.
    Design(usize),
    /// Goes to the page that was there before.
    Back,
    /// Forgets what the scripts of the design that is on keep for this MFD.
    Forget,
    /// Closes the app, once it has been held.
    Close,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hold_can_be_made_strict_in_any_order() {
        let press = Press::Confirm {
            hold: Duration::from_secs(1),
            tap: Some("v_on"),
            tap_within: None,
            alone: false,
        };
        let power = GameAction { name: "v_off", press };
        let limit = Duration::from_millis(300);
        let strict = GameAction {
            press: Press::Confirm {
                hold: Duration::from_secs(1),
                tap: Some("v_on"),
                tap_within: Some(limit),
                alone: true,
            },
            ..power
        };
        assert_eq!(power.alone().tap_within(limit), strict);
        assert_eq!(power.tap_within(limit).alone(), strict);
    }
}
