//! game-mfd: software-defined controller for WinWing MFDs.
//!
//! The Bevy app is split into focused modules:
//! - [`settings`]: per-MFD color palette + font state.
//! - [`buttons`]: bezel layout constants + button-kind data model.
//! - [`actions`]: what the buttons can send to the game.
//! - [`formats`]: the F-16 style row of three pages per MFD, and SWAP.
//! - [`pages`]: page registry, current-page state, built-in pages.
//! - [`layout`]: pixel positions for the 20 bezel slots on a 768x768 UI area.
//! - [`limits`]: from where on a percentage is low or critical.
//! - [`prompts`]: the words shown during a hold.
//! - [`readout`]: the live status text in the centre of a page.
//! - [`render`]: per-window camera + UI root and page rebuild on changes.
//! - [`mfd_window`]: detect 768x1024 monitors and spawn fullscreen MFD windows.
//! - [`input`]: gamepad → bezel-slot translation and event dispatch.
//! - [`ship`]: the live ship state the pages show.
//! - [`table`]: the price list with its selected line, and text in columns.
//! - [`telemetry`]: Star Citizen telemetry API — sends game actions, receives [`ship`] state.
//! - [`trade`]: the price lists and each MFD's filters for them.
//! - [`uex`]: UEX Corp trade data, kept up to date in the background.

use bevy::prelude::*;

pub mod actions;
pub mod buttons;
pub mod formats;
pub mod input;
pub mod layout;
pub mod limits;
pub mod mfd_window;
pub mod pages;
pub mod prompts;
pub mod readout;
pub mod render;
pub mod settings;
pub mod ship;
pub mod table;
pub mod telemetry;
pub mod trade;
pub mod uex;
pub mod vjoy;
pub mod winwing;

pub struct GameMfdPlugin;

impl Plugin for GameMfdPlugin {
    fn build(&self, app: &mut App) {
        let mut registry = pages::PageRegistry::default();
        pages::builtin::register_all(&mut registry);

        app.insert_resource(registry)
            .init_resource::<mfd_window::MfdsSpawned>()
            .init_resource::<input::ClaimedJoysticks>()
            .add_event::<input::MfdInput>()
            .add_plugins(vjoy::VJoyPlugin)
            .add_plugins(telemetry::TelemetryPlugin)
            .add_plugins(winwing::WinwingPlugin)
            .add_plugins(uex::UexPlugin)
            .add_systems(Startup, render::load_mfd_font)
            .add_systems(
                Update,
                (
                    mfd_window::discover_and_spawn_mfds,
                    render::setup_mfd_ui,
                    pages::tick_pages,
                    telemetry::update_ship,
                    input::update_prompts,
                    input::log_gamepad_connections,
                    input::translate_gamepad_events,
                    input::handle_mfd_input,
                    // After input: picks up page transitions / device binds
                    // and refreshes the fast-path snapshot the HID read
                    // threads consult (todo-11).
                    winwing::update_fast_path_snapshots,
                    trade::fill_lists,
                    // Also after input, so the screen never lags behind what
                    // the buttons already do.
                    render::draw_pages(),
                )
                    .chain(),
            );
    }
}
