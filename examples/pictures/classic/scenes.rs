//! The scenes of Classic. Those without an `x-` are in the guides. The tests of the app
//! have them too, so nothing here knows about the picture tool.

use std::time::Duration;

use game_mfd::buttons::GameOutput;
use game_mfd::classic::settings::MfdSettings;
use game_mfd::f16::PageId;
use game_mfd::f16::formats::FormatKey;
use game_mfd::f16::star_citizen as sc;
use game_mfd::input::HoldStage;
use game_mfd::ship::{
    Boost, Deploy, MasterMode, Quantum, QuantumPhase, Reading, SeatMode, ShipState, Warning,
};
use game_mfd::telemetry::Outcome;
use game_mfd::trade::{Panel, TradeKey};
use game_mfd::uex::{Failure, UexData, UexStatus};

use crate::samples::{self, OreCase, guns, light};
use crate::stand::Stand;

pub struct Scene {
    pub name: &'static str,
    pub stand: Stand,
    pub settings: MfdSettings,
    prices: fn(&mut UexData),
    keys: Vec<TradeKey>,
    /// The button that is held, after a call of `hold`.
    held: u8,
}

impl Scene {
    fn new(name: &'static str, page: PageId, mode: SeatMode) -> Self {
        let mut stand = Stand::new(page, mode);
        // The key for the others on SYS isn't there, so that these pictures are the same
        // however many designs there are.
        stand.design_key = false;
        if page == sc::PG_BINDS {
            stand.formats.press(FormatKey::Pick(page), stand.page);
        }
        let settings = MfdSettings::default();
        Self { name, stand, settings, prices: |_| (), keys: Vec::new(), held: 0 }
    }

    fn stand(self, change: impl FnOnce(Stand) -> Stand) -> Self {
        Self { stand: change(self.stand), ..self }
    }

    /// Changes the ship.
    fn ship(self, change: fn(&mut ShipState)) -> Self {
        self.stand(|stand| stand.ship(change))
    }

    fn prices(self, prices: fn(&mut UexData)) -> Self {
        let keys = self.keys.clone();
        Self { prices, ..self.stand(|stand| stand.prices(prices, &keys)) }
    }

    fn keys(self, keys: &[TradeKey]) -> Self {
        let prices = self.prices;
        Self { keys: keys.to_vec(), ..self.stand(|stand| stand.prices(prices, keys)) }
    }

    fn palette(self, palette_idx: usize) -> Self {
        Self { settings: MfdSettings { palette_idx }, ..self }
    }

    /// The button at `slot` is down, for its outline.
    fn down(self, slot: u8) -> Self {
        self.stand(|stand| stand.down(slot))
    }

    /// The button at `slot` has been held for so many milliseconds.
    fn hold(self, slot: u8, millis: u64) -> Self {
        let seen = self.stand.seen();
        let button = seen.buttons.and_then(|page| page.get(slot));
        let output = button.and_then(|button| button.output(&seen.ship.controls));
        let Some(GameOutput::Action(action)) = output else {
            panic!("{}: nothing to hold at {slot}", self.name)
        };
        let held = Duration::from_millis(millis);
        Self { held: slot, ..self.stand(|stand| stand.hold(slot, action, held)) }
    }

    /// Lets go of it early. The game hasn't said yet that the hold is off.
    fn let_go(self) -> Self {
        self.stand(|mut stand| {
            let mut prompt = stand.held.prompt.take().expect("something is held");
            prompt.stage = HoldStage::Due { at: prompt.since };
            stand.held = Default::default();
            stand.held.prompt = Some(prompt);
            stand
        })
    }

    /// What became of the hold. The button is still down, if it wasn't let go of.
    fn outcome(self, outcome: Outcome) -> Self {
        let (slot, page) = (self.held, self.stand.page);
        let down = self.stand.held.is_held(slot, page);
        self.stand(|stand| {
            let mut stand = stand.ended(outcome, Duration::ZERO);
            if down {
                stand.held.press(slot, page, true);
            }
            stand
        })
    }
}

const DOWN: TradeKey = TradeKey::Down(Panel::Goods);

/// Every picture. Those without an `x-` are in the guides.
#[rustfmt::skip]
pub fn scenes() -> Vec<Scene> {
    use SeatMode::{Flight, Guns, Mining, Salvage, Scan, Turret};
    use TradeKey::*;
    let on = Scene::new;
    // What is left of Stanton's prices, and the third line of them.
    let legal = [System, Raw, Raw, Illegal, Illegal];
    let third = [&legal[..], &[DOWN, DOWN]].concat();
    let details = [&[Price][..], &legal, &[Mineral, DOWN, DOWN, DOWN, Expand]].concat();
    let destruct = |name, millis| on(name, sc::PG_SHIP_OPS, Flight).hold(4, millis);
    let nav = |name, ship| on(name, sc::PG_NAV_OPS, Flight).ship(ship);
    fn low_fuel(s: &mut ShipState) {
        s.readouts.flight.as_mut().unwrap().quantum_fuel = Some(24);
    }
    fn all_alerts(s: &mut ShipState) {
        s.readouts.flight.as_mut().unwrap().hydrogen_fuel = Some(9);
        for name in ["PROX", "HIT", "MISL", "SHLD"] {
            light(s, name, Warning::Major);
        }
    }
    /// How far the drive has spooled and calibrated, the seconds left and how far.
    fn trip(
        s: &mut ShipState,
        phase: QuantumPhase,
        [spool, calibration]: [u8; 2],
        to: Option<&str>,
        eta_seconds: Option<u32>,
        metres: Option<f64>,
    ) {
        s.controls.quantum = Reading::Is(phase);
        let destination = to.map(str::to_string);
        let trip = Quantum { spool, calibration, destination, eta_seconds, metres };
        s.readouts.quantum = Some(trip);
    }
    let ore = |it: OreCase| {
        let scene = on(it.name, sc::PG_UTIL_ORE, Mining).prices(it.prices).keys(&it.keys);
        if it.alerts { scene.ship(all_alerts) } else { scene }
    };
    let far = [vec![Down(Panel::Ore); 3], vec![RefineAt { up: false }; 9]].concat();
    let mut scenes = vec![
        on("start", PageId::INIT, Flight),
        on("nav", sc::PG_NAV_OPS, SeatMode::Quantum)
            .ship(|s| trip(s, QuantumPhase::Calibrating, [100, 64], None, None, None)),
        on("nav-aligning", sc::PG_NAV_OPS, SeatMode::Quantum).ship(|s| {
            trip(s, QuantumPhase::Aligning, [100, 100], Some("Hurston"), None, None);
            s.readouts.flight.as_mut().unwrap().speed = 0;
        }),
        on("flight-settings", sc::PG_FLIGHT_CONTROLS, Flight),
        on("modes", sc::PG_SEAT_MODE, Flight),
        on("menu", sc::PG_ROOT, Flight),
        on("ship", sc::PG_SHIP_OPS, Flight),
        on("warnings", sc::PG_NAV_OPS, Flight).ship(samples::all_warnings),
        on("faults", sc::PG_SHIP_OPS, Flight).ship(samples::faults),
        on("player", sc::PG_PLAYER_OPS, Flight),
        on("weapons", sc::PG_WEAPON_OPS, Guns).ship(|s| light(s, "MISL", Warning::Major)),
        on("mining", sc::PG_UTIL_OPS, Mining),
        on("ore-details", sc::PG_UTIL_ORE, Mining).keys(&[Down(Panel::Ore); 3]),
        on("salvage", sc::PG_UTIL_OPS, Salvage),
        on("scanning", sc::PG_UTIL_OPS, Scan),
        on("prices", sc::PG_COMMODITY, Flight).keys(&third),
        on("price-details", sc::PG_COMMODITY, Flight).keys(&details),
        on("price-filters", sc::PG_COMMODITY_CONTROL, Flight).keys(&[Reset, System, Mineral, Raw, Raw]),
        on("price-planets", sc::PG_COMMODITY_PLANETS, Flight)
            .keys(&[Reset, System, System, Place(2), Place(2), Place(5), Place(5)]),
        on("binds", sc::PG_BINDS, Flight),
        on("hold", sc::PG_SHIP_OPS, Flight).hold(4, 480),
        on("power-off", sc::PG_SHIP_OPS, Flight).hold(12, 480),

        // The app's own pages.
        on("x-root", PageId::ROOT, Flight),
        on("x-games", PageId::GAMES, Flight),
        on("x-sys", PageId::SYS, Flight),
        on("x-test", PageId::TEST, Flight).down(12),
        on("x-blank", PageId::EMPTY, Flight),
        on("x-modes-weapons", sc::PG_WEAPON_SEAT_MODE, Guns),
        on("x-modes-unknown", sc::PG_UTIL_SEAT_MODE, Flight).ship(|s| s.controls.seat_mode = None),

        // Ships in trouble, ships that lack something, and no data at all.
        on("x-guns10", sc::PG_WEAPON_OPS, Guns).ship(|s| { guns(s, 10); light(s, "RADR", Warning::Minor); }),
        on("x-guns12", sc::PG_WEAPON_OPS, Guns).ship(|s| {
            guns(s, 12);
            s.readouts.shield_level = Some(0);
            s.readouts.hull = Some(22);
            all_alerts(s);
            light(s, "RADR", Warning::MajorFlashing);
        }),
        on("x-noshield", sc::PG_WEAPON_OPS, Guns).ship(|s| {
            s.readouts.shield_level = None;
            s.readouts.shield_faces.clear();
            let stores = s.readouts.stores.as_mut().unwrap();
            stores.decoys = None;
            stores.group.clear();
        }),
        on("x-shiphurt", sc::PG_SHIP_OPS, Flight).ship(|s| {
            s.readouts.shield_faces = vec![18, 74, 0, 62];
            s.readouts.hull = Some(41);
            s.readouts.warnings.iter_mut().for_each(|light| light.1 = Warning::Off);
            light(s, "THR", Warning::Major);
            light(s, "HIT", Warning::Major);
            s.controls.weapons = Reading::Is(false);
            s.controls.all_power = Reading::Is(false);
        }),
        on("x-ship2", sc::PG_SHIP_OPS, Flight).ship(|s| {
            s.readouts.shield_faces = vec![100, 85];
            s.readouts.warnings.retain(|light| light.0 != "QDRV");
        }),
        on("x-ship1", sc::PG_SHIP_OPS, Flight).ship(|s| {
            s.readouts.shield_faces = vec![100];
            s.readouts.warnings.retain(|light| light.0 == "PWR" || light.0 == "THR");
        }),
        on("x-util", sc::PG_UTIL_OPS, Flight),
        on("x-util-turret", sc::PG_UTIL_OPS, Turret),
        on("x-nothing", sc::PG_WEAPON_OPS, Flight).ship(|s| *s = ShipState::default()),
        on("x-nothing-nav", sc::PG_NAV_OPS, Flight).ship(|s| *s = ShipState::default()),
        on("x-nothing-ship", sc::PG_SHIP_OPS, Flight).ship(|s| *s = ShipState::default()),
        on("x-nothing-player", sc::PG_PLAYER_OPS, Flight).ship(|s| *s = ShipState::default()),
        on("x-nothing-settings", sc::PG_FLIGHT_CONTROLS, Flight).ship(|s| *s = ShipState::default()),
        on("x-player-hurt", sc::PG_PLAYER_OPS, Flight).ship(|s| {
            let player = s.readouts.player.as_mut().unwrap();
            (player.health, player.oxygen) = (Some(24), Some(45));
            (player.food, player.water) = (Some(9), Some(25));
            (player.breathable, player.crime_stat) = (Some(false), Some(3));
            player.place = Some(game_mfd::ship::Place { law: Some(String::new()), armistice: false });
            let contract = s.readouts.contract.as_mut().unwrap();
            contract.title = "Combat Gauntlet: Scenario #3 with more words than fit on two lines".into();
            contract.seconds_left = Some(3_725);
        }),

        // Quantum travel and flying near the ground.
        nav("x-nav-landing", |s| {
            let flight = s.readouts.flight.as_mut().unwrap();
            (flight.altitude, flight.radar_altitude, flight.climb) = (Some(25_340), Some(900), Some(-12));
            (flight.heading, flight.boost) = (213, Some(Boost { reserve: 9, low: true }));
            (s.controls.gear, s.controls.vtol) = (Reading::Is(Deploy::Deployed), Reading::Is(Deploy::Moving));
        }),
        nav("x-nav-unknown", |s| {
            s.controls = Default::default();
            s.readouts.quantum = None;
        }),
        nav("x-nav-unfitted", |s| {
            (s.controls.gear, s.controls.vtol) = (Reading::NotFitted, Reading::NotFitted);
            (s.controls.master_mode, s.controls.quantum) = (Reading::NotFitted, Reading::NotFitted);
            s.readouts.quantum = None;
            s.readouts.flight.as_mut().unwrap().quantum_fuel = None;
        }),
        nav("x-nav-spooling", |s| {
            s.controls.master_mode = Reading::Is(MasterMode::Nav);
            trip(s, QuantumPhase::Spooling, [43, 0], None, None, None);
        }),
        on("x-nav-ready", sc::PG_NAV_OPS, SeatMode::Quantum),
        on("x-nav-travelling", sc::PG_NAV_OPS, SeatMode::Quantum).ship(|s| {
            trip(s, QuantumPhase::Traveling, [100, 100], Some("Seraphim Station"), Some(4), Some(310e6));
            s.readouts.flight.as_mut().unwrap().speed = 158_000_000;
        }),
        on("x-nav-close", sc::PG_NAV_OPS, SeatMode::Quantum).ship(|s| {
            trip(s, QuantumPhase::Cooldown, [0, 0], Some("Seraphim Station"), None, Some(730e3));
        }),

        // The alerts, next to every kind of page.
        on("x-f-prices", sc::PG_COMMODITY, Flight).keys(&third).ship(low_fuel),
        on("x-f-details", sc::PG_COMMODITY, Flight).keys(&details).ship(low_fuel),
        on("x-f-mining", sc::PG_UTIL_OPS, Mining).ship(all_alerts),
        on("x-f-salvage", sc::PG_UTIL_OPS, Salvage).ship(all_alerts),
        on("x-f-nav", sc::PG_NAV_OPS, SeatMode::Quantum).ship(low_fuel),
        on("x-f-ship", sc::PG_SHIP_OPS, Flight).ship(low_fuel),
        on("x-f-sys", PageId::SYS, Flight).ship(all_alerts),
        on("x-f-flashing", sc::PG_NAV_OPS, Flight).ship(|s| {
            light(s, "PROX", Warning::MinorFlashing);
            light(s, "MISL", Warning::MajorFlashing);
        }),

        // Prices: long lists and names, filters, and reasons for having none.
        on("x-prices-all", sc::PG_COMMODITY, Flight),
        on("x-prices-page2", sc::PG_COMMODITY, Flight).keys(&[DOWN; 18]),
        on("x-prices-buy", sc::PG_COMMODITY, Flight).keys(&[Price, Size, Harvest]),
        on("x-prices-alert", sc::PG_COMMODITY, Flight).keys(&[Mineral, Refined, Raw, Harvest, Illegal, Buyable, Reset, Mineral, Raw, Raw])
            .prices(|uex| uex.status = UexStatus::Failed(Failure::RateLimited)),
        on("x-prices-none", sc::PG_COMMODITY, Flight).keys(&[Mineral, Harvest]),
        on("x-prices-loading", sc::PG_COMMODITY, Flight).prices(|uex| *uex = UexData::default()),
        on("x-prices-nokey", sc::PG_COMMODITY, Flight)
            .prices(|uex| *uex = UexData { status: UexStatus::NoKey, ..Default::default() }),
        on("x-prices-offline", sc::PG_COMMODITY, Flight)
            .prices(|uex| *uex = UexData { status: UexStatus::Failed(Failure::NoConnection), ..Default::default() }),
        on("x-prices-old", sc::PG_COMMODITY, Flight).prices(|uex| {
            uex.fetched = uex.fetched.map(|at| at - Duration::from_secs(3 * 3600));
            uex.status = UexStatus::Failed(Failure::NoConnection);
        }),
        on("x-details-long", sc::PG_COMMODITY, Flight).keys(&[DOWN, Expand])
            .prices(|uex| uex.status = UexStatus::Failed(Failure::UexError)),
        on("x-details-nobody", sc::PG_COMMODITY, Flight).keys(&[DOWN, DOWN, Expand, System, System, System, Size, Size]),
        on("x-details-off-list", sc::PG_COMMODITY, Flight).keys(&[DOWN, Expand, Raw]),
        // The answer: long and dear, in one star system, on the last page, and with no margin.
        on("x-prices-long", sc::PG_COMMODITY, Flight).keys(&[DOWN]).ship(all_alerts).prices(recalled),
        on("x-prices-dear", sc::PG_COMMODITY, Flight).ship(all_alerts).prices(recalled),
        on("x-prices-here", sc::PG_COMMODITY, Flight).keys(&[System, DOWN, DOWN, DOWN]),
        on("x-prices-last", sc::PG_COMMODITY, Flight).keys(&[DOWN; 45]),
        on("x-details-loss", sc::PG_COMMODITY, Flight).keys(&[Expand]).prices(|uex| {
            recalled(uex);
            uex.terminal_commodities[0].prices.price_buy = "35000000".into();
            uex.terminal_commodities[0].prices.status_buy = 2;
        }),
        on("x-details-sell", sc::PG_COMMODITY, Flight).keys(&[Expand]).ship(all_alerts).prices(recalled),
        on("x-details-buy", sc::PG_COMMODITY, Flight).keys(&[Price, Expand]).prices(recalled),
        on("x-details-neither", sc::PG_COMMODITY, Flight).keys(&[Expand, System, System, Size]).prices(recalled),
        on("x-filters-many", sc::PG_COMMODITY_CONTROL, Flight).keys(&[Raw, Raw, Harvest, Harvest, Price]),
        on("x-filters-none", sc::PG_COMMODITY_CONTROL, Flight).keys(&[Mineral, Harvest]),
        on("x-filters-nokey", sc::PG_COMMODITY_CONTROL, Flight)
            .prices(|uex| *uex = UexData { status: UexStatus::NoKey, ..Default::default() }),
        on("x-planets-no-system", sc::PG_COMMODITY_PLANETS, Flight),
        on("x-planets-one", sc::PG_COMMODITY_PLANETS, Flight).keys(&[System, Place(2)])
            .prices(|uex| uex.status = UexStatus::Failed(Failure::KeyRejected)),
        on("x-ores-line", sc::PG_UTIL_OPS, Mining).keys(&[Down(Panel::Ore); 17]),
        // Where to refine: several as good, nothing known, only bad ones, and no figures.
        on("x-ores-tie", sc::PG_UTIL_OPS, Mining).keys(&[Down(Panel::Ore); 8]),
        on("x-ores-unknown", sc::PG_UTIL_OPS, Mining).keys(&[Down(Panel::Ore)]),
        on("x-ores-negative", sc::PG_UTIL_OPS, Mining).keys(&[Down(Panel::Ore); 14]),
        on("x-ores-no-data", sc::PG_UTIL_OPS, Mining).ship(all_alerts).prices(|uex| uex.refineries = None),
        on("x-ores-long", sc::PG_UTIL_OPS, Mining).ship(all_alerts).prices(samples::long_ways),
        on("x-ores-old", sc::PG_UTIL_OPS, Mining).prices(|uex| {
            uex.fetched = uex.fetched.map(|at| at - Duration::from_secs(47 * 3600));
            uex.status = UexStatus::Failed(Failure::NoConnection);
        }),
        on("x-ores-hidden", sc::PG_UTIL_OPS, Mining).keys(&[Ores]),
        on("x-ores-alert", sc::PG_UTIL_OPS, Flight).prices(|uex| uex.status = UexStatus::Failed(Failure::Blocked)),
        on("x-ores-nokey", sc::PG_UTIL_OPS, Mining)
            .prices(|uex| *uex = UexData { status: UexStatus::NoKey, ..Default::default() }),

        // Every button that has to be held, and every way for it to end.
        on("x-hold-eject", sc::PG_WEAPON_OPS, Guns).hold(9, 700),
        on("x-hold-seat", sc::PG_NAV_OPS, Flight).hold(10, 700),
        on("x-hold-cargo", sc::PG_UTIL_OPS, Mining).hold(9, 700).ship(all_alerts),
        on("x-hold-all", sc::PG_SHIP_OPS, Flight).hold(11, 700),
        on("x-hold-engines", sc::PG_SHIP_OPS, Flight).hold(13, 900),
        on("x-hold-weapons", sc::PG_SHIP_OPS, Flight).hold(14, 100),
        destruct("x-hold-due", 1_600),
        destruct("x-hold-let-go", 600).let_go(),
        destruct("x-hold-cancelled", 600).let_go().outcome(Outcome::Cancelled),
        destruct("x-hold-accepted", 1_600).outcome(Outcome::Accepted),
        destruct("x-hold-offline", 1_600).outcome(Outcome::NotConnected),
        destruct("x-hold-too-soon", 1_600).outcome(Outcome::TooSoon),
        destruct("x-hold-refused", 1_600).outcome(Outcome::Refused),
        destruct("x-hold-no-answer", 1_600).outcome(Outcome::NoAnswer),

        // The other colours.
        on("x-colours1", sc::PG_WEAPON_OPS, Guns).palette(1).ship(all_alerts),
        on("x-colours2", sc::PG_COMMODITY, Flight).palette(2),
        on("x-colours3", sc::PG_NAV_OPS, Flight).palette(3).ship(low_fuel).down(12),
        on("x-colours4", sc::PG_SHIP_OPS, Flight).palette(4).down(13),
        on("x-colours5", sc::PG_PLAYER_OPS, Flight).palette(5),
        on("ore-colours1", sc::PG_UTIL_ORE, Mining).keys(&far).palette(1),
        on("ore-colours5", sc::PG_UTIL_ORE, Mining).keys(&far).palette(5),
        on("ore-down", sc::PG_UTIL_ORE, Mining).down(0).down(15),
    ];
    scenes.extend(samples::one_ore().into_iter().map(ore));
    scenes
}

/// The longest names at the longest place: one that is dear, one that is scarce, and one
/// that is only for sale.
fn recalled(uex: &mut UexData) {
    let place = "Area18 Trade and Development Division";
    uex.terminal_commodities.retain(|tc| tc.prices.terminal_name == place);
    uex.terminal_commodities.truncate(3);
    let names = ["Year of the Rat Envelope", "Re-Authorizer Cryptokey (Recalled)", "Waste"];
    let prices = [(34_913_568, 0), (190_000, 0), (0, 1_100)];
    for ((tc, name), (sell, buy)) in uex.terminal_commodities.iter_mut().zip(names).zip(prices) {
        tc.commodity.name = name.into();
        (tc.commodity.is_refined, tc.commodity.is_illegal) = (0, 1);
        (tc.prices.price_sell, tc.prices.price_buy) = (sell.to_string(), buy.to_string());
        (tc.prices.status_sell, tc.prices.status_buy) = (6, 2);
        tc.prices.scu_sell = "12".into();
    }
}
