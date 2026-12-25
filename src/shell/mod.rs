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

use crate::mfd_window::{Monitor, mfd_screens};
use crate::program::{Go, Program};

mod screen;

use screen::{SIZE, Screen};

/// The time from one frame to the next, for 60 in a second.
const STEP: Duration = Duration::from_nanos(16_666_667);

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
            opened: false,
            start,
            clock: Clock { next: start },
            stop,
            end: End::Closed,
        }
    }

    /// Opens a window on each monitor that is an MFD.
    fn open(&mut self, event_loop: &ActiveEventLoop) {
        let monitors = monitors(event_loop);
        let screens = mfd_screens(&monitors);
        self.program.add_mfds(screens.len() as u32);
        for (index, monitor) in (1..).zip(&screens) {
            match Screen::open(event_loop, index, monitor.place) {
                Ok(screen) => {
                    info!("Opened MFD{index} on monitor {:?}", monitor.name);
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
            event_loop.exit();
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
                    event_loop.exit();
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
            event_loop.exit();
            return;
        }
        if self.clock.is_due(Instant::now()) && self.frame() == Go::Close {
            event_loop.exit();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.clock.next));
    }
}

/// All monitors. The log gets them too, as that helps to find out why an MFD isn't there.
fn monitors(event_loop: &ActiveEventLoop) -> Vec<Monitor> {
    let monitors: Vec<_> = event_loop.available_monitors().collect();
    info!("Enumerating {} monitor(s):", monitors.len());
    let plain = monitors.iter().map(|monitor| {
        let (size, place) = (monitor.size(), monitor.position());
        let plain = Monitor {
            name: monitor.name(),
            place: [place.x, place.y],
            size: [size.width, size.height],
            scale: monitor.scale_factor(),
        };
        info!(
            "  monitor name={:?} physical={}x{} position={:?} refresh={:?} scale={}",
            plain.name,
            size.width,
            size.height,
            plain.place,
            monitor.refresh_rate_millihertz(),
            plain.scale,
        );
        plain
    });
    plain.collect()
}

/// Says when the next frame is.
struct Clock {
    next: Instant,
}

impl Clock {
    /// Whether it is time for a frame. The frames keep their pace if one is a bit late. After
    /// a longer stall the pace begins anew, so that the ones that were missed don't come all
    /// at once.
    fn is_due(&mut self, now: Instant) -> bool {
        if now < self.next {
            return false;
        }
        self.next += STEP;
        if self.next <= now {
            self.next = now + STEP;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_keep_their_pace() {
        let start = Instant::now();
        let mut clock = Clock { next: start };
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
        let mut clock = Clock { next: start };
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
