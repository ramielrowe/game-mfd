//! What scripts can do, and what they can't.

mod app;
mod rules;
mod same;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::design::Design;

use super::Scripts;

/// A folder with scripts for a test.
pub(crate) struct Folder(PathBuf);

impl Folder {
    pub(crate) fn new() -> Self {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let number = LAST.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("game-mfd-scripts-{}-{number}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    pub(crate) fn write(&self, design: Design, name: &str, text: impl AsRef<[u8]>) -> &Self {
        let folder = self.0.join(design.name().to_lowercase());
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{name}.luau")), text).unwrap();
        self
    }

    pub(crate) fn scripts(&self) -> Scripts {
        Scripts::in_folder(&self.0)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
