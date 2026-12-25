//! Panels that aren't there, to try the app without any. The file that `GAME_MFD_PANELS`
//! names says what is pressed on them, and when. Only the reading of the reports is
//! another one. All behind it is as with real panels.
//!
//! There is one line for each event, `<seconds> <panel> down|up <HID number>` or
//! `<seconds> <panel> unplug`. The seconds count from the start, and the panels from 0.
//! `<seconds> screen <number> off|on` takes one of the screens of `GAME_MFD_SCREENS` away
//! and brings it back, also counted from 0. `<seconds> screen <number> at <x>,<y>` moves it
//! there, counted from where the first one is at the start. The program on Bevy doesn't look
//! at those. A line that begins with `#` is not for the app.

use std::time::{Duration, Instant};

use super::{BUTTON_REPORT_ID, TURN};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    Button { raw: u8, down: bool },
    Unplug,
}

/// The screen of an MFD goes, comes back or moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScreenEvent {
    at: Duration,
    screen: usize,
    change: Change,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Off,
    On,
    At([i32; 2]),
}

/// A line of the file.
enum Line {
    Panel(usize, Duration, Event),
    // Only the program without Bevy looks at it.
    #[cfg_attr(not(feature = "winit"), allow(dead_code))]
    Screen(ScreenEvent),
}

/// All that happens on one panel, the first thing first.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Script(Vec<(Duration, Event)>);

/// What the environment asks for, if anything. A file that is no use ends the app: nobody
/// wants to look at a rehearsal of something else.
#[cfg(feature = "rehearsal")]
fn from_environment<T>(read: impl Fn(&str) -> Result<T, String>) -> Option<T> {
    let file = std::path::PathBuf::from(std::env::var_os("GAME_MFD_PANELS")?);
    let text = std::fs::read_to_string(&file).map_err(|e| e.to_string());
    match text.and_then(|text| read(&text)) {
        Ok(read) => Some(read),
        Err(e) => panic!("{}: {e}", file.display()),
    }
}

#[cfg(feature = "rehearsal")]
pub(super) fn scripts() -> Option<Vec<Script>> {
    from_environment(read_scripts)
}

/// When the screens go and come back.
#[cfg(all(feature = "rehearsal", feature = "winit"))]
pub(crate) fn screen_events() -> Vec<ScreenEvent> {
    from_environment(read_screens).unwrap_or_default()
}

/// Whether this screen is away.
#[cfg(any(test, all(feature = "rehearsal", feature = "winit")))]
pub(crate) fn is_off(events: &[ScreenEvent], screen: usize, now: Duration) -> bool {
    let mut changes = changes(events, screen, now);
    let last = changes.rfind(|change| !matches!(change, Change::At(_)));
    last == Some(Change::Off)
}

/// Where this screen is by now, if it has moved.
#[cfg(any(test, all(feature = "rehearsal", feature = "winit")))]
pub(crate) fn moved_to(events: &[ScreenEvent], screen: usize, now: Duration) -> Option<[i32; 2]> {
    changes(events, screen, now).rev().find_map(|change| match change {
        Change::At(place) => Some(place),
        Change::On | Change::Off => None,
    })
}

/// What has happened to this screen until now.
#[cfg(any(test, all(feature = "rehearsal", feature = "winit")))]
fn changes(
    events: &[ScreenEvent],
    screen: usize,
    now: Duration,
) -> impl DoubleEndedIterator<Item = Change> {
    let until_now = move |event: &&ScreenEvent| event.screen == screen && event.at <= now;
    events.iter().filter(until_now).map(|event| event.change)
}

#[cfg(any(test, all(feature = "rehearsal", feature = "winit")))]
fn read_screens(text: &str) -> Result<Vec<ScreenEvent>, String> {
    let screen = |(_, line)| match line {
        Line::Screen(event) => Some(event),
        Line::Panel(..) => None,
    };
    Ok(read_lines(text)?.into_iter().filter_map(screen).collect())
}

/// One for each panel, up to the last that has a line.
pub(crate) fn read_scripts(text: &str) -> Result<Vec<Script>, String> {
    let mut scripts: Vec<Script> = Vec::new();
    for (number, line) in read_lines(text)? {
        let Line::Panel(panel, at, event) = line else { continue };
        if scripts.len() <= panel {
            scripts.resize_with(panel + 1, Script::default);
        }
        let events = &mut scripts[panel].0;
        if events.last().is_some_and(|(last, _)| *last > at) {
            return Err(format!("line {number} goes back in time"));
        }
        events.push((at, event));
    }
    Ok(scripts)
}

/// Each line that is for the app, with its number.
fn read_lines(text: &str) -> Result<Vec<(usize, Line)>, String> {
    let lines = (1..).zip(text.lines());
    let lines = lines.filter(|(_, line)| !line.trim().is_empty() && !line.starts_with('#'));
    let read = |(number, line)| match read_line(line) {
        Some(read) => Ok((number, read)),
        None => Err(format!("line {number} makes no sense: {line}")),
    };
    lines.map(read).collect()
}

fn read_line(line: &str) -> Option<Line> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let at = Duration::try_from_secs_f64(words.first()?.parse().ok()?).ok()?;
    let below_8 = |number: &str| number.parse().ok().filter(|number| *number < 8);
    let (panel, event) = match words[1..] {
        ["screen", screen, way @ ("off" | "on")] => {
            let change = if way == "on" { Change::On } else { Change::Off };
            return Some(Line::Screen(ScreenEvent { at, screen: below_8(screen)?, change }));
        }
        ["screen", screen, "at", place] => {
            let (x, y) = place.split_once(',')?;
            let change = Change::At([x.parse().ok()?, y.parse().ok()?]);
            return Some(Line::Screen(ScreenEvent { at, screen: below_8(screen)?, change }));
        }
        [panel, "unplug"] => (panel, Event::Unplug),
        [panel, way @ ("down" | "up"), raw] => {
            // The first byte of a report says what kind it is.
            let raw = raw.parse().ok().filter(|raw| (8..64).contains(raw))?;
            (panel, Event::Button { raw, down: way == "down" })
        }
        _ => return None,
    };
    Some(Line::Panel(below_8(panel)?, at, event))
}

/// Reads as from a device: it waits until something happens, and gives the report that
/// says so, or nothing after a [`TURN`]. The first report, with nothing pressed, comes at
/// once.
pub(super) fn reader(
    script: Script,
    start: Instant,
) -> impl FnMut(&mut [u8]) -> Result<usize, String> {
    let mut report = [BUTTON_REPORT_ID, 0, 0, 0, 0, 0, 0, 0];
    let mut events = script.0.into_iter().peekable();
    let mut first = true;
    move |buf| {
        if !std::mem::take(&mut first) {
            let left = events.peek().map(|(at, _)| at.saturating_sub(start.elapsed()));
            std::thread::sleep(left.unwrap_or(TURN).min(TURN));
            let Some((_, event)) = events.next_if(|(at, _)| *at <= start.elapsed()) else {
                return Ok(0);
            };
            match event {
                Event::Unplug => return Err("unplugged by the rehearsal".into()),
                Event::Button { raw, down } => {
                    let byte = &mut report[usize::from(raw / 8)];
                    *byte = *byte & !(1 << (raw % 8)) | u8::from(down) << (raw % 8);
                }
            }
        }
        buf[..report.len()].copy_from_slice(&report);
        Ok(report.len())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        AtomicBool, FastPathSnapshots, GameOutputs, TelemetryHandle, VJoyHandle, WinwingDeviceId,
        WinwingEvent, read_loop, unbounded,
    };
    use super::*;

    #[test]
    fn a_script_has_the_events_of_each_panel() {
        let text = "# two panels\n1.5 1 down 49\n\n0 0 unplug\n2 1 up 49\r\n";
        let button =
            |millis, down| (Duration::from_millis(millis), Event::Button { raw: 49, down });
        let first = Script(vec![(Duration::ZERO, Event::Unplug)]);
        let second = Script(vec![button(1_500, true), button(2_000, false)]);
        assert_eq!(read_scripts(text), Ok(vec![first, second]));
    }

    #[test]
    fn a_screen_is_away_until_it_comes_back() {
        let text = "1 0 down 8\n2 screen 1 off\n3 screen 1 on\n0 screen 2 off\n4 screen 1 off";
        assert_eq!(read_scripts(text).unwrap().len(), 1);
        let events = read_screens(text).unwrap();
        let off = |millis| {
            [0, 1, 2].map(|screen| is_off(&events, screen, Duration::from_millis(millis)))
        };
        assert_eq!(off(0), [false, false, true]);
        assert_eq!(off(1_999), [false, false, true]);
        assert_eq!(off(2_000), [false, true, true]);
        assert_eq!(off(3_000), [false, false, true]);
        assert_eq!(off(9_000), [false, true, true]);
    }

    #[test]
    fn a_screen_can_move_also_while_it_is_away() {
        let text = "1 screen 0 off\n2 screen 0 at 768,-5\n3 screen 0 on\n4 screen 0 at 0,0";
        let events = read_screens(text).unwrap();
        let place = |seconds| moved_to(&events, 0, Duration::from_secs(seconds));
        assert_eq!([1, 2, 3, 4].map(place), [None, Some([768, -5]), Some([768, -5]), Some([0, 0])]);
        let off = [0, 1, 2, 3, 4].map(|second| is_off(&events, 0, Duration::from_secs(second)));
        assert_eq!(off, [false, true, true, false, false]);
        assert_eq!(moved_to(&events, 1, Duration::from_secs(9)), None);
    }

    #[test]
    fn a_line_that_makes_no_sense_is_named() {
        for line in [
            "1 0", "x 0 unplug", "-1 0 unplug", "1 -1 unplug", "1 0 press 49", "1 0 down 7",
            "1 0 up 64", "1 screen 0", "1 screen 0 gone", "1 screen 8 off", "x screen 0 off",
            "1 screen 0 at", "1 screen 0 at 5", "1 screen 0 at 5,y", "1 screen 8 at 0,0",
        ] {
            let error = read_scripts(&format!("0 0 down 8\n{line}")).unwrap_err();
            assert!(error.contains("line 2") && error.contains(line), "{error}");
        }
        // Each panel has a time of its own.
        assert!(read_scripts("2 0 down 8\n1 1 down 8\n1 0 up 8").unwrap_err().contains("line 3"));
    }

    #[test]
    fn the_reports_are_those_of_a_panel() {
        let text = "0 0 down 8\n0 0 down 55\n0 0 up 8\n0.02 0 unplug";
        let start = Instant::now();
        let mut read = reader(read_scripts(text).unwrap().remove(0), start);
        let mut next = || {
            let mut buf = [9; 128];
            read(&mut buf).map(|n| buf[..n].to_vec())
        };
        assert_eq!(next().unwrap(), [1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(next().unwrap(), [1, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(next().unwrap(), [1, 1, 0, 0, 0, 0, 128, 0]);
        assert_eq!(next().unwrap(), [1, 0, 0, 0, 0, 0, 128, 0]);
        assert!(next().is_err() && start.elapsed() >= Duration::from_millis(20));
    }

    #[test]
    fn a_panel_of_a_script_is_read_like_a_real_one() {
        let script = read_scripts("0 0 down 8\n0 0 up 8\n0 0 unplug").unwrap().remove(0);
        let id = WinwingDeviceId { vendor_id: 1, product_id: 2, path: "p".into() };
        let (tx, rx) = unbounded();
        let telemetry = TelemetryHandle::recording().0;
        let outputs = GameOutputs { vjoy: VJoyHandle::unavailable(), telemetry };
        // It comes back when the panel is unplugged.
        let read = reader(script, Instant::now());
        let stop = AtomicBool::new(false);
        read_loop(read, id.clone(), tx, outputs, FastPathSnapshots::default(), &stop);
        let events: Vec<_> = rx.iter().collect();
        let [WinwingEvent::Button(down), WinwingEvent::Button(up), WinwingEvent::Gone(gone)] =
            &events[..]
        else {
            panic!("{events:?}")
        };
        assert_eq!((down.raw_button_id, down.pressed), (8, true));
        assert_eq!((up.raw_button_id, up.pressed), (8, false));
        assert_eq!([&down.device, gone], [&id; 2]);
    }
}
