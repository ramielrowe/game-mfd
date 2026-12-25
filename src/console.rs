//! The console window that the program has on Windows. Closing it would end the program
//! before it could let go of what is held.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
#[cfg(any(windows, test))]
use std::time::Duration;

/// How long the program can take to end by itself once somebody has closed the console
/// window. Windows ends it after 5 seconds in any case.
#[cfg(any(windows, test))]
pub(crate) const TIME_TO_CLOSE: Duration = Duration::from_secs(4);

/// Sets `stop` when somebody closes the console window. The program then has `TIME_TO_CLOSE`
/// to end by itself. Call it after the handler for Ctrl+C is there, as Windows asks the newest
/// first, and that one would end the program at once.
///
/// Logging off and shutting down don't get here: Windows tells a program with windows only
/// by a message, and winit doesn't pass that on.
#[cfg(windows)]
pub fn stop_when_closed(stop: Arc<AtomicBool>) {
    use tracing::warn;
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;

    if windows::STOP.set(stop).is_err() {
        return;
    }
    // SAFETY: the handler is a plain function with the signature that Windows asks for.
    if unsafe { SetConsoleCtrlHandler(Some(windows::on_event), 1) } == 0 {
        let err = std::io::Error::last_os_error();
        warn!("Closing the console window will end the program at once: {err}");
    }
}

/// There is nothing to wait for but Ctrl+C.
#[cfg(not(windows))]
pub fn stop_when_closed(_: Arc<AtomicBool>) {}

/// Whether the console window goes away with this program, as after a double click. A
/// message in it would be gone before anybody could read it.
#[cfg(windows)]
pub(crate) fn is_ours_alone() -> bool {
    use windows_sys::Win32::System::Console::GetConsoleProcessList;

    let mut one = [0];
    // SAFETY: the buffer has room for as many as it says. The count is right even if there
    // are more.
    unsafe { GetConsoleProcessList(one.as_mut_ptr(), one.len() as u32) == 1 }
}

#[cfg(windows)]
mod windows {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};
    use std::thread;

    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT};

    pub static STOP: OnceLock<Arc<AtomicBool>> = OnceLock::new();

    /// Windows calls this in a thread of its own.
    pub unsafe extern "system" fn on_event(event: u32) -> i32 {
        if [CTRL_C_EVENT, CTRL_BREAK_EVENT].contains(&event) {
            // The next handler sees to it.
            return 0;
        }
        if let Some(stop) = STOP.get() {
            stop.store(true, Ordering::Relaxed);
        }
        // Windows ends the program once this returns.
        thread::sleep(super::TIME_TO_CLOSE);
        1
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    use windows_sys::Win32::System::Console::{CTRL_C_EVENT, CTRL_CLOSE_EVENT};

    use super::*;

    #[test]
    fn closing_the_console_stops_the_program_and_gives_it_time() {
        let stop = Arc::new(AtomicBool::new(false));
        stop_when_closed(stop.clone());
        // SAFETY: it is called as Windows would.
        assert_eq!(unsafe { windows::on_event(CTRL_C_EVENT) }, 0);
        assert!(!stop.load(Ordering::Relaxed), "that is for another handler");
        let start = Instant::now();
        assert_eq!(unsafe { windows::on_event(CTRL_CLOSE_EVENT) }, 1);
        assert!(stop.load(Ordering::Relaxed));
        assert!(start.elapsed() >= TIME_TO_CLOSE);
    }
}
