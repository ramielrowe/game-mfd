//! Page model: a page is a map from bezel slot (0..20) to a `ButtonKind`.
//!
//! Pages are keyed by `PageId(&'static str)` so transitions and registrations are
//! cheap to compare and don't allocate. The shared `PageRegistry` resource holds
//! mutable pages; multiple MFD windows showing the same page see the same state
//! (matching the Python implementation's shared-instance semantics).

use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;

use crate::buttons::{ButtonAction, ButtonKind};
use crate::readout::Line;
use crate::ship::{Controls, ShipState};
use crate::table::Table;

pub mod builtin;
pub mod star_citizen;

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
/// seconds. A page that wants timed refreshes (commodity prices, etc.) keeps
/// its own accumulator and acts when enough time has passed.
pub type PageUpdate = fn(&mut Page, f32);

#[derive(Debug, Clone, Default)]
pub struct Page {
    pub buttons: HashMap<u8, ButtonKind>,
    /// Optional per-frame update hook. `None` for static pages (all built-in
    /// pages today), so `tick_pages` stays free until a data-driven page adds
    /// one. See [`tick_pages`].
    pub update: Option<PageUpdate>,
    /// Action bound to the physical GAIN-up control. GAIN is not a bezel slot
    /// and is never rendered — it only triggers its action on release. In the
    /// Python pages GAIN up/down scroll the page's table.
    pub gain_up: Option<ButtonAction>,
    /// Action bound to the physical GAIN-down control. See [`Page::gain_up`].
    pub gain_down: Option<ButtonAction>,
    /// Optional paginated data table rendered inside the content frame —
    /// `None` for every button-only page. `ButtonAction::ScrollTable` (bound to
    /// GAIN up/down) pages it; data-driven pages refill it from their own
    /// systems (e.g. `star_citizen::populate_ore_table`).
    pub table: Option<Table>,
    /// When to show the table. `None` for always.
    pub table_when: Option<fn(&Controls) -> bool>,
    /// Builds the status text in the centre from the live ship state.
    pub readout: Option<fn(&ShipState) -> Vec<Line>>,
    /// Text on the left edge, halfway between the slot it names and the next
    /// one down: the value an increment/decrement pair changes.
    pub caption: Option<(u8, &'static str)>,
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

    /// Mounts a paginated [`Table`] on this page (see [`Page::table`]).
    pub fn with_table(mut self, table: Table) -> Self {
        self.table = Some(table);
        self
    }

    /// Shows the table only while `when` holds for the ship.
    pub fn with_table_when(mut self, when: fn(&Controls) -> bool) -> Self {
        self.table_when = Some(when);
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

    /// Whether any of this page is drawn from the live ship state.
    pub fn is_live(&self) -> bool {
        self.readout.is_some()
            || self.table_when.is_some()
            || self.buttons.values().any(|b| matches!(b, ButtonKind::Live(_)))
    }

    /// The table, if the page shows one with the ship as it is.
    pub fn shown_table(&self, controls: &Controls) -> Option<&Table> {
        self.table.as_ref().filter(|_| self.table_when.is_none_or(|when| when(controls)))
    }

    /// Binds page-local actions to the physical GAIN up/down controls — the
    /// equivalent of the Python pages keying `MomentaryTextButton`s under
    /// `GAIN_UP_BUTTON` / `GAIN_DOWN_BUTTON`. These controls are not rendered.
    pub fn with_gain(mut self, up: ButtonAction, down: ButtonAction) -> Self {
        self.gain_up = Some(up);
        self.gain_down = Some(down);
        self
    }

    /// Applies a page-local [`ButtonAction`] to this page — the Rust dispatch
    /// point that replaces Python's per-button `on_joybutton_release_callback`
    /// closures. Called by `handle_mfd_input` when a `ButtonKind::Action`
    /// button on this page is released.
    pub fn apply_action(&mut self, action: &ButtonAction) {
        match action {
            ButtonAction::ScrollTable(delta) => {
                // Page this page's table by `delta` (negative scrolls back),
                // clamped to its page count. Inert on a page with no table.
                if let Some(table) = self.table.as_mut() {
                    table.scroll(*delta);
                }
            }
            ButtonAction::ResetCommodityFilters => {
                // Not page-local: the commodity filter buttons span four pages,
                // so `input::handle_mfd_input` intercepts this action and runs
                // `star_citizen::reset_commodity_filters` against the whole
                // registry before `apply_action` is ever reached for it.
            }
        }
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
/// visible, which makes `rebuild_pages` re-render it — intended, since such a
/// page refreshes its own contents.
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
