//! Which monitors are MFDs, and the start screen that each of them gets.

use crate::buttons::ButtonKind;
use crate::f16::Page;

/// Width and height of the screen of an MFD, in pixels.
pub const MFD_WIDTH: u32 = 768;
pub const MFD_HEIGHT: u32 = 1024;

/// A monitor, whichever way it was found.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub name: Option<String>,
    /// Its top left corner on the desktop, in pixels.
    pub place: [i32; 2],
    /// Width and height in pixels.
    pub size: [u32; 2],
    pub scale: f64,
}

/// The monitors that are MFDs, in the order of their numbers.
///
/// With the feature `rehearsal`, `GAME_MFD_SCREENS=<n>` takes the first monitor for `n`
/// MFDs beside each other. `<n>@<x>,<y>` begins that far to the right and down.
pub fn mfd_screens(all: &[Monitor]) -> Vec<Monitor> {
    mfds_among(all).into_iter().map(|(_, monitor)| monitor).collect()
}

/// The same, each with its place in `all` and the number of the part that it is of that
/// monitor, which is 0 but for a rehearsal.
pub(crate) fn mfds_among(all: &[Monitor]) -> Vec<([usize; 2], Monitor)> {
    #[cfg(feature = "rehearsal")]
    if let Ok(text) = std::env::var("GAME_MFD_SCREENS") {
        let (count, by) = read_screens(&text).expect("GAME_MFD_SCREENS is <n> or <n>@<x>,<y>");
        let parts = all.first().map_or(Vec::new(), |first| split(first, count, by));
        return parts.into_iter().enumerate().map(|(part, monitor)| ([0, part], monitor)).collect();
    }
    let is_mfd = |monitor: &Monitor| monitor.size == [MFD_WIDTH, MFD_HEIGHT];
    let found = all.iter().enumerate().filter(|(_, monitor)| is_mfd(monitor));
    found.map(|(i, monitor)| ([i, 0], monitor.clone())).collect()
}

/// How many MFDs there are, and how far from the corner of the monitor they begin.
#[cfg(any(test, feature = "rehearsal"))]
fn read_screens(text: &str) -> Option<(u32, [i32; 2])> {
    let (count, by) = text.split_once('@').unwrap_or((text, "0,0"));
    let (x, y) = by.split_once(',')?;
    Some((count.parse().ok()?, [x.parse().ok()?, y.parse().ok()?]))
}

/// `count` MFDs beside each other on this monitor, moved by so much.
#[cfg(any(test, feature = "rehearsal"))]
fn split(monitor: &Monitor, count: u32, by: [i32; 2]) -> Vec<Monitor> {
    let [x, y] = monitor.place;
    let part = |i| Monitor {
        place: [x + by[0] + (i * MFD_WIDTH) as i32, y + by[1]],
        size: [MFD_WIDTH, MFD_HEIGHT],
        ..monitor.clone()
    };
    (0..count).map(part).collect()
}

/// The slot that claims a panel for MFD number `index`.
/// Mirrors `mfd.MFD.__init__` which placed the config button at `SIDE_BUTTONS[-screen_id]`
/// (i.e. the right side, working upward as screen_id increases).
pub fn claim_slot(index: u32) -> u8 {
    // -1 -> slot 19, -2 -> slot 18, etc. We use slot 19 for MFD1, 18 for MFD2…
    (20 - index as i32).clamp(0, 19) as u8
}

/// The start screen of an MFD: an MFD-config button labelled "MFDn" and an EXIT.
pub fn init_page_for(index: u32) -> Page {
    Page::new()
        .with(claim_slot(index), ButtonKind::MfdConfig { label: format!("MFD{index}") })
        .with(9, ButtonKind::Exit { label: "EXIT".into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(name: &str, place: [i32; 2], size: [u32; 2]) -> Monitor {
        Monitor { name: Some(name.into()), place, size, scale: 1.25 }
    }

    #[test]
    fn only_monitors_of_the_right_size_are_mfds_and_they_keep_their_order() {
        let size = [768, 1024];
        let right = monitor("right", [2560, 0], size);
        let left = monitor("left", [-768, 40], size);
        let game = monitor("game", [0, 0], [2560, 1440]);
        let turned = monitor("turned", [0, 1440], [1024, 768]);
        let all = [right.clone(), game.clone(), left.clone(), turned];
        assert_eq!(mfd_screens(&all), [right.clone(), left.clone()]);
        assert_eq!(mfds_among(&all), [([0, 0], right), ([2, 0], left)]);
        assert_eq!(mfd_screens(&[game]), []);
        assert_eq!(mfd_screens(&[]), []);
    }

    #[test]
    fn one_monitor_can_stand_in_for_several_mfds() {
        let parts = split(&monitor("all", [100, 20], [2560, 1440]), 3, [0, -256]);
        let places = [[100, -236], [868, -236], [1636, -236]];
        assert_eq!(parts, places.map(|place| monitor("all", place, [768, 1024])));
        assert_eq!(read_screens("2"), Some((2, [0, 0])));
        assert_eq!(read_screens("3@8,-256"), Some((3, [8, -256])));
        for wrong in ["", "x", "2@", "2@8", "2@8,y", "-1"] {
            assert_eq!(read_screens(wrong), None, "{wrong}");
        }
    }
}
