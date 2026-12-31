//! The console window that the program can have on Windows, and what there is without one.
//!
//! Closing it would end the program before it could let go of what is held. The version that
//! people use has none. Its log goes to a file, and what they have to know to a message.

use std::fs::{self, File};
use std::path::Path;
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

/// The log of this start, and of the one before.
const LOGS: [&str; 2] = ["game-mfd.log", "game-mfd.old.log"];

/// A new file for the log in this folder. The last one is kept beside it, as somebody may only
/// look for it after another start.
pub fn log_file(folder: &Path) -> Option<File> {
    let [log, old] = LOGS.map(|name| folder.join(name));
    fs::create_dir_all(folder).ok()?;
    // There is none at the first start.
    let _ = fs::rename(&log, old);
    File::create(log).ok()
}

/// Whether what goes to stderr gets anywhere.
pub fn is_read() -> bool {
    #[cfg(windows)]
    return windows::leads_somewhere(windows_sys::Win32::System::Console::STD_ERROR_HANDLE);
    #[cfg(not(windows))]
    true
}

/// Shows a message if there is no console that has said it already, and waits until somebody
/// has read it.
pub fn tell(text: &str) {
    #[cfg(windows)]
    if !is_read() {
        windows::show(text);
    }
    #[cfg(not(windows))]
    let _ = text;
}

/// Lets a command answer in the terminal where somebody has typed it, also in the version
/// without a console.
pub(crate) fn answer_there() {
    #[cfg(windows)]
    windows::go_to_the_caller();
}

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
    use std::fs::File;
    use std::os::windows::io::IntoRawHandle;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};
    use std::thread;

    use windows_sys::Win32::Storage::FileSystem::{
        FILE_TYPE_CHAR, FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType,
    };
    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, CTRL_BREAK_EVENT, CTRL_C_EVENT, GetConsoleMode,
        GetStdHandle, STD_ERROR_HANDLE, STD_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
    };
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONWARNING, MB_SETFOREGROUND, MessageBoxW,
    };

    /// Whether this output is a file, a pipe or a console. A program without a console can
    /// have a number there that means nothing, or the console of another program.
    pub fn leads_somewhere(kind: STD_HANDLE) -> bool {
        // SAFETY: Windows says so if the handle is none, and the mode has a place to go.
        unsafe {
            let handle = GetStdHandle(kind);
            match GetFileType(handle) {
                FILE_TYPE_DISK | FILE_TYPE_PIPE => true,
                FILE_TYPE_CHAR => GetConsoleMode(handle, &mut 0) != 0,
                _ => false,
            }
        }
    }

    pub fn show(text: &str) {
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<_>>();
        let (text, title) = (wide(text), wide("game-mfd"));
        // SAFETY: both texts end with a 0 and live longer than the call.
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let looks = MB_ICONWARNING | MB_SETFOREGROUND;
            MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), looks);
        }
    }

    pub fn go_to_the_caller() {
        let lost = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|kind| (kind, !leads_somewhere(kind)));
        // SAFETY: it takes only a number. It fails if there is a console already, or none.
        if !lost.iter().any(|(_, lost)| *lost) || unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0
        {
            return;
        }
        for (kind, _) in lost.into_iter().filter(|(_, lost)| *lost) {
            if let Ok(console) = File::options().read(true).write(true).open("CONOUT$") {
                // SAFETY: the handle stays open until the program ends.
                unsafe { SetStdHandle(kind, console.into_raw_handle()) };
            }
        }
    }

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

#[cfg(test)]
mod log_tests {
    use super::*;

    #[test]
    fn the_log_before_this_one_is_kept() {
        let folder = std::env::temp_dir().join(format!("game-mfd-test-log-{}", std::process::id()));
        let read = || LOGS.map(|name| fs::read_to_string(folder.join(name)).ok());
        for start in ["one", "two", "three"] {
            // The folder isn't there at first.
            std::io::Write::write_all(&mut log_file(&folder).unwrap(), start.as_bytes()).unwrap();
        }
        assert_eq!(read(), [Some("three".into()), Some("two".into())]);
        fs::remove_dir_all(&folder).unwrap();
    }
}
