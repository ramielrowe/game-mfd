//! Runs the [`Program`] in windows of its own, without Bevy. Nothing here knows what an MFD
//! does.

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
use screen::{SIZE, Screen};

/// The time from one frame to the next, for 60 in a second.
const STEP: Duration = Duration::from_nanos(16_666_667);

/// The time from one look at the monitors to the next.
const LOOK: Duration = Duration::from_secs(2);

/// Why the program has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Somebody closed it, or there is no MFD.
    Closed,
    /// Ctrl+C.
    Interrupted,
    /// There are MFDs, but not one window.
    Failed,
}

impl End {
    /// The exit code. 130 is the usual one after Ctrl+C.
    pub fn code(self) -> u8 {
        match self {
            Self::Closed => 0,
            Self::Failed => 1,
            Self::Interrupted => 130,
        }
    }
}

/// Runs the program until it closes, or until somebody sets `stop`.
pub fn run(mut program: Program, stop: Arc<AtomicBool>) -> Result<End, EventLoopError> {
    let event_loop = EventLoop::new()?;
    program.connect();
    let mut shell = Shell::new(program, stop);
    let ended = event_loop.run_app(&mut shell);
    shell.program.close();
    ended.map(|()| shell.end)
}

/// The program and its windows.
struct Shell {
    program: Program,
    /// One for each MFD.
    screens: Vec<Screen>,
    monitors: Monitors,
    watch: Watch<MfdScreen<Id>>,
    /// Says when to look at the monitors.
    look: Clock,
    /// Whether the windows have been opened.
    opened: bool,
    start: Instant,
    clock: Clock,
    stop: Arc<AtomicBool>,
    end: End,
}

impl Shell {
    fn new(program: Program, stop: Arc<AtomicBool>) -> Self {
        let start = Instant::now();
        Self {
            program,
            screens: Vec::new(),
            monitors: Monitors::new(),
            watch: Watch::new(Vec::new()),
            look: Clock { next: start + LOOK, step: LOOK },
            opened: false,
            start,
            clock: Clock { next: start, step: STEP },
            stop,
            end: End::Closed,
        }
    }

    /// Opens a window on each monitor that is an MFD.
    fn open(&mut self, event_loop: &ActiveEventLoop) {
        let screens = self.monitors.mfds(event_loop, self.start.elapsed(), true);
        self.watch = Watch::new(screens.clone());
        self.program.add_mfds(screens.len() as u32);
        for (index, monitor) in (1..).zip(&screens) {
            match Screen::open(event_loop, index, monitor.clone()) {
                Ok(screen) => {
                    info!("Opened MFD{index} at {:?}", monitor.place);
                    self.screens.push(screen);
                }
                Err(err) => {
                    error!("MFD{index} has no window: {err}");
                    self.program.remove_mfd(index);
                }
            }
        }
        if screens.is_empty() {
            warn!("No 768x1024 monitors detected, so there are no MFD windows.");
        } else if self.screens.is_empty() {
            self.end = End::Failed;
        }
        if self.screens.is_empty() {
            leave(event_loop);
        }
    }

    /// Hides the windows whose monitors are gone, and shows them again once those are back.
    /// winit doesn't tell about that. An MFD keeps its number, and there are never more of
    /// them than at the start.
    fn look(&mut self, event_loop: &ActiveEventLoop) {
        let now = self.monitors.mfds(event_loop, self.start.elapsed(), false);
        let Some(before) = self.watch.look(now.clone()) else { return };
        info!("The screens of the MFDs have changed");
        self.monitors.mfds(event_loop, self.start.elapsed(), true);
        let had: Vec<_> = self.screens.iter().map(|screen| screen.monitor.clone()).collect();
        let found = assign(&had, &before, &now);
        for (screen, at) in self.screens.iter_mut().zip(&found) {
            match at {
                Some(at) => screen.put(now[*at].clone()),
                None => screen.hide(),
            }
        }
        for (at, monitor) in now.iter().enumerate() {
            if !found.contains(&Some(at)) && before.iter().all(|old| old.id != monitor.id) {
                let place = monitor.place;
                info!("There is one more MFD at {place:?}. It is used after the next start.");
            }
        }
    }

    /// One frame of the program, for the MFDs whose windows are still there.
    fn frame(&mut self) -> Go {
        let go = self.program.frame(self.start.elapsed());
        for screen in &mut self.screens {
            if let Some(mfd) = self.program.mfds.iter().find(|mfd| mfd.index == screen.index) {
                screen.show(&mfd.picture);
            }
        }
        go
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
        if !std::mem::replace(&mut self.opened, true) {
            self.open(event_loop);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // The last events of a window can come after it was closed.
        let Some(at) = self.screens.iter().position(|screen| screen.id() == id) else { return };
        match event {
            WindowEvent::RedrawRequested => self.screens[at].present(),
            // winit makes the window larger or smaller, unless it hears of another size.
            WindowEvent::ScaleFactorChanged { mut inner_size_writer, .. } => {
                let _ = inner_size_writer.request_inner_size(SIZE);
            }
            WindowEvent::Moved(_) | WindowEvent::Resized(_) => self.screens[at].hold_place(),
            WindowEvent::CloseRequested => {
                let closed = self.screens.remove(at);
                info!("MFD{} was closed", closed.index);
                self.program.remove_mfd(closed.index);
                if self.screens.is_empty() {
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
        if self.stop.load(Ordering::Relaxed) {
            self.end = End::Interrupted;
            leave(event_loop);
            return;
        }
        if self.look.is_due(Instant::now()) {
            self.look(event_loop);
        }
        if self.clock.is_due(Instant::now()) && self.frame() == Go::Close {
            leave(event_loop);
            return;
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.clock.next));
    }
}

/// Says when the next frame is, or the next look at the monitors.
struct Clock {
    next: Instant,
    step: Duration,
}

impl Clock {
    /// Whether it is time for one. The frames keep their pace if one is a bit late. After
    /// a longer stall the pace begins anew, so that the ones that were missed don't come all
    /// at once.
    fn is_due(&mut self, now: Instant) -> bool {
        if now < self.next {
            return false;
        }
        self.next += self.step;
        if self.next <= now {
            self.next = now + self.step;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::hold_to_close;
    use crate::design::Designs;
    use crate::links::Links;

    /// A hold needs the time to go on.
    #[test]
    fn the_program_gets_the_time() {
        let (links, ends) = Links::loose();
        let mut program = Program::new(Designs::default());
        program.links = Some(links);
        program.add_mfds(1);
        hold_to_close(&mut program, &ends);
        let mut shell = Shell::new(program, Arc::default());
        let closes = (0..200).find(|_| {
            // As if each frame came so much later.
            shell.start -= Duration::from_millis(25);
            shell.frame() == Go::Close
        });
        assert!((50..80).contains(&closes.unwrap()), "{closes:?}");
    }

    #[test]
    fn frames_keep_their_pace() {
        let start = Instant::now();
        let mut clock = Clock { next: start, step: STEP };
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
        let mut clock = Clock { next: start, step: STEP };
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
