//! Which monitors there are, and which of them belongs to each MFD. A panel that sleeps or
//! is unplugged can take its monitor along.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use tracing::info;
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;

use crate::mfd_window::{Monitor, mfds_among};
#[cfg(feature = "rehearsal")]
use crate::winwing::rehearsal::{self, ScreenEvent};

/// The screen of an MFD. `I` tells whether it is the same one as before.
#[derive(Debug, Clone, PartialEq)]
pub struct MfdScreen<I> {
    pub id: I,
    /// Its top left corner on the desktop.
    pub place: [i32; 2],
}

/// The monitor, and which part of it in a rehearsal.
pub type Id = (MonitorHandle, usize);

/// Looks for monitors.
pub struct Monitors {
    /// When the screens of a rehearsal go and come back.
    #[cfg(feature = "rehearsal")]
    events: Vec<ScreenEvent>,
}

impl Monitors {
    pub fn new() -> Self {
        Self {
            #[cfg(feature = "rehearsal")]
            events: rehearsal::screen_events(),
        }
    }

    /// The screens of the MFDs, in the order of their numbers. `now` is the time since the
    /// program started. With `log`, the log gets all monitors, as that helps to find out
    /// why an MFD isn't there.
    pub fn mfds(
        &self,
        event_loop: &ActiveEventLoop,
        now: Duration,
        log: bool,
    ) -> Vec<MfdScreen<Id>> {
        let (handles, all): (Vec<_>, Vec<_>) = event_loop
            .available_monitors()
            .filter_map(|handle| ask(&handle).map(|monitor| (handle, monitor)))
            .unzip();
        if log {
            info!("Enumerating {} monitor(s):", all.len());
            for (handle, monitor) in handles.iter().zip(&all) {
                info!(
                    "  monitor name={:?} physical={}x{} position={:?} refresh={:?} scale={}",
                    monitor.name,
                    monitor.size[0],
                    monitor.size[1],
                    monitor.place,
                    handle.refresh_rate_millihertz(),
                    monitor.scale,
                );
            }
        }
        let mut found = mfds_among(&all);
        #[cfg(feature = "rehearsal")]
        found.retain(|([_, part], _)| !rehearsal::is_off(&self.events, *part, now));
        #[cfg(not(feature = "rehearsal"))]
        let _ = now;
        let screen = |([monitor, part], Monitor { place, .. }): ([usize; 2], Monitor)| {
            MfdScreen { id: (handles[monitor].clone(), part), place }
        };
        found.drain(..).map(screen).collect()
    }
}

/// `None` if the monitor has gone since it was listed. winit panics then, which the log
/// shows, but it does no harm.
fn ask(handle: &MonitorHandle) -> Option<Monitor> {
    let ask = || {
        let (size, place) = (handle.size(), handle.position());
        Monitor {
            name: handle.name(),
            place: [place.x, place.y],
            size: [size.width, size.height],
            scale: handle.scale_factor(),
        }
    };
    catch_unwind(AssertUnwindSafe(ask)).ok()
}

/// Notices when the screens are other ones, and waits until they are the same twice. In
/// between, Windows can have some of them in another place, or none at all.
pub struct Watch<S> {
    used: Vec<S>,
    last: Vec<S>,
}

impl<S: Clone + PartialEq> Watch<S> {
    pub fn new(used: Vec<S>) -> Self {
        Self { last: used.clone(), used }
    }

    /// Takes in what there is now. If it has settled on something new, that is what is used
    /// from now on. Returns what was used until then.
    pub fn look(&mut self, now: Vec<S>) -> Option<Vec<S>> {
        let settled = now == self.last && now != self.used;
        self.last = now;
        settled.then(|| std::mem::replace(&mut self.used, self.last.clone()))
    }
}

/// Which of the screens `now` belongs to each of `mfds`, given the ones they had. The same
/// monitor comes first, wherever it is now. Then one that is where the old one was. Then the
/// first one that wasn't there `before`. `None` means that it has none.
pub fn assign<I: PartialEq>(
    mfds: &[MfdScreen<I>],
    before: &[MfdScreen<I>],
    now: &[MfdScreen<I>],
) -> Vec<Option<usize>> {
    let is_new = |screen: &MfdScreen<I>| before.iter().all(|old| old.id != screen.id);
    type Fits<'a, I> = &'a dyn Fn(&MfdScreen<I>, &MfdScreen<I>) -> bool;
    let ways: [Fits<I>; 3] = [
        &|mfd, screen| mfd.id == screen.id,
        &|mfd, screen| is_new(screen) && mfd.place == screen.place,
        &|_, screen| is_new(screen),
    ];
    let mut found = vec![None; mfds.len()];
    for fits in ways {
        for (i, mfd) in mfds.iter().enumerate() {
            if found[i].is_none() {
                let free = |at: &usize| !found.contains(&Some(*at)) && fits(mfd, &now[*at]);
                found[i] = (0..now.len()).find(free);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens(all: &[(char, i32)]) -> Vec<MfdScreen<char>> {
        all.iter().map(|(id, x)| MfdScreen { id: *id, place: [*x, 0] }).collect()
    }

    /// Two MFDs, on the left of the monitor of the game.
    const START: [(char, i32); 2] = [('a', -1536), ('b', -768)];

    type All = [(char, i32)];

    fn assigned(mfds: &All, before: &All, now: &All) -> Vec<Option<usize>> {
        assign(&screens(mfds), &screens(before), &screens(now))
    }

    #[test]
    fn an_mfd_whose_screen_is_gone_has_none_and_the_others_stay() {
        assert_eq!(assigned(&START, &START, &[('b', -768)]), [None, Some(0)]);
        assert_eq!(assigned(&START, &START, &[('a', -1536)]), [Some(0), None]);
        assert_eq!(assigned(&START, &START, &[]), [None, None]);
    }

    /// Windows closes the gap, so the second one is where the first one was.
    #[test]
    fn a_screen_that_moves_keeps_its_mfd() {
        assert_eq!(assigned(&START, &START, &[('b', -1536)]), [None, Some(0)]);
        assert_eq!(assigned(&START, &START, &[('b', -1536), ('a', -768)]), [Some(1), Some(0)]);
    }

    #[test]
    fn a_screen_that_comes_back_gets_its_own_mfd() {
        // As another one to Windows, but in its old place.
        let left = [('b', -768)];
        assert_eq!(assigned(&START, &left, &[('b', -768), ('c', -1536)]), [Some(1), Some(0)]);
        // Both were gone, and come back in another order.
        let back = [('d', -768), ('c', -1536)];
        assert_eq!(assigned(&START, &[], &back), [Some(1), Some(0)]);
        // Only one is back, and nobody knows which one it is.
        assert_eq!(assigned(&START, &[], &[('c', 2560)]), [Some(0), None]);
        // Somewhere else: it is the only one that isn't there yet.
        assert_eq!(assigned(&START, &left, &[('b', -768), ('c', 2560)]), [Some(1), Some(0)]);
        // The first one is back in its place, and the other one in a new place.
        let back = [('c', 2560), ('d', -1536)];
        assert_eq!(assigned(&START, &[], &back), [Some(1), Some(0)]);
    }

    /// Such as the one of an MFD whose window was closed, or one that came later.
    #[test]
    fn a_screen_that_was_free_before_stays_free() {
        let first = &START[..1];
        assert_eq!(assigned(first, &START, &[('b', -768)]), [None]);
        assert_eq!(assigned(first, &START, &[('b', -1536)]), [None], "it moved there");
        assert_eq!(assigned(first, &START, &[('b', -768), ('c', -1536)]), [Some(1)]);
        let more = [('x', 0), START[0], START[1]];
        assert_eq!(assigned(&START, &START, &more), [Some(1), Some(2)]);
    }

    #[test]
    fn a_change_counts_once_it_is_there_twice() {
        let mut watch = Watch::new(vec!['a', 'b']);
        assert_eq!(watch.look(vec!['a', 'b']), None);
        assert_eq!(watch.look(vec!['b']), None);
        assert_eq!(watch.look(vec!['b']), Some(vec!['a', 'b']));
        assert_eq!(watch.look(vec!['b']), None, "only once");
        // It goes through several states before it settles.
        for now in [vec![], vec!['c'], vec!['b', 'c']] {
            assert_eq!(watch.look(now), None);
        }
        assert_eq!(watch.look(vec!['b', 'c']), Some(vec!['b']));
        // Gone for one look only: nothing to do.
        for now in [vec!['b'], vec!['b', 'c'], vec!['b', 'c']] {
            assert_eq!(watch.look(now), None);
        }
    }
}
