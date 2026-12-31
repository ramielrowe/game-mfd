//! The program without its windows: the MFDs, all that they share, and what happens in a
//! frame. It knows no window and no engine. Whoever has those calls [`Program::frame`]
//! and shows each [`Mfd::picture`].

use std::time::Duration;

use crate::canvas::{Picture, Rgb};
use crate::classic::settings::MfdSettings;
use crate::design::{Design, Designs};
use crate::f16::formats::Formats;
use crate::f16::{self, CurrentPage, Page, PageId, PageRegistry};
use crate::input::{Held, MfdInput, PromptClock};
use crate::links::Links;
use crate::mfd_window::init_page_for;
use crate::scripts::{Memories, Own, Scripts};
use crate::ship::ShipState;
use crate::telemetry::{ConfirmResult, ReadoutClock};
use crate::trade::Trade;
use crate::uex::UexData;
use crate::winwing::{FastPathSnapshots, NextButtons, PanelId, Panels};
use crate::{futuristic, modern};

/// All that belongs to one MFD.
pub struct Mfd {
    /// Its number, from 1.
    pub index: u32,
    pub page: CurrentPage,
    /// Its start screen, shown until it has a panel. Each has its own labels there.
    pub init: Page,
    /// The panel that drives it, once that has been chosen on its start screen.
    pub bound: Option<PanelId>,
    pub held: Held,
    pub trade: Trade,
    /// The bottom row of Classic and Modern.
    pub formats: Formats,
    /// What Classic keeps.
    pub settings: MfdSettings,
    /// What Modern keeps.
    pub light: modern::Light,
    /// What Futuristic keeps.
    pub futuristic: futuristic::State,
    /// What the scripts keep.
    pub memory: Memories,
    /// What the knob is doing.
    pub knob: Knob,
    /// The page that the one of the app has taken the place of.
    pub away: Option<Away>,
    /// What its screen has to show since the last frame. Black before the first.
    pub picture: Picture,
}

impl Mfd {
    /// Number `index` of `count`, on its start screen.
    pub fn new(index: u32, count: u32) -> Self {
        Self {
            index,
            page: CurrentPage::Init,
            init: init_page_for(index),
            bound: None,
            held: Held::default(),
            trade: Trade::default(),
            formats: Formats::at_start(index, count),
            settings: MfdSettings::default(),
            light: modern::Light::default(),
            futuristic: futuristic::State::default(),
            memory: Memories::default(),
            knob: Knob::default(),
            away: None,
            picture: Picture::new(Rgb(0, 0, 0)),
        }
    }

    /// What it keeps for `design`.
    pub fn own(&self, design: Design) -> Own<'_> {
        match design {
            Design::Classic => Own::Classic(&self.settings),
            Design::Modern => Own::Modern(self.light),
            Design::Futuristic => Own::Futuristic(&self.futuristic),
        }
    }
}

/// The knob of a panel, which can be pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Knob {
    #[default]
    Up,
    /// It has been down since then.
    Down(Duration),
    /// It was held for the page of the app, so letting go does nothing more.
    Held,
}

/// Where an MFD was before it came to the page of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Away {
    pub page: PageId,
    /// Nothing could show that page since then. It comes back once something can.
    pub lost: Option<Duration>,
    /// Whether that was in the last frame. It can have taken long, and nobody has seen its
    /// picture before its end, so the next one sets `lost` anew.
    pub fresh: bool,
}

/// All MFDs, and what they share.
pub struct Program {
    /// In the order of their numbers.
    pub mfds: Vec<Mfd>,
    pub registry: PageRegistry,
    pub design: Design,
    pub designs: Designs,
    pub scripts: Scripts,
    /// The ship as the pages show it.
    pub ship: ShipState,
    pub uex: UexData,
    /// Whether anything in `uex` is new since the lists were filled.
    pub(crate) uex_is_new: bool,
    pub panels: Panels,
    /// What the buttons of the panels send, for the threads that read them.
    pub snapshots: FastPathSnapshots,
    pub(crate) prompts: PromptClock,
    pub(crate) readouts: ReadoutClock,
    /// `None` before [`connect`](Self::connect) and after [`close`](Self::close).
    pub(crate) links: Option<Links>,
}

/// Whether the program goes on after a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub enum Go {
    On,
    Close,
}

impl Program {
    /// With all pages, in the design that was on last time. There is no MFD yet, and
    /// nothing is started.
    pub fn new(designs: Designs) -> Self {
        let mut registry = PageRegistry::default();
        f16::builtin::register_all(&mut registry);
        let mut scripts = Scripts::from_env(&designs.folders, designs.last());
        let choice = designs.load(&scripts);
        scripts.put_on(choice.own);
        Self {
            mfds: Vec::new(),
            registry,
            design: choice.looks,
            designs,
            scripts,
            ship: ShipState::default(),
            uex: UexData::default(),
            uex_is_new: true,
            panels: Panels::default(),
            snapshots: FastPathSnapshots::default(),
            prompts: PromptClock::default(),
            readouts: ReadoutClock::default(),
            links: None,
        }
    }

    /// Looks for the panels, and starts the threads for them, the game and the prices.
    pub fn connect(&mut self) {
        self.connect_with(Links::start);
    }

    fn connect_with(&mut self, start: impl FnOnce(&mut Panels, &FastPathSnapshots) -> Links) {
        self.links = Some(start(&mut self.panels, &self.snapshots));
    }

    /// Adds the MFDs 1 to `count`, each on its start screen.
    pub fn add_mfds(&mut self, count: u32) {
        self.mfds.extend((1..=count).map(|index| Mfd::new(index, count)));
    }

    /// Forgets an MFD whose window is gone. The others keep their numbers, and its panel
    /// can't be chosen for another one.
    pub fn remove_mfd(&mut self, index: u32) {
        self.mfds.retain(|mfd| mfd.index != index);
    }

    /// Lets go of all that is held in the game, and ends the threads. It takes a moment.
    /// Dropping the program does the same.
    pub fn close(&mut self) {
        self.links = None;
    }

    /// One frame. `now` is the time since the program started. It goes on to the end even
    /// if the program is to close.
    ///
    /// The order matters. What was pressed is on the screen, and known to the panels, at
    /// the end of the same frame. `window` puts the picture of an MFD there. If it had to paint
    /// the picture, it returns how long that took.
    pub fn frame(&mut self, now: Duration, window: impl FnMut(&Mfd) -> Option<Duration>) -> Go {
        let inputs = self.take_presses();
        self.take_prices();
        self.take_ship(now);
        let answers = self.take_answers();
        let prompts = self.move_prompts(now, &answers);
        let buttons = self.handle(now, &inputs);
        // A script that is read again must not change a button that is down.
        if !self.mfds.iter().any(|mfd| mfd.held.any_down()) {
            if self.scripts.refresh() {
                self.follow_the_scripts();
            }
            self.bring_back();
        }
        self.leave_what_is_lost(now);
        // What a button does can depend on the list that it is about.
        self.fill_lists();
        let mut buttons_then = self.next_buttons(now);
        let loads = self.loads();
        self.draw(now);
        // A script can fail only now.
        let is_lost = self.leave_what_is_lost(now);
        if is_lost {
            self.draw(now);
        }
        // The picture can also be the one of the page below it.
        if is_lost || self.loads() != loads {
            buttons_then = self.next_buttons(now);
        }
        self.show(buttons_then, window);
        let quit = self.links.as_ref().is_some_and(|links| links.tray.wants_to_quit());
        if quit || [prompts, buttons].contains(&Go::Close) { Go::Close } else { Go::On }
    }

    /// The scripts of the page on each MFD.
    fn loads(&self) -> Vec<u64> {
        self.mfds.iter().map(|mfd| self.scripts.load(self.design, mfd.page)).collect()
    }

    /// Shows the pictures. Only then do the panels get their new buttons. The windows can be held
    /// up for a while, and until then a key must do what the player still sees.
    ///
    /// The program on Bevy has its windows get the pictures later, so there it isn't so.
    pub(crate) fn show(
        &self,
        mut buttons: NextButtons,
        mut window: impl FnMut(&Mfd) -> Option<Duration>,
    ) {
        self.snapshots.turn_off_others(&buttons);
        for mfd in &self.mfds {
            if let Some(took) = window(mfd) {
                self.scripts.painted(self.design, mfd.page, took);
            }
            if let Some(panel) = mfd.bound {
                self.snapshots.turn_on(&mut buttons, self.panels.device(panel));
            }
        }
    }

    /// What was pressed since the last frame. Once all threads of the panels have ended,
    /// or if there never was one, nothing comes any more.
    pub(crate) fn take_presses(&mut self) -> Vec<MfdInput> {
        let Some(links) = &self.links else { return Vec::new() };
        links.events.try_iter().filter_map(|event| self.panels.input(event)).collect()
    }

    pub(crate) fn take_prices(&mut self) {
        if let Some(links) = &self.links {
            self.uex_is_new |= self.uex.receive(&links.uex);
        }
    }

    pub(crate) fn take_ship(&mut self, now: Duration) {
        if let Some(links) = &self.links {
            self.readouts.update(&mut self.ship, links.telemetry.ship(), now);
        }
    }

    /// What the game has answered since the last frame.
    pub(crate) fn take_answers(&mut self) -> Vec<ConfirmResult> {
        self.links.as_ref().map_or_else(Vec::new, |links| links.telemetry.answers())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::Instant;

    use tracing::span::{Attributes, Id, Record};
    use tracing::{Event, Metadata, Subscriber, warn};

    use super::*;
    use crate::bench::{Bench, MfdId, Part, button, device};
    use crate::buttons::{ButtonKind, GameAction};
    use crate::design::tests::{ALL_READY, Folder};
    use crate::f16::{PageId, star_citizen as sc};
    use crate::mfd_window::claim_slot;
    use crate::telemetry::Command;
    use crate::trade::Panel;
    use crate::uex::tests::{NewPrices, news};
    use crate::uex::{Failure, UexStatus};

    #[test]
    fn it_begins_with_the_design_of_last_time() {
        let folder = Folder::new("program");
        let designs = Designs::of(ALL_READY).kept_in(folder.files());
        let mut last = Design::Classic;
        for design in [Design::Futuristic, Design::Modern] {
            let program = Program::new(designs.clone());
            assert_eq!(program.design, last);
            program.designs.save(&design.into());
            last = design;
        }
        assert_eq!(Program::new(designs).design, last);
    }

    #[test]
    fn each_mfd_begins_on_a_start_screen_of_its_own() {
        for count in 0..=3 {
            let mut program = Program::new(Designs::default());
            program.add_mfds(count);
            assert_eq!(program.mfds.len(), count as usize);
            for (index, mfd) in (1..).zip(&program.mfds) {
                assert_eq!((mfd.index, mfd.page, mfd.bound), (index, CurrentPage::Init, None));
                assert_eq!(mfd.formats, Formats::at_start(index, count));
                let ButtonKind::MfdConfig { label } = &mfd.init.buttons[&claim_slot(index)]
                else { panic!("it can't be claimed") };
                assert_eq!(*label, format!("MFD{index}"));
            }
        }
    }

    /// From the start to the first command for the game. Each MFD is claimed with the panel
    /// that belongs to it, and then the threads know what its buttons send.
    #[test]
    fn the_panels_that_are_found_drive_the_mfds() {
        let mut program = Program::new(Designs::default());
        let lights = GameAction::tap("v_lights");
        let button = ButtonKind::GameAction { label: "LIGHTS".into(), action: lights };
        program.registry.register(PageId::ROOT, Page::new().with(0, button));
        program.add_mfds(2);
        // MFD2 is claimed first, and with the first panel. The second one gets MFD1.
        let mut script = String::from("0 0 down 47\n0 0 up 47\n0.1 1 down 49\n0.1 1 up 49\n");
        for tenth in 3..100 {
            script += &format!("{0} 1 down 8\n{0} 1 up 8\n", f64::from(tenth) / 10.0);
        }
        let mut commands = None;
        program.connect_with(|panels, snapshots| {
            let (links, _, sent) = Links::rehearsed(&script, panels, snapshots);
            commands = Some(sent);
            links
        });
        let mut commands = commands.unwrap();
        let start = Instant::now();
        let first = loop {
            assert!(start.elapsed() < Duration::from_secs(9), "nothing was sent");
            assert_eq!(program.frame(start.elapsed(), |_| None), Go::On);
            if let Ok(command) = commands.try_recv() {
                break command;
            }
            thread::sleep(Duration::from_millis(1));
        };
        assert!(matches!(first, Command::Press(_, action) if action == lights));
        let names = program.mfds.iter().map(|mfd| {
            let path = &program.panels.device(mfd.bound.unwrap()).path;
            (mfd.index, path.as_str(), mfd.page)
        });
        let root = CurrentPage::Registered(PageId::ROOT);
        assert!(names.eq([(1, "rehearsal 1", root), (2, "rehearsal 0", root)]));
        program.close();
    }

    /// MFDs in use on these pages, each with the panel of its number, and the whole frame.
    fn in_use(pages: &[f16::PageId]) -> (Bench, Vec<MfdId>) {
        let mut registry = PageRegistry::default();
        f16::builtin::register_all(&mut registry);
        let mut app = Bench::new(registry, &Part::ALL);
        let mfds = (1..).zip(pages).map(|(index, page)| {
            let panel = app.add_panel(device(&format!("{index}")));
            app.claim(panel);
            let (page, init) = (CurrentPage::Registered(*page), init_page_for(index));
            app.add_mfd(index, page, init, Formats::default(), Some(panel))
        });
        let mfds = mfds.collect();
        app.at(0);
        (app, mfds)
    }

    /// Moves a button on the panel with this number.
    fn set(app: &Bench, panel: u32, slot: u8, pressed: bool) {
        app.presses.send(button(device(&format!("{panel}")), slot, pressed)).unwrap();
    }

    /// Presses a button and lets go of it.
    fn tap(app: &Bench, panel: u32, slot: u8) {
        set(app, panel, slot, true);
        set(app, panel, slot, false);
    }

    #[test]
    fn a_press_is_on_the_screen_and_known_to_the_panel_in_the_same_frame() {
        let (mut app, mfds) = in_use(&[sc::PG_SHIP_OPS]);
        let before = app.picture(mfds[0]).clone();
        let sends = app.snapshots().page_of(&device("1"));
        assert_eq!(sends, Some(sc::PG_SHIP_OPS));
        // One of the other two pages in its row.
        tap(&app, 1, 7);
        app.at(16);
        let CurrentPage::Registered(page) = app.page(mfds[0]) else { panic!("it is in use") };
        assert_ne!(page, sc::PG_SHIP_OPS);
        assert!(*app.picture(mfds[0]) != before);
        assert_eq!(app.snapshots().page_of(&device("1")), Some(page));
    }

    /// EXIT does it at once, and in Futuristic it takes a hold.
    #[test]
    fn a_frame_says_when_the_program_is_to_close() {
        let (mut app, mfds) = in_use(&[f16::PageId::ROOT]);
        app.set_page(mfds[0], CurrentPage::Init);
        app.unbind(mfds[0]);
        app.add_panel(device("2"));
        assert!(!app.at(16).closed_now());
        tap(&app, 2, 9);
        assert!(app.at(32).closed_now());
        assert!(!app.at(48).closed_now());

        let (mut app, _) = in_use(&[futuristic::ALL_PAGES]);
        app.set_design(Design::Futuristic);
        app.at(16);
        set(&app, 1, 4, true);
        let frames: Vec<u64> = (2..200).map(|frame| frame * 16).collect();
        let closes = frames.iter().find(|millis| app.at(**millis).closed_now());
        assert!((1_500..2_000).contains(closes.unwrap()));
    }

    #[test]
    fn quit_in_the_menu_of_the_icon_closes_the_program() {
        let (mut links, _ends) = Links::loose();
        let mut program = Program::new(Designs::default());
        assert_eq!(program.frame(Duration::ZERO, |_| None), Go::On);
        links.tray = crate::tray::Tray::quitting();
        program.links = Some(links);
        assert_eq!(program.frame(Duration::ZERO, |_| None), Go::Close);
    }

    #[test]
    fn new_prices_fill_the_lists_of_every_mfd_once() {
        let (mut app, mfds) = in_use(&[sc::PG_SHIP_OPS; 2]);
        let offers = |app: &Bench| {
            let goods = |mfd: &MfdId| app.trade(*mfd).list(Panel::Goods).unwrap().offers().len();
            mfds.iter().map(goods).collect::<Vec<_>>()
        };
        app.feed(news(crate::samples::prices())).at(16);
        let filled = offers(&app);
        assert!(filled[0] > 9 && filled[0] == filled[1]);
        // Taken away by hand, they only come back if they are filled again.
        let empty = |app: &mut Bench| {
            for mfd in &mfds {
                app.trade_mut(*mfd).goods = Trade::default().goods;
            }
        };
        empty(&mut app);
        app.at(32).at(48);
        assert_eq!(offers(&app), [0, 0]);
        // The status alone is something new too, if it has changed.
        let status = UexStatus::Failed(Failure::RateLimited);
        app.feed(NewPrices { data: None, status }).at(64);
        assert_eq!(offers(&app), filled);
        empty(&mut app);
        app.feed(NewPrices { data: None, status }).at(80);
        assert_eq!(offers(&app), [0, 0]);
    }

    #[test]
    fn without_an_mfd_the_others_go_on() {
        let pages = [sc::PG_SHIP_OPS, sc::PG_NAV_OPS, sc::PG_WEAPON_OPS];
        let (mut app, _) = in_use(&pages);
        app.remove_mfd(1);
        app.at(16);
        let numbers =
            |app: &Bench| app.program().mfds.iter().map(|mfd| mfd.index).collect::<Vec<_>>();
        assert_eq!(numbers(&app), [1, 3]);
        let sends =
            |app: &Bench| [1, 2, 3].map(|i| app.snapshots().page_of(&device(&i.to_string())));
        assert_eq!(sends(&app), [Some(pages[0]), None, Some(pages[2])]);
        // Its panel does nothing any more, and SWAP goes past it.
        tap(&app, 2, 9);
        tap(&app, 1, 5);
        app.at(32);
        assert_eq!(sends(&app), [Some(pages[2]), None, Some(pages[0])]);
        // The last one has nobody to swap with, and doesn't offer it.
        let with_swap = app.picture(1).clone();
        app.remove_mfd(0);
        app.at(48);
        assert_eq!(numbers(&app), [3]);
        assert!(*app.picture(0) != with_swap);
        tap(&app, 3, 5);
        app.at(64);
        assert_eq!(sends(&app), [None, None, Some(pages[0])]);
    }

    #[test]
    fn a_closed_mfd_does_not_give_its_panel_back() {
        let (mut app, mfds) = in_use(&[sc::PG_SHIP_OPS, sc::PG_NAV_OPS]);
        app.unbind(mfds[1]);
        app.set_page(mfds[1], CurrentPage::Init);
        app.remove_mfd(0);
        // Its panel can't have the MFD that is still free, but a new one can.
        for (panel, bound) in [(1, false), (3, true)] {
            app.add_panel(device(&panel.to_string()));
            tap(&app, panel, claim_slot(2));
            app.at(16);
            assert_eq!(app.bound(0).is_some(), bound);
        }
    }

    /// Counts what is logged.
    struct Log(Arc<AtomicUsize>);

    impl Subscriber for Log {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &Attributes<'_>) -> Id {
            Id::from_u64(1)
        }
        fn record(&self, _: &Id, _: &Record<'_>) {}
        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, _: &Event<'_>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }

    /// Without a panel there is no thread that could send anything. That is said once, when
    /// they are looked for, and not in every frame.
    #[test]
    fn nothing_is_logged_in_a_frame_without_panels() {
        let logged = Arc::new(AtomicUsize::new(0));
        tracing::subscriber::with_default(Log(logged.clone()), || {
            warn!("this counts");
            let mut app = Bench::new(PageRegistry::default(), &Part::ALL);
            app.add_mfd(1, CurrentPage::Init, init_page_for(1), Formats::default(), None);
            app.presses = crossbeam_channel::unbounded().0;
            for millis in 0..5 {
                app.at(16 * millis);
            }
        });
        assert_eq!(logged.load(Ordering::Relaxed), 1);
    }
}
