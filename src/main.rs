// The app that people use has no console window. While working on it, it has one.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::IsTerminal;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tracing::{error, warn};
use tracing_subscriber::EnvFilter;

use game_mfd::console;
use game_mfd::design::{self, Designs};
use game_mfd::guard;
use game_mfd::program::Program;
use game_mfd::scripts;
use game_mfd::settings::Store;
use game_mfd::shell::{self, End};

fn main() -> ExitCode {
    if let Some(end) = scripts::command(std::env::args().skip(1)) {
        return end;
    }
    let Some(guard) = guard::only_one() else { return ExitCode::FAILURE };
    start_log();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    if let Err(err) = ctrlc::try_set_handler(move || flag.store(true, Ordering::Relaxed)) {
        warn!("The program can't listen for Ctrl+C: {err}");
    }
    console::stop_when_closed(stop.clone());
    let program = Program::new(Designs::default().kept_in(design::FILES).with_own(design::FOLDERS));
    let ended = shell::run(program, stop);
    // Whoever reads a message here can start the program again meanwhile.
    drop(guard);
    match ended {
        Ok(end) => {
            match end {
                End::NoScreens => console::tell(
                    "No MFD was found. The app looks for displays of 768 by 1024 pixels.\n\n\
                     Plug in your MFDs, and start it again.",
                ),
                End::Failed => console::tell("The windows on the MFDs can't be opened."),
                End::Closed | End::Interrupted => {}
            }
            end.code().into()
        }
        Err(err) => {
            error!("There can't be any windows: {err}");
            console::tell(&format!("There can't be any windows: {err}"));
            ExitCode::FAILURE
        }
    }
}

/// The log goes to stderr. If nobody can read that, it goes to a file beside the settings.
/// `RUST_LOG` can ask for more or less of it.
fn start_log() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let log = tracing_subscriber::fmt().with_env_filter(filter);
    let file = if console::is_read() {
        None
    } else {
        Store::of_this_person().folder().and_then(console::log_file)
    };
    if let Some(file) = file {
        log.with_writer(Mutex::new(file)).with_ansi(false).init();
        std::panic::set_hook(Box::new(|panic| error!("{panic}")));
        return;
    }
    let colours = std::io::stderr().is_terminal()
        && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
    log.with_writer(std::io::stderr).with_ansi(colours).init();
}
