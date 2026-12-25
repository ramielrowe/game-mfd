//! A ship, a player and prices to draw. All of the figures are made up, and so is
//! what is sold where.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use game_mfd::ship::{
    Boost, Contract, Controls, Deploy, Flight, Gun, MasterMode, Place, Player, Quantum,
    QuantumPhase, Reading, Readouts, SeatMode, ShipState, Stores, Warning,
};
use game_mfd::trade::{Panel, TradeKey};
use game_mfd::uex::{
    Commodity, CommodityPricesAll, Failure, Refineries, Terminal, TerminalCommodity, UexData, UexStatus,
};

/// A ship in good order, with everything reported and the pilot in `mode`.
pub fn ship(mode: SeatMode) -> ShipState {
    let quantum = mode == SeatMode::Quantum;
    let (on, off) = (Reading::Is(true), Reading::Is(false));
    let gun = |name: &str, selected| Gun { name: name.into(), powered: true, ready: true, selected };
    ShipState {
        linked: true,
        trip_metres: None,
        controls: Controls {
            gear: Reading::Is(Deploy::Retracted),
            vtol: Reading::Is(Deploy::Retracted),
            // The game doesn't report these.
            wings: Reading::Unknown,
            lights: on,
            doors_open: off,
            doors_locked: on,
            engines: on,
            shields: on,
            weapons: on,
            all_power: on,
            seat_mode: Some(mode),
            master_mode: Reading::Is(if quantum { MasterMode::Nav } else { MasterMode::Scm }),
            quantum: Reading::Is(if quantum { QuantumPhase::Ready } else { QuantumPhase::Standby }),
            coupled: on,
            esp: on,
            gravity_compensation: on,
            g_safe: on,
            cruise: off,
            speed_limiter: off,
            proximity_assist: off,
            stability: on,
            wind_compensation: on,
            command_behaviour: off,
            light_amplification: off,
            gimbals_locked: off,
            lag_pips: off,
            single_pips: off,
            precision_lines: on,
            staggered_fire: on,
            ..Default::default()
        },
        readouts: Readouts {
            flight: Some(Flight {
                speed: 210,
                boost: Some(Boost { reserve: 100, low: false }),
                heading: 42,
                hydrogen_fuel: Some(88),
                quantum_fuel: Some(63),
                g: Some((12, 64)),
                ..Default::default()
            }),
            quantum: Some(Quantum {
                spool: 100,
                calibration: 100,
                destination: Some("Hurston".into()),
                eta_seconds: Some(125),
                metres: Some(42e9),
            }),
            warnings: ["PWR", "THR", "WPN", "SHLD", "COOL", "QDRV", "RADR", "PROX", "HIT", "MISL"]
                .map(|name| (name, if name == "COOL" { Warning::Minor } else { Warning::Nominal }))
                .to_vec(),
            shield_faces: vec![100, 85, 60, 100],
            shield_level: Some(86),
            hull: Some(87),
            stores: Some(Stores {
                group: "Group 1".into(),
                guns: vec![
                    gun("CF-337 Panther Repeater", true),
                    gun("CF-337 Panther Repeater", true),
                    gun("M6A Laser Cannon", false),
                ],
                decoys: Some(24),
                noise: Some(12),
            }),
            player: Some(Player {
                health: Some(92),
                oxygen: Some(100),
                food: Some(61),
                water: Some(48),
                breathable: Some(true),
                crime_stat: Some(0),
                place: Some(Place { law: Some("Hurston Dynamics".into()), armistice: true }),
            }),
            contract: Some(Contract {
                title: "Deliver medical supplies".into(),
                seconds_left: Some(2705),
            }),
        },
    }
}

/// Puts one of the ship's lights in another state.
pub fn light(ship: &mut ShipState, name: &str, warning: Warning) {
    for light in &mut ship.readouts.warnings {
        if light.0 == name {
            light.1 = warning;
        }
    }
}

/// All five warnings at once, some of them small and some serious, low above a planet.
/// For the pictures of the guides, so that they show the same in every design.
pub fn all_warnings(ship: &mut ShipState) {
    let kinds = [
        ("PROX", Warning::Minor),
        ("MISL", Warning::Major),
        ("HIT", Warning::MajorFlashing),
        ("SHLD", Warning::Major),
    ];
    for (name, warning) in kinds {
        light(ship, name, warning);
    }
    let flight = ship.readouts.flight.as_mut().expect("the sample ship flies");
    flight.hydrogen_fuel = Some(26);
    (flight.altitude, flight.climb, flight.radar_altitude) = (Some(3_200), Some(-85), Some(900));
    // On the way to nowhere.
    let trip = ship.readouts.quantum.as_mut().expect("the sample ship has a drive");
    (trip.destination, trip.eta_seconds, trip.metres) = (None, None, None);
}

/// Several systems with a fault, one that is off, and a shield that is low.
pub fn faults(ship: &mut ShipState) {
    let kinds = [
        ("PWR", Warning::Minor),
        ("THR", Warning::Major),
        ("COOL", Warning::Minor),
        ("QDRV", Warning::Off),
    ];
    for (name, warning) in kinds {
        light(ship, name, warning);
    }
    ship.readouts.shield_faces = vec![62, 48, 20, 77];
    ship.readouts.hull = Some(58);
}

/// Gives the ship `count` guns, one of them not ready and one without power.
pub fn guns(ship: &mut ShipState, count: usize) {
    let stores = ship.readouts.stores.as_mut().expect("the sample ship has guns");
    let (first, last) = (stores.guns[0].clone(), stores.guns[2].clone());
    let gun = |i| if i > 3 { &last } else { &first }.clone();
    stores.guns = (0..count).map(|i| Gun { powered: i != 8, ready: i != 7, ..gun(i) }).collect();
}

/// What kind of commodity it is.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// A metal or mineral that an ore is refined into.
    Metal,
    Ore,
    Goods,
    Plant,
    Illegal,
}
use Kind::*;

/// Name, kind, what one SCU of it costs, and what it sells for. Those that cost 0
/// are never for sale.
#[rustfmt::skip]
const COMMODITIES: &[(&str, Kind, i64, i64)] = &[
    ("Quantainium", Metal, 0, 168_000),
    ("Stileron", Metal, 0, 141_500),
    ("Riccite", Metal, 0, 118_250),
    ("Bexalite", Metal, 0, 46_300),
    ("Taranite", Metal, 0, 38_900),
    ("Borase", Metal, 0, 32_100),
    ("Gold", Metal, 5_850, 6_410),
    ("Laranite", Metal, 2_810, 3_105),
    ("Agricium", Metal, 2_480, 2_755),
    ("Hephaestanite", Metal, 2_020, 2_330),
    ("Beryl", Metal, 2_290, 2_520),
    ("Tungsten", Metal, 605, 688),
    ("Titanium", Metal, 430, 508),
    ("Iron", Metal, 365, 422),
    ("Quartz", Metal, 338, 401),
    ("Corundum", Metal, 330, 387),
    ("Copper", Metal, 312, 366),
    ("Aluminum", Metal, 290, 341),
    ("Tin", Metal, 270, 318),
    ("Silicon", Metal, 198, 243),
    ("Quantainium (Raw)", Ore, 0, 84_000),
    ("Gold (Ore)", Ore, 0, 3_050),
    ("Iron (Ore)", Ore, 0, 205),
    ("Recycled Material Composite", Goods, 8_100, 9_240),
    ("Construction Materials", Goods, 1_690, 1_985),
    ("Medical Supplies", Goods, 1_700, 1_935),
    ("Ammunition - Size 1", Goods, 2_100, 2_330),
    ("Ammunition - Size 4", Goods, 2_900, 3_240),
    ("Re-Authorizer Cryptokey (Recalled)", Illegal, 0, 1_250_000),
    ("Year of the Rat Envelope", Goods, 0, 34_567_890),
    ("Processed Food", Goods, 142, 171),
    ("Distilled Spirits", Goods, 540, 611),
    ("Scrap", Goods, 165, 196),
    ("Hydrogen Fuel", Goods, 98, 113),
    ("Stims", Goods, 377, 431),
    ("Agricultural Supplies", Goods, 101, 122),
    ("Altruciatoxin", Illegal, 0, 5_100),
    ("WiDoW", Illegal, 7_260, 8_230),
    ("Neon", Illegal, 6_550, 7_310),
    ("Maze", Illegal, 5_980, 7_090),
    ("SLAM", Illegal, 5_420, 6_660),
    ("E'tam", Illegal, 5_020, 6_190),
    ("Revenant Pod", Plant, 1_510, 1_770),
    ("Golden Medmon", Plant, 0, 2_140),
    ("Pitambu", Plant, 0, 890),
    ("Prota", Plant, 0, 960),
    ("Sunset Berries", Plant, 660, 730),
];

/// Terminal, star system, planet, the largest box it takes, and how its prices
/// compare with the list above, in percent.
#[rustfmt::skip]
const TERMINALS: &[(&str, &str, &str, i64, i64)] = &[
    ("TDD Orison", "Stanton", "Crusader", 32, 100),
    ("TDD New Babbage", "Stanton", "MicroTech", 32, 101),
    ("CBD Lorville", "Stanton", "Hurston", 32, 99),
    ("Area18 Trade and Development Division", "Stanton", "ArcCorp", 24, 98),
    ("HDMS-Stanhope", "Stanton", "Hurston", 8, 94),
    ("Pyro Gateway (Stanton)", "Stanton", "", 32, 97),
    ("Checkmate", "Pyro", "Monox", 32, 96),
    ("Orbituary", "Pyro", "Bloom", 16, 95),
    ("Ruin Station", "Pyro", "Terminus", 32, 103),
    ("Rat's Nest", "Pyro", "Pyro V", 4, 92),
    ("Levski", "Nyx", "", 32, 93),
];

/// Place and star system of the refineries, with invented figures below.
const REFINERIES: [(&str, &str); 20] = [
    ("ARC-L1", "Stanton"),
    ("ARC-L2", "Stanton"),
    ("ARC-L4", "Stanton"),
    ("CRU-L1", "Stanton"),
    ("HUR-L1", "Stanton"),
    ("HUR-L2", "Stanton"),
    ("MIC-L1", "Stanton"),
    ("MIC-L2", "Stanton"),
    ("MIC-L5", "Stanton"),
    ("Nyx Gateway", "Stanton"),
    ("Pyro Gateway", "Stanton"),
    ("Terra Gateway", "Stanton"),
    ("Levski", "Nyx"),
    ("Pyro Gateway", "Nyx"),
    ("Stanton Gateway", "Nyx"),
    ("Checkmate", "Pyro"),
    ("Nyx Gateway", "Pyro"),
    ("Orbituary", "Pyro"),
    ("Ruin Station", "Pyro"),
    ("Stanton Gateway", "Pyro"),
];

/// Not known.
const NO: i64 = i64::MIN;

/// What each of them makes of an ore. Nothing is known about those that aren't here.
#[rustfmt::skip]
const BONUSES: &[(&str, [i64; 20])] = &[
    ("Quantainium", [ 4, NO,  3,  4, NO,  1, NO,  2,  6, NO,  3, NO,  5,  1,  1,  1,  1,  1,  1,  1]),
    ("Bexalite",    [NO,  3, NO, -5, -2, NO, NO,  8, 11, NO, -5, NO,  7, -2, -2, -2, -2, -2, -2, -2]),
    ("Taranite",    [NO, NO, NO, NO, NO, NO, NO, NO,  4, NO, NO,  2,  9, NO, NO, NO, NO, NO,  0, NO]),
    ("Borase",      [NO,  2, NO, NO,  1, NO, NO, -3,  9, NO, NO, NO,  8,  1,  1,  1,  1,  1,  1,  1]),
    ("Gold",        [NO,  6, -4, -5, -3,  2,  2,  8, NO, NO, -5,  1,  4, -3, -3, -3, -3, -3, -3, -3]),
    ("Laranite",    [ 7, -6,  2, NO,  2,  5, NO,  3, NO,  3, -6, NO,  8,  2,  2,  2,  2,  2,  2,  2]),
    ("Agricium",    [NO, NO, -4, NO, -7, -1,  7, NO, NO, NO, NO,  7,  7, -7, -7, -7, -7, -7, -7, -7]),
    ("Hephaestanite", [NO, NO, NO, 3, NO, NO, -1, NO, NO, NO, NO, NO, 6, NO, NO, NO, NO,  2,  2, NO]),
    ("Beryl",       [ 3, NO, NO, NO,  1, NO, NO, NO,  5, NO, NO, NO,  9,  1,  1,  1,  1,  1,  1,  1]),
    ("Tungsten",    [-5, -4, NO,  6, NO, NO, -2, NO,  4, NO, NO,  1,  7, NO, NO, NO, -5, -5, -5, -5]),
    ("Titanium",    [NO, NO,  2, NO, NO, NO, NO,  4, NO, NO, NO, NO,  7, NO, NO, NO, -1, -1, -1, -1]),
    ("Iron",        [ 1, NO, NO,  2, -5, NO, NO, NO,  8,  1,  2, NO,  8, -5, -5, -5, -5, -5, -5, -5]),
    ("Quartz",      [NO, NO, NO, NO, NO, -8, NO, NO, NO, -3, NO, NO, -2, NO, NO, NO, NO, NO, NO, NO]),
    ("Corundum",    [-4, -3, -9,  7, -5,  2,  3,  6, NO, -4,  7,  1,  8, -5, -5, -5, -5, -5, -5, -5]),
    ("Copper",      [NO, 10, NO,  3, NO,  2,  4, NO, NO,  5, NO,  2,  6, -6, -6, -6, -6, -6, -6, -6]),
    ("Aluminum",    [ 5, NO, NO,  9, -4, NO, NO,  2, NO, NO,  4, NO,  7, -4, -4, -4, -4, -4, -4, -4]),
    ("Lindinium",   [NO, NO, NO, NO, NO, NO, NO, NO,  6, NO, NO, NO,  3, NO, NO, NO, NO, NO, NO, NO]),
];

/// What the refineries make of the ores: what it becomes, the place, its star system, and
/// the bonus.
pub fn yields() -> impl Iterator<Item = (&'static str, &'static str, &'static str, i64)> {
    BONUSES.iter().flat_map(|(ore, bonuses)| {
        let known = REFINERIES.iter().zip(bonuses).filter(|(_, bonus)| **bonus != NO);
        known.map(|((place, system), bonus)| (*ore, *place, *system, *bonus))
    })
}

/// The same, put together.
pub fn refineries() -> Refineries {
    let mut all = Refineries::default();
    for (ore, place, system, bonus) in yields() {
        all.add(ore, place, system, bonus);
    }
    all
}

/// Prices for the whole list, as they were fetched a few minutes ago. Not
/// everything is traded everywhere.
pub fn prices() -> UexData {
    let mut rows = Vec::new();
    for (c, (name, kind, buy, sell)) in COMMODITIES.iter().enumerate() {
        for (t, (terminal, system, planet, box_size, percent)) in TERMINALS.iter().enumerate() {
            // An even spread that looks like none.
            let pick = c * 7 + t * 5;
            if pick % 3 == 0 {
                continue;
            }
            let is = |kinds: &[Kind]| i64::from(kinds.contains(kind));
            let sells = pick % 4 != 1 && *buy > 0;
            let in_percent = |price: i64| (price * percent / 100).to_string();
            rows.push(TerminalCommodity {
                prices: CommodityPricesAll {
                    commodity_name: name.to_string(),
                    terminal_name: terminal.to_string(),
                    price_buy: if sells { in_percent(*buy) } else { "0".into() },
                    price_sell: in_percent(*sell),
                    // Now and then UEX doesn't know the amount.
                    scu_buy: (pick % 9 * 260).to_string(),
                    scu_sell: (pick % 8 * 1_310).to_string(),
                    status_buy: if sells { (pick % 6) as i64 + 2 } else { 0 },
                    status_sell: (pick % 6) as i64 + 1,
                    container_sizes: String::new(),
                    ..Default::default()
                },
                commodity: Commodity {
                    name: name.to_string(),
                    is_mineral: is(&[Metal, Ore]),
                    is_refined: is(&[Metal]),
                    is_raw: is(&[Ore]),
                    is_harvestable: is(&[Plant]),
                    is_illegal: is(&[Illegal]),
                    is_buyable: i64::from(*buy > 0),
                    is_refined_ore: *kind == Metal,
                    ..Default::default()
                },
                terminal: Some(Terminal {
                    name: terminal.to_string(),
                    star_system_name: system.to_string(),
                    planet_name: Some(planet.to_string()).filter(|planet| !planet.is_empty()),
                    max_container_size: *box_size,
                    ..Default::default()
                }),
            });
        }
    }
    let fetched = Some(SystemTime::now() - Duration::from_secs(190));
    UexData {
        terminal_commodities: rows,
        refineries: Some(Arc::new(refineries())),
        fetched,
        status: UexStatus::Ready,
    }
}

/// The longest place that buys anything has the ores, and three refineries with long names
/// are the best for them.
pub fn long_ways(uex: &mut UexData) {
    let mut refineries = Refineries::default();
    for tc in uex.terminal_commodities.iter_mut().filter(|tc| tc.commodity.is_refined_ore) {
        let name = "Area18 Trade and Development Division";
        tc.prices.terminal_name = name.into();
        tc.prices.status_sell = 6;
        let system = "Stanton".to_string();
        tc.terminal = Some(Terminal { name: name.into(), star_system_name: system, ..Default::default() });
        for (place, system) in
            [("Terra Gateway", "Stanton"), ("Stanton Gateway", "Nyx"), ("Stanton Gateway", "Pyro")]
        {
            refineries.add(&tc.commodity.name, place, system, 12);
        }
    }
    uex.refineries = Some(Arc::new(refineries));
}

/// What is sold where, and the keys that lead to one line or the other of each list.
pub struct OreCase {
    pub name: &'static str,
    pub prices: fn(&mut UexData),
    pub keys: Vec<TradeKey>,
    /// Whether all of the warnings are on.
    pub alerts: bool,
}

/// The page of one ore, with much and little to list. They are the same in every design.
pub fn one_ore() -> Vec<OreCase> {
    let keys = |ore, sell, refine| {
        let ore = vec![TradeKey::Down(Panel::Ore); ore];
        let sell = vec![TradeKey::SellAt { up: false }; sell];
        let refine = vec![TradeKey::RefineAt { up: false }; refine];
        [ore, sell, refine].concat()
    };
    let case = |name, prices, keys| OreCase { name, prices, keys, alerts: false };
    let alerts = |it| OreCase { alerts: true, ..it };
    let same = |_: &mut UexData| ();
    // Riccite is on line 2, Bexalite on line 3 and Corundum, with nearly all of the refineries
    // known, on line 15.
    vec![
        case("ore-scrolled", same, keys(3, 2, 4)),
        case("ore-both-far", same, keys(3, 6, 11)),
        case("ore-at-the-end", same, keys(3, 99, 99)),
        alerts(case("ore-scarce-and-less", some_scarce, keys(3, 1, 12))),
        case("ore-tie", same, keys(8, 0, 0)),
        case("ore-tie-left", same, keys(8, 0, 1)),
        case("ore-most-known", same, keys(15, 0, 18)),
        case("ore-two-known", two_known, keys(2, 0, 0)),
        case("ore-two-known-one-buyer", |uex| {
            two_known(uex);
            buyers(uex, 1);
        }, keys(2, 0, 2)),
        case("ore-only-less", same, keys(14, 0, 0)),
        case("ore-nothing-known", same, keys(1, 0, 0)),
        case("ore-nothing-known-one-buyer", |uex| buyers(uex, 1), keys(1, 0, 0)),
        alerts(case("ore-nothing-known-many", |uex| buyers(uex, 27), keys(1, 13, 0))),
        case("ore-many-buyers", |uex| buyers(uex, 27), keys(3, 26, 0)),
        alerts(case("ore-longest", longest, keys(0, 0, 0))),
        alerts(case("ore-not-loaded", |uex| uex.refineries = None, keys(0, 0, 0))),
        case("ore-old", |uex| {
            uex.fetched = uex.fetched.map(|at| at - Duration::from_secs(47 * 3600));
            uex.status = UexStatus::Failed(Failure::NoConnection);
        }, keys(0, 0, 0)),
        case("ore-no-key", |uex| {
            *uex = UexData { status: UexStatus::NoKey, ..Default::default() };
        }, vec![]),
    ]
}

/// So many places buy each of the ores. Those that aren't there yet pay less and less.
pub fn buyers(uex: &mut UexData, count: usize) {
    let all = std::mem::take(&mut uex.terminal_commodities);
    let (ores, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|tc| tc.commodity.is_refined_ore);
    uex.terminal_commodities = others;
    let names: BTreeSet<_> = ores.iter().map(|tc| tc.commodity.name.clone()).collect();
    for name in names {
        let mut rows: Vec<_> = ores.iter().filter(|tc| tc.commodity.name == name).cloned().collect();
        rows.sort_by_key(|tc| std::cmp::Reverse(tc.sell_price()));
        let last = rows.last().expect("each ore is sold somewhere").clone();
        for i in rows.len()..count {
            let mut row = last.clone();
            row.prices.terminal_name = format!("Rayari Outpost {}", i + 1);
            row.prices.price_sell = (last.sell_price() * (100 - i as i64) / 100).to_string();
            rows.push(row);
        }
        rows.truncate(count);
        uex.terminal_commodities.extend(rows);
    }
}

/// Nothing but these two about Riccite.
fn two_known(uex: &mut UexData) {
    let mut all = refineries();
    all.add("Riccite", "Levski", "Nyx", 3);
    all.add("Riccite", "MIC-L5", "Stanton", 6);
    uex.refineries = Some(Arc::new(all));
}

/// Every other place wants almost nothing more.
fn some_scarce(uex: &mut UexData) {
    for tc in uex.terminal_commodities.iter_mut().step_by(2) {
        (tc.prices.status_sell, tc.prices.scu_sell) = (6, "131".into());
    }
    for tc in uex.terminal_commodities.iter_mut().skip(1).step_by(2) {
        tc.prices.status_sell = 1;
    }
}

/// The longest names with the highest price that UEX has had for anything.
fn longest(uex: &mut UexData) {
    long_ways(uex);
    for tc in &mut uex.terminal_commodities {
        (tc.prices.price_sell, tc.prices.scu_sell) = ("34913568".into(), "123456".into());
    }
}
