//! The icon beside the clock of Windows. Its menu opens the window for the settings and ends
//! the program. It knows nothing of the MFDs, and works the same in both programs.
//!
//! The icon and the window have a thread of their own, with the messages of Windows and
//! nothing else. winit allows one event loop only, and a menu that is open would hold up the
//! MFDs in there. If there can't be an icon, the program goes on without.
//!
//! On any other system there is no icon.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(any(windows, test))]
mod icon;
#[cfg(windows)]
mod settings_window;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub(crate) use windows::start;

/// The way to the thread of the icon.
#[derive(Default)]
pub(crate) struct Tray {
    /// Is set when somebody ends the program from the menu.
    quit: Arc<AtomicBool>,
    /// Its window, which gets no messages before there is one.
    #[cfg(windows)]
    window: Option<windows::Address>,
}

impl Tray {
    /// Whether the program is to end.
    pub(crate) fn wants_to_quit(&self) -> bool {
        self.quit.load(Ordering::Relaxed)
    }

    /// Takes the icon away, and ends its thread. What isn't saved in the window is lost.
    pub(crate) fn close(&self) {
        #[cfg(windows)]
        if let Some(window) = &self.window {
            window.close();
        }
    }

    /// One whose menu has been used to end the program.
    #[cfg(test)]
    pub(crate) fn quitting() -> Self {
        let tray = Self::default();
        tray.quit.store(true, Ordering::Relaxed);
        tray
    }
}

#[cfg(not(windows))]
pub(crate) fn start(_: crate::settings::Store) -> (Tray, Option<std::thread::JoinHandle<()>>) {
    (Tray::default(), None)
}
