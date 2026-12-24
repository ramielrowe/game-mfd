//! The scenes of Modern. The tests of the app have them too, so nothing here knows about
//! the picture tool.
//!
//! Those that begin with `a-` are the boards on which the design was agreed. Their
//! figures and names are set here to the letter, whatever the sample ship has.

use std::time::Duration;

use game_mfd::actions;
use game_mfd::buttons::ButtonKind;
use game_mfd::f16::formats::FormatKey;
use game_mfd::f16::star_citizen as sc;
use game_mfd::f16::{CurrentPage, PageId};
use game_mfd::input::{Held, HoldPrompt, HoldStage};
use game_mfd::modern::Light;
use game_mfd::ship::{
    Boost, Contract, Deploy, Flight, Gun, MasterMode, Place as Whereabouts, Player, Quantum,
    QuantumPhase, Reading, SeatMode, ShipState, Warning,
};
use game_mfd::telemetry::Outcome;
use game_mfd::trade::{Panel, TradeKey};
use game_mfd::uex::{
    Commodity, CommodityPricesAll, Failure, Terminal, TerminalCommodity, UexData, UexStatus,
};

use crate::samples::{self, OreCase, guns, light};
use crate::stand::Stand;

pub struct Scene {
    pub name: &'static str,
    pub stand: Stand,
    pub light: Light,
}

impl Scene {
    fn at(self, light: Light) -> Self {
        Self { light, ..self }
    }
}

fn scene(name: &'static str, stand: Stand) -> Scene {
    Scene { name, stand, light: Light::Standard }
}

/// Every picture.
pub fn scenes() -> Vec<Scene> {
    let mut scenes = boards();
    let others = states().into_iter().chain(guide()).chain(one_ore());
    scenes.extend(others.map(|mut scene| {
        only_together(&mut scene.stand.ship);
        scene
    }));
    scenes
}

/// Leaves out what the game never reports at the same time. It names the place of a trip
/// from the moment the ship lines up, and says how far that is only on the way. The drive
/// does nothing outside of the master mode NAV.
fn only_together(ship: &mut ShipState) {
    use QuantumPhase::*;
    let Reading::Is(phase) = ship.controls.quantum else { return };
    if !matches!(phase, Off | Standby) {
        ship.controls.master_mode = Reading::Is(MasterMode::Nav);
    }
    if let Some(trip) = &mut ship.readouts.quantum {
        if !matches!(phase, Aligning | Traveling) {
            trip.destination = None;
        }
        if phase != Traveling {
            (trip.eta_seconds, trip.metres) = (None, None);
        }
    }
}

/// What the ship does on a board, in the order of the design's own samples.
type Moment = fn(&mut ShipState);

/// The boards, made before there was a DESIGN key.
#[rustfmt::skip]
fn boards() -> Vec<Scene> {
    let board = |name, page, moments: &[Moment]| {
        let mut stand = Stand::new(page, SeatMode::Quantum).ship(calibrating);
        for moment in moments {
            stand = stand.ship(moment);
        }
        stand.design_key = false;
        scene(name, stand)
    };
    let with = |scene: Scene, change: &dyn Fn(Stand) -> Stand| Scene { stand: change(scene.stand), ..scene };
    let nav = |name, moments: &[Moment]| board(name, sc::PG_NAV_OPS, moments);
    let wpn = |name, moments: &[Moment]| board(name, sc::PG_WEAPON_OPS, moments);
    let ship = |name, moments: &[Moment]| board(name, sc::PG_SHIP_OPS, moments);
    let util = |name, moments: &[Moment], keys: &[TradeKey]| {
        with(board(name, sc::PG_UTIL_OPS, moments), &|it| it.prices(best_ores, keys))
    };
    let trade = |name, page, moments: &[Moment], prices: fn(&mut UexData), keys: &[TradeKey]| {
        with(board(name, page, moments), &|it| it.prices(prices, keys))
    };
    let app = |name, page| board(name, page, &[]);
    use TradeKey::*;
    let listed = [System, Raw, Raw, Illegal, Illegal, Down(Panel::Goods), Down(Panel::Goods)];
    let minerals = [System, Mineral, Raw, Raw];
    vec![
        nav("a-NavCruise", &[cruise]),
        nav("a-NavLanding", &[cruise, landing]),
        nav("a-NavFuel", &[cruise, |s| flight(s).hydrogen_fuel = Some(12)]),
        nav("a-NavHurt", &[hurt]),
        nav("a-NavSpool", &[|s| {
            s.controls.seat_mode = Some(SeatMode::Flight);
            drive(s, QuantumPhase::Spooling, 46, 0);
        }]),
        nav("a-NavWarm", &[|s| drive(s, QuantumPhase::Spooled, 100, 0)]),
        nav("a-NavCalibrate", &[|s| {
            let flight = flight(s);
            (flight.altitude, flight.climb, flight.radar_altitude) = (Some(8240), Some(12), Some(1310));
        }]),
        nav("a-NavReady", &[|s| drive(s, QuantumPhase::Ready, 100, 100)]),
        nav("a-NavTravel", &[travel]),
        wpn("a-Wpn", &[cruise]),
        wpn("a-WpnFight", &[fight]),
        wpn("a-WpnHurt", &[hurt]),
        wpn("a-WpnTen", &[fight, |s| armed(s, 10)]),
        wpn("a-WpnTwelve", &[fight, |s| armed(s, 12)]),
        wpn("a-WpnNoShields", &[no_shields]),
        ship("a-Ship", &[cruise]),
        ship("a-ShipParked", &[cruise, |s| {
            s.controls.gear = Reading::Is(Deploy::Deployed);
            s.controls.doors_open = Reading::Is(true);
            s.controls.doors_locked = Reading::Is(false);
        }]),
        ship("a-ShipFuel", &[cruise, low_fuel]),
        ship("a-ShipTrouble", &[trouble]),
        ship("a-ShipHurt", &[hurt]),
        ship("a-ShipTwo", &[cruise, |s| { s.readouts.shield_faces = vec![90, 24]; s.readouts.hull = Some(87); }]),
        ship("a-ShipOne", &[cruise, |s| { s.readouts.shield_faces = vec![62]; s.readouts.hull = Some(87); }]),
        ship("a-ShipNone", &[no_shields]),
        trade("a-Comm", sc::PG_COMMODITY, &[], best_goods, &listed),
        trade("a-CommFuel", sc::PG_COMMODITY, &[low_fuel], best_goods, &listed),
        trade("a-CommAlerts", sc::PG_COMMODITY, &[hurt], best_goods, &listed),
        trade("a-Detail", sc::PG_COMMODITY, &[], cobalt, &[&minerals[..], &[Price], &[Down(Panel::Goods); 3], &[Expand]].concat()),
        trade("a-Filters", sc::PG_COMMODITY_CONTROL, &[], refined, &minerals),
        trade("a-Planets", sc::PG_COMMODITY_PLANETS, &[], of_pyro, &[System, System, Place(2), Place(2), Place(5), Place(5)]),
        trade("a-CommOld", sc::PG_COMMODITY, &[], |uex| {
            best_goods(uex);
            uex.fetched = uex.fetched.map(|at| at - Duration::from_secs(2 * 60 * 60));
            uex.status = UexStatus::Failed(Failure::NoConnection);
        }, &[]),
        trade("a-CommEmpty", sc::PG_COMMODITY, &[], best_goods, &[System, Refined, Raw]),
        util("a-UtilMine", &[|s| s.controls.seat_mode = Some(SeatMode::Mining)], &[]),
        util("a-UtilMineFuel", &[|s| s.controls.seat_mode = Some(SeatMode::Mining), low_fuel], &[]),
        util("a-UtilMineDark", &[|s| s.controls.seat_mode = Some(SeatMode::Mining)], &[Ores]),
        with(util("a-UtilScan", &[|s| s.controls.seat_mode = Some(SeatMode::Scan)], &[]),
            &|it| it.scan(Duration::from_millis(1500)).down(2)),
        util("a-UtilSalvage", &[|s| s.controls.seat_mode = Some(SeatMode::Salvage)], &[]),
        util("a-UtilNone", &[|s| s.controls.seat_mode = Some(SeatMode::Flight)], &[Ores]),
        board("a-Plyr", sc::PG_PLAYER_OPS, &[]),
        board("a-PlyrHurt", sc::PG_PLAYER_OPS, &[in_danger]),
        app("a-Cntl", sc::PG_FLIGHT_CONTROLS),
        board("a-Mode", sc::PG_SEAT_MODE, &[|s| s.controls.seat_mode = Some(SeatMode::Flight)]),
        board("a-ModeWpn", sc::PG_WEAPON_SEAT_MODE, &[|s| s.controls.seat_mode = Some(SeatMode::Guns)]),
        app("a-Start", PageId::INIT),
        app("a-Root", PageId::ROOT),
        app("a-Games", PageId::GAMES),
        with(app("a-Menu", sc::PG_ROOT), &|mut it| {
            it.formats.press(FormatKey::Slot(1), it.page);
            it
        }),
        with(app("a-Binds", sc::PG_BINDS), &|mut it| {
            it.formats.press(FormatKey::Slot(2), it.page);
            it.formats.press(FormatKey::Pick(sc::PG_BINDS), it.page);
            it
        }),
        app("a-Sys", PageId::SYS),
        with(app("a-Test", PageId::TEST), &|it| lit(it, &[0, 1, 6]).down(12)),
        board("a-Blk", PageId::EMPTY, &[|s| light(s, "MISL", Warning::MajorFlashing)]),
        nav("a-NavNight", &[cruise]).at(Light::Night),
        nav("a-NavStd", &[cruise]),
        nav("a-NavDay", &[cruise]).at(Light::Day),
        ship("a-LightNight", &[trouble]).at(Light::Night),
        ship("a-LightStd", &[trouble]),
        ship("a-LightDay", &[trouble]).at(Light::Day),
        nav("a-NavNoData", &[|s| *s = ShipState::default()]),
        wpn("a-WpnNoData", &[|s| *s = ShipState::default()]),
        ship("a-ShipNoData", &[|s| *s = ShipState::default()]),
        board("a-PlyrNoData", sc::PG_PLAYER_OPS, &[|s| *s = ShipState::default()]),
    ]
}

/// The pictures of the guide. It has two MFDs and a choice of designs.
#[rustfmt::skip]
fn guide() -> Vec<Scene> {
    let on = |page, mode| Stand::new(page, mode);
    use TradeKey::*;
    vec![
        scene("nav", on(sc::PG_NAV_OPS, SeatMode::Quantum).ship(calibrating).ship(|s| {
            let flight = flight(s);
            (flight.altitude, flight.climb, flight.radar_altitude) = (Some(8240), Some(12), Some(1310));
        })),
        scene("nav-travel", on(sc::PG_NAV_OPS, SeatMode::Quantum).ship(travel)),
        scene("nav-night", on(sc::PG_NAV_OPS, SeatMode::Flight).ship(cruise)).at(Light::Night),
        scene("nav-day", on(sc::PG_NAV_OPS, SeatMode::Flight).ship(cruise)).at(Light::Day),
        scene("sys", on(PageId::SYS, SeatMode::Flight)),
        scene("flight-settings", on(sc::PG_FLIGHT_CONTROLS, SeatMode::Flight)),
        scene("weapons", on(sc::PG_WEAPON_OPS, SeatMode::Guns).ship(|s| {
            light(s, "MISL", Warning::Major);
            light(s, "RADR", Warning::Major);
        })),
        scene("ship", on(sc::PG_SHIP_OPS, SeatMode::Flight).ship(|s| s.readouts.shield_faces = vec![100, 85, 22, 100])),
        scene("warnings", on(sc::PG_NAV_OPS, SeatMode::Flight).ship(samples::all_warnings)),
        scene("faults", on(sc::PG_SHIP_OPS, SeatMode::Flight).ship(samples::faults)),
        scene("hold", on(sc::PG_SHIP_OPS, SeatMode::Flight).hold(4, actions::SELF_DESTRUCT, Duration::from_millis(900))),
        scene("mining", on(sc::PG_UTIL_OPS, SeatMode::Mining)),
        scene("ore-details", on(sc::PG_UTIL_ORE, SeatMode::Mining).prices(|_| (), &[Down(Panel::Ore); 3])),
        scene("player", on(sc::PG_PLAYER_OPS, SeatMode::Flight)),
        scene("prices", on(sc::PG_COMMODITY, SeatMode::Flight).prices(|_| (), &[Raw, Raw, Illegal, Illegal, Down(Panel::Goods), Down(Panel::Goods)])),
        scene("price-details", on(sc::PG_COMMODITY, SeatMode::Flight).prices(|_| (), &[Down(Panel::Goods), Down(Panel::Goods), Down(Panel::Goods), Expand])),
        scene("price-margin", on(sc::PG_COMMODITY, SeatMode::Flight).prices(|_| (), &[&[Down(Panel::Goods); 9][..], &[Expand]].concat())),
        scene("price-filters", on(sc::PG_COMMODITY_CONTROL, SeatMode::Flight).prices(|_| (), &[Mineral, Raw, Raw])),
    ]
}

/// The page of one ore with much and little to list, and at each level of the light.
fn one_ore() -> Vec<Scene> {
    let on = |it: &OreCase| {
        let stand = Stand::new(sc::PG_UTIL_ORE, SeatMode::Mining).prices(it.prices, &it.keys);
        if !it.alerts {
            return stand;
        }
        stand.ship(|s| {
            hurt(s);
            s.controls.seat_mode = Some(SeatMode::Mining);
        })
    };
    let all = samples::one_ore();
    let scarce = all.iter().find(|it| it.alerts).expect("one has all the alerts");
    let lights = [("ore-day", Light::Day), ("ore-night", Light::Night)];
    let mut scenes: Vec<_> =
        lights.into_iter().map(|(name, light)| scene(name, on(scarce)).at(light)).collect();
    scenes.push(scene("ore-down", Stand::new(sc::PG_UTIL_ORE, SeatMode::Mining).down(4).down(15)));
    scenes.extend(all.iter().map(|it| scene(it.name, on(it))));
    scenes
}

/// A player of whom the game reports nothing.
const NOTHING_KNOWN: Player = Player {
    health: None,
    oxygen: None,
    food: None,
    water: None,
    breathable: None,
    crime_stat: None,
    place: None,
};

/// States that no board shows: long names, much and little of everything, what isn't
/// known or fitted, all the alerts, holds, and buttons that are down.
#[rustfmt::skip]
fn states() -> Vec<Scene> {
    let on = |page, mode| Stand::new(page, mode);
    let nav = || on(sc::PG_NAV_OPS, SeatMode::Flight);
    let wpn = || on(sc::PG_WEAPON_OPS, SeatMode::Guns);
    let ship = || on(sc::PG_SHIP_OPS, SeatMode::Flight);
    let util = |mode| on(sc::PG_UTIL_OPS, mode);
    let plyr = || on(sc::PG_PLAYER_OPS, SeatMode::Flight);
    let trde = || on(sc::PG_COMMODITY, SeatMode::Flight);
    let filters = || on(sc::PG_COMMODITY_CONTROL, SeatMode::Flight);
    let planets = || on(sc::PG_COMMODITY_PLANETS, SeatMode::Flight);
    let none = |_: &mut UexData| ();
    let long = |ms| Duration::from_millis(ms);
    let failed = |failure| move |uex: &mut UexData| {
        (uex.fetched, uex.status) = (None, UexStatus::Failed(failure));
        uex.terminal_commodities.clear();
    };
    use TradeKey::*;
    vec![
        // All five alerts, on every page, and the dark part of their flashing.
        scene("alerts-start", on(PageId::INIT, SeatMode::Guns).ship(hurt)),
        scene("alerts-root", on(PageId::ROOT, SeatMode::Guns).ship(hurt)),
        scene("alerts-games", on(PageId::GAMES, SeatMode::Guns).ship(hurt)),
        scene("alerts-sys", on(PageId::SYS, SeatMode::Guns).ship(hurt)),
        scene("alerts-test", on(PageId::TEST, SeatMode::Guns).ship(hurt)),
        scene("alerts-blk", on(PageId::EMPTY, SeatMode::Guns).ship(hurt)),
        scene("alerts-menu", on(sc::PG_ROOT, SeatMode::Guns).ship(hurt)),
        scene("alerts-binds", on(sc::PG_BINDS, SeatMode::Guns).ship(hurt)),
        scene("alerts-cntl", on(sc::PG_FLIGHT_CONTROLS, SeatMode::Guns).ship(hurt).ship(|s| s.controls.light_amplification = Reading::Is(true))),
        scene("alerts-mode", on(sc::PG_SEAT_MODE, SeatMode::Guns).ship(hurt)),
        scene("alerts-util", util(SeatMode::Mining).ship(|s| { hurt(s); s.controls.seat_mode = Some(SeatMode::Mining); })),
        scene("alerts-salvage", util(SeatMode::Mining).ship(|s| { hurt(s); s.controls.seat_mode = Some(SeatMode::Salvage); })),
        scene("alerts-plyr", plyr().ship(hurt).ship(in_danger)),
        scene("alerts-detail", trde().ship(hurt).prices(none, &[Expand])),
        scene("alerts-filters", filters().ship(hurt)),
        scene("alerts-planets", planets().ship(hurt).prices(none, &[System, System])),
        scene("alerts-dark", Stand { now: long(60_600), ..ship().ship(hurt) }),
        scene("alerts-other", Stand::new(PageId::EMPTY, SeatMode::Guns).ship(|s| lights(s, &[
            ("PROX", Warning::MinorFlashing), ("MISL", Warning::MinorFlashing), ("HIT", Warning::Major), ("SHLD", Warning::MinorFlashing),
        ]))),
        // Much, little and nothing on NAV.
        scene("nav-long", nav().ship(|s| {
            travel(s);
            let trip = s.readouts.quantum.as_mut().unwrap();
            trip.destination = Some("Stanton Gateway Jump Point (Pyro)".into());
            (trip.eta_seconds, trip.metres) = (Some(12_345), Some(998.4e9));
            let flight = flight(s);
            (flight.speed, flight.altitude) = (-9_876, Some(-123_456));
            (flight.radar_altitude, flight.climb) = (Some(98_765), Some(-9_999));
            flight.hydrogen_fuel = Some(100);
            flight.quantum_fuel = Some(100);
        })),
        scene("nav-high", nav().ship(|s| {
            cruise(s);
            let flight = flight(s);
            (flight.speed, flight.heading) = (1_250, 359);
            (flight.altitude, flight.climb, flight.radar_altitude) = (Some(63_400), Some(-812), None);
            (flight.hydrogen_fuel, flight.quantum_fuel) = (Some(30), Some(15));
        })),
        scene("nav-low", nav().ship(|s| {
            cruise(s);
            let flight = flight(s);
            (flight.speed, flight.heading) = (0, 0);
            (flight.altitude, flight.climb, flight.radar_altitude) = (Some(-35), Some(0), Some(0));
            (flight.hydrogen_fuel, flight.quantum_fuel) = (Some(0), None);
            flight.boost = None;
        })),
        scene("nav-unknown", nav().ship(|s| {
            s.controls = Default::default();
            s.readouts.quantum = None;
            *flight(s) = Flight { speed: 87, heading: 91, ..Default::default() };
        })),
        scene("nav-not-fitted", nav().ship(|s| {
            cruise(s);
            let c = &mut s.controls;
            (c.gear, c.vtol, c.wings) = (Reading::NotFitted, Reading::NotFitted, Reading::NotFitted);
            (c.lights, c.master_mode, c.quantum) = (Reading::NotFitted, Reading::NotFitted, Reading::NotFitted);
            s.readouts.quantum = None;
        })),
        scene("nav-moving", nav().ship(|s| {
            cruise(s);
            let moving = Reading::Is(Deploy::Moving);
            (s.controls.gear, s.controls.vtol, s.controls.wings) = (moving, moving, moving);
            s.controls.lights = Reading::Is(false);
            s.controls.master_mode = Reading::Is(MasterMode::Stealth);
        })),
        scene("nav-warm-mode", nav().ship(|s| drive(s, QuantumPhase::Spooled, 100, 0))),
        scene("nav-trip-only", nav().ship(travel).ship(|s| s.readouts.flight = None)),
        scene("nav-align", nav().ship(travel).ship(|s| s.controls.quantum = Reading::Is(QuantumPhase::Aligning)).ship(|s| flight(s).speed = 40)),
        scene("nav-cool", nav().ship(|s| drive(s, QuantumPhase::Cooldown, 0, 0))),
        scene("nav-cool-mode", on(sc::PG_NAV_OPS, SeatMode::Quantum).ship(|s| drive(s, QuantumPhase::Cooldown, 0, 0))),
        scene("nav-no-trip", nav().ship(|s| { drive(s, QuantumPhase::Calibrating, 0, 0); s.readouts.quantum = None; })),
        scene("nav-one", nav().mfd(1, 1)),
        // A frame round a long word beside the centre.
        scene("down-dock", nav().ship(high).down(12)),
        scene("down-vtol", nav().ship(high).ship(|s| s.controls.vtol = Reading::Is(Deploy::Moving)).down(2)),
        scene("down-pipper", wpn().ship(|s| s.controls.single_pips = Reading::Is(true)).down(3)),
        scene("down-helmet", plyr().ship(|s| s.readouts.player.as_mut().unwrap().health = Some(40)).down(0)),
        // Holds and what comes of them.
        scene("hold-begin", nav().hold(10, actions::LEAVE_SEAT, long(0))),
        scene("hold-seat", nav().ship(landing).hold(10, actions::LEAVE_SEAT, long(900))),
        scene("hold-due", nav().hold(10, actions::LEAVE_SEAT, long(1_700))),
        scene("hold-destruct", ship().ship(hurt).hold(4, actions::SELF_DESTRUCT, long(1_100))),
        scene("hold-power", ship().ship(trouble).hold(14, actions::WEAPON_POWER, long(500))),
        scene("hold-all-power", ship().hold(11, actions::ALL_POWER, long(800))),
        // Let go, which isn't confirmed yet.
        scene("hold-let-go", let_go(nav().hold(10, actions::LEAVE_SEAT, long(700)))),
        scene("hold-power-tap", let_go(ship().hold(11, actions::ALL_POWER, long(300)))),
        // Begun on SHIP, where the button is another one than here.
        scene("hold-other-page", {
            let mut it = ship().hold(4, actions::SELF_DESTRUCT, long(900));
            it.page = CurrentPage::Registered(sc::PG_BINDS);
            it
        }),
        scene("hold-power-let-go", ship().hold(11, actions::ALL_POWER, long(300)).ended(Outcome::Cancelled, long(100))),
        scene("hold-eject", wpn().hold(9, actions::EJECT, long(400))),
        scene("hold-jettison", util(SeatMode::Mining).hold(9, actions::JETTISON_VOLATILE, long(1_200))),
        scene("hold-sent", nav().hold(10, actions::LEAVE_SEAT, long(1_700)).ended(Outcome::Accepted, long(500))),
        scene("hold-cancelled", nav().hold(10, actions::LEAVE_SEAT, long(700)).ended(Outcome::Cancelled, long(500))),
        scene("hold-not-connected", ship().hold(4, actions::SELF_DESTRUCT, long(1_700)).ended(Outcome::NotConnected, long(500))),
        scene("hold-too-soon", wpn().hold(9, actions::EJECT, long(1_700)).ended(Outcome::TooSoon, long(500))),
        scene("hold-refused", ship().hold(11, actions::ALL_POWER, long(1_700)).ended(Outcome::Refused, long(500))),
        scene("hold-no-answer", util(SeatMode::Mining).hold(9, actions::JETTISON_VOLATILE, long(1_700)).ended(Outcome::NoAnswer, long(500))),
        scene("hold-menu", {
            let mut it = nav().hold(10, actions::LEAVE_SEAT, long(1_700)).ended(Outcome::Accepted, long(500));
            it.page = CurrentPage::Registered(sc::PG_ROOT);
            it
        }),
        // Guns, or none.
        scene("wpn-no-guns", wpn().ship(|s| s.readouts.stores.as_mut().unwrap().guns.clear())),
        scene("wpn-one", wpn().ship(|s| s.readouts.stores.as_mut().unwrap().guns.truncate(1))),
        scene("wpn-five", wpn().ship(|s| guns(s, 5))),
        scene("wpn-long", wpn().ship(|s| {
            guns(s, 4);
            let stores = s.readouts.stores.as_mut().unwrap();
            stores.group = "Weapon Group 1 (Pilot and Turrets)".into();
            (stores.decoys, stores.noise) = (Some(188), Some(144));
            stores.guns[0].name = "Jericho XL Missile Launcher Array Extended".into();
            stores.guns[1].name = "Revenant".into();
            stores.guns[2].selected = false;
        })),
        scene("wpn-long-many", wpn().ship(|s| {
            guns(s, 24);
            for gun in &mut s.readouts.stores.as_mut().unwrap().guns { gun.name = "GVSR Repeater Extended Magazine Mk II".into(); }
        })),
        scene("wpn-unknown", wpn().ship(|s| {
            s.controls = Default::default();
            s.readouts.stores = None;
            s.readouts.shield_level = None;
        })),
        scene("wpn-not-fitted", wpn().ship(|s| {
            let c = &mut s.controls;
            (c.precision_lines, c.staggered_fire, c.gimbals_locked) = (Reading::NotFitted, Reading::NotFitted, Reading::NotFitted);
            (c.lag_pips, c.single_pips, c.master_mode) = (Reading::NotFitted, Reading::NotFitted, Reading::NotFitted);
        })),
        scene("wpn-switches", wpn().ship(|s| {
            let c = &mut s.controls;
            (c.precision_lines, c.staggered_fire, c.gimbals_locked) = (Reading::Is(false), Reading::Is(false), Reading::Is(true));
            (c.lag_pips, c.single_pips) = (Reading::Is(true), Reading::Is(true));
        })),
        // The ship.
        scene("ship-unknown", ship().ship(|s| s.controls = Default::default())),
        scene("ship-not-fitted", ship().ship(|s| {
            let c = &mut s.controls;
            (c.doors_open, c.doors_locked) = (Reading::NotFitted, Reading::NotFitted);
            (c.weapons, c.shields, c.engines, c.all_power) = (Reading::NotFitted, Reading::NotFitted, Reading::NotFitted, Reading::NotFitted);
        })),
        scene("ship-lamps", ship().ship(|s| {
            s.readouts.warnings.retain(|(name, _)| *name != "THR");
            lights(s, &[("PWR", Warning::Off), ("WPN", Warning::MinorFlashing), ("SHLD", Warning::Minor), ("COOL", Warning::MajorFlashing), ("QDRV", Warning::MinorFlashing)]);
            s.readouts.shield_faces = vec![100, 3, 25, 26];
            s.readouts.hull = Some(26);
        })),
        // A number of shields that the game doesn't have.
        scene("ship-odd", ship().ship(|s| s.readouts.shield_faces = vec![40; 3])),
        scene("ship-gone", ship().ship(|s| { s.readouts.shield_faces = vec![0]; s.readouts.hull = Some(0); })),
        // On foot.
        scene("plyr-long", plyr().ship(|s| {
            let player = s.readouts.player.as_mut().unwrap();
            player.crime_stat = Some(5);
            (player.health, player.oxygen, player.food, player.water) = (Some(100), Some(100), Some(100), Some(100));
            player.place = Some(Whereabouts { law: Some("People's Alliance of Levski and Surroundings".into()), armistice: false });
            let title = "Bounty: Very High Risk Target wanted for the destruction of three Hurston Dynamics haulers".into();
            s.readouts.contract = Some(Contract { title, seconds_left: Some(359_999) });
        })),
        scene("plyr-little", plyr().ship(|s| {
            s.readouts.player = Some(Player { health: Some(8), ..NOTHING_KNOWN });
            s.readouts.contract = Some(Contract { title: "Haul".into(), seconds_left: None });
        })),
        scene("plyr-unnamed", plyr().ship(|s| {
            s.readouts.player.as_mut().unwrap().place = Some(Whereabouts { law: Some(String::new()), armistice: true });
            s.readouts.contract = None;
        })),
        scene("plyr-contract", plyr().ship(|s| s.readouts.player = None)),
        scene("plyr-contract-unnamed", plyr().ship(|s| s.readouts.contract.as_mut().unwrap().title.clear())),
        scene("plyr-crime", plyr().ship(|s| {
            s.readouts.player = Some(Player { crime_stat: Some(3), ..NOTHING_KNOWN });
            s.readouts.contract = None;
        })),
        scene("plyr-nothing", plyr().ship(|s| (s.readouts.player, s.readouts.contract) = (Some(NOTHING_KNOWN), None))),
        // Tools.
        scene("util-turret", util(SeatMode::Turret).prices(none, &[Ores])),
        scene("util-unknown", util(SeatMode::Mining).ship(|s| s.controls = Default::default())),
        scene("util-unknown-dark", util(SeatMode::Mining).ship(|s| s.controls = Default::default()).prices(none, &[Ores])),
        scene("util-scan", util(SeatMode::Scan)),
        scene("util-old", util(SeatMode::Mining).prices(|uex| uex.status = UexStatus::Failed(Failure::RateLimited), &[])),
        scene("util-no-ores", util(SeatMode::Mining).prices(unwanted, &[])),
        scene("util-no-ores-old", util(SeatMode::Mining).prices(|uex| { unwanted(uex); uex.status = UexStatus::Failed(Failure::KeyRejected); }, &[])),
        // Where to refine: several as good, nothing known, only bad ones, and no figures.
        scene("util-tie", util(SeatMode::Mining).prices(none, &[Down(Panel::Ore); 8])),
        scene("util-not-known", util(SeatMode::Mining).prices(none, &[Down(Panel::Ore)])),
        scene("util-negative", util(SeatMode::Mining).prices(none, &[Down(Panel::Ore); 14])),
        scene("util-no-data", util(SeatMode::Mining).prices(|uex| uex.refineries = None, &[])),
        scene("util-long", util(SeatMode::Mining).ship(|s| { hurt(s); s.controls.seat_mode = Some(SeatMode::Mining); }).prices(samples::long_ways, &[])),
        scene("util-last", util(SeatMode::Mining).prices(none, &[Down(Panel::Ore); 17])),
        scene("trde-no-offers", trde().prices(|uex| uex.terminal_commodities.clear(), &[])),
        scene("filters-one", filters().prices(unwanted, &[Price, Raw])),
        scene("util-no-prices", util(SeatMode::Mining).prices(failed(Failure::KeyRejected), &[])),
        scene("util-none", util(SeatMode::Flight)),
        scene("mode-unknown", on(sc::PG_UTIL_SEAT_MODE, SeatMode::Flight).ship(|s| s.controls = Default::default())),
        scene("cntl-unknown", on(sc::PG_FLIGHT_CONTROLS, SeatMode::Flight).ship(|s| s.controls = Default::default())),
        scene("cntl-no-g", on(sc::PG_FLIGHT_CONTROLS, SeatMode::Flight).ship(|s| flight(s).g = None)),
        scene("cntl-off", on(sc::PG_FLIGHT_CONTROLS, SeatMode::Flight).ship(|s| {
            let c = &mut s.controls;
            for it in [&mut c.coupled, &mut c.stability, &mut c.esp, &mut c.g_safe, &mut c.wind_compensation, &mut c.gravity_compensation] { *it = Reading::Is(false); }
            for it in [&mut c.command_behaviour, &mut c.light_amplification, &mut c.proximity_assist, &mut c.cruise, &mut c.speed_limiter] { *it = Reading::Is(true); }
            flight(s).g = Some((-128, 245));
            flight(s).speed = -1_234;
        })),
        // Prices.
        scene("trde", trde()),
        scene("trde-pyro", trde().prices(none, &[System, System, Price, Size, Raw, Illegal, Harvest, Harvest, Place(0), Place(0)])),
        scene("trde-long", trde().prices(costly, &[])),
        scene("trde-loading", trde().prices(|uex| { *uex = UexData::default(); }, &[])),
        scene("trde-no-key", trde().prices(|uex| { *uex = UexData { status: UexStatus::NoKey, ..Default::default() }; }, &[])),
        scene("trde-no-connection", trde().prices(failed(Failure::NoConnection), &[])),
        scene("trde-key-rejected", trde().prices(failed(Failure::KeyRejected), &[])),
        scene("trde-blocked", trde().prices(failed(Failure::Blocked), &[])),
        scene("trde-rate-limited", trde().prices(failed(Failure::RateLimited), &[])),
        scene("trde-uex-error", trde().prices(failed(Failure::UexError), &[])),
        scene("trde-nothing", trde().prices(|uex| uex.status = UexStatus::Failed(Failure::NoConnection), &[System, System, System, Price, Size, Size, Size, Size, Size, Size, Size, Raw, Illegal, Harvest, Mineral, Refined])),
        scene("detail-nobody", trde().prices(unwanted, &[Price, System, Size, Expand])),
        scene("detail-not-here", trde().prices(none, &[Expand, System, System, System, Size, Size, Size, Size, Size, Size, Size])),
        scene("detail-loss", trde().prices(costly, &[Down(Panel::Goods), Expand])),
        scene("detail-dear", trde().prices(costly, &[Expand])),
        scene("detail-gone", trde().prices(none, &[Expand, Raw, Illegal])),
        scene("trde-scarce-long", trde().prices(recalled, &[System, Down(Panel::Goods)])),
        scene("trde-scarce-long-buy", trde().prices(recalled, &[Price])),
        scene("trde-last", trde().prices(none, &[Down(Panel::Goods); 46])),
        scene("trde-one", trde().prices(unwanted, &[Price])),
        scene("detail-only-sell", trde().ship(hurt).prices(none, &[&[Down(Panel::Goods); 6][..], &[Expand]].concat())),
        scene("detail-only-sell-here", trde().prices(none, &[&[System][..], &[Down(Panel::Goods); 6], &[Expand]].concat())),
        scene("detail-only-sell-long", trde().prices(recalled, &[Expand])),
        scene("detail-only-sell-kinds", trde().prices(recalled, &[Down(Panel::Goods), Expand])),
        scene("detail-only-buy", trde().prices(unwanted, &[Price, Expand])),
        scene("detail-neither", trde().prices(unwanted, &[Price, Expand, System, System, System, Size])),
        scene("filters-all", filters().prices(none, &[Mineral, Refined, Refined, Raw, Raw, Harvest, Harvest, Illegal, Illegal, Buyable])),
        scene("filters-old", filters().prices(|uex| uex.status = UexStatus::Failed(Failure::NoConnection), &[Price])),
        scene("filters-loading", filters().prices(|uex| *uex = UexData::default(), &[])),
        scene("planets-none", planets()),
        scene("planets-nyx", planets().prices(none, &[System, System, System, Place(0)])),
        scene("planets-stanton", planets().prices(none, &[System, Place(0), Place(3), Place(3)])),
        // The app itself.
        scene("start-three", on(PageId::INIT, SeatMode::Flight).mfd(3, 3)),
        scene("test-many", [3, 7, 12, 18].into_iter().fold(on(PageId::TEST, SeatMode::Flight), Stand::down)),
        // Buttons that are down: all of them at once, which shows every frame.
        scene("down-nav", all_down(nav())),
        scene("test-all", all_down(on(PageId::TEST, SeatMode::Flight))),
        scene("down-nav-abort", all_down(nav().ship(travel))),
        scene("down-nav-unknown", all_down(nav().ship(|s| s.controls = Default::default()))),
        scene("down-wpn", all_down(wpn().ship(hurt))),
        scene("down-ship", all_down(ship().ship(hurt))),
        scene("down-ship-unknown", all_down(ship().ship(|s| s.controls = Default::default()))),
        scene("down-util", all_down(util(SeatMode::Mining).ship(low_fuel))),
        scene("down-salvage", all_down(util(SeatMode::Salvage).ship(low_fuel))),
        scene("down-plyr", all_down(plyr().ship(low_fuel))),
        scene("down-cntl", all_down(on(sc::PG_FLIGHT_CONTROLS, SeatMode::Flight).ship(low_fuel))),
        scene("down-cntl-unknown", all_down(on(sc::PG_FLIGHT_CONTROLS, SeatMode::Flight).ship(|s| s.controls = Default::default()))),
        scene("down-mode", all_down(on(sc::PG_SEAT_MODE, SeatMode::Flight).ship(low_fuel))),
        scene("down-menu", all_down(on(sc::PG_ROOT, SeatMode::Flight).ship(low_fuel))),
        scene("down-binds", all_down(on(sc::PG_BINDS, SeatMode::Flight).ship(low_fuel))),
        scene("down-trde", all_down(trde().ship(low_fuel))),
        scene("down-filters", all_down(filters().ship(low_fuel))),
        scene("down-planets", all_down(planets().ship(low_fuel).prices(none, &[System, System]))),
        scene("down-sys", all_down(on(PageId::SYS, SeatMode::Flight).ship(low_fuel))),
        scene("down-root", all_down(on(PageId::ROOT, SeatMode::Flight).ship(low_fuel))),
        scene("down-games", all_down(on(PageId::GAMES, SeatMode::Flight).ship(low_fuel))),
        // The other light levels.
        scene("night-trde", trde()).at(Light::Night),
        scene("day-trde", trde()).at(Light::Day),
        scene("night-wpn", wpn().ship(hurt)).at(Light::Night),
        scene("day-hold", ship().hold(4, actions::SELF_DESTRUCT, long(900))).at(Light::Day),
    ]
}

/// The button that was held has just been let go.
fn let_go(mut stand: Stand) -> Stand {
    let prompt = stand.held.prompt.expect("something has been held");
    let stage = HoldStage::Due { at: stand.now };
    stand.held = Held::default();
    stand.held.prompt = Some(HoldPrompt { stage, ..prompt });
    stand
}

fn all_down(stand: Stand) -> Stand {
    (0..20).fold(stand, Stand::down)
}

/// The longest names there are, and prices and amounts of many digits.
fn costly(uex: &mut UexData) {
    let goods = [
        ("Re-Authorizer Cryptokey (Recalled)", 99_999_999, 101_000_000),
        ("Recycled Material Composite", 12_345_678, 22_000_000),
        ("Construction Materials", 1_234_567, 20),
        ("Ammunition - Size 12", 640_000, 700_000),
        ("Ammunition - Size 1", 630_000, 700_000),
        ("Year of the Rat Envelope", 34_567_890_000, 11),
        ("Tin", 1, 1),
    ];
    let goods = goods.map(|(name, sell, buy)| Offered {
        name,
        at: "Area18 Trade and Development Division",
        system: "Stanton",
        planet: "ArcCorp",
        sell,
        wanted: 1_234_567,
        buy,
        stock: 9_999,
        ..Default::default()
    });
    only(uex, &goods, 0);
    for row in uex.terminal_commodities.iter_mut().step_by(2) {
        row.prices.status_sell = 7;
        row.prices.status_buy = 1;
    }
}

/// The longest name, place and price that go together, for goods that
/// can only be sold, and one that can only be bought.
fn recalled(uex: &mut UexData) {
    let goods = Offered {
        name: "Year of the Rat Envelope",
        at: "Area18 Trade and Development Division",
        system: "Stanton",
        planet: "ArcCorp",
        sell: 34_913_568,
        ..Default::default()
    };
    let name = "Re-Authorizer Cryptokey (Recalled)";
    let recalled = Offered { name, sell: 190_000, wanted: 12, mineral: true, ..goods };
    let bought = Offered { name: "Tin", sell: 0, buy: 1_100, stock: 9, scarce: true, ..goods };
    only(uex, &[goods, recalled, bought], 0);
    uex.terminal_commodities[1].prices.status_sell = 6;
}

/// Something of every kind that nobody buys.
fn unwanted(uex: &mut UexData) {
    let goods = Offered {
        name: "Altruciatoxin",
        at: "Orison Gift Shop",
        system: "Stanton",
        planet: "Crusader",
        buy: 5_100,
        stock: 40,
        scarce: true,
        ..Default::default()
    };
    only(uex, &[goods], 0);
    let kinds = &mut uex.terminal_commodities[0].commodity;
    (kinds.is_mineral, kinds.is_refined, kinds.is_raw) = (1, 1, 1);
    (kinds.is_harvestable, kinds.is_illegal) = (1, 1);
}

/// Lights up these switches of the test page.
fn lit(mut stand: Stand, slots: &[u8]) -> Stand {
    let page = stand.registry.get_mut(PageId::TEST).expect("it is one of the pages");
    for slot in slots {
        if let Some(ButtonKind::Toggle { selected, .. }) = page.get_mut(*slot) {
            *selected = true;
        }
    }
    assert_eq!(stand.page, CurrentPage::Registered(PageId::TEST));
    stand
}

// Moments of a flight.

fn flight(ship: &mut ShipState) -> &mut Flight {
    ship.readouts.flight.as_mut().expect("the sample ship flies")
}

/// Without a place to go to.
fn drive(ship: &mut ShipState, phase: QuantumPhase, spool: u8, calibration: u8) {
    ship.controls.quantum = Reading::Is(phase);
    ship.readouts.quantum =
        Some(Quantum { spool, calibration, destination: None, eta_seconds: None, metres: None });
}

/// How the boards begin.
fn calibrating(ship: &mut ShipState) {
    drive(ship, QuantumPhase::Calibrating, 100, 64);
}

fn lights(ship: &mut ShipState, warnings: &[(&str, Warning)]) {
    light(ship, "COOL", Warning::Nominal);
    for (name, warning) in warnings {
        light(ship, name, *warning);
    }
}

fn flying(ship: &mut ShipState, mode: SeatMode) {
    ship.controls.master_mode = Reading::Is(MasterMode::Scm);
    ship.controls.seat_mode = Some(mode);
    drive(ship, QuantumPhase::Standby, 0, 0);
}

/// Above a planet.
fn high(ship: &mut ShipState) {
    let flight = flight(ship);
    (flight.altitude, flight.climb) = (Some(8_240), Some(12));
}

/// All is well.
fn cruise(ship: &mut ShipState) {
    flying(ship, SeatMode::Flight);
    lights(ship, &[]);
    ship.readouts.shield_faces = vec![100; 4];
    (ship.readouts.shield_level, ship.readouts.hull) = (Some(100), Some(100));
}

fn landing(ship: &mut ShipState) {
    ship.controls.gear = Reading::Is(Deploy::Deployed);
    ship.controls.vtol = Reading::Is(Deploy::Deployed);
    *flight(ship) = Flight {
        speed: 24,
        altitude: Some(412),
        climb: Some(-6),
        radar_altitude: Some(38),
        heading: 268,
        hydrogen_fuel: Some(27),
        quantum_fuel: Some(41),
        ..flight(ship).clone()
    };
}

fn low_fuel(ship: &mut ShipState) {
    flight(ship).hydrogen_fuel = Some(24);
}

fn travel(ship: &mut ShipState) {
    drive(ship, QuantumPhase::Traveling, 100, 64);
    let trip = ship.readouts.quantum.as_mut().expect("it has just been set");
    trip.destination = Some("Hurston".into());
    (trip.eta_seconds, trip.metres) = (Some(134), Some(25.3e9));
    flight(ship).speed = 283_000_000;
}

/// A missile is coming.
fn fight(ship: &mut ShipState) {
    flying(ship, SeatMode::Guns);
    lights(ship, &[("RADR", Warning::Major), ("MISL", Warning::MajorFlashing)]);
    let flight = flight(ship);
    (flight.speed, flight.heading) = (214, 217);
    flight.boost = Some(Boost { reserve: 22, low: true });
    ship.readouts.shield_faces = vec![54, 80, 22, 61];
    (ship.readouts.shield_level, ship.readouts.hull) = (Some(54), Some(87));
    let stores = ship.readouts.stores.as_mut().expect("the sample ship has guns");
    (stores.decoys, stores.noise) = (Some(14), Some(6));
}

fn trouble(ship: &mut ShipState) {
    flying(ship, SeatMode::Guns);
    ship.controls.weapons = Reading::Is(false);
    ship.controls.all_power = Reading::Is(false);
    lights(
        ship,
        &[
            ("PWR", Warning::Minor),
            ("THR", Warning::Major),
            ("WPN", Warning::Off),
            ("SHLD", Warning::MinorFlashing),
            ("COOL", Warning::Major),
            ("QDRV", Warning::Minor),
            ("RADR", Warning::Major),
            ("HIT", Warning::MajorFlashing),
        ],
    );
    ship.readouts.shield_faces = vec![54, 80, 22, 61];
    (ship.readouts.shield_level, ship.readouts.hull) = (Some(54), Some(63));
}

/// Badly, with all five alerts.
fn hurt(ship: &mut ShipState) {
    flying(ship, SeatMode::Guns);
    lights(
        ship,
        &[
            ("PWR", Warning::MajorFlashing),
            ("THR", Warning::MinorFlashing),
            ("WPN", Warning::Major),
            ("SHLD", Warning::Major),
            ("COOL", Warning::Major),
            ("QDRV", Warning::MajorFlashing),
            ("RADR", Warning::Major),
            ("PROX", Warning::Minor),
            ("MISL", Warning::Major),
            ("HIT", Warning::MajorFlashing),
        ],
    );
    *flight(ship) = Flight {
        speed: 188,
        heading: 217,
        altitude: Some(640),
        climb: Some(-38),
        radar_altitude: Some(152),
        hydrogen_fuel: Some(12),
        boost: Some(Boost { reserve: 22, low: true }),
        ..flight(ship).clone()
    };
    ship.readouts.shield_faces = vec![0; 4];
    (ship.readouts.shield_level, ship.readouts.hull) = (Some(0), Some(22));
    let stores = ship.readouts.stores.as_mut().expect("the sample ship has guns");
    (stores.decoys, stores.noise) = (Some(0), Some(1));
    stores.guns[1].ready = false;
    stores.guns[2].ready = false;
}

/// On foot, in bad air.
fn in_danger(ship: &mut ShipState) {
    ship.readouts.player = Some(Player {
        health: Some(22),
        oxygen: Some(46),
        food: Some(61),
        water: Some(9),
        breathable: Some(false),
        crime_stat: Some(2),
        place: Some(Whereabouts { law: None, armistice: false }),
    });
    let title = "Eliminate the Nine Tails Squad Leader".into();
    ship.readouts.contract = Some(Contract { title, seconds_left: Some(412) });
}

/// Many guns, the first four in the group.
fn armed(ship: &mut ShipState, count: usize) {
    const GUNS: [&str; 6] = [
        "CF-337 Panther Repeater",
        "M6A Laser Cannon",
        "Attrition-4 Repeater",
        "M5A Laser Cannon",
        "Deadbolt III Cannon",
        "AD4B Ballistic Gatling",
    ];
    lights(ship, &[("RADR", Warning::Minor), ("MISL", Warning::Nominal)]);
    ship.readouts.shield_level = Some(72);
    let stores = ship.readouts.stores.as_mut().expect("the sample ship has guns");
    (stores.decoys, stores.noise) = (Some(48), Some(24));
    let gun = |i: usize| Gun {
        name: GUNS[i / 2].into(),
        selected: i < 4,
        powered: i != 5,
        ready: i != 3,
    };
    stores.guns = (0..count).map(gun).collect();
}

fn no_shields(ship: &mut ShipState) {
    flying(ship, SeatMode::Guns);
    lights(ship, &[("RADR", Warning::Minor)]);
    ship.readouts.warnings.retain(|(name, _)| *name != "SHLD");
    ship.readouts.shield_faces.clear();
    (ship.readouts.shield_level, ship.readouts.hull) = (None, Some(74));
    let stores = ship.readouts.stores.as_mut().expect("the sample ship has guns");
    (stores.decoys, stores.noise) = (Some(8), None);
    stores.guns.truncate(2);
    for gun in &mut stores.guns {
        gun.name = "M3A Laser Cannon".into();
    }
}

// Prices that make the lists of the boards.

/// A commodity at a terminal: what it sells for there, how much is wanted, what it costs
/// there and how much there is. 0 is not traded, or an amount that isn't known.
#[derive(Clone, Copy, Default)]
struct Offered {
    name: &'static str,
    at: &'static str,
    system: &'static str,
    planet: &'static str,
    sell: i64,
    wanted: i64,
    buy: i64,
    stock: i64,
    /// Whether the stock is nearly gone.
    scarce: bool,
    mineral: bool,
    refined_ore: bool,
}

fn row(offered: Offered) -> TerminalCommodity {
    let Offered { name, at, system, planet, sell, wanted, buy, stock, scarce, .. } = offered;
    TerminalCommodity {
        prices: CommodityPricesAll {
            commodity_name: name.into(),
            terminal_name: at.into(),
            price_buy: buy.to_string(),
            price_sell: sell.to_string(),
            scu_buy: stock.to_string(),
            scu_sell: wanted.to_string(),
            status_buy: if scarce { 2 } else { 4 },
            status_sell: 4,
            ..Default::default()
        },
        commodity: Commodity {
            name: name.into(),
            is_mineral: offered.mineral.into(),
            is_refined: offered.mineral.into(),
            is_buyable: 1,
            is_refined_ore: offered.refined_ore,
            ..Default::default()
        },
        terminal: Some(Terminal {
            name: at.into(),
            star_system_name: system.into(),
            planet_name: Some(planet.into()),
            max_container_size: 32,
            ..Default::default()
        }),
    }
}

/// Only these, and so many more that are worth less than any of them.
fn only(uex: &mut UexData, offered: &[Offered], more: usize) {
    let like = *offered.last().expect("a board lists something");
    let mut rows: Vec<_> = offered.iter().copied().map(row).collect();
    rows.extend((0..more).map(|i| {
        let mut row = row(Offered { sell: like.sell.min(1), buy: like.buy.min(1), ..like });
        row.commodity.name = format!("Goods {i}");
        row
    }));
    uex.terminal_commodities = rows;
}

fn best_goods(uex: &mut UexData) {
    let goods = [
        ("Saldynium (Ore)", "ArcCorp 045", 0, 34_000_000),
        ("Luminalia Gift", "TDD Area 18", 7, 5_500_000),
        ("Year of the Rat Envelope", "Nyx Gateway", 0, 2_200_000),
        ("Sadaryx", "CBD Lorville", 0, 500_000),
        ("Icepick Cryptokey", "TDD New Babbage", 0, 390_000),
        ("Funt Cryptokey", "CBD Lorville", 7, 360_000),
        ("Walesko Cryptokey", "CBD Lorville", 0, 200_000),
        ("Re-Authorizer Cryptokey", "CBD Lorville", 0, 190_000),
        ("Quantainium", "ArcCorp 141", 0, 170_000),
        ("Stileron", "Deakins Research", 0, 150_000),
        ("Savrilium", "TDD Orison", 0, 130_000),
        ("Neograph", "Rayari Cantwell", 21, 100_000),
        ("Atlasium", "HDMS-Oparei", 29, 96_000),
        ("Riccite", "ArcCorp 141", 0, 91_000),
        ("Partillium", "GrimHEX", 0, 85_000),
        ("Sunset Berries", "Rayari Deltana", 11, 82_000),
    ];
    let goods = goods.map(|(name, at, wanted, sell)| Offered {
        name,
        at,
        system: "Stanton",
        wanted,
        sell,
        ..Default::default()
    });
    only(uex, &goods, 7 * 14 - 16);
}

fn best_ores(uex: &mut UexData) {
    let ores = [
        ("Quantainium", "ArcCorp 141", "Stanton", 170_000),
        ("Savrilium", "The Golden Riviera", "Pyro", 150_000),
        ("Stileron", "Deakins Research", "Stanton", 150_000),
        ("Riccite", "ArcCorp 141", "Stanton", 91_000),
        ("Lindinium", "TDD Area 18", "Stanton", 51_000),
        ("Ouratite", "TDD New Babbage", "Stanton", 46_000),
        ("Bexalite", "Sacren's Plot", "Pyro", 34_000),
        ("Borase", "Gaslight", "Pyro", 33_000),
        ("Gold", "TDD Area 18", "Stanton", 31_000),
        ("Taranite", "TDD New Babbage", "Stanton", 28_000),
        ("Beryl", "HUR-L4", "Stanton", 22_000),
        ("Cobalt", "Shubin SCD-1", "Stanton", 22_000),
        ("Tungsten", "Megumi", "Pyro", 12_000),
        ("Agricium", "ARC-L3", "Stanton", 11_000),
        ("Titanium", "Megumi", "Pyro", 10_000),
        ("Diamond", "HUR-L1", "Stanton", 9_700),
    ];
    let ores = ores.map(|(name, at, system, sell)| Offered {
        name,
        at,
        system,
        sell,
        mineral: true,
        refined_ore: true,
        ..Default::default()
    });
    only(uex, &ores, 0);
}

fn refined(uex: &mut UexData) {
    let metals = [
        ("Quantainium", 170_000),
        ("Stileron", 150_000),
        ("Savrilium", 130_000),
        ("Riccite", 91_000),
        ("Lindinium", 51_000),
        ("Ouratite", 46_000),
    ];
    let metals = metals.map(|(name, sell)| {
        let (at, system) = ("TDD Orison", "Stanton");
        Offered { name, at, system, sell, mineral: true, ..Default::default() }
    });
    only(uex, &metals, 27 - 6);
}

fn of_pyro(uex: &mut UexData) {
    let goods = [
        ("Luminalia Gift", 5_000_000),
        ("Year of the Rat Envelope", 2_000_000),
        ("Hadanite", 570_000),
        ("Maze", 230_000),
        ("Quantainium", 170_000),
        ("Stileron", 140_000),
    ];
    let goods = goods.map(|(name, sell)| {
        let (at, system, planet) = ("Checkmate", "Pyro", "Monox");
        Offered { name, at, system, planet, sell, ..Default::default() }
    });
    only(uex, &goods, 77 - 6);
}

/// Three minerals cost more than cobalt, and 13 cost less.
fn cobalt(uex: &mut UexData) {
    let cobalt = Offered { name: "Cobalt", system: "Stanton", mineral: true, ..Default::default() };
    let wanted = [
        ("Shubin SCD-1", 0, 22_000),
        ("CBD Lorville", 0, 20_000),
        ("TDD Orison", 0, 20_000),
        ("TDD Area 18", 0, 19_000),
        ("TDD New Babbage", 287, 19_000),
        ("GrimHEX", 0, 18_000),
    ];
    let sold = [
        ("HDMS-Edmond", 110, 18_270),
        ("HDMS-Oparei", 18, 18_270),
        ("Shubin SM0-10", 258, 19_140),
        ("Shubin SM0-13", 258, 19_140),
        ("Shubin SM0-22", 258, 19_140),
        ("ArcCorp 045", 258, 20_000),
        ("ArcCorp 048", 258, 20_000),
        ("ArcCorp 056", 258, 20_000),
    ];
    let mut offered =
        Vec::from(wanted.map(|(at, wanted, sell)| Offered { at, wanted, sell, ..cobalt }));
    offered.extend(["Gold", "Quantainium", "Stileron"].map(|name| Offered {
        name,
        at: "HDMS-Edmond",
        buy: 30_000,
        ..cobalt
    }));
    offered.extend(sold.map(|(at, stock, buy)| Offered {
        at,
        stock,
        buy,
        scarce: stock < 20,
        ..cobalt
    }));
    only(uex, &offered, 13);
}
