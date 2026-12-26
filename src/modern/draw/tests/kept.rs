//! What the screens looked like and said when somebody last looked at them, in two files
//! beside this one. Whoever changes something on purpose looks at the pictures and at the
//! lines that change, and writes them anew with
//!
//! ```sh
//! KEEP=1 cargo test --lib kept
//! ```
//!
//! Classic, which has the same pages, keeps two files of its own by the same means.

use std::fmt::Write;
use std::path::Path;
use std::time::Duration;

use super::cases::{PAGES, switches};
use super::*;
use crate::buttons::AppKey;
use crate::f16::formats::FormatKey;
use crate::modern::draw;
use crate::ship::{Deploy, MasterMode, QuantumPhase, Reading, Tool};
use crate::trade::{Panel, TradeKey};
use crate::uex::UexData;

#[path = "../../../../examples/pictures/modern/scenes.rs"]
mod scenes;

/// Compares `now` with the file of this name in `src`, line by line.
pub(crate) fn compare(name: &str, now: &str) {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(name);
    if std::env::var_os("KEEP").is_some() {
        std::fs::write(&file, now).unwrap();
    }
    let kept = std::fs::read_to_string(&file).unwrap().replace('\r', "");
    let only = |a: &str, b: &str, mark: char| {
        let b: std::collections::BTreeSet<_> = b.lines().collect();
        a.lines().filter(|line| !b.contains(line)).take(30).fold(String::new(), |mut all, line| {
            let _ = write!(all, "\n{mark} {line}");
            all
        })
    };
    if kept != now {
        let (gone, new) = (only(&kept, now, '-'), only(now, &kept, '+'));
        panic!("{name} says otherwise. If this is meant, see kept.rs.{gone}{new}");
    }
}

/// FNV-1a, which is the same everywhere and for ever.
pub(crate) fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn every_scene_is_drawn_as_it_was_kept() {
    let mut now = String::new();
    for scene in scenes::scenes() {
        let picture = draw(&scene.stand.seen(), scene.light);
        writeln!(now, "{:016x} {}", hash(&format!("{picture:?}")), scene.name).unwrap();
    }
    compare("modern/draw/tests/scenes.txt", &now);
}

/// What a press of the button at `slot` does.
fn does(stand: &Stand, slot: u8) -> String {
    let seen = stand.seen();
    let button = seen.buttons.and_then(|page| page.get(slot)).expect("there is a button");
    let mut does = Vec::new();
    match button.output(&seen.ship.controls) {
        // The app drops it while the game still holds the last one.
        Some(GameOutput::Action(it)) if it == actions::SCAN && seen.held.scan.is_some() => {
            does.push("nothing until it is over".into());
        }
        Some(GameOutput::VJoy(number)) => does.push(format!("vjoy {number}")),
        Some(GameOutput::Action(GameAction { name, press })) => does.push(match press {
            Press::Tap => name.into(),
            Press::Repeat => format!("{name}, while it is down"),
            Press::HoldFor(time) => format!("{name}, for {time:?}"),
            Press::Confirm { hold, tap: None, .. } => format!("{name}, after {hold:?}"),
            Press::Confirm { hold, tap: Some(tap), .. } => {
                format!("{name}, after {hold:?}, or {tap}")
            }
        }),
        None => {}
    }
    let live = |face: &Face| face.goes_to.map(|page| format!("open {}", page.0));
    match button {
        ButtonKind::Live(face) | ButtonKind::LiveOrTrade(face, _)
            if face(&seen.ship.controls).is_some() =>
        {
            does.extend(face(&seen.ship.controls).as_ref().and_then(live));
        }
        ButtonKind::PageSelect { destination, .. } => does.push(format!("open {}", destination.0)),
        ButtonKind::Format(FormatKey::Pick(page)) => does.push(format!("open {}", page.0)),
        ButtonKind::Format(FormatKey::Slot(i)) => does.push(format!("format {}", i + 1)),
        ButtonKind::Format(key) => does.push(format!("{key:?}").to_lowercase()),
        ButtonKind::Trade(key) | ButtonKind::LiveOrTrade(_, key) => {
            does.push(format!("prices: {key:?}"));
        }
        ButtonKind::Exit { .. } => does.push("close the app".into()),
        ButtonKind::App(AppKey::Close) => does.push("close the app, after a hold".into()),
        ButtonKind::Design => does.push("next design".into()),
        ButtonKind::MfdConfig { .. } => does.push("claim".into()),
        ButtonKind::Toggle { .. } | ButtonKind::Momentary { .. } => does.push("try".into()),
        _ => {}
    }
    does.join(", ")
}

/// The states that change a legend, each with what it is called in the file.
fn states(page: PageId) -> Vec<(String, Stand)> {
    let fresh = |mode| Stand::new(page, mode);
    let mut states = vec![("as it is".into(), fresh(SeatMode::Flight))];
    let mut add = |name: &str, stand: Stand| states.push((name.into(), stand));
    for (name, it, part) in [
        ("on", Reading::Is(true), Reading::Is(Deploy::Deployed)),
        ("off", Reading::Is(false), Reading::Is(Deploy::Retracted)),
        ("moving", Reading::Is(true), Reading::Is(Deploy::Moving)),
        ("not known", Reading::Unknown, Reading::Unknown),
        ("not fitted", Reading::NotFitted, Reading::NotFitted),
    ] {
        // Only NAV has parts that move.
        if name != "moving" || page == sc::PG_NAV_OPS {
            add(name, fresh(SeatMode::Flight).ship(|ship| switches(ship, it, part)));
        }
    }
    for (lag, each) in [(false, true), (true, true), (true, false)] {
        let change = |ship: &mut ShipState| {
            ship.controls.lag_pips = Reading::Is(lag);
            ship.controls.single_pips = Reading::Is(each);
        };
        add(&format!("lag {lag}, each {each}"), fresh(SeatMode::Flight).ship(change));
    }
    for mode in [
        SeatMode::Inactive,
        SeatMode::Guns,
        SeatMode::Turret,
        SeatMode::Missile,
        SeatMode::Scan,
        SeatMode::Mining,
        SeatMode::Quantum,
        SeatMode::Refuel,
        SeatMode::Salvage,
    ] {
        let change = |ship: &mut ShipState| ship.controls.seat_mode = Some(mode);
        add(&format!("{mode:?}"), fresh(SeatMode::Flight).ship(change));
    }
    let after = |ship: &mut ShipState| {
        (ship.controls.seat_mode, ship.controls.last_tool) = (None, Tool::Salvage);
    };
    add("mode not known, after salvage", fresh(SeatMode::Flight).ship(after));
    add("scanning", fresh(SeatMode::Scan).scan(Duration::from_millis(1_500)));
    for master in [MasterMode::Nav, MasterMode::Stealth, MasterMode::Smp] {
        let change = |ship: &mut ShipState| ship.controls.master_mode = Reading::Is(master);
        add(&format!("master {master:?}"), fresh(SeatMode::Flight).ship(change));
    }
    let change = |ship: &mut ShipState| ship.controls.master_mode = Reading::Unknown;
    add("master not known", fresh(SeatMode::Flight).ship(change));
    for phase in [
        Reading::Is(QuantumPhase::Off),
        Reading::Is(QuantumPhase::Standby),
        Reading::Is(QuantumPhase::Spooling),
        Reading::Is(QuantumPhase::Spooled),
        Reading::Is(QuantumPhase::Calibrating),
        Reading::Is(QuantumPhase::Ready),
        Reading::Is(QuantumPhase::Aligning),
        Reading::Is(QuantumPhase::Traveling),
        Reading::Is(QuantumPhase::Cooldown),
        Reading::Unknown,
        Reading::NotFitted,
    ] {
        // Only NAV has the drive.
        for mode in [SeatMode::Flight, SeatMode::Quantum] {
            if page != sc::PG_NAV_OPS {
                continue;
            }
            let change = |ship: &mut ShipState| {
                ship.controls.quantum = phase;
                ship.controls.seat_mode = Some(mode);
            };
            add(&format!("drive {phase:?}, {mode:?}"), fresh(SeatMode::Flight).ship(change));
        }
    }
    use TradeKey::*;
    for keys in [
        &[Price][..],
        &[Size, Size],
        &[Expand],
        &[System],
        &[System, System, Place(1), Place(1)],
        &[System, System, System],
        &[Mineral, Raw, Raw, Illegal, Harvest, Buyable],
        &[Ores],
        &[Down(Panel::Ore)],
    ] {
        add(&format!("pressed {keys:?}"), fresh(SeatMode::Flight).prices(|_| (), keys));
    }
    add("no prices", fresh(SeatMode::Flight).prices(|uex| *uex = Default::default(), &[]));
    if page == sc::PG_UTIL_ORE {
        let one = |uex: &mut UexData| crate::samples::buyers(uex, 1);
        add("one buyer", fresh(SeatMode::Flight).prices(one, &[]));
        let nothing = |uex: &mut UexData| uex.refineries = Some(Default::default());
        add("no refinery known", fresh(SeatMode::Flight).prices(nothing, &[]));
        add("refineries not loaded", fresh(SeatMode::Flight).prices(|uex| uex.refineries = None, &[]));
    }
    add("one MFD", fresh(SeatMode::Flight).mfd(1, 1));
    let mut alone = fresh(SeatMode::Flight);
    alone.design_key = false;
    add("no other design", alone);
    states
}

/// What stands at each button beside what it does. The first state of a page has every
/// button that isn't dark, and the others have only what is different from it. `told`
/// gives what stands at a slot.
pub(crate) fn legends(told: impl Fn(&Stand) -> [Option<String>; 20]) -> String {
    let mut now = String::new();
    for page in PAGES {
        writeln!(now, "{}", page.0).unwrap();
        let mut first: Vec<String> = Vec::new();
        for (name, stand) in states(page) {
            let line = |(slot, told): (u8, Option<String>)| match told {
                Some(told) => format!("{slot:>4}  {told} -> {}", does(&stand, slot)),
                None => format!("{slot:>4}  dark"),
            };
            let lines: Vec<String> = (0..).zip(told(&stand)).map(line).collect();
            let is_new = |line: &&String| match first.is_empty() {
                true => !line.ends_with("dark"),
                false => !first.contains(line),
            };
            let new: Vec<_> = lines.iter().filter(is_new).collect();
            if !new.is_empty() {
                writeln!(now, "  {name}").unwrap();
                new.iter().for_each(|line| writeln!(now, "{line}").unwrap());
            }
            if first.is_empty() {
                first = lines;
            }
        }
    }
    now
}

#[test]
fn every_legend_says_what_was_kept() {
    let now = legends(|stand| {
        let legends = screen(&stand.seen(), Light::Standard).legends;
        std::array::from_fn(|slot| Some(legends.get(&(slot as u8))?.told()))
    });
    compare("modern/draw/tests/legends.txt", &now);
}
