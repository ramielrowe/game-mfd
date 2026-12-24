//! game-mfd: software-defined controller for WinWing MFDs.
//!
//! The Bevy app is split into focused modules:
//! - [`buttons`]: bezel layout constants + button-kind data model.
//! - [`actions`]: what the buttons can send to the game.
//! - [`f16`]: the pages and their buttons, page registry, and the row of three.
//! - [`classic`]: how these pages look.
//! - [`mfd_window`]: detect 768x1024 monitors and spawn fullscreen MFD windows.
//! - [`input`]: gamepad → bezel-slot translation and event dispatch.
//! - [`ship`]: the live ship state the pages show.
//! - [`limits`]: from where on a percentage is low or critical.
//! - [`telemetry`]: Star Citizen telemetry API — sends game actions, receives [`ship`] state.
//! - [`trade`]: the price lists and each MFD's filters for them.
//! - [`uex`]: UEX Corp trade data, kept up to date in the background.

use bevy::prelude::*;

pub mod actions;
pub mod buttons;
pub mod classic;
pub mod f16;
pub mod input;
pub mod limits;
pub mod mfd_window;
pub mod ship;
pub mod telemetry;
pub mod trade;
pub mod uex;
pub mod vjoy;
pub mod winwing;

use classic::render;

pub struct GameMfdPlugin;

impl Plugin for GameMfdPlugin {
    fn build(&self, app: &mut App) {
        let mut registry = f16::PageRegistry::default();
        f16::builtin::register_all(&mut registry);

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
                    f16::tick_pages,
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
