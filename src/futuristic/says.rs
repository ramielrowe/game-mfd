//! What the screen says, in three files that can be read: `keys.txt` has every key with
//! its look, its words and what it does, `pages.txt` has the words between the keys, row
//! by row, and `shapes.txt` what is drawn there besides words. All of it next to the state
//! of the ship that it is for.
//!
//! No other test would notice a wrong word, and one can cost a ship. After a change that
//! is meant, `WRITE_SAYS=1 cargo test says` writes the files again. Read the difference
//! before it is kept: each line has to be true for the state that it names.

use std::fmt::Write;
use std::time::Duration;

use crate::actions::*;
use crate::buttons::{GameAction, GameOutput, Press};
use crate::canvas::{Picture, Rgb, Seg, Shape};
use crate::f16::{CurrentPage, PageId};
use crate::ship::*;
use crate::stand::Stand;
use crate::telemetry::{CONFIRM_SETTLE, Outcome};
use crate::trade::{Panel, TradeKey};
use crate::uex::{Failure, UexData, UexStatus};

use super::keys::{Bar, Deed, Key, Kind, keys};
use super::look::*;
use super::pages::*;
use super::pen::Pen;
use super::tests::*;
use super::{State, draw, holds, label};

fn check(name: &str, is: &str, kept: &str) {
    if std::env::var_os("WRITE_SAYS").is_some() {
        let path = format!("{}/src/futuristic/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::write(path, is).expect("the source can be written");
        return;
    }
    for (is, kept) in is.lines().zip(kept.lines()) {
        assert_eq!(is, kept, "{name}");
    }
    assert_eq!(is.lines().count(), kept.lines().count(), "{name}");
}

// ---------------------------------------------------------------------------
// The keys.
// ---------------------------------------------------------------------------

fn sent(output: GameOutput) -> String {
    let action = match output {
        GameOutput::VJoy(button) => return format!("vJoy {button}"),
        GameOutput::Action(action) => action,
    };
    let name = action.name;
    match action.press {
        Press::Tap => name.into(),
        Press::Confirm { tap: None, alone: true, .. } => format!("held alone {name}"),
        Press::Confirm { tap: Some(tap), alone: false, .. } => format!("tap {tap}, held {name}"),
        Press::HoldFor(time) => format!("{name} for {} s", time.as_secs()),
        Press::Repeat => format!("{name} as long as it is down"),
        other => panic!("{name} {other:?}"),
    }
}

/// ` (the look) "the setting": what it does`
fn describe(key: &Key) -> String {
    let look = match key.kind {
        Kind::Once => "".to_string(),
        Kind::Toggle(Bar::On) => "on".into(),
        Kind::Toggle(Bar::Off) => "off".into(),
        Kind::Toggle(Bar::Moving) => "moving".into(),
        Kind::Toggle(Bar::Unknown) => "hollow".into(),
        // How many are ready is for `design.rs` to say.
        Kind::Choice { .. } if key.name == "Design" => "a choice".into(),
        Kind::Choice { n, lit: Some(lit) } => format!("{} of {n}", lit + 1),
        Kind::Choice { n, lit: None } => format!("none of {n}"),
        Kind::Step { up: true } => "up".into(),
        Kind::Step { up: false } => "down".into(),
        Kind::Page { open: false } => "page".into(),
        Kind::Page { open: true } | Kind::Tab { open: true } => "open".into(),
        Kind::Tab { open: false } => "tab".into(),
        Kind::Hold { deadly: true } => "deadly".into(),
        Kind::Hold { deadly: false } => "hold".into(),
        Kind::Here => "here".into(),
        Kind::Go => "GO".into(),
        Kind::Stop => "STOP".into(),
    };
    let mut text = if look.is_empty() { look } else { format!(" ({look})") };
    for words in key.value.iter().map(AsRef::as_ref).chain(key.hint) {
        write!(text, " \"{}\"", words.replace('\n', " ")).unwrap();
    }
    let mut does: Vec<String> = key.sends.map(sent).into_iter().collect();
    does.extend(key.deed.clone().map(|deed| match deed {
        Deed::Open(page) => format!("opens {}", page.0),
        Deed::Trade(key) => format!("prices {key:?}"),
        Deed::Test(slot) => format!("turns {}", place(slot)),
        Deed::Ask(ask) => format!("asks {ask:?}"),
        #[cfg(feature = "lua")]
        Deed::Script(wish) => format!("{wish:?}"),
    }));
    does.extend(key.closes_app.then(|| "closes the app".into()));
    does.extend(key.rests.then(|| "rests".into()));
    if does.is_empty() {
        does.push("nothing".into());
    }
    format!("{}: {}", text, does.join(", "))
}

type Case = (String, Stand, State);

/// The keys of these cases. One that is the same in all of them has one line. Those that
/// `only` leaves out are elsewhere.
fn table(text: &mut String, title: &str, cases: &[Case], only: impl Fn(u8) -> bool) {
    writeln!(text, "\n{title}").unwrap();
    let all: Vec<_> = cases.iter().map(|(_, stand, my)| keys(&stand.seen(), my)).collect();
    // From the top left clockwise, as one reads the screen.
    let order = [19, 18, 17, 16, 15, 0, 1, 2, 3, 4, 14, 13, 12, 11, 10, 5, 6, 7, 8, 9];
    for slot in order.into_iter().filter(|slot| only(*slot)) {
        let say = |key: Option<&Key>| {
            key.map_or("no key".into(), |key| format!("{}{}", flat(key), describe(key)))
        };
        let said: Vec<_> = all.iter().map(|keys| say(keys.get(slot))).collect();
        if said.iter().all(|say| *say == said[0]) {
            if all[0].get(slot).is_some() {
                writeln!(text, "  {} {}", place(slot), said[0]).unwrap();
            }
            continue;
        }
        // The cases that say the same share a line, and most of them are the others.
        let mut lines: Vec<(&String, Vec<&str>)> = Vec::new();
        for ((case, ..), say) in cases.iter().zip(&said) {
            match lines.iter_mut().find(|(line, _)| *line == say) {
                Some((_, cases)) => cases.push(case),
                None => lines.push((say, vec![case])),
            }
        }
        for (say, of) in lines {
            let of = if of.len() * 2 > cases.len() && of.len() > 2 { "others".into() } else { of.join("; ") };
            writeln!(text, "  {} [{of}] {say}", place(slot)).unwrap();
        }
    }
}

fn case(name: impl Into<String>, stand: Stand) -> Case {
    (name.into(), stand, State::default())
}

#[test]
fn keys_say_what_they_do() {
    let mut text = String::from("What each key looks like, says and does. See says.rs.\n");
    let everywhere = |_| true;
    let not_tabs = |slot| !(5..10).contains(&slot);
    for page in EVERY_PAGE {
        let tools = [SeatMode::Flight, SeatMode::Mining, SeatMode::Scan, SeatMode::Salvage];
        for mode in if page == WORK { &tools[..] } else { &tools[..1] } {
            let states = [
                ("on", Reading::Is(true)),
                ("off", Reading::Is(false)),
                ("unknown", Reading::Unknown),
                ("not fitted", Reading::NotFitted),
            ];
            let cases = states.map(|(name, state)| {
                case(name, Stand::new(page, *mode).mfd(1, 2).ship(|ship| all(&mut ship.controls, state)))
            });
            let mode = if page == WORK { format!(", seat mode {mode:?}") } else { "".into() };
            table(&mut text, &format!("{}{mode}", page.0), &cases, everywhere);
        }
    }

    let phases = DRIVES.map(Reading::Is).into_iter();
    let cases: Vec<_> = phases
        .chain([Reading::Unknown, Reading::NotFitted])
        .map(|phase| {
            case(format!("{phase:?}"), stand(FLY).ship(|ship| {
                ship.controls.quantum = phase;
                let trip = ship.readouts.quantum.as_mut().unwrap();
                (trip.spool, trip.calibration) = (71, 23);
            }))
        })
        .collect();
    table(&mut text, "fly, by the drive (spool 71%, calibration 23%)", &cases, not_tabs);

    let modes = [MasterMode::Nav, MasterMode::Scm, MasterMode::Stealth, MasterMode::Smp];
    let cases: Vec<_> = modes
        .map(Reading::Is)
        .into_iter()
        .chain([Reading::Unknown, Reading::NotFitted])
        .map(|mode| case(format!("{mode:?}"), stand(FLY).ship(|ship| ship.controls.master_mode = mode)))
        .collect();
    table(&mut text, "fly, by the master mode", &cases, not_tabs);

    let moving = stand(FLY).ship(|ship| {
        let c = &mut ship.controls;
        (c.gear, c.vtol, c.wings) =
            (Reading::Is(Deploy::Moving), Reading::Is(Deploy::Moving), Reading::Is(Deploy::Moving));
    });
    table(&mut text, "fly, while the parts move", &[case("", moving)], |slot| (2..5).contains(&slot));

    for page in [FLY, FLY_SEAT, WORK] {
        let cases: Vec<_> = MODES
            .into_iter()
            .map(|mode| {
                let stand = stand(page).ship(|ship| ship.controls.seat_mode = mode);
                case(mode.map_or("unknown".into(), |mode| format!("{mode:?}")), stand)
            })
            .collect();
        table(&mut text, &format!("{}, by the seat mode", page.0), &cases, not_tabs);
    }
    let turret = |tool| {
        case(format!("{tool:?} before"), stand(WORK).ship(|ship| {
            (ship.controls.seat_mode, ship.controls.last_tool) = (Some(SeatMode::Turret), tool);
        }))
    };
    let cases = [turret(Tool::Mining), turret(Tool::Salvage)];
    table(&mut text, "work, in a turret", &cases, not_tabs);
    let scan = Stand::new(WORK, SeatMode::Scan);
    let cases = [
        case("still", Stand::new(WORK, SeatMode::Scan)),
        case("while a scan runs", scan.scan(Duration::from_secs(2))),
    ];
    table(&mut text, "work, scanning", &cases, not_tabs);

    // One group off, the others on, and so on: All power is a hold while any may be on.
    let power = |name, [engines, shields, weapons]: [bool; 3]| {
        case(name, stand(SHIP).ship(|ship| {
            let c = &mut ship.controls;
            (c.engines, c.shields, c.weapons) =
                (Reading::Is(engines), Reading::Is(shields), Reading::Is(weapons));
            c.all_power = Reading::Is(engines && shields && weapons);
        }))
    };
    let cases = [
        power("only the engines on", [true, false, false]),
        power("only the shields on", [false, true, false]),
        power("only the weapons on", [false, false, true]),
        power("none on", [false; 3]),
    ];
    table(&mut text, "ship, by the power", &cases, |slot| slot < 4);

    use TradeKey::*;
    for page in [WORK, TRADE, FILTERS, PLANETS] {
        let set = |name: &str, keys: &[TradeKey]| {
            case(name, Stand::new(page, SeatMode::Mining).prices(|_| (), keys))
        };
        let cases = [
            set("at first", &[]),
            set("Price", &[Price]),
            set("System", &[System]),
            set("System twice", &[System, System]),
            set("System, first planet only", &[System, Place(0)]),
            set("System, second planet hidden", &[System, Place(1), Place(1)]),
            set("Mineral", &[Mineral]),
            set("Refined twice", &[Refined, Refined]),
            set("Raw", &[Raw]),
            set("Harvest twice", &[Harvest, Harvest]),
            set("Illegal", &[Illegal]),
            set("Buyable", &[Buyable]),
            set("Size", &[Size]),
            set("Size twice", &[Size, Size]),
            set("Ores", &[Ores]),
            set("Expand", &[Expand]),
            case("no prices", Stand::new(page, SeatMode::Mining).prices(|uex| *uex = UexData::default(), &[])),
        ];
        // These three have nothing to do with most of it.
        let cases: Vec<_> = cases
            .into_iter()
            .filter(|(name, ..)| page != WORK || ["at first", "Ores", "no prices"].contains(&name.as_str()))
            .collect();
        table(&mut text, &format!("{}, after pressing", page.0), &cases, not_tabs);
    }

    let ore = |name, prices: fn(&mut UexData)| {
        case(name, Stand::new(ORE, SeatMode::Mining).prices(prices, &[]))
    };
    let cases = [
        ore("much to list", |_| ()),
        ore("one buyer", |uex| crate::samples::buyers(uex, 1)),
        ore("nothing known", |uex| uex.refineries = Some(Default::default())),
        ore("not loaded", |uex| uex.refineries = None),
        ore("no prices", |uex| *uex = UexData::default()),
    ];
    table(&mut text, "work, one ore, by what is known", &cases, not_tabs);

    let cases = [
        case("the only one", stand(ALL_PAGES).mfd(1, 1)),
        case("1 of 2", stand(ALL_PAGES).mfd(1, 2)),
        case("2 of 2", stand(ALL_PAGES).mfd(2, 2)),
    ];
    table(&mut text, "all pages, by the MFD", &cases, everywhere);
    let start = |mfd| case(format!("screen {mfd}"), stand(PageId::INIT).mfd(mfd, 0));
    let cases = [start(1), start(2), start(3), start(4)];
    table(&mut text, "the start screen", &cases, everywhere);

    let last = |page: PageId| {
        let my = State { last: Some(page), fifth: Some(ON_FOOT), on: 0b10_0000_0101, ..State::default() };
        (page.0.to_string(), page, my)
    };
    let cases = [last(SHIP), last(TRADE)].map(|(name, _, my)| (name, stand(SWITCH_GAME), my));
    table(&mut text, "switch game, by the page that was open last", &cases, everywhere);
    let cases = [("L1, L3 and B5 on".to_string(), stand(TEST), last(FLY).2)];
    table(&mut text, "the test page", &cases, everywhere);

    check("keys.txt", &text, include_str!("keys.txt"));
}

// ---------------------------------------------------------------------------
// The words between them.
// ---------------------------------------------------------------------------

/// The colour that a thing stands on, if it says something.
fn colored(color: Rgb) -> Option<&'static str> {
    let l = &NIGHT;
    Some(match color {
        color if color == l.bad => "red",
        color if color == l.warn => "amber",
        color if color == l.live => "blue",
        color if color == l.tab => "lit",
        _ => return None,
    })
}

/// The rows of words between the keys from top to bottom, each from left to right. With
/// the colour round them, or of the dot before them, and how far the well is filled.
fn rows(stand: &Stand, my: &State) -> String {
    let seen = stand.seen();
    let (picture, keys) = (draw(&seen, my), keys(&seen, my));
    let sides = draw::sides(&seen);
    let plates: Vec<_> = keys.iter().map(|(slot, key)| covered(slot, key, sides)).collect();
    let mut found: Vec<(f64, f64, String)> = Vec::new();
    for (i, shape) in picture.shapes.iter().enumerate() {
        let one = Picture { ground: picture.ground, shapes: vec![shape.clone()] };
        if let Some((mut text, at)) = texts(&one).pop() {
            let (x, y) = ((at[0] + at[2]) / 2.0, (at[1] + at[3]) / 2.0);
            let on_key = |plate: &Box| {
                plate[0] <= x && x <= plate[2] && plate[1] <= y && y <= plate[3]
            };
            if plates.iter().any(on_key) {
                continue;
            }
            // What lies on top under the words, and the dot left of them.
            let mut ground = None;
            let mut dot = None;
            for below in &picture.shapes[..i] {
                let Shape::Rect { x: left, y: top, w, h, fill: Some(fill), .. } = below else {
                    continue;
                };
                let [left, top, w, h] = [*left, *top, *w, *h].map(f64::from);
                if left <= x && x <= left + w && top <= y && y <= top + h {
                    ground = colored(*fill);
                } else if w == 10.0 && h == 10.0 && (top - at[1]).abs() < 12.0 {
                    let gap = at[0] - left - w;
                    if (0.0..20.0).contains(&gap) {
                        dot = colored(*fill);
                    }
                }
            }
            if let Some(color) = ground {
                text = format!("{color}({text})");
            }
            if let Some(color) = dot {
                text = format!("{color} dot {text}");
            }
            found.push((at[3], at[0], text));
        } else if let Shape::Rect { w, fill: Some(fill), line: Some((3.0, _)), .. } = shape {
            let color = if *fill == NIGHT.danger { "red" } else { "blue" };
            let from = |r: f64| f64::from(*w) / 2.0 - r;
            let full = if from(WELL_R).abs() < 0.1 { "full" } else { "up to" };
            found.push((0.0, 0.0, format!("{color} well {full} {:.0}", f64::from(*w) / 2.0)));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut text = String::new();
    let mut last: Option<f64> = None;
    // Those of one row differ a little: they are of different sizes.
    let mut row: Vec<(f64, String)> = Vec::new();
    let mut flush = |row: &mut Vec<(f64, String)>| {
        row.sort_by(|a, b| a.0.total_cmp(&b.0));
        let words: Vec<_> = row.drain(..).map(|(_, text)| text).collect();
        if !words.is_empty() {
            text += if text.is_empty() { "" } else { " / " };
            text += &words.join(" | ");
        }
    };
    for (y, x, words) in found {
        if last.is_some_and(|last| y - last > 5.0) {
            flush(&mut row);
        }
        last = Some(y);
        row.push((x, words));
    }
    flush(&mut row);
    text
}

/// A ship in which no two figures are the same, so that none can stand under the name of
/// another.
fn plain(page: PageId) -> Stand {
    stand(page).ship(|ship| {
        let r = &mut ship.readouts;
        let flight = r.flight.as_mut().unwrap();
        (flight.speed, flight.heading, flight.g) = (210, 42, Some((12, 64)));
        (flight.altitude, flight.climb, flight.radar_altitude) = (Some(1_250), Some(-18), Some(940));
        (flight.hydrogen_fuel, flight.quantum_fuel) = (Some(88), Some(63));
        flight.boost = Some(Boost { reserve: 77, low: false });
        r.shield_faces = vec![91, 82, 73, 64];
        r.hull = Some(87);
        for (_, warning) in &mut r.warnings {
            *warning = Warning::Nominal;
        }
    })
}

/// Sets one of the lights, which `plain` has all of.
fn light(stand: Stand, name: &str, warning: Warning) -> Stand {
    stand.ship(|ship| crate::samples::light(ship, name, warning))
}

const STATION: &str = "ARC-L1 Wide Forest Station";

const WARNINGS: [Warning; 6] = [
    Warning::Nominal,
    Warning::Off,
    Warning::Minor,
    Warning::MinorFlashing,
    Warning::Major,
    Warning::MajorFlashing,
];

#[test]
fn pages_say_what_the_ship_reports() {
    let mut text = String::from("The words between the keys: rows / and | columns. See says.rs.\n");
    let mut say = |name: String, stand: Stand| {
        writeln!(text, "{name}: {}", rows(&stand, &State::default())).unwrap();
    };
    for page in EVERY_PAGE {
        say(page.0.to_string(), plain(page));
        if ![TRADE, FILTERS, PLANETS, WORK, ORE].contains(&page) {
            let lost = plain(page).ship(|ship| *ship = ShipState::default());
            say(format!("{}, no connection", page.0), lost);
        }
    }
    say("start screen of the second".into(), plain(PageId::INIT).mfd(2, 1));

    // Fly.
    for phase in DRIVES.map(Reading::Is).into_iter().chain([Reading::Unknown, Reading::NotFitted]) {
        let trip = |to: Option<&str>| {
            plain(FLY).ship(|ship| {
                ship.controls.quantum = phase;
                ship.trip_metres = Some(84e9);
                ship.readouts.quantum = Some(Quantum {
                    spool: 71,
                    calibration: 23,
                    destination: to.map(String::from),
                    eta_seconds: Some(125),
                    metres: Some(21e9),
                });
            })
        };
        say(format!("fly, drive {phase:?}, to Hurston"), trip(Some("Hurston")));
        say(format!("fly, drive {phase:?}, nowhere"), trip(None));
        // Too long for the whole sentence, and with the drive warm.
        say(format!("fly, drive {phase:?}, warm, to a station"), trip(Some(STATION)).ship(|ship| {
            ship.readouts.quantum.as_mut().unwrap().spool = 100;
        }));
    }
    let travel = |eta| {
        plain(FLY).ship(|ship| {
            ship.controls.quantum = Reading::Is(QuantumPhase::Traveling);
            ship.readouts.quantum.as_mut().unwrap().eta_seconds = eta;
        })
    };
    say("fly, on a trip, no time".into(), travel(None));
    say("fly, on a trip, 99:59:59".into(), travel(Some(359_999)));
    say("fly, on a trip, 100 hours".into(), travel(Some(360_000)));
    say("fly, on a trip, no end".into(), travel(Some(u32::MAX)));
    for [hydrogen, quantum, boost] in [[24, 63, 77], [9, 63, 77], [88, 24, 77], [88, 9, 77], [88, 63, 0], [31, 31, 1]] {
        say(format!("fly, fuel {hydrogen}, quantum fuel {quantum}, boost {boost}"), plain(FLY).ship(|ship| {
            let flight = ship.readouts.flight.as_mut().unwrap();
            (flight.hydrogen_fuel, flight.quantum_fuel) = (Some(hydrogen), Some(quantum));
            flight.boost = Some(Boost { reserve: boost, low: false });
        }));
    }
    say("fly, boost low".into(), plain(FLY).ship(|ship| {
        ship.readouts.flight.as_mut().unwrap().boost = Some(Boost { reserve: 20, low: true });
    }));

    for mode in MODES {
        let name = mode.map_or("unknown".into(), |mode| format!("{mode:?}"));
        say(format!("seat mode {name}"), plain(FLY_SEAT).ship(|ship| ship.controls.seat_mode = mode));
    }

    // Fight.
    for warning in WARNINGS {
        say(format!("fight, radar {warning:?}"), light(plain(FIGHT), RADAR, warning));
    }
    let missile = light(plain(FIGHT), RADAR, Warning::Major);
    say("fight, radar Major and a missile".into(), light(missile, ALERTS[1], Warning::Minor));
    for hull in [60, 45, 5] {
        say(format!("fight, hull {hull}"), plain(FIGHT).ship(|ship| ship.readouts.hull = Some(hull)));
    }
    say("flight settings, no g".into(), plain(FLIGHT_SETTINGS).ship(|ship| {
        ship.readouts.flight.as_mut().unwrap().g = None;
    }));
    for i in 0..8 {
        let [powered, ready, selected] = [i & 4 != 0, i & 2 != 0, i & 1 != 0];
        say(
            format!("fight, a gun, powered {powered}, ready {ready}, in the group {selected}"),
            plain(FIGHT).ship(|ship| {
                let name = "Gun".into();
                let stores = ship.readouts.stores.as_mut().unwrap();
                stores.guns = vec![Gun { name, powered, ready, selected }];
            }),
        );
    }
    say("fight, 12 guns".into(), plain(FIGHT).ship(|ship| crate::samples::guns(ship, 12)));
    say("fight, no guns".into(), plain(FIGHT).ship(|ship| crate::samples::guns(ship, 0)));

    // Ship.
    for system in ["PWR", "THR", "WPN", "QDRV", "COOL", "SHLD"] {
        for warning in &WARNINGS[1..] {
            say(format!("ship, {system} {warning:?}"), light(plain(SHIP), system, *warning));
        }
    }
    for hull in [60, 45, 5] {
        say(format!("ship, hull {hull}"), plain(SHIP).ship(|ship| ship.readouts.hull = Some(hull)));
    }
    for faces in [vec![40, 0, 82, 91], vec![20, 91, 82, 73], vec![91, 40], vec![73], vec![0], vec![]] {
        say(format!("ship, shields {faces:?}"), plain(SHIP).ship(|ship| {
            ship.readouts.shield_faces = faces.clone();
        }));
    }

    // The alerts, where there is nothing else.
    for alert in ALERTS {
        for warning in WARNINGS {
            let mut stand = light(plain(BLANK), alert, warning);
            // The fuel has no light: it is the level itself.
            if alert == ALERTS[4] {
                let level = match warning {
                    Warning::Minor => 24,
                    Warning::Major => 9,
                    _ => continue,
                };
                stand = stand.ship(|ship| {
                    ship.readouts.flight.as_mut().unwrap().hydrogen_fuel = Some(level);
                });
            }
            say(format!("alert {alert} {warning:?}"), stand);
        }
    }
    say("alert for quantum fuel".into(), plain(BLANK).ship(|ship| {
        ship.readouts.flight.as_mut().unwrap().quantum_fuel = Some(9);
    }));

    // Work.
    use TradeKey::*;
    for mode in [SeatMode::Flight, SeatMode::Mining, SeatMode::Scan, SeatMode::Salvage] {
        say(format!("work, {mode:?}"), Stand::new(WORK, mode));
        say(format!("work, {mode:?}, ore prices hidden"), Stand::new(WORK, mode).prices(|_| (), &[Ores]));
        say(format!("work, {mode:?}, no prices"), Stand::new(WORK, mode).prices(|uex| *uex = UexData::default(), &[]));
    }
    for (name, line) in [("an ore of which nothing is known", 1), ("an ore that several do as well", 8), ("an ore that all do badly", 14)] {
        let keys = vec![Down(Panel::Ore); line];
        say(format!("work, where to refine {name}"), Stand::new(WORK, SeatMode::Mining).prices(|_| (), &keys));
    }
    let unknown = Stand::new(WORK, SeatMode::Mining).prices(|uex| uex.refineries = None, &[]);
    say("work, without the refineries".into(), unknown);
    for it in crate::samples::one_ore() {
        let stand = Stand::new(ORE, SeatMode::Mining).prices(it.prices, &it.keys);
        say(format!("work, one ore, {}", it.name), stand);
    }
    for millis in [0, 1_000, 2_500, 4_900, 5_000] {
        let stand = Stand::new(WORK, SeatMode::Scan).scan(Duration::from_millis(millis));
        say(format!("work, {millis} ms after Scan"), stand);
    }
    say("work, mining while a scan runs".into(), Stand::new(WORK, SeatMode::Mining).scan(Duration::from_secs(1)));

    // Trade.
    let nyx = [System, System, System];
    let last = [&[Down(Panel::Goods); 9][..], &[Expand]].concat();
    for (name, page, keys) in [
        ("trade, to sell in every system", TRADE, vec![]),
        ("trade, to buy in every system", TRADE, vec![Price]),
        ("trade, to sell in Stanton", TRADE, vec![System]),
        ("trade, the next line", TRADE, vec![Down(Panel::Goods)]),
        ("trade, only minerals", TRADE, vec![Mineral]),
        ("trade, no minerals", TRADE, vec![Mineral, Mineral]),
        ("trade, only raw and refined", TRADE, vec![Raw, Refined]),
        ("trade, details", TRADE, last.clone()),
        ("trade, details in Nyx", TRADE, [&nyx[..], &last].concat()),
        ("trade, details of what nobody sells", TRADE, vec![Down(Panel::Goods), Expand]),
        ("trade, details of what nobody in Nyx sells in 32 SCU", TRADE, vec![Expand, System, System, System, Size]),
        ("filters, only illegal", FILTERS, vec![Illegal]),
        ("filters, to buy", FILTERS, vec![Price]),
        ("planets, no system", PLANETS, vec![]),
        ("planets, Pyro", PLANETS, vec![System, System]),
    ] {
        say(name.into(), Stand::new(page, SeatMode::Flight).prices(|_| (), &keys));
    }
    let many = |uex: &mut UexData| {
        for (i, tc) in uex.terminal_commodities.iter_mut().enumerate() {
            tc.prices.scu_sell = ["9999", "10000", "12999", "123456", "1499999"][i % 5].into();
        }
    };
    say("trade, large amounts".into(), stand(TRADE).prices(many, &[]));
    say("trade, details with large amounts".into(), stand(TRADE).prices(many, &last));
    let long = |uex: &mut UexData| {
        for tc in &mut uex.terminal_commodities {
            tc.prices.terminal_name = "Area18 Trade and Development Division".into();
            (tc.prices.status_sell, tc.prices.scu_sell) = (6, "123456".into());
        }
    };
    for (name, keys) in [
        ("trade, long places in every system", vec![]),
        ("trade, long places in Stanton", vec![System]),
        ("trade, details of long places in Stanton", vec![System, Expand]),
    ] {
        say(name.into(), stand(TRADE).prices(long, &keys));
    }
    // Only for sale, and nothing of it in Nyx.
    let unwanted = |uex: &mut UexData| {
        uex.terminal_commodities.retain(|tc| {
            tc.terminal.as_ref().is_some_and(|terminal| terminal.star_system_name != "Nyx")
        });
        uex.terminal_commodities.iter_mut().for_each(|tc| tc.prices.price_sell = "0".into());
    };
    for (name, keys) in [
        ("trade, details of what nobody buys", vec![Price, Expand]),
        ("trade, details of what nobody trades in Nyx", [&[Price, Expand], &nyx[..]].concat()),
    ] {
        say(name.into(), stand(TRADE).prices(unwanted, &keys));
    }
    let failures = [
        Failure::NoConnection,
        Failure::KeyRejected,
        Failure::Blocked,
        Failure::RateLimited,
        Failure::UexError,
    ];
    let states = [UexStatus::Loading, UexStatus::NoKey];
    for status in states.into_iter().chain(failures.map(UexStatus::Failed)) {
        let none = |uex: &mut UexData| *uex = UexData { status, ..UexData::default() };
        say(format!("trade, no prices, {status:?}"), stand(TRADE).prices(none, &[]));
        let old = |uex: &mut UexData| uex.status = status;
        say(format!("filters, old prices, {status:?}"), stand(FILTERS).prices(old, &[Illegal]));
    }

    // On foot.
    let mut foot = |name: &str, change: fn(&mut Player)| {
        say(format!("on foot, {name}"), plain(ON_FOOT).ship(|ship| {
            change(ship.readouts.player.as_mut().unwrap());
        }));
    };
    foot("health low", |p| p.health = Some(40));
    foot("health critical", |p| p.health = Some(10));
    foot("oxygen low", |p| p.oxygen = Some(40));
    foot("food and water at the levels where health is low", |p| (p.food, p.water) = (Some(40), Some(26)));
    foot("food low, water critical", |p| (p.food, p.water) = (Some(20), Some(3)));
    foot("bad air, a crime", |p| (p.breathable, p.crime_stat) = (Some(false), Some(3)));
    foot("no law", |p| p.place = Some(crate::ship::Place { law: None, armistice: false }));
    foot("a law not known", |p| {
        p.place = Some(crate::ship::Place { law: Some("".into()), armistice: false });
    });
    foot("nothing but health", |p| {
        *p = Player {
            health: Some(92),
            oxygen: None,
            food: None,
            water: None,
            breathable: None,
            crime_stat: None,
            place: None,
        };
    });

    // Set up: the button that is down.
    for slot in (0..20).filter(|slot| keys(&stand(SET_UP).seen(), &State::default()).get(*slot).is_some()) {
        if !(5..10).contains(&slot) {
            say(format!("set up, {} down", place(slot)), stand(SET_UP).down(slot));
        }
    }

    // The holds.
    let holds: [(u8, PageId, GameAction); 8] = [
        (11, SHIP, EJECT),
        (10, SHIP, SELF_DESTRUCT),
        (15, SHIP, LEAVE_SEAT),
        (0, SHIP, ENGINE_POWER),
        (1, SHIP, SHIELD_POWER),
        (2, SHIP, WEAPON_POWER),
        (3, SHIP, ALL_POWER),
        (11, WORK, JETTISON_VOLATILE),
    ];
    for (slot, page, action) in holds {
        let held = |millis| plain(page).hold(slot, action, Duration::from_millis(millis));
        say(format!("{} held for 0.7 s", action.name), held(700));
        say(format!("{} held to the end", action.name), held(1_600));
        for outcome in EVERY_OUTCOME {
            let ended = held(1_600).ended(outcome, Duration::from_millis(100));
            say(format!("{} {outcome:?}", action.name), ended);
        }
    }
    let close = |millis| plain(ALL_PAGES).hold_to_close(4, Duration::from_millis(millis));
    say("close app held for 0.7 s".into(), close(700));
    say("close app held to the end".into(), close(1_600));
    say("close app let go".into(), close(700).ended(Outcome::Cancelled, Duration::from_millis(50)));

    check("pages.txt", &text, include_str!("pages.txt"));
}

// ---------------------------------------------------------------------------
// What is drawn between them.
// ---------------------------------------------------------------------------

/// The colour as the look calls it.
fn name_of(color: Rgb) -> &'static str {
    let l = &NIGHT;
    let names = [
        (l.field, "field"),
        (l.plate, "plate"),
        (l.tide, "tide"),
        (l.tab, "tab"),
        (l.dim, "dim"),
        (l.mid, "mid"),
        (l.ink, "ink"),
        (l.on_tab, "white"),
        (l.quiet, "quiet"),
        (l.live, "live"),
        (l.warn, "warn"),
        (l.bad, "bad"),
        (l.bad_dim, "bad_dim"),
        (l.danger, "danger"),
    ];
    names.into_iter().find(|(known, _)| *known == color).map_or("another colour", |(_, name)| name)
}

/// The box, its colour, and for a path what is seen of it.
fn shape(shape: &Shape) -> Option<String> {
    let area = |[x, y, w, h]: [f32; 4]| format!("{w:.0}x{h:.0} at {x:.0},{y:.0}");
    Some(match shape {
        Shape::Text { .. } => return None,
        Shape::Symbol { .. } => unreachable!("only Classic has these"),
        Shape::Rect { x, y, w, h, fill, line, .. } => {
            let fill = fill.map_or("hollow", name_of);
            let line = line.map(|(_, color)| format!(", edge {}", name_of(color)));
            format!("{fill} {}{}", area([*x, *y, *w, *h]), line.unwrap_or_default())
        }
        Shape::Path { d, fill, line, clip } => {
            let color = fill.or(line.map(|line| line.color)).map_or("hollow", name_of);
            // An arc is told by its end.
            let end = d.iter().rev().find_map(|seg| match seg {
                Seg::Arc { x, y, .. } => Some(format!(" to {x:.0},{y:.0}")),
                _ => None,
            });
            let clip = clip.map(|clip| format!(" in {}", area(clip)));
            format!("{color} path{}{}", end.unwrap_or_default(), clip.unwrap_or_default())
        }
    })
}

/// All that is no word and belongs to no key.
fn drawn_between(stand: &Stand, my: &State) -> String {
    let seen = stand.seen();
    let sides = draw::sides(&seen);
    let look = if seen.page == CurrentPage::Registered(BLANK) { &DARK } else { &NIGHT };
    let mut pen = Pen::new(look, look.ground, seen.now);
    for (slot, key) in keys(&seen, my).iter() {
        let len = if slot < 5 { sides[0] } else { sides[1] };
        label::label(&mut pen, slot, key, len, holds::finger(&seen, slot, key));
    }
    let of_keys = pen.picture.shapes;
    let picture = draw(&seen, my);
    let shapes = picture.shapes.iter().filter(|shape| !of_keys.contains(shape));
    let shapes = shapes.filter_map(shape).map(|shape| format!("\n  {shape}"));
    format!("keys {:.0} and {:.0} long{}", sides[0], sides[1], shapes.collect::<String>())
}

/// The bars, the ship, the shields, the discs, the wells and the places of the alerts. A
/// bar that is wrong is as bad as a wrong word.
#[test]
fn shapes_show_what_the_ship_reports() {
    let mut text = String::from("What is drawn between the keys, from back to front. See says.rs.\n");
    let mut say = |name: &str, stand: Stand| {
        writeln!(text, "\n{name}: {}", drawn_between(&stand, &State::default())).unwrap();
    };
    let trip = |phase, spool, calibration, metres| {
        plain(FLY).ship(|ship| {
            ship.controls.quantum = Reading::Is(phase);
            ship.trip_metres = Some(80e9);
            let trip = ship.readouts.quantum.as_mut().unwrap();
            (trip.spool, trip.calibration, trip.metres) = (spool, calibration, Some(metres));
        })
    };
    say("fly", plain(FLY));
    say("fly, spool 40", trip(QuantumPhase::Spooling, 40, 0, 0.0));
    say("fly, spool 100, calibration 60", trip(QuantumPhase::Calibrating, 100, 60, 0.0));
    say("fly, ready", trip(QuantumPhase::Ready, 100, 100, 0.0));
    say("fly, a quarter of the way", trip(QuantumPhase::Traveling, 100, 100, 60e9));
    say("fly, fuel 24, quantum fuel 9, boost 0", plain(FLY).ship(|ship| {
        let flight = ship.readouts.flight.as_mut().unwrap();
        (flight.hydrogen_fuel, flight.quantum_fuel) = (Some(24), Some(9));
        flight.boost = Some(Boost { reserve: 0, low: true });
    }));
    say("flight settings", plain(FLIGHT_SETTINGS));
    say("seat mode", plain(FLY_SEAT));

    for (page, name) in [(SHIP, "ship"), (FIGHT, "fight")] {
        let hurt = |hull, faces: &[u8]| {
            plain(page).ship(|ship| {
                ship.readouts.hull = Some(hull);
                ship.readouts.shield_faces = faces.to_vec();
            })
        };
        say(name, plain(page));
        say(&format!("{name}, hull 45, shields 20, 0, 40, 100"), hurt(45, &[20, 0, 40, 100]));
        say(&format!("{name}, hull 20, shields 70, 30"), hurt(20, &[70, 30]));
        say(&format!("{name}, hull 100, shield 25"), hurt(100, &[25]));
        say(&format!("{name}, hull 0, shield 0"), hurt(0, &[0]));
    }
    say("fight, radar Off", light(plain(FIGHT), RADAR, Warning::Off));
    say("fight, 12 guns", plain(FIGHT).ship(|ship| crate::samples::guns(ship, 12)));
    // One of each, all of them lit and then all dark.
    let faults = || {
        let kinds = [
            ("PWR", Warning::Major),
            ("THR", Warning::MajorFlashing),
            ("WPN", Warning::Off),
            ("COOL", Warning::Minor),
        ];
        let stand = plain(SHIP).ship(|ship| {
            ship.readouts.flight.as_mut().unwrap().hydrogen_fuel = Some(9);
        });
        let stand = kinds.into_iter().fold(stand, |stand, (name, kind)| light(stand, name, kind));
        let alerts = [Warning::Major, Warning::MajorFlashing, Warning::MajorFlashing, Warning::Major];
        ALERTS.into_iter().zip(alerts).fold(stand, |stand, (name, kind)| light(stand, name, kind))
    };
    say("ship, faults and serious alerts, lit", faults());
    let mut dark = faults();
    dark.now += Duration::from_millis(600);
    say("ship, faults and serious alerts, dark", dark);
    let mut small = plain(BLANK).ship(|ship| {
        ship.readouts.flight.as_mut().unwrap().hydrogen_fuel = Some(24);
    });
    for (name, kind) in ALERTS.into_iter().zip([Warning::Minor, Warning::Minor, Warning::Minor, Warning::MinorFlashing]) {
        small = light(small, name, kind);
    }
    small.now += Duration::from_millis(600);
    say("small alerts never flash", small);

    say("on foot", plain(ON_FOOT));
    say("on foot, health 40, oxygen 40, food 20, water 3", plain(ON_FOOT).ship(|ship| {
        let player = ship.readouts.player.as_mut().unwrap();
        (player.health, player.oxygen) = (Some(40), Some(40));
        (player.food, player.water) = (Some(20), Some(3));
    }));
    say("on foot, health 10", plain(ON_FOOT).ship(|ship| {
        ship.readouts.player.as_mut().unwrap().health = Some(10);
    }));

    for mode in [SeatMode::Flight, SeatMode::Mining, SeatMode::Salvage] {
        say(&format!("work, {mode:?}"), Stand::new(WORK, mode));
    }
    say("work, half of a scan", Stand::new(WORK, SeatMode::Scan).scan(SCAN_HOLD / 2));
    say("trade", stand(TRADE));
    say("trade, the third line", stand(TRADE).prices(|_| (), &[TradeKey::Down(Panel::Goods); 2]));
    say("trade, details", stand(TRADE).prices(|_| (), &[TradeKey::Expand]));
    say("set up, L1 down", stand(SET_UP).down(0));
    say("all pages, no connection", stand(ALL_PAGES).ship(|ship| *ship = ShipState::default()));

    // Of the time that the hold takes. It isn't over a moment before the end.
    let held = |slot, action: GameAction, part: f64| {
        let Press::Confirm { hold, .. } = action.press else { panic!("it is held") };
        plain(SHIP).hold(slot, action, (hold + CONFIRM_SETTLE).mul_f64(part))
    };
    say("engines off, half", held(0, ENGINE_POWER, 0.5));
    say("eject, half", held(11, EJECT, 0.5));
    say("eject, almost", held(11, EJECT, 0.99));
    say("eject, refused", held(11, EJECT, 1.0).ended(Outcome::Refused, Duration::ZERO));
    say("eject, accepted", held(11, EJECT, 1.0).ended(Outcome::Accepted, Duration::ZERO));

    check("shapes.txt", &text, include_str!("shapes.txt"));
}
