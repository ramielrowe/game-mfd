//! Page model: a page is a map from bezel slot (0..20) to a `ButtonKind`.
//!
//! Pages are keyed by `PageId(&'static str)` so transitions and registrations are
//! cheap to compare and don't allocate. The shared `PageRegistry` resource holds
//! mutable pages; multiple MFD windows showing the same page see the same state
//! (matching the Python implementation's shared-instance semantics).

use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;

use crate::buttons::{ButtonKind, Slots};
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
}

/// Per-frame update hook for a page — the Rust shape of `PageABC.update`.
/// Receives the page (so it can mutate its own buttons) and the frame's delta
/// seconds. A page that wants timed refreshes keeps its own accumulator and acts
/// when enough time has passed.
pub type PageUpdate = fn(&mut Page, f32);

#[derive(Debug, Clone, Default)]
pub struct Page {
    pub buttons: HashMap<u8, ButtonKind>,
    /// Optional per-frame update hook. `None` for static pages (all built-in
    /// pages today), so `tick_pages` stays free until a data-driven page adds
    /// one. See [`tick_pages`].
    pub update: Option<PageUpdate>,
    /// What the page shows of the prices, paged with GAIN up/down. The contents
    /// belong to the window, see [`Trade`](crate::trade::Trade).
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

    /// Attaches a per-frame update hook (see [`tick_pages`]).
    pub fn with_update(mut self, update: PageUpdate) -> Self {
        self.update = Some(update);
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

/// What each slot of `page` sends to the game, with the ship as it is now.
/// None of them rest.
pub fn slots(page: &Page, controls: &Controls) -> Slots {
    let output = |(slot, button): (&u8, &ButtonKind)| Some((*slot, button.output(controls)?));
    let outputs = page.buttons.iter().filter_map(output).collect();
    Slots { outputs, rest_after: page.rest_after, ..Slots::default() }
}

/// Release-edge behaviour. Nothing here goes to the game: both edges of that are
/// sent from the HID read thread's fast path (`winwing::run_device_thread`),
/// decoupled from this frame-bound system. `sent` is whether the press has started a
/// game action.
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
#[derive(Resource, Default)]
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

/// Marker for which page a window is currently showing. The `init` variant uses
/// the window's own `InitPage` component rather than the shared registry, since
/// the init page labels are window-specific (e.g. "MFD1", "MFD2").
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurrentPage {
    Init,
    Registered(PageId),
}

impl CurrentPage {
    pub fn is_init(&self) -> bool {
        matches!(self, CurrentPage::Init)
    }
}

/// Per-window init page (configuration screen shown before a joystick is bound).
#[derive(Component, Debug, Clone)]
pub struct InitPage(pub Page);

/// Per-frame page update tick — the Rust counterpart of the Python `main.py`
/// clock callback that walks every MFD's `current_page` and calls `update`.
///
/// Visible registered pages are deduped first, so two windows showing the same
/// page tick its shared instance exactly once. Init pages are per-window state,
/// so each visible one is ticked in place.
///
/// A page with no `update` fn (every built-in page today) is never accessed
/// mutably, so this system is free until a data-driven page is introduced. A
/// page that *does* have an update fn flags its store changed every frame it is
/// visible.
pub fn tick_pages(
    time: Res<Time>,
    mut registry: ResMut<PageRegistry>,
    pages: Query<&CurrentPage>,
    mut init_pages: Query<(&CurrentPage, &mut InitPage)>,
) {
    let dt = time.delta_secs();

    // Dedup visible registered pages.
    let mut visible: HashSet<PageId> = HashSet::new();
    for current in pages.iter() {
        if let CurrentPage::Registered(id) = current {
            visible.insert(*id);
        }
    }
    // Read-only pass: only pages that actually have an update fn need the
    // mutable (change-flagging) registry access below.
    let to_tick: Vec<PageId> = visible
        .into_iter()
        .filter(|id| registry.get(*id).is_some_and(|p| p.update.is_some()))
        .collect();
    for id in to_tick {
        if let Some(page) = registry.get_mut(id) {
            if let Some(update) = page.update {
                update(page, dt);
            }
        }
    }

    // Init pages are per-window, not shared — tick each currently-visible one.
    for (current, mut init) in init_pages.iter_mut() {
        if !current.is_init() {
            continue;
        }
        // Peek the fn pointer without flagging the component changed; only the
        // `&mut init.0` deref inside `update` should mark it dirty.
        if let Some(update) = init.bypass_change_detection().0.update {
            update(&mut init.0, dt);
        }
    }
}
