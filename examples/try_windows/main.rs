//! Tries the program without Bevy on a Windows that has no panels and no game: whether the
//! pictures get to the screen, whether another window keeps the focus, whether a window
//! hides and comes back with its screen, whether the menu of the icon opens the settings, and
//! whether every way out lets go of a hold. The workflow runs it. Build all with the feature
//! `rehearsal`.
//!
//! ```sh
//! cargo run --release --example try_windows -- <program> <mock_game> <new folder>
//! ```
//!
//! The folder gets pictures of the desktop, and the logs. The program ends with an error if
//! something is wrong. What can't be tried on this PC is only said. Leave the PC alone
//! meanwhile. It makes all other windows small, and it takes about two minutes.

#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod tries;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    tries::main()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("There is nothing to try but on Windows.");
    std::process::ExitCode::FAILURE
}
