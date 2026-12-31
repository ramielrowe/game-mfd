//! Runs the [`Program`] in windows of its own. Nothing here knows what an MFD does.

use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tracing::{error, info, warn};
use winit::application::ApplicationHandler;
use winit::error::EventLoopError;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

use crate::program::{Go, Program};

mod monitors;
mod screen;

use monitors::{Id, MfdScreen, Monitors, Watch, assign};
use screen::{Glass, Pane, SIZE, Screen};

/// The time from one frame to the next, for 60 in a second.
const STEP: Duration = Duration::from_nanos(16_666_667);

/// The time from one look at the monitors to the next.
const LOOK: Duration = Duration::from_secs(2);

/// The same while they change. It is also the least there is in any case, as another program
/// could want a window elsewhere again and again.
const LOOK_SOON: Duration = Duration::from_millis(250);

/// The log says so when a frame comes this late.
const LATE: Duration = Duration::from_millis(100);

/// So long after the first frame it doesn't, as the windows still open.
const OPENING: Duration = Duration::from_secs(5);

/// The least time from one such line in the log to the next.
const QUIET: Duration = Duration::from_secs(10);

/// Why the program has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Somebody closed it.
    Closed,
    /// There is no MFD.
    NoScreens,
    /// Ctrl+C.
    Interrupted,
    /// There are MFDs, but not one window.
    Failed,
}

impl End {
    /// The exit code. 130 is the usual one after Ctrl+C.
    pub fn code(self) -> u8 {
        match self {
            Self::Closed | Self::NoScreens => 0,
            Self::Failed => 1,
            Self::Interrupted => 130,
        }
    }
}

/// Runs the program until it closes, or until somebody sets `stop`.
pub fn run(mut program: Program, stop: Arc<AtomicBool>) -> Result<End, EventLoopError> {
    let event_loop = EventLoop::new()?;
    program.connect();
    let desk = Desk::new(program, stop);
    let mut shell = Shell { monitors: Monitors::new(), opened: false, desk };
    let ended = event_loop.run_app(&mut shell);
    shell.desk.program.close();
    ended.map(|()| shell.desk.end)
}

/// What winit talks to.
struct Shell {
    monitors: Monitors,
    /// Whether the windows have been opened.
    opened: bool,
    desk: Desk<Glass>,
}

/// The program and its windows.
struct Desk<P> {
    program: Program,
    /// One for each MFD.
    screens: Vec<Screen<P>>,
    watch: Watch<MfdScreen<Id>>,
    /// The screens that belong to none of the windows.
    others: Vec<Id>,
    /// Says when to look at the monitors.
    look: Clock,
    start: Instant,
    clock: Clock,
    stalls: Stalls,
    stop: Arc<AtomicBool>,
    end: End,
}

impl<P: Pane> Desk<P> {
    fn new(program: Program, stop: Arc<AtomicBool>) -> Self {
        let start = Instant::now();
        Self {
            program,
            screens: Vec::new(),
            watch: Watch::new(Vec::new()),
            others: Vec::new(),
            look: Clock::new(start + LOOK, LOOK),
            start,
            clock: Clock::new(start, STEP),
            stalls: Stalls::default(),
            stop,
            end: End::Closed,
        }
    }

    /// Opens a window on each screen of an MFD. Returns whether there is any.
    fn open(
        &mut self,
        screens: Vec<MfdScreen<Id>>,
        window: impl Fn(u32, [i32; 2]) -> Result<P, Box<dyn Error>>,
    ) -> bool {
        self.program.add_mfds(screens.len() as u32);
        for (index, screen) in (1..).zip(&screens) {
            match window(index, screen.place) {
                Ok(pane) => {
                    info!("Opened MFD{index} at {:?}", screen.place);
                    self.screens.push(Screen::new(index, pane, screen.clone()));
                }
                Err(err) => {
                    error!("MFD{index} has no window: {err}");
                    self.others.push(screen.id.clone());
                    self.program.remove_mfd(index);
                }
            }
        }
        if screens.is_empty() {
            warn!("No 768x1024 monitors detected, so there are no MFD windows.");
            self.end = End::NoScreens;
        } else if self.screens.is_empty() {
            self.end = End::Failed;
        }
        self.watch = Watch::new(screens);
        !self.screens.is_empty()
    }

    /// What there is to do at this time. `screens` looks for the screens of the MFDs, and
    /// tells the log what there is if it gets `true`. Returns whether the program goes on.
    fn turn(&mut self, now: Instant, screens: impl Fn(bool) -> Vec<MfdScreen<Id>>) -> bool {
        if self.stop.load(Ordering::Relaxed) {
            self.end = End::Interrupted;
            return false;
        }
        if self.look.is_due(now) && self.look(screens(false), now - self.start) {
            info!("The screens of the MFDs have changed");
            screens(true);
        }
        let late = now.saturating_duration_since(self.clock.next);
        if !self.clock.is_due(now) {
            return true;
        }
        if let Some((times, longest)) = self.stalls.note(late, now) {
            let longest = longest.as_millis();
            warn!(
                "The MFDs stood still {times} time(s), for up to {longest} ms. Until a new page is \
                 on the screen, the keys belong to the one before."
            );
        }
        self.frame(now) != Go::Close
    }

    /// Hides the windows whose screens are gone, and shows them again once those are back.
    /// winit doesn't tell about that. An MFD keeps its number, and there are never more of
    /// them than at the start. Returns whether the screens have changed.
    fn look(&mut self, screens: Vec<MfdScreen<Id>>, now: Duration) -> bool {
        let changed = self.watch.look(screens.clone(), now);
        let settled = self.watch.has_settled(now);
        let had: Vec<_> = self.screens.iter().map(|screen| screen.had.clone()).collect();
        let found = assign(&had, &self.others, &screens, settled);
        for (window, at) in self.screens.iter_mut().zip(&found) {
            match at {
                Some(at) => window.put(screens[*at].clone(), !settled),
                None => window.hide(),
            }
        }
        if !settled {
            // The next change can come soon.
            self.look.hurry(LOOK_SOON);
            return changed;
        }
        if found.iter().all(Option::is_some) {
            for window in &mut self.screens {
                window.had.sure = window.had.last.clone();
            }
        }
        for (at, screen) in screens.into_iter().enumerate() {
            if !found.contains(&Some(at)) && !self.others.contains(&screen.id) {
                let place = screen.place;
                info!("There is one more MFD at {place:?}. It is used after the next start.");
                self.others.push(screen.id);
            }
        }
        changed
    }

    /// Something has moved this window or changed its size. That is put right, but the
    /// monitors may have moved too. So it looks at them first, or the window could get in the
    /// way of the game.
    fn moved(&mut self, id: WindowId) {
        if self.screens.iter().any(|screen| screen.id() == id && screen.is_out_of_place()) {
            self.look.hurry(LOOK_SOON);
        }
    }

    /// Somebody closed this window. Returns whether there are any left.
    fn closed(&mut self, id: WindowId) -> bool {
        // The last events of a window can come after it was closed.
        if let Some(at) = self.screens.iter().position(|screen| screen.id() == id) {
            let closed = self.screens.remove(at);
            info!("MFD{} was closed", closed.index);
            // If the last one was only a guess, it can still belong to another MFD.
            self.others.extend([closed.had.first, closed.had.sure.id]);
            self.program.remove_mfd(closed.index);
        }
        !self.screens.is_empty()
    }

    /// One frame of the program, for the MFDs whose windows are still there.
    fn frame(&mut self, now: Instant) -> Go {
        let screens = &mut self.screens;
        self.program.frame(now - self.start, |mfd| {
            let screen = screens.iter_mut().find(|screen| screen.index == mfd.index)?;
            screen.show(&mfd.picture)
        })
    }
}

/// Ends the program. winit looks at that only after its next wait. On Windows that wait could
/// last until somebody moves the mouse, unless it is told not to wait at all.
fn leave(event_loop: &ActiveEventLoop) {
    event_loop.exit();
    event_loop.set_control_flow(ControlFlow::Poll);
}

impl ApplicationHandler for Shell {
    /// winit says when windows can be made. It may say so again later.
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if std::mem::replace(&mut self.opened, true) {
            return;
        }
        let screens = self.monitors.mfds(event_loop, self.desk.start.elapsed(), true);
        if !self.desk.open(screens, |index, place| Glass::new(event_loop, index, place)) {
            leave(event_loop);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::RedrawRequested => {
                if let Some(screen) = self.desk.screens.iter_mut().find(|screen| screen.id() == id) {
                    screen.present();
                }
            }
            // winit makes the window larger or smaller, unless it hears of another size.
            WindowEvent::ScaleFactorChanged { mut inner_size_writer, .. } => {
                let _ = inner_size_writer.request_inner_size(SIZE);
            }
            WindowEvent::Moved(_) | WindowEvent::Resized(_) => self.desk.moved(id),
            WindowEvent::CloseRequested => {
                let goes_on = self.desk.closed(id);
                if !goes_on {
                    leave(event_loop);
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if event_loop.exiting() {
            return;
        }
        let (monitors, now) = (&self.monitors, Instant::now());
        let since = now - self.desk.start;
        if self.desk.turn(now, |log| monitors.mfds(event_loop, since, log)) {
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.desk.clock.next));
        } else {
            leave(event_loop);
        }
    }
}

/// The times that something has held up the windows, such as a game that needs all of the PC.
#[derive(Default)]
struct Stalls {
    first_frame: Option<Instant>,
    last_line: Option<Instant>,
    /// Those that the log doesn't know yet.
    times: u32,
    longest: Duration,
}

impl Stalls {
    /// Takes in how late a frame is. Returns how often one was late and by how much, if it is
    /// time to say so.
    fn note(&mut self, late: Duration, now: Instant) -> Option<(u32, Duration)> {
        let first = *self.first_frame.get_or_insert(now);
        if late >= LATE && now - first >= OPENING {
            self.times += 1;
            self.longest = self.longest.max(late);
        }
        let is_quiet = self.last_line.is_none_or(|last| now - last >= QUIET);
        if self.times == 0 || !is_quiet {
            return None;
        }
        self.last_line = Some(now);
        Some((std::mem::take(&mut self.times), std::mem::take(&mut self.longest)))
    }
}

/// Says when the next frame is, or the next look at the monitors.
struct Clock {
    last: Instant,
    next: Instant,
    step: Duration,
}

impl Clock {
    fn new(next: Instant, step: Duration) -> Self {
        Self { last: next, next, step }
    }

    /// Whether it is time for one. The frames keep their pace if one is a bit late. After
    /// a longer stall the pace begins anew, so that the ones that were missed don't come all
    /// at once.
    fn is_due(&mut self, now: Instant) -> bool {
        if now < self.next {
            return false;
        }
        self.last = now;
        self.next += self.step;
        if self.next <= now {
            self.next = now + self.step;
        }
        true
    }

    /// Makes the next one come so soon after the last one.
    fn hurry(&mut self, step: Duration) {
        self.next = self.next.min(self.last + step);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::fmt::Display;
    use std::rc::Rc;

    use super::*;
    use crate::bench::hold_to_close;
    use crate::design::Designs;
    use crate::links::{Ends, Links};

    /// Windows puts a minimised window here.
    const FAR_AWAY: [i32; 2] = [-32_000; 2];

    /// A window that isn't there.
    #[derive(Default)]
    struct Pretended {
        id: u64,
        place: Cell<[i32; 2]>,
        /// All places where the program has put it.
        moves: RefCell<Vec<[i32; 2]>>,
        wrong_size: Cell<bool>,
        minimised: Cell<bool>,
        visible: Cell<bool>,
        pixels: RefCell<Vec<u32>>,
        /// How often it was asked for its pixels.
        redraws: Cell<usize>,
    }

    impl Pretended {
        fn minimise(&self) {
            self.minimised.set(true);
            self.place.set(FAR_AWAY);
        }

        /// Whether the player can see it, and where.
        fn seen_at(&self) -> Option<[i32; 2]> {
            (self.visible.get() && !self.minimised.get()).then(|| self.place.get())
        }
    }

    impl Pane for Rc<Pretended> {
        fn id(&self) -> WindowId {
            self.id.into()
        }
        fn place(&self) -> Option<[i32; 2]> {
            Some(self.place.get())
        }
        fn has_its_size(&self) -> bool {
            !self.wrong_size.get()
        }
        fn move_to(&self, place: [i32; 2]) {
            assert!(!self.minimised.get(), "that would move only its small picture");
            self.place.set(place);
            self.moves.borrow_mut().push(place);
        }
        fn ask_for_its_size(&self) {
            self.wrong_size.set(false);
        }
        fn is_minimised(&self) -> bool {
            self.minimised.get()
        }
        fn restore(&self) {
            assert!(self.visible.get(), "it would forget its place");
            self.minimised.set(false);
            self.place.set([0; 2]);
        }
        fn set_visible(&self, visible: bool) {
            assert!(visible || !self.minimised.get(), "it would forget its place");
            self.visible.set(visible);
        }
        fn redraw(&self) {
            self.redraws.set(self.redraws.get() + 1);
        }
        fn copy(&mut self, pixels: &[u32]) -> Result<(), impl Display> {
            self.pixels.replace(pixels.to_vec());
            Ok::<_, &str>(())
        }
    }

    fn screen(monitor: &str, x: i32) -> MfdScreen<Id> {
        MfdScreen { id: Id { monitor: monitor.into(), part: 0 }, place: [x, 0] }
    }

    /// The program with windows that aren't there, on screens that aren't there either.
    struct Stage {
        desk: Desk<Rc<Pretended>>,
        panes: Vec<Rc<Pretended>>,
        screens: Vec<MfdScreen<Id>>,
        /// Milliseconds since the start.
        now: u64,
        /// When it looked at the monitors.
        looks: Vec<u64>,
        _ends: Ends,
    }

    impl Stage {
        fn new(screens: &[MfdScreen<Id>]) -> Self {
            let (links, ends) = Links::loose();
            let mut program = Program::new(Designs::default());
            program.links = Some(links);
            let mut desk = Desk::new(program, Arc::default());
            let panes = RefCell::new(Vec::new());
            let opens = desk.open(screens.to_vec(), |index, place| {
                let id = u64::from(index);
                let pane = Rc::new(Pretended { id, place: place.into(), ..Default::default() });
                panes.borrow_mut().push(pane.clone());
                Ok(pane)
            });
            assert!(opens);
            let (screens, looks) = (screens.to_vec(), Vec::new());
            Self { desk, panes: panes.into_inner(), screens, now: 0, looks, _ends: ends }
        }

        /// Two MFDs, on the left of the monitor of the game.
        fn with_two() -> Self {
            Self::new(&[screen("a", -1536), screen("b", -768)])
        }

        /// Runs until this time. Returns whether it goes on.
        fn at(&mut self, millis: u64) -> bool {
            while self.now < millis {
                self.now += 10;
                let now = self.desk.start + Duration::from_millis(self.now);
                let looks = RefCell::new(&mut self.looks);
                let screens = |log: bool| {
                    if !log {
                        looks.borrow_mut().push(self.now);
                    }
                    self.screens.clone()
                };
                if !self.desk.turn(now, screens) {
                    return false;
                }
            }
            true
        }

        /// What the player sees of each window.
        fn seen_at(&self) -> Vec<Option<[i32; 2]>> {
            self.panes.iter().map(|pane| pane.seen_at()).collect()
        }

        /// As winit says it when Windows has moved a window or changed its size.
        fn moved(&mut self, window: usize) {
            let id = self.panes[window].id();
            self.desk.moved(id);
        }
    }

    const BOTH: [Option<[i32; 2]>; 2] = [Some([-1536, 0]), Some([-768, 0])];

    #[test]
    fn each_window_shows_its_own_mfd() {
        let mut stage = Stage::with_two();
        assert_eq!(stage.seen_at(), [None, None], "they have no picture yet");
        stage.at(100);
        assert_eq!(stage.seen_at(), BOTH);
        for (pane, mfd) in stage.panes.iter().zip(&stage.desk.program.mfds) {
            let painted = crate::canvas::paint(&mfd.picture, 1.0);
            let square = &pane.pixels.borrow()[256 * 768..];
            let same = |(pixel, rgba): (&u32, &[u8])| pixel.to_be_bytes()[1..] == rgba[..3];
            assert!(square.iter().zip(painted.data().chunks_exact(4)).all(same));
        }
        assert_ne!(stage.panes[0].pixels, stage.panes[1].pixels);
    }

    /// The log tells of each time that something holds up the windows, but not in many lines.
    #[test]
    fn late_frames_are_noted() {
        let start = Instant::now();
        let mut stalls = Stalls::default();
        let mut note = |at: u64, late: u64| {
            let said = stalls.note(Duration::from_millis(late), start + Duration::from_millis(at));
            said.map(|(times, longest)| (times, longest.as_millis()))
        };
        // The windows have taken long to open.
        assert_eq!(note(9_000, 9_000), None);
        assert_eq!(note(13_900, 400), None);
        assert_eq!(note(14_000, 99), None);
        assert_eq!(note(14_100, 100), Some((1, 100)));
        assert_eq!(note(15_000, 700), None);
        assert_eq!(note(16_000, 300), None);
        assert_eq!(note(24_000, 0), None);
        assert_eq!(note(24_100, 0), Some((2, 700)), "also if nothing more happens");
        assert_eq!(note(50_000, 0), None);
        // The PC was asleep. That doesn't hide what comes later.
        assert_eq!(note(3_650_000, 3_600_000), Some((1, 3_600_000)));
        assert_eq!(note(3_661_000, 200), Some((1, 200)));
    }

    /// While something holds up a window, the key does what the player still sees.
    #[test]
    fn the_buttons_are_new_only_once_the_window_shows_them() {
        use crate::bench::device;
        use crate::design::Design;
        use crate::f16::star_citizen as sc;

        /// What the panel would send while the window gets its pixels.
        #[derive(Clone)]
        struct Slow(Rc<Pretended>, Rc<dyn Fn()>);
        impl Pane for Slow {
            fn id(&self) -> WindowId {
                Pane::id(&self.0)
            }
            fn place(&self) -> Option<[i32; 2]> {
                self.0.place()
            }
            fn has_its_size(&self) -> bool {
                true
            }
            fn move_to(&self, _: [i32; 2]) {}
            fn ask_for_its_size(&self) {}
            fn is_minimised(&self) -> bool {
                false
            }
            fn restore(&self) {}
            fn set_visible(&self, _: bool) {}
            fn redraw(&self) {}
            fn copy(&mut self, _: &[u32]) -> Result<(), impl Display> {
                self.1();
                Ok::<_, &str>(())
            }
        }

        let mut program = Program::new(Designs::default());
        program.design = Design::Classic;
        let ids = ["a", "b"].map(device);
        let panels = ids.each_ref().map(|id| program.panels.add(id.clone()));
        let snapshots = program.snapshots.clone();
        let seen: Rc<RefCell<Vec<_>>> = Rc::default();
        let look: Rc<dyn Fn()> = Rc::new({
            let (seen, ids) = (seen.clone(), ids.clone());
            move || seen.borrow_mut().push(ids.each_ref().map(|id| snapshots.page_of(id)))
        });
        let mut desk = Desk::new(program, Arc::default());
        let screens = vec![screen("a", -1536), screen("b", -768)];
        desk.open(screens, |index, _| {
            let id = u64::from(index);
            Ok(Slow(Rc::new(Pretended { id, ..Default::default() }), look.clone()))
        });
        let mut show = |millis: u64, pages: [crate::f16::PageId; 2]| {
            for ((mfd, page), panel) in desk.program.mfds.iter_mut().zip(pages).zip(panels) {
                mfd.bound = Some(panel);
                mfd.page = crate::f16::CurrentPage::Registered(page);
            }
            seen.borrow_mut().clear();
            let _ = desk.frame(desk.start + Duration::from_millis(millis));
            let after = ids.each_ref().map(|id| desk.program.snapshots.page_of(id));
            (seen.take(), after)
        };
        let (nav, fight) = (sc::PG_NAV_OPS, sc::PG_WEAPON_OPS);
        show(20, [nav, fight]);
        let (during, after) = show(40, [fight, nav]);
        let [nav, fight] = [Some(nav), Some(fight)];
        // First one window, and then the other. Each has its own buttons.
        assert_eq!(during, [[nav, fight], [fight, fight]]);
        assert_eq!(after, [fight, nav]);
    }

    /// Both go, and only the first one comes back, where the second one was. The keys act on
    /// the page of their own MFD, so it needs its own window.
    #[test]
    fn a_window_comes_back_on_its_own_screen() {
        let mut stage = Stage::with_two();
        stage.at(3_000);
        stage.screens.clear();
        stage.at(5_100);
        assert_eq!(stage.seen_at(), [None, None]);
        stage.screens = vec![screen("a", -768)];
        stage.at(7_200);
        assert_eq!(stage.seen_at(), [Some([-768, 0]), None]);
        stage.screens = vec![screen("b", -1536), screen("a", -768)];
        stage.at(9_300);
        assert_eq!(stage.seen_at(), [Some([-768, 0]), Some([-1536, 0])]);
        // It is drawn anew, as Windows may have forgotten it.
        assert!(stage.panes.iter().all(|pane| pane.redraws.get() >= 2));
        stage.at(20_000);
        assert_eq!(stage.seen_at(), [Some([-768, 0]), Some([-1536, 0])]);
    }

    /// In another socket of the PC a monitor can be a new one. It has to stay for a while
    /// before it counts.
    #[test]
    fn a_new_screen_goes_to_the_mfd_that_has_none() {
        let mut stage = Stage::with_two();
        stage.at(3_000);
        stage.screens = vec![screen("c", 2560), screen("b", -768)];
        stage.at(5_700);
        assert_eq!(stage.seen_at(), [None, BOTH[1]]);
        stage.at(6_500);
        assert_eq!(stage.seen_at(), [Some([2560, 0]), BOTH[1]]);
        // One more is left alone, also when the first MFD loses its screen again.
        stage.screens.push(screen("d", 0));
        stage.at(12_000);
        stage.screens.remove(0);
        stage.at(18_000);
        assert_eq!(stage.seen_at(), [None, BOTH[1]]);
    }

    /// All are there, so each keeps its screen from then on.
    #[test]
    fn a_screen_in_a_new_socket_stays_with_its_mfd() {
        let mut stage = Stage::with_two();
        stage.at(3_000);
        // The one of the first MFD moves to another socket. It can only be that one.
        stage.screens = vec![screen("b", -768)];
        stage.at(6_000);
        stage.screens = vec![screen("b", -768), screen("c", -1536)];
        stage.at(12_000);
        assert_eq!(stage.seen_at(), BOTH);
        // Then the other one moves, and comes back as the first in the list and in place.
        stage.screens = vec![screen("c", -768)];
        stage.at(18_000);
        assert_eq!(stage.seen_at(), [BOTH[1], None]);
        stage.screens = vec![screen("d", -1536), screen("c", -768)];
        stage.at(24_000);
        assert_eq!(stage.seen_at(), [BOTH[1], BOTH[0]]);
    }

    /// Both are in new sockets. The places tell which one is which, but only once.
    #[test]
    fn two_new_screens_do_not_change_places_later() {
        let new = |[c, d]: [i32; 2]| vec![screen("c", c), screen("d", d)];
        let mut stage = Stage::with_two();
        stage.at(3_000);
        stage.screens = new([-1536, -768]);
        stage.at(9_000);
        assert_eq!(stage.seen_at(), BOTH);
        // The whole desktop moves by the width of an MFD.
        stage.screens = new([-768, 0]);
        stage.at(15_000);
        assert_eq!(stage.seen_at(), [Some([-768, 0]), Some([0, 0])]);

        // In no place that anybody knows, and then in another order.
        let mut stage = Stage::with_two();
        stage.at(3_000);
        stage.screens = new([2560, 3328]);
        stage.at(9_000);
        let there = [Some([2560, 0]), Some([3328, 0])];
        assert_eq!(stage.seen_at(), there);
        stage.screens.reverse();
        stage.at(15_000);
        assert_eq!(stage.seen_at(), there);
        // Also after both were away.
        stage.screens.clear();
        stage.at(18_000);
        assert_eq!(stage.seen_at(), [None, None]);
        stage.screens = new([-768, -1536]);
        stage.at(24_000);
        assert_eq!(stage.seen_at(), [BOTH[1], BOTH[0]]);
        // The one of a closed window is nobody's.
        assert!(stage.desk.closed(1.into()));
        stage.screens.pop();
        stage.at(30_000);
        assert_eq!(stage.panes[1].seen_at(), None);
    }

    /// An MFD that was off at the start is on now, and gets the page of the one that is away.
    #[test]
    fn the_first_screen_of_an_mfd_comes_before_a_later_one() {
        let mut stage = Stage::with_two();
        stage.at(3_000);
        stage.screens[0] = screen("x", 0);
        stage.at(9_000);
        assert_eq!(stage.seen_at(), [Some([0, 0]), BOTH[1]]);
        stage.screens.push(screen("a", -1536));
        stage.at(15_000);
        assert_eq!(stage.seen_at(), BOTH);
    }

    /// The first MFD got the only screen that is back, and then its window was closed.
    #[test]
    fn a_screen_that_was_only_a_guess_is_free_again() {
        let mut stage = Stage::with_two();
        stage.at(3_000);
        stage.screens.clear();
        stage.at(6_000);
        stage.screens = vec![screen("c", 2560)];
        stage.at(12_000);
        assert_eq!(stage.seen_at(), [Some([2560, 0]), None]);
        assert!(stage.desk.closed(1.into()));
        stage.at(18_000);
        assert_eq!(stage.panes[1].seen_at(), Some([2560, 0]));
    }

    /// Windows counts all places from the corner of the main monitor. If a different one
    /// is that now, the game can be where a window was.
    #[test]
    fn a_window_that_moves_with_its_monitor_is_not_pushed_back() {
        let mut stage = Stage::with_two();
        stage.at(2_100);
        for pane in &stage.panes {
            pane.place.set([pane.place.get()[0] + 1536, 0]);
        }
        stage.screens = vec![screen("a", 0), screen("b", 768)];
        stage.moved(0);
        stage.at(2_300);
        assert_eq!(stage.seen_at(), [Some([0, 0]), Some([768, 0])]);
        for pane in &stage.panes {
            assert_eq!(*pane.moves.borrow(), [[0; 2]; 0]);
        }
        // If Windows doesn't move the windows, the program does at the next look.
        stage.screens = vec![screen("a", 10), screen("b", 778)];
        stage.at(4_400);
        assert_eq!(stage.seen_at(), [Some([10, 0]), Some([778, 0])]);
    }

    #[test]
    fn a_window_that_something_else_moves_goes_back() {
        let mut stage = Stage::with_two();
        stage.at(2_100);
        stage.panes[1].place.set([5, 5]);
        stage.panes[1].wrong_size.set(true);
        stage.moved(1);
        stage.at(2_300);
        assert_eq!(stage.seen_at(), BOTH);
        assert!(stage.panes[1].has_its_size());
        // Its own moves are no reason to look again.
        let looks = stage.looks.len();
        stage.moved(1);
        stage.at(3_900);
        assert_eq!(stage.looks.len(), looks);
        // Something that never gives up doesn't keep the program busy.
        while stage.now < 13_900 {
            stage.panes[1].place.set([5, 5]);
            stage.moved(1);
            stage.at(stage.now + 10);
        }
        assert!((35..=41).contains(&(stage.looks.len() - looks)), "{:?}", stage.looks);
    }

    #[test]
    fn it_looks_at_the_monitors_every_two_seconds() {
        let mut stage = Stage::with_two();
        stage.at(11_000);
        assert_eq!(stage.looks, [2_000, 4_000, 6_000, 8_000, 10_000]);
        // More often while they change, and then again as before.
        stage.screens.pop();
        stage.at(18_500);
        let sooner = (0..=8).map(|n| 12_000 + 250 * n);
        assert_eq!(stage.looks[5..], sooner.chain([16_000, 18_000]).collect::<Vec<_>>());
    }

    #[test]
    fn a_window_that_was_minimised_with_its_monitor_is_shown_again() {
        // Windows does it before the program sees that the monitor is gone, or after.
        for before in [true, false] {
            let mut stage = Stage::with_two();
            stage.at(3_000);
            stage.screens.remove(0);
            if before {
                stage.panes[0].minimise();
                stage.moved(0);
                stage.at(3_300);
            } else {
                stage.at(4_100);
                stage.panes[0].minimise();
            }
            stage.screens.insert(0, screen("a", -1536));
            stage.at(6_000);
            assert_eq!(stage.seen_at(), BOTH, "{before}");
        }
        // The monitor was gone for so short a time that only a look at the others tells.
        let mut stage = Stage::with_two();
        stage.at(3_000);
        stage.panes[0].minimise();
        stage.screens[1].place = [-700, 0];
        stage.at(4_100);
        assert_eq!(stage.seen_at(), [BOTH[0], Some([-700, 0])]);
    }

    #[test]
    fn a_window_that_the_player_minimised_stays_so() {
        let mut stage = Stage::with_two();
        stage.at(3_000);
        stage.panes[0].minimise();
        stage.moved(0);
        stage.at(12_000);
        assert_eq!(stage.seen_at(), [None, BOTH[1]]);
        assert!(stage.panes[0].visible.get());
    }

    #[test]
    fn it_stops_when_it_is_told_to() {
        let mut stage = Stage::with_two();
        assert!(stage.at(1_000));
        stage.desk.stop.store(true, Ordering::Relaxed);
        assert!(!stage.at(1_010));
        assert_eq!(stage.desk.end.code(), 130);
    }

    #[test]
    fn it_ends_with_its_last_window() {
        let mut stage = Stage::with_two();
        assert!(stage.at(100));
        assert!(stage.desk.closed(1.into()));
        // winit can still send something for it.
        assert!(stage.desk.closed(1.into()));
        stage.moved(0);
        // Its screen is there, but no longer anybody's.
        stage.screens = vec![screen("a", -1536)];
        assert!(stage.at(6_000));
        assert_eq!(stage.panes[1].seen_at(), None);
        assert_eq!(stage.desk.program.mfds.len(), 1);
        assert!(!stage.desk.closed(2.into()));
        assert_eq!(stage.desk.end.code(), 0);
    }

    #[test]
    fn without_a_window_it_does_not_begin() {
        let desk = || Desk::<Rc<Pretended>>::new(Program::new(Designs::default()), Arc::default());
        let mut nowhere = desk();
        assert!(!nowhere.open(vec![], |_, _| unreachable!()));
        assert_eq!(nowhere.end.code(), 0, "there is nothing wrong with the program");
        let mut broken = desk();
        let screens = vec![screen("a", 0), screen("b", 768)];
        assert!(!broken.open(screens.clone(), |_, _| Err("no".into())));
        assert_eq!(broken.end.code(), 1);
        let mut half = desk();
        let second = |index, _| if index == 2 { Ok(Rc::default()) } else { Err("no".into()) };
        assert!(half.open(screens, second));
        assert_eq!(half.program.mfds.iter().map(|mfd| mfd.index).collect::<Vec<_>>(), [2]);
        assert_eq!(half.screens[0].index, 2);
    }

    /// A hold needs the time to go on.
    #[test]
    fn the_program_gets_the_time() {
        let (links, ends) = Links::loose();
        let mut program = Program::new(Designs::default());
        program.links = Some(links);
        let mut desk = Desk::new(program, Arc::default());
        assert!(desk.open(vec![screen("a", 0)], |_, _| Ok(Rc::<Pretended>::default())));
        hold_to_close(&mut desk.program, &ends);
        let closes = (0..200).find(|frame| {
            let now = desk.start + Duration::from_millis(25) * *frame;
            !desk.turn(now, |_| vec![screen("a", 0)])
        });
        assert!((50..80).contains(&closes.unwrap()), "{closes:?}");
    }

    #[test]
    fn frames_keep_their_pace() {
        let start = Instant::now();
        let mut clock = Clock::new(start, STEP);
        assert!(clock.is_due(start));
        assert!(!clock.is_due(start));
        assert!(!clock.is_due(start + STEP - Duration::from_nanos(1)));
        // Each frame is a bit late, and they don't add up.
        for frame in 1..1_000 {
            assert!(clock.is_due(start + STEP * frame + Duration::from_millis(3)));
            assert_eq!(clock.next, start + STEP * (frame + 1));
        }
    }

    #[test]
    fn a_stall_is_not_made_up_for() {
        let start = Instant::now();
        let mut clock = Clock::new(start, STEP);
        assert!(clock.is_due(start));
        let late = start + Duration::from_secs(5);
        assert!(clock.is_due(late));
        assert!(!clock.is_due(late));
        assert_eq!(clock.next, late + STEP);
        assert!(clock.is_due(late + STEP));
        assert_eq!(clock.next, late + STEP * 2);
        // The same if it is late by exactly one frame.
        let late = late + STEP * 3;
        assert!(clock.is_due(late));
        assert_eq!(clock.next, late + STEP);
    }
}
