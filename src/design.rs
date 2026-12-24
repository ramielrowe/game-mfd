//! Which of the three designs is on, for all MFDs together.
//!
//! These are the only places that ask, besides the DESIGN key for its own name:
//!
//! | Place | Classic, Modern | Futuristic |
//! |---|---|---|
//! | what the slots send, in [`crate::winwing`] | [`f16::slots`] | [`futuristic::slots`] |
//! | a press, for the hold that closes the app, in [`crate::input`] | nothing | [`futuristic::closes`] |
//! | a running scan, in [`crate::winwing`] | only Classic can start another | sends nothing |
//! | a release, in [`crate::input`] | [`f16::release`] | [`futuristic::act`] |
//! | where the knob and a new panel start | [`Design::home`] | [`Design::home`] |
//! | DAY, NIGHT, GAIN and SWAP, in [`crate::input`] | each its own | its own |
//! | the page after a switch, in [`crate::input`] | the same pages | [`futuristic::enter`], [`futuristic::leave`] |
//! | drawing, in [`crate::GameMfdPlugin`] | each its own | its own |

use std::io::ErrorKind;
use std::path::PathBuf;

use bevy::prelude::*;
use tracing::{info, warn};

use crate::f16::PageId;
#[cfg(doc)]
use crate::f16;
use crate::futuristic;

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Design {
    #[default]
    Classic,
    Modern,
    Futuristic,
}

impl Design {
    const ALL: [Design; 3] = [Design::Classic, Design::Modern, Design::Futuristic];

    /// The finished ones, in the order of the DESIGN key. With only one there is
    /// no key.
    pub const READY: &'static [Design] = &[Design::Classic];

    /// The key that goes to the next design is on this slot in all of them, so
    /// pressing it again goes on.
    pub const SLOT: u8 = 14;

    pub fn name(self) -> &'static str {
        match self {
            Design::Classic => "Classic",
            Design::Modern => "Modern",
            Design::Futuristic => "Futuristic",
        }
    }

    /// Where the knob leads, and an MFD that has just been claimed.
    pub fn home(self) -> PageId {
        match self {
            Design::Classic | Design::Modern => PageId::ROOT,
            Design::Futuristic => futuristic::ALL_PAGES,
        }
    }
}

/// The designs to choose from, and where the choice is kept.
#[derive(Resource, Debug, Clone)]
pub struct Designs {
    ready: &'static [Design],
    /// Looked for in this order. A new one is made at the first.
    files: Vec<PathBuf>,
}

impl Default for Designs {
    /// The finished ones. Nothing is read or written.
    fn default() -> Self {
        Self::of(Design::READY)
    }
}

impl Designs {
    /// Only these. Nothing is read or written.
    pub fn of(ready: &'static [Design]) -> Self {
        Self { ready, files: Vec::new() }
    }

    /// The same, but the choice is kept in one of these files.
    pub fn kept_in(self, files: impl IntoIterator<Item = impl Into<PathBuf>>) -> Self {
        Self { files: files.into_iter().map(Into::into).collect(), ..self }
    }

    /// Whether there is anything to choose, and so a key for it.
    pub fn choice(&self) -> bool {
        self.ready.len() > 1
    }

    /// The one that the key leads to.
    pub fn next(&self, now: Design) -> Design {
        let next = self.ready.iter().position(|d| *d == now).map_or(0, |i| i + 1);
        self.ready.get(next).or(self.ready.first()).copied().unwrap_or_default()
    }

    /// The first file with something in it, and what that is.
    fn kept(&self) -> Option<(&PathBuf, String)> {
        self.files.iter().find_map(|file| {
            let text = match std::fs::read(file) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(e) if e.kind() == ErrorKind::NotFound => return None,
                Err(e) => {
                    warn!("{} can't be read: {e}", file.display());
                    return None;
                }
            };
            let word = text.trim_start_matches('\u{feff}').trim().to_string();
            (!word.is_empty()).then_some((file, word))
        })
    }

    /// The one that was on last time. Classic if that isn't known.
    pub fn load(&self) -> Design {
        let Some((file, word)) = self.kept() else { return Design::default() };
        let known = Design::ALL.into_iter().find(|d| d.name().eq_ignore_ascii_case(&word));
        known.filter(|design| self.ready.contains(design)).unwrap_or_else(|| {
            warn!("{} names no design to choose, so it is Classic", file.display());
            Design::default()
        })
    }

    /// Keeps `design` for the next start, where the last choice was found, or else in
    /// the first file that can be written. If none can, it is only for now.
    pub fn save(&self, design: Design) {
        let word = format!("{}\n", design.name().to_lowercase());
        let files = match self.kept() {
            Some((file, _)) => std::slice::from_ref(file),
            None => &self.files,
        };
        for file in files {
            match std::fs::write(file, &word) {
                Ok(()) => return info!("The design is {}", design.name()),
                Err(e) => warn!("{} can't be written: {e}", file.display()),
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// All three, as they will be once the new ones are finished.
    pub(crate) const ALL_READY: &[Design] = &Design::ALL;

    /// A folder of its own for one test, removed at the end.
    pub(crate) struct Folder(PathBuf);

    impl Folder {
        pub(crate) fn new(test: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("game-mfd-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(folder.join("app")).unwrap();
            Self(folder)
        }

        /// In the app's folder and the one above.
        pub(crate) fn files(&self) -> [PathBuf; 2] {
            [self.0.join("app/design.txt"), self.0.join("design.txt")]
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_key_goes_round_the_finished_ones() {
        let all = Designs::of(ALL_READY);
        assert!(all.choice());
        assert_eq!(all.next(Design::Classic), Design::Modern);
        assert_eq!(all.next(Design::Modern), Design::Futuristic);
        assert_eq!(all.next(Design::Futuristic), Design::Classic);
        let two = Designs::of(&[Design::Classic, Design::Futuristic]);
        assert_eq!(two.next(Design::Classic), Design::Futuristic);
        // One that is no longer to be had leads back.
        assert_eq!(two.next(Design::Modern), Design::Classic);
        let one = Designs::of(&[Design::Classic]);
        assert!(!one.choice());
        assert_eq!(one.next(Design::Classic), Design::Classic);
    }

    #[test]
    fn the_choice_is_there_at_the_next_start() {
        let folder = Folder::new("kept");
        let designs = Designs::of(ALL_READY).kept_in(folder.files());
        assert_eq!(designs.load(), Design::Classic, "no file yet");
        for design in ALL_READY {
            designs.save(*design);
            assert_eq!(designs.load(), *design);
        }
        let [here, above] = folder.files();
        assert_eq!(std::fs::read_to_string(&here).unwrap(), "futuristic\n");
        assert!(!above.exists());
    }

    #[test]
    fn the_file_above_is_used_if_that_is_the_one() {
        let folder = Folder::new("above");
        let [here, above] = folder.files();
        std::fs::write(&above, "modern").unwrap();
        let designs = Designs::of(ALL_READY).kept_in([&here, &above]);
        assert_eq!(designs.load(), Design::Modern);
        designs.save(Design::Futuristic);
        assert!(!here.exists());
        assert_eq!(designs.load(), Design::Futuristic);
    }

    #[test]
    fn what_a_person_types_is_understood_and_nonsense_is_classic() {
        let folder = Folder::new("words");
        let [here, above] = folder.files();
        let read = |ready: &'static [Design], bytes: &[u8]| {
            std::fs::write(&here, bytes).unwrap();
            Designs::of(ready).kept_in([&here, &above]).load()
        };
        assert_eq!(read(ALL_READY, b" Futuristic \r\n"), Design::Futuristic);
        assert_eq!(read(ALL_READY, b"\xef\xbb\xbfMODERN"), Design::Modern);
        for nonsense in [&b""[..], b"f-16", b"modern futuristic", b"\xff\xfe\x00"] {
            assert_eq!(read(ALL_READY, nonsense), Design::Classic);
        }
        // Not finished, so not to be had by way of the file either.
        assert_eq!(read(&[Design::Classic], b"modern"), Design::Classic);
    }

    /// As with the key files, which are looked for in the same two places.
    #[test]
    fn a_file_that_is_no_use_gives_way_to_the_other() {
        let folder = Folder::new("no-use");
        let [here, above] = folder.files();
        let designs = Designs::of(ALL_READY).kept_in([&here, &above]);
        // A folder in its place can be neither read nor written, whoever asks.
        std::fs::create_dir(&here).unwrap();
        std::fs::write(&above, "modern").unwrap();
        assert_eq!(designs.load(), Design::Modern);
        designs.save(Design::Futuristic);
        assert_eq!(designs.load(), Design::Futuristic);
        std::fs::remove_dir(&here).unwrap();
        std::fs::write(&here, " \n").unwrap();
        assert_eq!(designs.load(), Design::Futuristic);
    }

    #[test]
    fn if_nothing_can_be_written_the_app_goes_on() {
        let folder = Folder::new("unwritable");
        let [here, _] = folder.files();
        std::fs::create_dir(&here).unwrap();
        let nowhere = folder.0.join("none/design.txt");
        let designs = Designs::of(ALL_READY).kept_in([here, nowhere]);
        designs.save(Design::Modern);
        assert_eq!(designs.load(), Design::Classic);
    }

    #[test]
    fn without_a_file_nothing_is_kept() {
        let designs = Designs::default();
        designs.save(Design::Modern);
        assert_eq!(designs.load(), Design::Classic);
    }
}
