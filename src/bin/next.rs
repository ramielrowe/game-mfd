//! The program without Bevy.

use std::io::IsTerminal;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tracing::{error, warn};
use tracing_subscriber::EnvFilter;

use game_mfd::console;
use game_mfd::design::{self, Designs};
use game_mfd::guard;
use game_mfd::program::Program;
use game_mfd::scripts;
use game_mfd::shell;

fn main() -> ExitCode {
    if let Some(end) = scripts::command(std::env::args().skip(1)) {
        return end;
    }
    let Some(_guard) = guard::only_one() else { return ExitCode::FAILURE };
    start_log();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    if let Err(err) = ctrlc::try_set_handler(move || flag.store(true, Ordering::Relaxed)) {
        warn!("The program can't listen for Ctrl+C: {err}");
    }
    console::stop_when_closed(stop.clone());
    let program = Program::new(Designs::default().kept_in(design::FILES).with_own(design::FOLDERS));
    match shell::run(program, stop) {
        Ok(end) => end.code().into(),
        Err(err) => {
            error!("There can't be any windows: {err}");
            ExitCode::FAILURE
        }
    }
}

/// The log goes to stderr. `RUST_LOG` can ask for more or less of it.
fn start_log() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let colours = std::io::stderr().is_terminal()
        && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(colours)
        .init();
}
