//! Which design is on, for all MFDs together. It is one of the three of the app, or one that a
//! person has made of scripts. That one has the looks of one of the app: its alerts, its hold
//! screens, and what DAY and NIGHT do.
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
//! | drawing | [`classic::draw`], [`modern::draw`] | [`futuristic::draw`] |
//!
//! For a page that has a script, the script is asked first: see [`crate::scripts`]. The page of
//! the app itself, [`PageId::APP`], is the one of Classic in every design: see [`Design::on`].

use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::Duration;

use tracing::{info, warn};

#[cfg(doc)]
use crate::f16;
use crate::f16::{CurrentPage, PageId};
use crate::program::Program;
use crate::scripts::Scripts;
use crate::seen::{Common, Seen};
use crate::{classic, futuristic, modern};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Design {
    #[default]
    Classic,
    Modern,
    Futuristic,
}

impl Design {
    /// The finished ones, in the order of the DESIGN key. With only one there is
    /// no key.
    pub const READY: &'static [Design] = &[Design::Classic, Design::Modern, Design::Futuristic];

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

    /// The design that draws `page`, and knows its buttons. The page of the app itself is always
    /// the same.
    pub fn on(self, page: CurrentPage) -> Design {
        if page == CurrentPage::Registered(PageId::APP) { Design::Classic } else { self }
    }

    /// Where the knob leads, and an MFD that has just been claimed.
    pub fn home(self) -> PageId {
        match self {
            Design::Classic | Design::Modern => PageId::ROOT,
            Design::Futuristic => futuristic::ALL_PAGES,
        }
    }
}

/// Where the choice of design is kept, looked for like the key files.
pub const FILES: [&str; 2] = ["design.txt", "../design.txt"];
/// Where a person can put designs, each in a folder of its own. The first that is there counts.
pub const FOLDERS: [&str; 2] = ["designs", "../designs"];

/// A design to choose: one of the app, or one that a person has made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The design of the app, or the one whose looks it has.
    pub looks: Design,
    /// The place of the one of a person: see [`OwnDesign::place`](crate::scripts::OwnDesign).
    pub own: Option<usize>,
    pub name: String,
    /// What is kept in the file.
    word: String,
}

impl From<Design> for Choice {
    fn from(design: Design) -> Self {
        let name = design.name();
        Self { looks: design, own: None, name: name.into(), word: name.to_lowercase() }
    }
}

/// The designs to choose from, and where the choice is kept.
#[derive(Debug, Clone)]
pub struct Designs {
    ready: &'static [Design],
    /// Where those of persons are.
    pub folders: Vec<PathBuf>,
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
        Self { ready, folders: Vec::new(), files: Vec::new() }
    }

    /// The same, but the choice is kept in one of these files.
    pub fn kept_in(self, files: impl IntoIterator<Item = impl Into<PathBuf>>) -> Self {
        Self { files: files.into_iter().map(Into::into).collect(), ..self }
    }

    /// The same, and those that persons have put in the first of these folders.
    pub fn with_own(self, folders: impl IntoIterator<Item = impl Into<PathBuf>>) -> Self {
        Self { folders: folders.into_iter().map(Into::into).collect(), ..self }
    }

    /// All of them, in the order of the DESIGN key.
    pub fn all(&self, scripts: &Scripts) -> Vec<Choice> {
        let own = scripts.own().iter().map(|own| Choice {
            looks: own.looks,
            own: Some(own.place),
            name: own.name.clone(),
            word: own.folder.clone(),
        });
        self.ready.iter().map(|design| (*design).into()).chain(own).collect()
    }

    /// Whether there is anything to choose, and so a key for it.
    pub fn choice(&self, scripts: &Scripts) -> bool {
        self.ready.len() + scripts.own().len() > 1
    }

    /// The one that the key leads to, if there is another one than now. `design` is the one of
    /// the app that is on, or whose looks are.
    pub fn next(&self, design: Design, scripts: &Scripts) -> Option<Choice> {
        let mut all = self.all(scripts);
        let now = all.iter().position(|it| match scripts.on() {
            None => it.own.is_none() && it.looks == design,
            on => it.own == on,
        });
        let next = now.map_or(0, |now| now + 1);
        let next = if next < all.len() { next } else { 0 };
        (now != Some(next) && !all.is_empty()).then(|| all.swap_remove(next))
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

    /// The word for the one that was on last time.
    pub fn last(&self) -> Option<String> {
        self.kept().map(|(_, word)| word)
    }

    /// The one that was on last time. Classic if that isn't known.
    pub fn load(&self, scripts: &Scripts) -> Choice {
        let Some((file, word)) = self.kept() else { return Design::default().into() };
        let known = self.all(scripts).into_iter().find(|it| it.word.trim().eq_ignore_ascii_case(&word));
        known.unwrap_or_else(|| {
            warn!("{} names no design to choose, so it is Classic", file.display());
            Design::default().into()
        })
    }

    /// Keeps `choice` for the next start, where the last one was found, or else in
    /// the first file that can be written. If none can, it is only for now.
    pub fn save(&self, choice: &Choice) {
        let word = format!("{}\n", choice.word);
        let files = match self.kept() {
            Some((file, _)) => std::slice::from_ref(file),
            None => &self.files,
        };
        for file in files {
            match std::fs::write(file, &word) {
                Ok(()) => return info!("The design is {}", choice.name),
                Err(e) => warn!("{} can't be written: {e}", file.display()),
            }
        }
    }
}

impl Program {
    /// Draws every MFD in the design that is on. It does so in each frame. Whoever shows
    /// a picture looks whether it differs from the last one.
    pub(crate) fn draw(&mut self, now: Duration) {
        let common = Common {
            ship: &self.ship,
            registry: &self.registry,
            in_use: self.mfds.iter().filter(|mfd| mfd.bound.is_some()).count(),
            design_key: self.designs.choice(&self.scripts),
            design: self.design,
            scripts: &self.scripts,
            now,
        };
        for mfd in &mut self.mfds {
            let seen = Seen::new(mfd, common);
            mfd.picture = match self.design.on(mfd.page) {
                Design::Classic => classic::draw(&seen, &mfd.settings),
                Design::Modern => modern::draw(&seen, mfd.light),
                Design::Futuristic => futuristic::draw(&seen, &mfd.futuristic),
            };
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::bench::{self, MfdId, Part, device};
    use crate::canvas::Picture;
    use crate::f16::formats::Formats;
    use crate::f16::{self, CurrentPage, Page, PageRegistry, star_citizen as sc};
    use crate::input::MfdInput;
    use crate::winwing::PanelId;

    /// All three, as they will be once the new ones are finished.
    pub(crate) const ALL_READY: &[Design] = Design::READY;

    /// The one that was kept.
    pub(crate) fn load(designs: &Designs) -> Design {
        designs.load(&Scripts::default()).looks
    }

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
        let none = Scripts::default();
        let next = |of: &Designs, now| of.next(now, &none).map(|next| next.looks);
        let all = Designs::of(ALL_READY);
        assert!(all.choice(&none));
        assert_eq!(next(&all, Design::Classic), Some(Design::Modern));
        assert_eq!(next(&all, Design::Modern), Some(Design::Futuristic));
        assert_eq!(next(&all, Design::Futuristic), Some(Design::Classic));
        let two = Designs::of(&[Design::Classic, Design::Futuristic]);
        assert_eq!(next(&two, Design::Classic), Some(Design::Futuristic));
        // One that is no longer to be had leads back.
        assert_eq!(next(&two, Design::Modern), Some(Design::Classic));
        let one = Designs::of(&[Design::Classic]);
        assert!(!one.choice(&none));
        assert_eq!(next(&one, Design::Classic), None);
    }

    #[test]
    fn the_choice_is_there_at_the_next_start() {
        let folder = Folder::new("kept");
        let designs = Designs::of(ALL_READY).kept_in(folder.files());
        assert_eq!(load(&designs), Design::Classic, "no file yet");
        for design in ALL_READY {
            designs.save(&(*design).into());
            assert_eq!(load(&designs), *design);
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
        assert_eq!(load(&designs), Design::Modern);
        designs.save(&Design::Futuristic.into());
        assert!(!here.exists());
        assert_eq!(load(&designs), Design::Futuristic);
    }

    #[test]
    fn what_a_person_types_is_understood_and_nonsense_is_classic() {
        let folder = Folder::new("words");
        let [here, above] = folder.files();
        let read = |ready: &'static [Design], bytes: &[u8]| {
            std::fs::write(&here, bytes).unwrap();
            load(&Designs::of(ready).kept_in([&here, &above]))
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
        assert_eq!(load(&designs), Design::Modern);
        designs.save(&Design::Futuristic.into());
        assert_eq!(load(&designs), Design::Futuristic);
        std::fs::remove_dir(&here).unwrap();
        std::fs::write(&here, " \n").unwrap();
        assert_eq!(load(&designs), Design::Futuristic);
    }

    #[test]
    fn if_nothing_can_be_written_the_app_goes_on() {
        let folder = Folder::new("unwritable");
        let [here, _] = folder.files();
        std::fs::create_dir(&here).unwrap();
        let nowhere = folder.0.join("none/design.txt");
        let designs = Designs::of(ALL_READY).kept_in([here, nowhere]);
        designs.save(&Design::Modern.into());
        assert_eq!(load(&designs), Design::Classic);
    }

    #[test]
    fn without_a_file_nothing_is_kept() {
        let designs = Designs::default();
        designs.save(&Design::Modern.into());
        assert_eq!(load(&designs), Design::Classic);
    }

    /// Two MFDs in the app as it is, from the presses to the pictures. Only the
    /// panels, the game and the graphics card are missing.
    struct Bench {
        app: bench::Bench,
        mfds: [MfdId; 2],
        panels: [PanelId; 2],
    }

    impl Bench {
        fn new() -> Self {
            let mut registry = PageRegistry::default();
            f16::builtin::register_all(&mut registry);
            let mut app = bench::Bench::new(registry, &[Part::Input, Part::Draw]);
            app.set_designs(Designs::of(ALL_READY));
            let panels = [1, 2].map(|i| app.add_panel(device(&format!("mfd{i}"))));
            let pages = [PageId::SYS, sc::PG_COMMODITY];
            let mfds = [0, 1].map(|i| {
                let index = i as u32 + 1;
                let mut row = Formats::at_start(index, 2);
                row.come_back(pages[i]);
                let page = CurrentPage::Registered(pages[i]);
                app.add_mfd(index, page, Page::new(), row, Some(panels[i]))
            });
            app.update();
            Self { app, mfds, panels }
        }

        /// Presses the DESIGN key on the first MFD.
        fn switch(&mut self) -> Design {
            let (panel, slot) = (self.panels[0], Design::SLOT);
            let press = MfdInput::SlotPressed { panel, slot, alone: true, page: None, load: 0, sent: None };
            self.app.send(press).update();
            self.app.send(MfdInput::SlotReleased { panel, slot }).update();
            self.app.design()
        }

        fn canvases(&self) -> [Picture; 2] {
            self.mfds.map(|mfd| self.app.picture(mfd).clone())
        }
    }

    #[test]
    fn a_switch_goes_all_the_way_to_the_screen_and_back() {
        let mut bench = Bench::new();
        let pages = |bench: &Bench| bench.mfds.map(|mfd| bench.app.page(mfd));
        let (before, classic) = (pages(&bench), bench.canvases());
        for _ in 0..2 {
            assert!(classic[0] != classic[1], "each MFD has its own page");
            let mut last = classic.clone();
            // The MFD with the key goes to where the key is in the next design.
            let with_key = [PageId::SYS, futuristic::ALL_PAGES];
            for (design, page) in [Design::Modern, Design::Futuristic].into_iter().zip(with_key) {
                assert_eq!(bench.switch(), design);
                assert_eq!(pages(&bench)[0], CurrentPage::Registered(page));
                let now = bench.canvases();
                assert!(now[0] != now[1], "{design:?}: each MFD has its own page");
                assert!(now[0] != last[0] && now[1] != last[1], "{design:?} looks different");
                last = now;
            }
            assert_eq!(bench.switch(), Design::Classic);
            assert_eq!(pages(&bench), before);
            assert!(bench.canvases() == classic);
        }
    }

    #[test]
    fn day_and_night_are_for_one_mfd() {
        let mut bench = Bench::new();
        for design in [Design::Classic, Design::Modern, Design::Futuristic] {
            if design != Design::Classic {
                assert_eq!(bench.switch(), design);
            }
            let before = bench.canvases();
            let panel = bench.panels[1];
            let press = |bench: &mut Bench, button| {
                bench.app.send(button).update();
            };
            press(&mut bench, MfdInput::DayPressed { panel });
            let day = bench.canvases();
            assert!(day[0] == before[0] && day[1] != before[1], "{design:?}");
            press(&mut bench, MfdInput::NightPressed { panel });
            assert!(bench.canvases() == before);
        }
    }
}
