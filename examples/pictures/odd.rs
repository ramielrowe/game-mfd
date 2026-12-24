//! Pages of Classic in states picked by chance, but the same each time: long names, odd
//! letters, more lines than fit, every colour. Only for comparing the two ways to draw it.

use std::time::Duration;

use game_mfd::actions;
use game_mfd::classic::settings::{MfdSettings, PALETTES};
use game_mfd::f16::PageId;
use game_mfd::f16::star_citizen as sc;
use game_mfd::ship::{
    Boost, Contract, Deploy, Flight, Gun, MasterMode, Place, Player, Quantum, QuantumPhase,
    Reading, SeatMode, ShipState, Stores, Tool, Warning,
};
use game_mfd::telemetry::Outcome;
use game_mfd::trade::{Panel, TradeKey};

use crate::stand::Stand;

pub const COUNT: u32 = 400;

struct Dice(u64);

impl Dice {
    /// From 0 to below `n`.
    fn below(&mut self, n: u32) -> u32 {
        self.0 = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        ((self.0 >> 33) % u64::from(n)) as u32
    }

    fn one<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len() as u32) as usize]
    }

    fn yes(&mut self) -> bool {
        self.below(2) == 0
    }

    /// Mostly there.
    fn maybe<T>(&mut self, value: impl FnOnce(&mut Self) -> T) -> Option<T> {
        (self.below(5) > 0).then(|| value(self))
    }

    fn percent(&mut self) -> u8 {
        self.below(101) as u8
    }

    fn reading<T: Copy>(&mut self, all: &[T]) -> Reading<T> {
        match self.below(8) {
            0 => Reading::Unknown,
            1 => Reading::NotFitted,
            _ => Reading::Is(self.one(all)),
        }
    }

    fn words(&mut self) -> String {
        let count = self.below(7) + 1;
        let words = [
            "Hurston", "Élan", "of", "the", "Größe", "CF-337", "#3", "中文", "…", "—", "Ω",
            "Kraken's", "(Raw)", "I", "Microtechnological-Advancements-Incorporated", "№5", "✈",
            "e\u{301}", "Щит", "½", "->", "!=", "www", "&", "fi",
        ];
        (0..count).map(|_| self.one(&words)).collect::<Vec<_>>().join(" ")
    }
}

const ON: [bool; 2] = [true, false];
const DEPLOY: [Deploy; 3] = [Deploy::Retracted, Deploy::Moving, Deploy::Deployed];
const MODES: [SeatMode; 10] = [
    SeatMode::Inactive, SeatMode::Flight, SeatMode::Guns, SeatMode::Turret, SeatMode::Missile,
    SeatMode::Scan, SeatMode::Mining, SeatMode::Quantum, SeatMode::Refuel, SeatMode::Salvage,
];
const WARNINGS: [Warning; 6] = [
    Warning::Nominal, Warning::Off, Warning::Minor, Warning::MinorFlashing, Warning::Major,
    Warning::MajorFlashing,
];

fn change(d: &mut Dice, s: &mut ShipState) {
    let c = &mut s.controls;
    for part in [&mut c.gear, &mut c.vtol, &mut c.wings] {
        *part = d.reading(&DEPLOY);
    }
    for switch in [
        &mut c.lights, &mut c.doors_open, &mut c.doors_locked, &mut c.engines, &mut c.shields,
        &mut c.weapons, &mut c.all_power, &mut c.coupled, &mut c.esp, &mut c.gravity_compensation,
        &mut c.g_safe, &mut c.cruise, &mut c.speed_limiter, &mut c.proximity_assist,
        &mut c.stability, &mut c.wind_compensation, &mut c.command_behaviour,
        &mut c.light_amplification, &mut c.gimbals_locked, &mut c.lag_pips, &mut c.single_pips,
        &mut c.precision_lines, &mut c.staggered_fire,
    ] {
        *switch = d.reading(&ON);
    }
    c.last_tool = d.one(&[Tool::Mining, Tool::Salvage, Tool::Scan]);
    c.was_scanning = d.yes();
    if d.below(6) == 0 {
        c.seat_mode = None;
    }
    c.master_mode =
        d.reading(&[MasterMode::Nav, MasterMode::Scm, MasterMode::Stealth, MasterMode::Smp]);
    use QuantumPhase::*;
    c.quantum = d.reading(&[
        Off, Standby, Spooling, Spooled, Calibrating, Ready, Aligning, Traveling, Cooldown,
    ]);
    let r = &mut s.readouts;
    r.flight = d.maybe(|d| Flight {
        speed: d.one(&[0, 7, 210, 1_280, 45_000, 158_000_000]),
        radar_altitude: d.maybe(|d| d.one(&[0, 12, 900, 4_999])),
        altitude: d.maybe(|d| d.one(&[-120, 80, 3_200, 25_340, 912_000])),
        climb: d.maybe(|d| d.one(&[-1_250, -85, 0, 4, 330])),
        boost: d.maybe(|d| Boost { reserve: d.percent(), low: d.yes() }),
        heading: d.below(360) as u16,
        hydrogen_fuel: d.maybe(Dice::percent),
        quantum_fuel: d.maybe(Dice::percent),
        g: d.maybe(|d| (d.below(120) as i32 - 30, d.below(120) as i32)),
    });
    r.quantum = d.maybe(|d| Quantum {
        spool: d.percent(),
        calibration: d.percent(),
        destination: d.maybe(Dice::words),
        eta_seconds: d.maybe(|d| d.one(&[0, 4, 125, 3_725, 90_000])),
        metres: d.maybe(|d| d.one(&[0.0, 730e3, 310e6, 42e9])),
    });
    for light in &mut r.warnings {
        light.1 = d.one(&WARNINGS);
    }
    for _ in 0..d.below(4) {
        let gone = d.below(r.warnings.len() as u32) as usize;
        r.warnings.remove(gone);
    }
    r.shield_faces = (0..d.one(&[0, 1, 2, 4, 6])).map(|_| d.percent()).collect();
    r.shield_level = d.maybe(Dice::percent);
    r.hull = d.maybe(Dice::percent);
    r.stores = d.maybe(|d| Stores {
        group: if d.yes() { d.words() } else { String::new() },
        guns: (0..d.below(14))
            .map(|_| Gun { name: d.words(), powered: d.yes(), ready: d.yes(), selected: d.yes() })
            .collect(),
        decoys: d.maybe(|d| d.below(200)),
        noise: d.maybe(|d| d.below(200)),
    });
    r.player = d.maybe(|d| Player {
        health: d.maybe(Dice::percent),
        oxygen: d.maybe(Dice::percent),
        food: d.maybe(Dice::percent),
        water: d.maybe(Dice::percent),
        breathable: d.maybe(Dice::yes),
        crime_stat: d.maybe(|d| d.below(6)),
        place: d.maybe(|d| Place { law: d.maybe(Dice::words), armistice: d.yes() }),
    });
    r.contract = d.maybe(|d| Contract {
        title: d.words(),
        seconds_left: d.maybe(|d| d.below(100_000)),
    });
}

pub fn name(number: u32) -> &'static str {
    Box::leak(format!("odd{number:03}").into_boxed_str())
}

/// How far the clock is past a full second: every other time, what flashes is unlit.
pub fn beat(number: u32) -> Duration {
    Duration::from_millis(u64::from(number % 2) * 300)
}

/// The state with this number, and its colours. `now` is the time on the clock.
pub fn stand(number: u32, now: Duration) -> (Stand, MfdSettings) {
    let d = &mut Dice(u64::from(number) * 7_919 + 1);
    d.below(9);
    let readouts = [
        sc::PG_NAV_OPS, sc::PG_SHIP_OPS, sc::PG_UTIL_OPS, sc::PG_PLAYER_OPS, sc::PG_WEAPON_OPS,
    ];
    let others = [
        PageId::INIT, PageId::ROOT, PageId::SYS, PageId::TEST, PageId::GAMES, sc::PG_ROOT,
        sc::PG_FLIGHT_CONTROLS, sc::PG_SEAT_MODE, sc::PG_WEAPON_SEAT_MODE,
        sc::PG_UTIL_SEAT_MODE, sc::PG_BINDS, sc::PG_COMMODITY, sc::PG_COMMODITY_CONTROL,
        sc::PG_COMMODITY_PLANETS,
    ];
    let page = if d.below(3) > 0 { d.one(&readouts) } else { d.one(&others) };
    let mode = d.one(&MODES);
    use TradeKey::*;
    let keys = [
        Mineral, Refined, Raw, Harvest, Illegal, Buyable, Place(0), Place(1), Place(2), Place(5),
        Size, System, System, Price, Reset, Up(Panel::Goods), Down(Panel::Goods),
        Down(Panel::Goods), Down(Panel::Ore), Down(Panel::Ore), Expand, Ores,
    ];
    let keys: Vec<_> = (0..d.below(12)).map(|_| d.one(&keys)).collect();
    let mut stand = Stand::new(page, mode).prices(|_| (), &keys);
    stand.now = now;
    stand.design_key = false;
    change(d, &mut stand.ship);
    if d.below(6) == 0 {
        let action = d.one(&[
            actions::EJECT, actions::SELF_DESTRUCT, actions::LEAVE_SEAT, actions::ALL_POWER,
            actions::JETTISON_VOLATILE, actions::SHIELD_POWER, actions::ENGINE_POWER,
        ]);
        let slot = d.below(20) as u8;
        stand = stand.hold(slot, action, Duration::from_millis(u64::from(d.below(1_600))));
        if d.yes() {
            let outcome = d.one(&[
                Outcome::Accepted, Outcome::NotConnected, Outcome::TooSoon, Outcome::Refused,
                Outcome::NoAnswer,
            ]);
            stand = stand.ended(outcome, Duration::from_millis(u64::from(d.below(1_000))));
        }
    }
    for _ in 0..d.below(3) {
        stand = stand.down(d.below(20) as u8);
    }
    let palette_idx = d.below(PALETTES.len() as u32) as usize;
    (stand, MfdSettings { palette_idx })
}
