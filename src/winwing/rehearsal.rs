//! Panels that aren't there, to try the app without any. The file that `GAME_MFD_PANELS`
//! names says what is pressed on them, and when. Only the reading of the reports is
//! another one. All behind it is as with real panels.
//!
//! There is one line for each event, `<seconds> <panel> down|up <HID number>` or
//! `<seconds> <panel> unplug`. The seconds count from the start, and the panels from 0.
//! A line that begins with `#` is not for the panels.

use std::time::{Duration, Instant};

use super::{BUTTON_REPORT_ID, TURN};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    Button { raw: u8, down: bool },
    Unplug,
}

/// All that happens on one panel, the first thing first.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Script(Vec<(Duration, Event)>);

/// What the environment asks for, if anything. A file that is no use ends the app: nobody
/// wants to look at a rehearsal of something else.
#[cfg(feature = "rehearsal")]
pub(super) fn scripts() -> Option<Vec<Script>> {
    let file = std::path::PathBuf::from(std::env::var_os("GAME_MFD_PANELS")?);
    let text = std::fs::read_to_string(&file).map_err(|e| e.to_string());
    match text.and_then(|text| read_scripts(&text)) {
        Ok(scripts) => Some(scripts),
        Err(e) => panic!("{}: {e}", file.display()),
    }
}

/// One for each panel, up to the last that has a line.
pub(crate) fn read_scripts(text: &str) -> Result<Vec<Script>, String> {
    let mut scripts: Vec<Script> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (panel, at, event) =
            read_line(line).ok_or_else(|| format!("line {} makes no sense: {line}", i + 1))?;
        if scripts.len() <= panel {
            scripts.resize_with(panel + 1, Script::default);
        }
        let events = &mut scripts[panel].0;
        if events.last().is_some_and(|(last, _)| *last > at) {
            return Err(format!("line {} goes back in time: {line}", i + 1));
        }
        events.push((at, event));
    }
    Ok(scripts)
}

fn read_line(line: &str) -> Option<(usize, Duration, Event)> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let (at, panel, event) = match words[..] {
        [at, panel, "unplug"] => (at, panel, Event::Unplug),
        [at, panel, way @ ("down" | "up"), raw] => {
            // The first byte of a report says what kind it is.
            let raw = raw.parse().ok().filter(|raw| (8..64).contains(raw))?;
            (at, panel, Event::Button { raw, down: way == "down" })
        }
        _ => return None,
    };
    let at = Duration::try_from_secs_f64(at.parse().ok()?).ok()?;
    let panel = panel.parse().ok().filter(|panel| *panel < 8)?;
    Some((panel, at, event))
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
        AtomicBool, FastPathSnapshots, GameOutputs, TelemetryHandle, VJoyHandle, WinwingDeviceId, WinwingEvent,
        read_loop, unbounded,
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
    fn a_line_that_makes_no_sense_is_named() {
        for line in [
            "1 0", "x 0 unplug", "-1 0 unplug", "1 -1 unplug", "1 0 press 49", "1 0 down 7",
            "1 0 up 64",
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
