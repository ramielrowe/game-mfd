//! game-mfd: software-defined controller for WinWing MFDs.
//!
//! The Bevy app is split into focused modules:
//! - [`buttons`]: bezel layout constants + button-kind data model.
//! - [`actions`]: what the buttons can send to the game.
//! - [`design`]: which of the three designs is on, which are finished, and who asks.
//! - [`seen`]: what a design gets to see, and what it can ask for.
//! - [`mod@f16`]: the pages of Classic and Modern and their buttons, page registry, and the row of three.
//! - [`canvas`]: pictures for the two new designs, painted without Bevy.
//! - [`classic`]: the first design.
//! - [`modern`]: the second.
//! - [`futuristic`]: the third, with pages of its own.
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
pub mod canvas;
pub mod classic;
pub mod design;
pub mod f16;
pub mod futuristic;
pub mod input;
pub mod limits;
pub mod mfd_window;
pub mod modern;
pub mod seen;
pub mod ship;
pub mod telemetry;
pub mod trade;
pub mod uex;
pub mod vjoy;
pub mod winwing;

// The ship, the prices and the MFDs of `examples/pictures`, for the tests of the designs.
#[cfg(test)]
extern crate self as game_mfd;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../examples/pictures/samples.rs"]
pub(crate) mod samples;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../examples/pictures/stand.rs"]
pub(crate) mod stand;

use classic::render;
use design::{Design, Designs};

/// Where the choice of design is kept, looked for like the key files.
const DESIGN_FILES: [&str; 2] = ["design.txt", "../design.txt"];

pub struct GameMfdPlugin;

impl Plugin for GameMfdPlugin {
    fn build(&self, app: &mut App) {
        let mut registry = f16::PageRegistry::default();
        f16::builtin::register_all(&mut registry);

        let designs = Designs::default().kept_in(DESIGN_FILES);

        app.insert_resource(registry)
            .insert_resource(designs.load())
            .insert_resource(designs)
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
                    render::draw_pages().run_if(resource_equals(Design::Classic)),
                    design::draw_pictures,
                    canvas::show_pictures,
                )
                    .chain(),
            );
    }
}
