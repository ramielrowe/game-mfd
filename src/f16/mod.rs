//! Page model: a page is a map from bezel slot (0..20) to a `ButtonKind`.
//!
//! Pages are keyed by `PageId(&'static str)` so transitions and registrations are
//! cheap to compare and don't allocate. The shared `PageRegistry` holds
//! mutable pages; multiple MFDs showing the same page see the same state
//! (matching the Python implementation's shared-instance semantics).

use std::collections::HashMap;

use crate::actions::QUANTUM_GO;
use crate::buttons::{ButtonKind, GameOutput, Slots};
use crate::classic::readout::Line;
use crate::seen::{Ask, Mine};
use crate::ship::{Controls, ShipState};
use crate::trade::Panel;

pub mod builtin;
pub mod formats;
mod ops;
pub mod star_citizen;

use formats::FormatKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageId(pub &'static str);

impl PageId {
    pub const INIT: PageId = PageId("init");
    pub const ROOT: PageId = PageId("root");
    pub const SYS: PageId = PageId("sys");
    pub const TEST: PageId = PageId("test");
    pub const EMPTY: PageId = PageId("empty");
    pub const GAMES: PageId = PageId("games");
    /// The one of the app itself, which is there in every design: see [`builtin`].
    pub const APP: PageId = PageId("app");
}

#[derive(Debug, Clone, Default)]
pub struct Page {
    pub buttons: HashMap<u8, ButtonKind>,
    /// What the page shows of the prices, paged with GAIN up/down. The contents
    /// belong to the MFD, see [`Trade`](crate::trade::Trade).
    pub panel: Option<Panel>,
    /// When to show the panel. `None` for always.
    pub panel_when: Option<fn(&Controls) -> bool>,
    /// Builds the status text in the centre from the live ship state.
    pub readout: Option<fn(&ShipState) -> Vec<Line>>,
    /// Text on the left edge, halfway between the slot it names and the next
    /// one down: the value an increment/decrement pair changes.
    pub caption: Option<(u8, &'static str)>,
    /// See [`Slots::rest_after`].
    pub rest_after: bool,
}

impl Page {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, slot: u8, kind: ButtonKind) -> Self {
        self.buttons.insert(slot, kind);
        self
    }

    /// Shows some of the prices (see [`Page::panel`]).
    pub fn with_panel(mut self, panel: Panel) -> Self {
        self.panel = Some(panel);
        self
    }

    /// Shows the panel only while `when` holds for the ship.
    pub fn with_panel_when(mut self, when: fn(&Controls) -> bool) -> Self {
        self.panel_when = Some(when);
        self
    }

    /// Shows live status text in the centre (see [`Page::readout`]).
    pub fn with_readout(mut self, readout: fn(&ShipState) -> Vec<Line>) -> Self {
        self.readout = Some(readout);
        self
    }

    /// Labels an increment/decrement pair (see [`Page::caption`]).
    pub fn with_caption(mut self, above: u8, text: &'static str) -> Self {
        self.caption = Some((above, text));
        self
    }

    /// Lets what sends something rest once this page is left (see
    /// [`Slots::rest_after`]).
    pub fn with_rest_after(mut self) -> Self {
        self.rest_after = true;
        self
    }

    /// Whether any of this page is drawn from the live ship state.
    pub fn is_live(&self) -> bool {
        self.readout.is_some()
            || self.panel_when.is_some()
            || self
                .buttons
                .values()
                .any(|b| matches!(b, ButtonKind::Live(_) | ButtonKind::LiveOrTrade(..)))
    }

    /// The panel, if the page shows one with the ship as it is.
    pub fn shown_panel(&self, controls: &Controls) -> Option<Panel> {
        self.panel.filter(|_| self.panel_when.is_none_or(|when| when(controls)))
    }

    pub fn insert(&mut self, slot: u8, kind: ButtonKind) -> &mut Self {
        self.buttons.insert(slot, kind);
        self
    }

    pub fn get(&self, slot: u8) -> Option<&ButtonKind> {
        self.buttons.get(&slot)
    }

    pub fn get_mut(&mut self, slot: u8) -> Option<&mut ButtonKind> {
        self.buttons.get_mut(&slot)
    }
}

/// What each slot of `page` sends to the game, with the ship as it is now. Only what starts a
/// trip rests, as the same action ends it.
pub fn slots(page: &Page, controls: &Controls) -> Slots {
    let output = |(slot, button): (&u8, &ButtonKind)| Some((*slot, button.output(controls)?));
    let outputs: HashMap<_, _> = page.buttons.iter().filter_map(output).collect();
    let go = GameOutput::Action(QUANTUM_GO);
    let rests = outputs.iter().filter(|(_, output)| **output == go).map(|(slot, _)| *slot).collect();
    Slots { outputs, rests, rest_after: page.rest_after }
}

/// Release-edge behaviour. Nothing here goes to the game: both edges of that are
/// sent from the HID read thread's fast path (`winwing::read_loop`), which doesn't wait
/// for a frame. `sent` is whether the press has started a game action.
pub fn release(button: &mut ButtonKind, sent: bool, controls: &Controls, mfd: &mut Mine) -> Ask {
    let mut dest = None;
    match button {
        ButtonKind::Toggle { selected, .. } => *selected = !*selected,
        ButtonKind::PageSelect { destination, .. } => dest = Some(*destination),
        ButtonKind::Format(FormatKey::Swap) => return Ask::Swap,
        ButtonKind::Format(key) => dest = mfd.formats.press(*key, *mfd.page),
        ButtonKind::Live(face) | ButtonKind::LiveOrTrade(face, _) if face(controls).is_some() => {
            dest = face(controls).and_then(|f| f.goes_to);
        }
        // The button was one for the game when it was pressed.
        ButtonKind::LiveOrTrade(..) | ButtonKind::Trade(_) if sent => {}
        ButtonKind::LiveOrTrade(_, key) | ButtonKind::Trade(key) => {
            dest = star_citizen::opened_by(*key).filter(|_| mfd.trade.works(*key));
            mfd.trade.press(*key);
        }
        ButtonKind::MfdConfig { .. } => return Ask::Claim,
        ButtonKind::Exit { .. } => return Ask::Exit,
        ButtonKind::Design => return Ask::NextDesign,
        ButtonKind::App(key) => return Ask::App(*key),
        ButtonKind::Live(_)
        | ButtonKind::Static { .. }
        | ButtonKind::Momentary { .. }
        | ButtonKind::VJoy { .. }
        | ButtonKind::GameAction { .. } => {}
    }
    // The start screen is left only by claiming a panel.
    if let Some(dest) = dest.filter(|_| !mfd.page.is_init()) {
        *mfd.page = CurrentPage::Registered(dest);
    }
    Ask::Nothing
}

/// Shared registry of named pages.
#[derive(Default)]
pub struct PageRegistry {
    pages: HashMap<PageId, Page>,
}

impl PageRegistry {
    pub fn register(&mut self, id: PageId, page: Page) -> &mut Self {
        self.pages.insert(id, page);
        self
    }

    pub fn get(&self, id: PageId) -> Option<&Page> {
        self.pages.get(&id)
    }

    pub fn get_mut(&mut self, id: PageId) -> Option<&mut Page> {
        self.pages.get_mut(&id)
    }

    pub fn pages_mut(&mut self) -> impl Iterator<Item = &mut Page> {
        self.pages.values_mut()
    }
}

/// Which page an MFD is currently showing. The `init` variant uses the MFD's own
/// start screen rather than the shared registry, since each has its own labels there
/// (e.g. "MFD1", "MFD2").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurrentPage {
    Init,
    Registered(PageId),
}

impl CurrentPage {
    pub fn is_init(&self) -> bool {
        matches!(self, CurrentPage::Init)
    }
}
