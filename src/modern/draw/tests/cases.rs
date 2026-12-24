//! Every page with the longest, lowest, highest and missing values, much of which no
//! board shows.

use std::time::Duration;

use crate::actions::{JETTISON_VOLATILE, SHIELD_POWER};
use crate::f16::PageId;
use crate::f16::star_citizen as sc;
use crate::input::{Held, HoldPrompt, HoldStage};
use crate::ship::{
    Boost, Contract, Deploy, Flight, Gun, MasterMode, Place, Player, Quantum, QuantumPhase,
    Reading, SeatMode, ShipState, Stores, Tool, Warning,
};
use crate::stand::Stand;
use crate::telemetry::Outcome;
use crate::trade::{Panel, TradeKey};
use crate::uex::{Failure, UexData, UexStatus};

pub const PAGES: [PageId; 21] = [
    PageId::INIT,
    PageId::ROOT,
    PageId::GAMES,
    PageId::SYS,
    PageId::TEST,
    PageId::EMPTY,
    sc::PG_ROOT,
    sc::PG_NAV_OPS,
    sc::PG_FLIGHT_CONTROLS,
    sc::PG_SEAT_MODE,
    sc::PG_WEAPON_OPS,
    sc::PG_WEAPON_SEAT_MODE,
    sc::PG_SHIP_OPS,
    sc::PG_UTIL_OPS,
    sc::PG_UTIL_ORE,
    sc::PG_UTIL_SEAT_MODE,
    sc::PG_COMMODITY,
    sc::PG_COMMODITY_CONTROL,
    sc::PG_COMMODITY_PLANETS,
    sc::PG_PLAYER_OPS,
    sc::PG_BINDS,
];

const MODES: [Option<SeatMode>; 11] = [
    None,
    Some(SeatMode::Inactive),
    Some(SeatMode::Flight),
    Some(SeatMode::Guns),
    Some(SeatMode::Turret),
    Some(SeatMode::Missile),
    Some(SeatMode::Scan),
    Some(SeatMode::Mining),
    Some(SeatMode::Quantum),
    Some(SeatMode::Refuel),
    Some(SeatMode::Salvage),
];
const PHASES: [Reading<QuantumPhase>; 11] = [
    Reading::Unknown,
    Reading::NotFitted,
    Reading::Is(QuantumPhase::Off),
    Reading::Is(QuantumPhase::Standby),
    Reading::Is(QuantumPhase::Spooling),
    Reading::Is(QuantumPhase::Spooled),
    Reading::Is(QuantumPhase::Calibrating),
    Reading::Is(QuantumPhase::Ready),
    Reading::Is(QuantumPhase::Aligning),
    Reading::Is(QuantumPhase::Traveling),
    Reading::Is(QuantumPhase::Cooldown),
];
const LEVELS: [Warning; 6] = [
    Warning::Nominal,
    Warning::Off,
    Warning::Minor,
    Warning::MinorFlashing,
    Warning::Major,
    Warning::MajorFlashing,
];

/// Every switch of the ship in one state.
pub fn switches(ship: &mut ShipState, it: Reading<bool>, part: Reading<Deploy>) {
    let c = &mut ship.controls;
    (c.gear, c.vtol, c.wings) = (part, part, part);
    for switch in [
        &mut c.lights,
        &mut c.doors_open,
        &mut c.doors_locked,
        &mut c.engines,
        &mut c.shields,
        &mut c.weapons,
        &mut c.all_power,
        &mut c.coupled,
        &mut c.esp,
        &mut c.gravity_compensation,
        &mut c.g_safe,
        &mut c.cruise,
        &mut c.speed_limiter,
        &mut c.proximity_assist,
        &mut c.stability,
        &mut c.wind_compensation,
        &mut c.command_behaviour,
        &mut c.light_amplification,
        &mut c.gimbals_locked,
        &mut c.lag_pips,
        &mut c.single_pips,
        &mut c.precision_lines,
        &mut c.staggered_fire,
    ] {
        *switch = it;
    }
}

/// All five alerts. FUEL comes from the fuel.
fn alarm(ship: &mut ShipState, level: Warning, fuel: u8) {
    for (name, warning) in &mut ship.readouts.warnings {
        if ["PROX", "MISL", "HIT", "SHLD"].contains(name) {
            *warning = level;
        }
    }
    let flight = ship.readouts.flight.get_or_insert_default();
    flight.hydrogen_fuel = Some(fuel);
}

type Change = Box<dyn Fn(&mut ShipState)>;

/// The switches in every state, which concerns every page.
fn controls() -> Vec<(String, Change)> {
    let mut cases: Vec<(String, Change)> = Vec::new();
    for (name, it, part) in [
        ("unknown", Reading::Unknown, Reading::Unknown),
        ("not fitted", Reading::NotFitted, Reading::NotFitted),
        ("on", Reading::Is(true), Reading::Is(Deploy::Deployed)),
        ("off", Reading::Is(false), Reading::Is(Deploy::Retracted)),
        ("moving", Reading::Is(true), Reading::Is(Deploy::Moving)),
    ] {
        for (master, mode) in [
            (Reading::Unknown, None),
            (Reading::NotFitted, Some(SeatMode::Flight)),
            (Reading::Is(MasterMode::Stealth), Some(SeatMode::Refuel)),
            (Reading::Is(MasterMode::Smp), Some(SeatMode::Turret)),
        ] {
            let change = move |ship: &mut ShipState| {
                switches(ship, it, part);
                (ship.controls.master_mode, ship.controls.seat_mode) = (master, mode);
            };
            cases.push((format!("all {name}, {mode:?}"), Box::new(change)));
        }
    }
    for mode in MODES {
        for tool in [Tool::Mining, Tool::Salvage] {
            for scanning in [false, true] {
                let change = move |ship: &mut ShipState| {
                    let c = &mut ship.controls;
                    (c.seat_mode, c.last_tool, c.was_scanning) = (mode, tool, scanning);
                };
                cases.push((format!("{mode:?} after {tool:?} {scanning}"), Box::new(change)));
            }
        }
    }
    cases.push(("no data".into(), Box::new(|ship| *ship = ShipState::default())));
    cases
}

const FAR: &str = "ARC-L1 Wide Forest Station and Freight Terminal";

fn flights() -> Vec<(String, Change)> {
    let mut cases: Vec<(String, Change)> = Vec::new();
    // Speed, altitude, climb and what lies below.
    let heights = [
        (0, None, None, None),
        (-1_234, Some(-2_345), Some(-1_240), Some(-9)),
        (9_999, Some(9_999), Some(9_999), Some(9_999)),
        (283_000_000, None, None, Some(99_000)),
        (-999_999, Some(1_234_567), Some(12_000), Some(0)),
        (1_200, Some(-99_999), Some(-9_999), None),
        (210, Some(8_240), Some(12), Some(1_310)),
    ];
    let trips = [
        None,
        Some((None, None, None)),
        Some((Some("Hurston"), Some(59), Some(42e9))),
        Some((Some(FAR), Some(360_000), Some(999.9e9))),
        Some((Some(""), Some(7_534), Some(0.0))),
    ];
    for phase in PHASES {
        for (i, (speed, altitude, climb, radar_altitude)) in heights.into_iter().enumerate() {
            for (k, trip) in trips.into_iter().enumerate() {
                let change = move |ship: &mut ShipState| {
                    ship.controls.quantum = phase;
                    let quantum = [SeatMode::Flight, SeatMode::Quantum][(i + k) % 2];
                    ship.controls.seat_mode = Some(quantum);
                    let flight = Flight {
                        speed,
                        altitude,
                        climb,
                        radar_altitude,
                        heading: (i * 53 + k * 17) as u16 % 360,
                        hydrogen_fuel: Some(100),
                        quantum_fuel: Some(100),
                        boost: Some(Boost { reserve: 100, low: false }),
                        g: Some((-124, 999)),
                    };
                    ship.readouts.flight = Some(flight);
                    ship.readouts.quantum = trip.map(|(to, eta_seconds, metres)| Quantum {
                        spool: 100,
                        calibration: 100,
                        destination: to.map(Into::into),
                        eta_seconds,
                        metres,
                    });
                };
                cases.push((format!("{phase:?}, {speed} m/s, trip {k}"), Box::new(change)));
            }
        }
    }
    for heading in 0..360 {
        for ground in [None, Some(1_310)] {
            let change = move |ship: &mut ShipState| {
                ship.controls.quantum = Reading::Is(QuantumPhase::Standby);
                let flight = ship.readouts.flight.as_mut().unwrap();
                (flight.heading, flight.radar_altitude) = (heading, ground);
                flight.altitude = Some(8_240);
            };
            cases.push((format!("heading {heading}"), Box::new(change)));
        }
    }
    for (hydrogen, quantum, reserve) in
        [(Some(100), Some(15), 0), (Some(30), Some(1), 9), (Some(0), None, 100), (None, None, 1)]
    {
        let change = move |ship: &mut ShipState| {
            let flight = ship.readouts.flight.as_mut().unwrap();
            (flight.hydrogen_fuel, flight.quantum_fuel) = (hydrogen, quantum);
            flight.boost = Some(Boost { reserve, low: reserve < 10 });
        };
        cases.push((format!("fuel {hydrogen:?} {quantum:?}"), Box::new(change)));
    }
    let no_flight = |ship: &mut ShipState| ship.readouts.flight = None;
    cases.push(("no flight".into(), Box::new(no_flight)));
    cases
}

fn fights() -> Vec<(String, Change)> {
    let names = [
        "CF-337 Panther Repeater",
        "M6A Laser Cannon",
        "Yellowjacket GT-210 Gatling",
        "BRVS Repeater",
        "Deadbolt III Cannon Long Barrel Edition",
        "Scattergun",
    ];
    let hits = [
        (Some(100), Some(100)),
        (Some(0), Some(0)),
        (Some(25), Some(50)),
        (None, Some(100)),
        (None, Some(18)),
        (Some(7), None),
        (None, None),
    ];
    let mut cases: Vec<(String, Change)> = Vec::new();
    for count in 0..=16 {
        for (i, (shields, hull)) in hits.into_iter().enumerate() {
            let radar = LEVELS[(count + i) % LEVELS.len()];
            let change = move |ship: &mut ShipState| {
                let gun = |k: usize| Gun {
                    name: names[(k + count) % names.len()].into(),
                    selected: k % 3 < 2,
                    powered: k % 5 != 3,
                    ready: k % 4 != 2,
                };
                let readouts = &mut ship.readouts;
                (readouts.shield_level, readouts.hull) = (shields, hull);
                for light in readouts.warnings.iter_mut().filter(|(name, _)| *name == "RADR") {
                    light.1 = radar;
                }
                readouts.stores = Some(Stores {
                    group: ["Group 1", "Missile Group 12", ""][count % 3].into(),
                    guns: (0..count).map(gun).collect(),
                    decoys: [Some(0), Some(24), Some(9_999), None][count % 4],
                    noise: [Some(100), None, Some(0)][count % 3],
                });
            };
            let name = format!("{count} guns, shields {shields:?}, hull {hull:?}, {radar:?}");
            cases.push((name, Box::new(change)));
        }
    }
    let unarmed = |ship: &mut ShipState| ship.readouts.stores = None;
    cases.push(("no stores".into(), Box::new(unarmed)));
    cases
}

fn damages() -> Vec<(String, Change)> {
    let mut cases: Vec<(String, Change)> = Vec::new();
    for percent in [0, 1, 25, 50, 100] {
        for faces in [4, 2, 1, 0, 3, 6] {
            for level in LEVELS {
                let change = move |ship: &mut ShipState| {
                    ship.readouts.shield_faces = vec![percent; faces];
                    ship.readouts.hull = Some(percent);
                    for light in &mut ship.readouts.warnings {
                        light.1 = level;
                    }
                };
                let name = format!("{faces} shields at {percent}, lights {level:?}");
                cases.push((name, Box::new(change)));
            }
        }
    }
    let gone = |ship: &mut ShipState| {
        let readouts = &mut ship.readouts;
        (readouts.hull, readouts.shield_faces) = (None, Vec::new());
        readouts.warnings.clear();
    };
    cases.push(("no hull, shields or lights".into(), Box::new(gone)));
    cases
}

fn walks() -> Vec<(String, Change)> {
    let mut cases: Vec<(String, Change)> = Vec::new();
    let laws = [
        None,
        Some(Place { law: None, armistice: false }),
        Some(Place { law: Some(String::new()), armistice: true }),
        Some(Place { law: Some("United Empire of Earth Advocacy".into()), armistice: true }),
    ];
    let titles = [
        None,
        Some(("Haul", None)),
        Some(("Bounty: Very High Risk Target wanted for three murders", Some(359_999))),
        Some(("Xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx", Some(0))),
        Some(("", Some(u32::MAX))),
    ];
    for (i, percent) in
        [Some(0), Some(9), Some(10), Some(25), Some(50), Some(100), None].into_iter().enumerate()
    {
        for (k, place) in laws.iter().cloned().enumerate() {
            for title in titles {
                let name = format!("at {percent:?}, {place:?}, {title:?}");
                let place = place.clone();
                let change = move |ship: &mut ShipState| {
                    let player = Player {
                        health: percent,
                        oxygen: percent,
                        food: percent,
                        water: percent,
                        breathable: [Some(true), Some(false), None][(i + k) % 3],
                        crime_stat: [Some(0), None, Some(5)][k % 3],
                        place: place.clone(),
                    };
                    ship.readouts.player = Some(player);
                    ship.readouts.contract = title.map(|(title, seconds_left)| Contract {
                        title: title.into(),
                        seconds_left,
                    });
                };
                cases.push((name, Box::new(change)));
            }
        }
    }
    let gone = |ship: &mut ShipState| ship.readouts.player = None;
    cases.push(("no player".into(), Box::new(gone)));
    cases
}

/// The longest names with the highest prices and amounts.
fn costly(uex: &mut UexData) {
    let long = ["Re-Authorizer Cryptokey (Recalled) of Everything", "Construction Materials"];
    let prices = ["34567890000", "99999999", "12345678", "1"];
    for (i, row) in uex.terminal_commodities.iter_mut().enumerate() {
        row.prices.price_sell = prices[i / 7 % prices.len()].into();
        if row.prices.price_buy != "0" {
            row.prices.price_buy = prices[i / 5 % prices.len()].into();
        }
        (row.prices.scu_buy, row.prices.scu_sell) = ("99999".into(), "1234567".into());
        if i % 3 == 0 {
            row.prices.commodity_name = format!("{} {}", long[i % 2], i / 40);
            row.commodity.name = row.prices.commodity_name.clone();
        }
        row.prices.terminal_name = "Area18 Trade and Development Division".into();
        if let Some(terminal) = &mut row.terminal {
            terminal.name = row.prices.terminal_name.clone();
        }
    }
}

type Prices = fn(&mut UexData);

fn markets() -> Vec<(String, Prices, Vec<TradeKey>)> {
    use TradeKey::*;
    let prices: [(&str, Prices); 13] = [
        ("samples", |_| ()),
        ("costly", costly),
        // Each can only be sold, or only be bought.
        ("one way", |uex| {
            costly(uex);
            for row in &mut uex.terminal_commodities {
                let prices = &mut row.prices;
                let only_sold = row.commodity.name.len() % 2 == 0;
                *if only_sold { &mut prices.price_sell } else { &mut prices.price_buy } = "0".into();
            }
        }),
        ("long ways", crate::samples::long_ways),
        ("no refineries", |uex| uex.refineries = None),
        ("nothing refined", |uex| uex.refineries = Some(Default::default())),
        ("loading", |uex| *uex = UexData::default()),
        ("no key", |uex| {
            *uex = UexData { status: UexStatus::NoKey, ..Default::default() };
        }),
        ("rejected", |uex| {
            let status = UexStatus::Failed(Failure::KeyRejected);
            *uex = UexData { status, ..Default::default() };
        }),
        ("old, no connection", |uex| {
            uex.status = UexStatus::Failed(Failure::NoConnection);
            uex.fetched = uex.fetched.map(|at| at - Duration::from_secs(47 * 3600));
        }),
        ("old, rejected", |uex| uex.status = UexStatus::Failed(Failure::KeyRejected)),
        ("old, limited", |uex| {
            uex.status = UexStatus::Failed(Failure::RateLimited);
            uex.fetched = uex.fetched.map(|at| at - Duration::from_secs(59 * 60));
        }),
        ("costly, error", |uex| {
            costly(uex);
            uex.status = UexStatus::Failed(Failure::UexError);
        }),
    ];
    let all = [Mineral, Refined, Refined, Raw, Raw, Harvest, Harvest, Illegal, Illegal, Buyable];
    let keys: [(&str, Vec<TradeKey>); 18] = [
        ("", vec![]),
        ("sorted by buying", vec![Price]),
        // Beside SCU.
        ("line 4", vec![Down(Panel::Goods); 3]),
        ("line 5", vec![Down(Panel::Goods); 4]),
        ("line 20", vec![Down(Panel::Goods); 20]),
        ("ores hidden", vec![Ores]),
        ("ore line 9", vec![Down(Panel::Ore); 8]),
        ("ore line 16", vec![Down(Panel::Ore); 16]),
        ("detail", vec![Expand]),
        ("detail, buying", vec![Price, Expand]),
        ("detail, line 2", vec![Down(Panel::Goods), Expand]),
        ("detail, line 12", [vec![Down(Panel::Goods); 12], vec![Expand]].concat()),
        ("detail, Nyx, 1 SCU", [vec![Expand, System, System, System], vec![Size; 7]].concat()),
        ("Stanton without two", vec![System, Place(0), Place(0), Place(3), Place(3)]),
        ("Pyro, some", vec![System, System, Place(0), Place(1), Place(1), Raw, Raw]),
        ("Pyro, all but one", vec![System, System, Place(5), Place(5), Size, Illegal, Raw]),
        ("nothing fits", all.to_vec()),
        ("nothing fits in Nyx", [vec![System, System, System, Place(0)], all.to_vec()].concat()),
    ];
    let mut cases = Vec::new();
    for (name, prices) in prices {
        for (pressed, keys) in &keys {
            cases.push((format!("{name}, {pressed}"), prices, keys.clone()));
        }
    }
    cases
}

/// Goes through all of them with one page after another. Each comes as it is, with the
/// alerts, and with every button down.
pub fn every_case(mut check: impl FnMut(&str, &Stand)) {
    for page in PAGES {
        let mut stand = Stand::new(page, SeatMode::Flight);
        let fresh = stand.ship.clone();
        let mut changes: Vec<(String, Change)> = vec![("as it is".into(), Box::new(|_| ()))];
        changes.extend(controls());
        changes.extend(match page {
            sc::PG_NAV_OPS | sc::PG_FLIGHT_CONTROLS => flights(),
            sc::PG_WEAPON_OPS => fights(),
            sc::PG_SHIP_OPS => damages(),
            sc::PG_PLAYER_OPS => walks(),
            _ => Vec::new(),
        });
        for (i, (name, change)) in changes.iter().enumerate() {
            let name = format!("{}: {name}", page.0);
            stand.ship = fresh.clone();
            change(&mut stand.ship);
            check(&name, &stand);
            // Not all of them for each heading.
            if i % 7 < 3 {
                let level = LEVELS[2 + i % 4];
                alarm(&mut stand.ship, level, [30, 15, 0][i % 3]);
                check(&format!("{name}, alerts"), &stand);
                for slot in 0..20 {
                    stand.held.press(slot, stand.page, false);
                }
                check(&format!("{name}, alerts, buttons down"), &stand);
                stand.held = Held::default();
            }
        }
    }
    for page in [
        sc::PG_COMMODITY,
        sc::PG_COMMODITY_CONTROL,
        sc::PG_COMMODITY_PLANETS,
        sc::PG_UTIL_OPS,
        sc::PG_UTIL_ORE,
    ] {
        let mut stand = Stand::new(page, SeatMode::Mining);
        for (name, prices, keys) in markets() {
            stand = stand.prices(prices, &keys);
            check(&format!("{}: {name}", page.0), &stand);
        }
        // With every button down, and the alerts on.
        stand.ship.readouts.warnings.iter_mut().for_each(|it| it.1 = Warning::MajorFlashing);
        for slot in 0..20 {
            stand.held.press(slot, stand.page, false);
        }
        for (name, prices, keys) in markets() {
            stand = stand.prices(prices, &keys);
            check(&format!("{}: {name}, alerts, buttons down", page.0), &stand);
        }
    }
    for it in crate::samples::one_ore() {
        let mut stand = Stand::new(sc::PG_UTIL_ORE, SeatMode::Mining).prices(it.prices, &it.keys);
        check(it.name, &stand);
        alarm(&mut stand.ship, Warning::MajorFlashing, 0);
        for slot in 0..20 {
            stand.held.press(slot, stand.page, false);
        }
        check(&format!("{}, alerts, buttons down", it.name), &stand);
    }
    // A hold that was begun elsewhere stays in the centre of the next page.
    for page in PAGES {
        for (action, title) in [(JETTISON_VOLATILE, "jettison"), (SHIELD_POWER, "shields")] {
            let mut stand = Stand::new(page, SeatMode::Mining);
            alarm(&mut stand.ship, Warning::Major, 0);
            stand = stand.hold(9, action, Duration::from_millis(900));
            let prompt = stand.held.prompt.expect("it has just begun");
            let ended = |outcome| HoldStage::Ended { at: stand.now, outcome };
            for stage in [
                HoldStage::Holding,
                HoldStage::Due { at: stand.now },
                HoldStage::Due { at: prompt.since + prompt.hold },
                ended(Outcome::Accepted),
                ended(Outcome::NotConnected),
                ended(Outcome::NoAnswer),
            ] {
                stand.held.prompt = Some(HoldPrompt { stage, ..prompt });
                check(&format!("{}: {title}, {stage:?}", page.0), &stand);
            }
        }
    }
    // Other numbers of MFDs, and no key for the design.
    for page in PAGES {
        for (mfd, in_use) in [(1, 1), (2, 2), (3, 3), (12, 12)] {
            let mut stand = Stand::new(page, SeatMode::Flight).mfd(mfd, in_use);
            stand.design_key = in_use != 1;
            check(&format!("{}: MFD {mfd} of {in_use}", page.0), &stand);
        }
    }
}
