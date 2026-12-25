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

/// Tells one monitor from the others, also after it was away.
#[derive(Debug, Clone, PartialEq)]
pub struct Id {
    /// See [`path_of`]. If there is no such path, this is the name that the system gives it
    /// for now.
    pub monitor: String,
    /// Which part of the monitor it is in a rehearsal.
    pub part: usize,
}

/// Looks for monitors.
pub struct Monitors {
    /// When the screens of a rehearsal go, move and come back.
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
        #[cfg_attr(not(feature = "rehearsal"), allow(unused_mut))]
        let mut found: Vec<_> = mfds_among(&all)
            .into_iter()
            .map(|([_, part], Monitor { name, place, .. })| {
                let name = name.unwrap_or_default();
                let monitor = path_of(&name).unwrap_or(name);
                MfdScreen { id: Id { monitor, part }, place }
            })
            .collect();
        #[cfg(feature = "rehearsal")]
        if let Some([left, top]) = found.first().map(|first| first.place) {
            found.retain_mut(|screen| {
                let part = screen.id.part;
                if let Some([x, y]) = rehearsal::moved_to(&self.events, part, now) {
                    screen.place = [left + x, top + y];
                }
                !rehearsal::is_off(&self.events, part, now)
            });
        }
        #[cfg(not(feature = "rehearsal"))]
        let _ = now;
        if log {
            for screen in &found {
                info!("  {} is at {:?}", screen.id.monitor, screen.place);
            }
        }
        found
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

/// The path under which Windows knows the monitor as a device. It holds the model and
/// either a serial number or the place where it is plugged in, and stays the same after the
/// monitor was away and after Windows was started again. In another socket of the PC the
/// monitor can get another path. The name, such as `\\.\DISPLAY2`, says only which one it is
/// for now.
#[cfg(windows)]
fn path_of(name: &str) -> Option<String> {
    use windows_sys::Win32::Graphics::Gdi::{
        DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICEW, EnumDisplayDevicesW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME;

    if name.is_empty() {
        return None;
    }
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let device = |number| {
        let cb = size_of::<DISPLAY_DEVICEW>() as u32;
        let mut device = DISPLAY_DEVICEW { cb, ..Default::default() };
        let flags = EDD_GET_DEVICE_INTERFACE_NAME;
        // SAFETY: the name ends with 0, and the structure says how large it is.
        let there = unsafe { EnumDisplayDevicesW(name.as_ptr(), number, &mut device, flags) };
        (there != 0).then_some(device)
    };
    // The list can have monitors that are off too.
    let is_on = |device: &DISPLAY_DEVICEW| device.StateFlags & DISPLAY_DEVICE_ACTIVE != 0;
    let path = (0..).map_while(device).find(is_on)?.DeviceID;
    let path = String::from_utf16_lossy(path.split(|letter| *letter == 0).next()?);
    (!path.is_empty()).then_some(path)
}

#[cfg(not(windows))]
fn path_of(_: &str) -> Option<String> {
    None
}

/// How long the screens have to stay the same before they count as settled. Until then,
/// Windows can have some of them in another place, or none at all.
pub const SETTLES: Duration = Duration::from_secs(2);

/// Notices when the screens change.
pub struct Watch<S> {
    last: Vec<S>,
    /// When they changed.
    since: Option<Duration>,
}

impl<S: PartialEq> Watch<S> {
    pub fn new(last: Vec<S>) -> Self {
        Self { last, since: None }
    }

    /// Takes in what there is `now`. Returns whether that is new.
    pub fn look(&mut self, screens: Vec<S>, now: Duration) -> bool {
        let changed = screens != self.last;
        if changed {
            self.last = screens;
            self.since = Some(now);
        }
        changed
    }

    pub fn has_settled(&self, now: Duration) -> bool {
        self.since.is_none_or(|since| now >= since + SETTLES)
    }
}

/// The screens that an MFD had.
#[derive(Debug, Clone)]
pub struct Had<I> {
    /// When the program started.
    pub first: I,
    /// When each MFD had one the last time. Nothing was left to guess then.
    pub sure: MfdScreen<I>,
    /// The last one, which can be a guess.
    pub last: MfdScreen<I>,
}

impl<I: Clone> Had<I> {
    pub fn new(screen: MfdScreen<I>) -> Self {
        Self { first: screen.id.clone(), sure: screen.clone(), last: screen }
    }
}

/// Which of the screens `now` belongs to each of `mfds`. `None` means that it has none.
///
/// Each MFD gets the screen that it had when the program started, wherever that is now. The
/// keys stay with their panel, so with the screen of another MFD they would act on the wrong
/// page.
///
/// A screen in another socket of the PC can be a new one. So the one that an MFD had when
/// there was one for each counts in the same way, or they could change places each time that
/// Windows lists them in another order. If it is now in the socket of another MFD, it gets
/// the page of that one.
///
/// `others` are the screens that surely belong to no MFD. For the rest, once all has
/// `settled`: if there is one for each MFD that has none, they are given out anew, as after a
/// new start. Otherwise an MFD keeps what it had last. Then comes a screen where its sure one
/// was, and then the first that is free.
pub fn assign<I: PartialEq>(
    mfds: &[Had<I>],
    others: &[I],
    now: &[MfdScreen<I>],
    settled: bool,
) -> Vec<Option<usize>> {
    type Fits<'a, I> = &'a dyn Fn(&Had<I>, &MfdScreen<I>) -> bool;
    let first: Fits<I> = &|mfd, screen| mfd.first == screen.id;
    let sure: Fits<I> = &|mfd, screen| mfd.sure.id == screen.id;
    let last: Fits<I> = &|mfd, screen| mfd.last.id == screen.id;
    let place: Fits<I> = &|mfd, screen| mfd.sure.place == screen.place;
    let any: Fits<I> = &|_, _| true;

    let mut found = vec![None; mfds.len()];
    let give = |found: &mut Vec<Option<usize>>, fits: Fits<I>| {
        for (i, mfd) in mfds.iter().enumerate() {
            if found[i].is_none() {
                let free = |at: &usize| {
                    !found.contains(&Some(*at))
                        && !others.contains(&now[*at].id)
                        && fits(mfd, &now[*at])
                };
                found[i] = (0..now.len()).find(free);
            }
        }
    };
    give(&mut found, first);
    give(&mut found, sure);
    let free = |at: &usize| !found.contains(&Some(*at)) && !others.contains(&now[*at].id);
    let unknown = (0..now.len()).filter(free).count();
    let without = found.iter().filter(|at| at.is_none()).count();
    let ways: &[Fits<I>] = match settled {
        false => &[last],
        true if unknown == without => &[place, any],
        true => &[last, place, any],
    };
    for fits in ways {
        give(&mut found, fits);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen((id, x): (char, i32)) -> MfdScreen<char> {
        MfdScreen { id, place: [x, 0] }
    }

    /// Two MFDs, on the left of the monitor of the game.
    const START: [(char, i32); 2] = [('a', -1536), ('b', -768)];

    type All = [(char, i32)];

    /// After all has settled. The MFDs had `last` before that.
    fn assigned_after(last: &All, others: &[char], now: &All) -> Vec<Option<usize>> {
        let had = |(first, last)| Had { last: screen(last), ..Had::new(screen(first)) };
        let mfds: Vec<_> = START.into_iter().zip(last.iter().copied()).map(had).collect();
        assign(&mfds, others, &now.iter().copied().map(screen).collect::<Vec<_>>(), true)
    }

    fn assigned(now: &All) -> Vec<Option<usize>> {
        assigned_after(&START, &[], now)
    }

    #[test]
    fn an_mfd_whose_screen_is_gone_has_none_and_the_others_stay() {
        assert_eq!(assigned(&[('b', -768)]), [None, Some(0)]);
        assert_eq!(assigned(&[('a', -1536)]), [Some(0), None]);
        assert_eq!(assigned(&[]), [None, None]);
    }

    /// Windows closes the gap, so the second one is where the first one was.
    #[test]
    fn a_screen_that_moves_keeps_its_mfd() {
        assert_eq!(assigned(&[('b', -1536)]), [None, Some(0)]);
        assert_eq!(assigned(&[('b', -1536), ('a', -768)]), [Some(1), Some(0)]);
    }

    /// Both are gone, and the first one is back alone, where the second one was.
    #[test]
    fn a_screen_that_comes_back_elsewhere_gets_its_own_mfd() {
        assert_eq!(assigned(&[('a', -768)]), [Some(0), None]);
        assert_eq!(assigned(&[('b', -1536)]), [None, Some(0)]);
        // The other one follows.
        assert_eq!(assigned(&[('a', -768), ('b', -1536)]), [Some(0), Some(1)]);
    }

    /// Such as in another socket of the PC.
    #[test]
    fn a_screen_that_comes_back_gets_its_own_mfd() {
        // Windows doesn't know it any more, but it is in its old place.
        assert_eq!(assigned(&[('b', -768), ('c', -1536)]), [Some(1), Some(0)]);
        // Both were gone, and come back in another order.
        assert_eq!(assigned(&[('d', -768), ('c', -1536)]), [Some(1), Some(0)]);
        // Only one is back, and nobody knows which one it is.
        assert_eq!(assigned(&[('c', 2560)]), [Some(0), None]);
        assert_eq!(assigned(&[('c', -768)]), [None, Some(0)]);
        // Somewhere else: it is the only one that isn't there yet.
        assert_eq!(assigned(&[('b', -768), ('c', 2560)]), [Some(1), Some(0)]);
        // The first one is back in its place, and the other one in a new place.
        assert_eq!(assigned(&[('c', 2560), ('d', -1536)]), [Some(1), Some(0)]);
    }

    /// Nothing that was only a guess stays wrong once more is known.
    #[test]
    fn a_wrong_guess_ends_when_the_other_screen_is_back() {
        // The first one was alone in the place of the second one, and got its page.
        let guessed = [('a', -1536), ('c', -768)];
        assert_eq!(assigned_after(&guessed, &[], &[('c', -768)]), [None, Some(0)]);
        // It keeps that while it is alone, wherever it goes.
        assert_eq!(assigned_after(&guessed, &[], &[('c', -1536)]), [None, Some(0)]);
        // With both, it is as after a new start.
        let both = [('c', -1536), ('d', -768)];
        assert_eq!(assigned_after(&guessed, &[], &both), [Some(0), Some(1)]);
        // The one that is known again is not a guess.
        assert_eq!(assigned_after(&guessed, &[], &[('c', -768), ('b', 0)]), [Some(0), Some(1)]);
    }

    /// In between, an MFD has only what is certain, or what it had anyway.
    #[test]
    fn nobody_guesses_before_all_has_settled() {
        let had = |last| Had { last: screen(last), ..Had::new(screen(START[0])) };
        let now = [screen(('b', -1536)), screen(('c', 0))];
        assert_eq!(assign(&[had(START[0])], &[], &now, false), [None]);
        assert_eq!(assign(&[had(('c', -1536))], &[], &now, false), [Some(1)]);
        let now = [screen(('c', 0)), screen(('a', 9))];
        assert_eq!(assign(&[had(('c', -1536))], &[], &now, false), [Some(1)]);
    }

    /// Such as the one of an MFD whose window was closed, or one that came later.
    #[test]
    fn a_screen_that_was_free_before_stays_free() {
        let first = [Had::new(screen(START[0]))];
        let assigned = |others: &[char], now: &All| {
            assign(&first, others, &now.iter().copied().map(screen).collect::<Vec<_>>(), true)
        };
        assert_eq!(assigned(&['b'], &[('b', -768)]), [None]);
        assert_eq!(assigned(&['b'], &[('b', -1536)]), [None], "it moved there");
        assert_eq!(assigned(&['b'], &[('b', -768), ('c', -1536)]), [Some(1)]);
        let more = [('x', 0), START[0], START[1]];
        assert_eq!(assigned_after(&START, &['x'], &more), [Some(1), Some(2)]);
        assert_eq!(assigned_after(&START, &['x'], &more[..2]), [Some(1), None]);
    }

    #[test]
    fn a_change_counts_once_it_has_settled() {
        let at = Duration::from_millis;
        let mut watch = Watch::new(vec!['a', 'b']);
        assert!(watch.has_settled(at(0)));
        assert!(!watch.look(vec!['a', 'b'], at(0)));
        assert!(watch.look(vec!['b'], at(5_000)));
        assert!(!watch.look(vec!['b'], at(6_999)), "only once");
        assert!(!watch.has_settled(at(6_999)));
        // It goes on changing, and the time begins anew.
        assert!(watch.look(vec![], at(6_999)));
        assert!(!watch.has_settled(at(8_998)));
        assert!(watch.has_settled(at(8_999)));
        // Gone for one look only.
        assert!(watch.look(vec!['b'], at(9_000)));
        assert!(!watch.has_settled(at(9_001)));
    }

    /// The one that the tests run on has no MFD, but it has a path like one.
    #[cfg(windows)]
    #[test]
    fn a_monitor_has_a_path_that_does_not_change() {
        use windows_sys::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW};

        assert_eq!(path_of(r"\\.\DISPLAY99"), None);
        assert_eq!(path_of(""), None);
        let mut paths = Vec::new();
        for number in 0..16 {
            let cb = size_of::<DISPLAY_DEVICEW>() as u32;
            let mut device = DISPLAY_DEVICEW { cb, ..Default::default() };
            // SAFETY: without a name it lists the outputs, and the structure says its size.
            if unsafe { EnumDisplayDevicesW(std::ptr::null(), number, &mut device, 0) } == 0 {
                break;
            }
            let name = device.DeviceName.split(|letter| *letter == 0).next().unwrap();
            let name = String::from_utf16_lossy(name);
            let path = path_of(&name);
            assert_eq!(path, path_of(&name));
            paths.extend(path);
        }
        println!("The monitors are {paths:?}");
        let with_prefix = |path: &String| path.starts_with(r"\\?\DISPLAY#");
        assert!(paths.iter().all(with_prefix), "{paths:?}");
        let mut unique = paths.clone();
        unique.dedup();
        assert_eq!(unique, paths);
    }
}
