//! Scripts in the whole app, from a press to what comes of it.

use std::time::Duration;

use crate::bench::device;
use crate::design::Design::Futuristic;
use crate::design::{Choice, Designs};
use crate::f16::CurrentPage;
use crate::futuristic::pages;
use crate::input::MfdInput;
use crate::mfd_window::claim_slot;
use crate::program::{Go, Program};
use crate::winwing::PanelId;

use super::super::{Kept, Scripts};
use super::Folder;

/// Two MFDs in Futuristic, each with a panel.
pub(super) struct App {
    pub(super) program: Program,
    pub(super) panels: Vec<PanelId>,
    pub(super) now: u64,
}

impl App {
    fn new(folder: &Folder) -> Self {
        Self::with(folder.scripts(), Futuristic.into(), Designs::default())
    }

    /// With `choice` on.
    pub(super) fn with(mut scripts: Scripts, choice: Choice, designs: Designs) -> Self {
        let mut program = Program::new(designs);
        program.design = choice.looks;
        scripts.put_on(choice.own);
        program.scripts = scripts;
        program.add_mfds(2);
        let panels = ["a", "b"].map(|name| program.panels.add(device(name))).to_vec();
        let mut app = Self { program, panels, now: 1000 };
        for mfd in 0..2 {
            app.press(mfd, claim_slot(mfd as u32 + 1));
            app.release(mfd, claim_slot(mfd as u32 + 1));
            assert_eq!(app.program.mfds[mfd].bound, Some(app.panels[mfd]), "it is claimed");
        }
        app
    }

    /// A whole frame, `after` so many milliseconds. Whether it goes on.
    pub(super) fn frame(&mut self, after: u64) -> Go {
        self.now += after;
        self.program.frame(Duration::from_millis(self.now), |_| None)
    }

    /// Presses the button and lets it go, each in a frame of its own.
    pub(super) fn tap(&mut self, mfd: usize, slot: u8) {
        self.press(mfd, slot);
        let _ = self.frame(16);
        self.release(mfd, slot);
        let _ = self.frame(16);
    }

    /// Holds the knob for so long.
    pub(super) fn knob(&mut self, mfd: usize, long: u64) {
        let panel = self.panels[mfd];
        let _ = self.input(MfdInput::KnobPressed { panel });
        for _ in 0..long / 20 {
            let _ = self.frame(20);
        }
        let _ = self.input(MfdInput::RootPressed { panel });
        let _ = self.frame(16);
    }

    pub(super) fn input(&mut self, input: MfdInput) -> Go {
        self.now += 16;
        let go = self.program.handle(Duration::from_millis(self.now), &[input]);
        self.program.fill_lists();
        self.program.show(self.program.next_buttons(Duration::from_millis(self.now)), |_| None);
        go
    }

    /// As the thread of the panel reports it, for the page and the scripts of the last frame.
    pub(super) fn press(&mut self, mfd: usize, slot: u8) {
        let page = match self.program.mfds[mfd].page {
            CurrentPage::Init => None,
            CurrentPage::Registered(page) => Some(page),
        };
        let load = self.program.scripts.load(self.program.design, self.program.mfds[mfd].page);
        let panel = self.panels[mfd];
        let _ = self.input(MfdInput::SlotPressed { panel, slot, alone: true, page, load, sent: None });
    }

    pub(super) fn release(&mut self, mfd: usize, slot: u8) {
        let _ = self.input(MfdInput::SlotReleased { panel: self.panels[mfd], slot });
    }

    pub(super) fn page(&self, mfd: usize) -> CurrentPage {
        self.program.mfds[mfd].page
    }

    fn kept(&self, mfd: usize) -> Vec<(String, Kept)> {
        let kept = self.program.mfds[mfd].memory.get(Futuristic).iter();
        kept.map(|(name, value)| (name.to_string(), value.clone())).collect()
    }
}

const FLY: CurrentPage = CurrentPage::Registered(pages::FLY);

/// L1 opens Fly, L2 counts, L3 swaps and L4 closes the app.
const PAGE: &str = r#"return {
  draw = print,
  buttons = function(seen)
    return {
      L1 = { page = "fly" },
      L2 = { remember = { count = (seen.memory.count or 0) + 1 } },
      L3 = { app = "swap" },
      L4 = { app = "close" },
    }
  end,
}"#;

fn folder() -> Folder {
    let folder = Folder::new();
    folder.write(Futuristic, "all_pages", PAGE);
    folder
}

#[test]
fn a_press_belongs_to_the_scripts_it_was_made_with() {
    let folder = folder();
    for changes in [false, true] {
        let mut app = App::new(&folder);
        let before = app.page(0);
        app.press(0, 0);
        if changes {
            app.program.scripts = folder.scripts();
        }
        app.release(0, 0);
        assert_eq!(app.page(0), if changes { before } else { FLY });
        // The next one counts again.
        app.program.mfds[0].page = before;
        app.press(0, 0);
        app.release(0, 0);
        assert_eq!(app.page(0), FLY);
    }
}

/// Not even what is built in for that button happens.
#[test]
fn nothing_happens_when_a_script_fails_at_the_release() {
    let folder = Folder::new();
    folder.write(Futuristic, "all_pages", r#"return {
      draw = print,
      buttons = function(seen)
        if seen.seconds > 1.2 then error("no") end
        return { L1 = { page = "fly" } }
      end,
    }"#);
    let mut app = App::new(&folder);
    let before = app.page(0);
    app.press(0, 0);
    app.now = 1500;
    app.release(0, 0);
    assert_eq!(app.page(0), before);
    // From now on it is the button that is built in, which opens Trade.
    app.press(0, 0);
    app.release(0, 0);
    assert_eq!(app.page(0), CurrentPage::Registered(pages::TRADE));
}

#[test]
fn what_is_remembered_goes_along_with_a_swap() {
    let folder = folder();
    let mut app = App::new(&folder);
    let count = |n: f64| vec![("count".to_string(), Kept::Number(n))];
    for n in 1..=3 {
        app.press(0, 1);
        app.release(0, 1);
        assert_eq!(app.kept(0), count(n.into()));
    }
    assert_eq!(app.kept(1), []);
    app.press(0, 2);
    app.release(0, 2);
    assert_eq!((app.kept(0), app.kept(1)), (vec![], count(3.0)));
}

#[test]
fn a_script_can_have_the_button_that_closes_the_app() {
    let folder = folder();
    for changes in [false, true] {
        let mut app = App::new(&folder);
        app.press(0, 3);
        let mut closed = false;
        for frame in 0..200 {
            if changes && frame == 20 {
                app.program.scripts = folder.scripts();
            }
            app.now += 16;
            closed |= app.program.move_prompts(Duration::from_millis(app.now), &[]) == Go::Close;
        }
        assert_eq!(closed, !changes, "a hold ends with the scripts it began with");
    }
}

/// Two quick presses in one frame: the second one works with what the first has changed.
#[test]
fn presses_in_one_frame_count_one_after_the_other() {
    let mut app = App::new(&folder());
    let panel = app.panels[0];
    let load = app.program.scripts.load(Futuristic, app.page(0));
    let press = MfdInput::SlotPressed {
        panel, slot: 1, alone: true, page: Some(pages::ALL_PAGES), load, sent: None,
    };
    let release = MfdInput::SlotReleased { panel, slot: 1 };
    let _ = app.program.handle(Duration::from_millis(app.now), &[press, release, press, release]);
    assert_eq!(app.kept(0), [("count".to_string(), Kept::Number(2.0))]);
}

/// The app only ever closes with a button that says so.
#[test]
fn nothing_begins_when_a_script_fails_at_the_press() {
    let folder = Folder::new();
    // L5 of the page that is built in closes the app. The script has nothing there.
    folder.write(Futuristic, "all_pages", r#"return {
      draw = print,
      buttons = function(seen)
        if seen.seconds > 1.2 then error("no") end
        return {}
      end,
    }"#);
    let mut app = App::new(&folder);
    app.now = 1500;
    app.press(0, 4);
    assert_eq!(app.program.mfds[0].held.prompt, None);
}

/// Two panels are tied to their screens at the same time. Each lets go of its button only
/// once the other screen no longer hears it.
#[test]
fn no_button_stays_down_on_a_start_screen() {
    let mut program = Program::new(Designs::default());
    program.design = Futuristic;
    program.add_mfds(2);
    let panels = ["a", "b"].map(|name| program.panels.add(device(name))).to_vec();
    let mut app = App { program, panels, now: 1000 };
    app.press(0, claim_slot(1));
    app.press(1, claim_slot(2));
    app.release(0, claim_slot(1));
    app.release(1, claim_slot(2));
    for mfd in &app.program.mfds {
        assert!(mfd.bound.is_some() && !mfd.held.any_down());
    }
}
