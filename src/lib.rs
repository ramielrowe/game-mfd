//! game-mfd: software-defined controller for WinWing MFDs.
//!
//! - [`program`]: the MFDs, what they share, and what happens in a frame.
//! - `links`: the threads beside it, for the panels, the game and the prices.
//! - `bevy_shell`: the windows of the program on Bevy, with the feature `bevy`.
//! - `shell`: the windows of the program without Bevy, with the feature `winit`.
//! - [`buttons`]: bezel layout constants + button-kind data model.
//! - [`actions`]: what the buttons can send to the game.
//! - [`console`]: what happens when the console window is closed.
//! - [`design`]: which of the three designs is on, which are finished, and who asks.
//! - [`scripts`]: the designs as Luau scripts: those of the app, and those of persons.
//! - [`seen`]: what a design gets to see, and what it can ask for.
//! - [`mod@f16`]: the pages of Classic and Modern and their buttons, page registry, and the row of three.
//! - [`canvas`]: the pictures that the designs draw, and their pixels.
//! - [`classic`]: the first design.
//! - [`modern`]: the second.
//! - [`futuristic`]: the third, with pages of its own.
//! - [`mfd_window`]: which monitors are MFDs, and their start screens.
//! - [`input`]: what the buttons of a panel do to its MFD.
//! - [`settings`]: the keys that a person has set, and the file with them.
//! - [`ship`]: the live ship state the pages show.
//! - [`guard`]: only one program at a time.
//! - [`limits`]: from where on a percentage is low or critical.
//! - [`telemetry`]: Star Citizen telemetry API — sends game actions, receives [`ship`] state.
//! - [`trade`]: the price lists and each MFD's filters for them.
//! - `tray`: the icon beside the clock of Windows, and the window for the settings.
//! - [`uex`]: UEX Corp trade data, kept up to date in the background.

pub mod actions;
#[cfg(feature = "bevy")]
pub mod bevy_shell;
pub mod buttons;
pub mod canvas;
pub mod classic;
pub mod console;
pub mod design;
pub mod f16;
pub mod futuristic;
pub mod guard;
pub mod input;
pub mod limits;
mod links;
pub mod mfd_window;
pub mod modern;
pub mod program;
pub mod scripts;
pub mod seen;
pub mod settings;
#[cfg(feature = "winit")]
pub mod shell;
pub mod ship;
pub mod telemetry;
pub mod trade;
mod tray;
pub mod uex;
pub mod vjoy;
pub mod winwing;

#[cfg(test)]
mod bench;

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
