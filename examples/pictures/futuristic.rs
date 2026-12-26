//! The pages of Futuristic. A scene whose name begins with `b-` is one of the boards
//! that the design was accepted as, and is compared with its picture. `x-` are states
//! that no board shows, and the rest is for the guide.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use game_mfd::actions;
use game_mfd::buttons::{GameAction, Press};
use game_mfd::design::Design;
use game_mfd::f16::{CurrentPage, PageId};
use game_mfd::futuristic::pages::*;
use game_mfd::futuristic::{self, State};
use game_mfd::input::Held;
use game_mfd::scripts::Kept;
use game_mfd::ship::{
    Boost, Contract, Controls, Deploy, Flight, Gun, MasterMode, Place, Player, Quantum,
    QuantumPhase, Reading, SeatMode, ShipState, Tool, Warning,
};
use game_mfd::telemetry::{CONFIRM_SETTLE, Outcome};
use game_mfd::trade::{Panel, TradeKey};
use game_mfd::uex::{
    Commodity, CommodityPricesAll, Failure, Terminal, TerminalCommodity, UexData, UexStatus,
};

use crate::samples::{self, OreCase};
use crate::stand::Stand;
use crate::{Shot, painted};

struct Scene {
    name: &'static str,
    stand: Stand,
    state: State,
}

pub fn names() -> Vec<&'static str> {
    scenes().iter().map(|scene| scene.name).collect()
}

/// Draws the scenes that `wanted` picks by name.
pub fn shots(wanted: impl Fn(&str) -> bool) -> Vec<Shot> {
    let draw = |scene: Scene| {
        painted(scene.name, &futuristic::draw(&scene.stand.seen(), &scene.state))
    };
    scenes().into_iter().filter(|scene| wanted(scene.name)).map(draw).collect()
}

fn scenes() -> Vec<Scene> {
    let mut scenes = boards();
    scenes.extend(others());
    scenes.extend(guide());
    scenes
}

// ---------------------------------------------------------------------------
// The state that every board begins with.
// ---------------------------------------------------------------------------

fn is<T>(value: T) -> Reading<T> {
    Reading::Is(value)
}

/// One MFD, alone, with the ship and the prices of the boards.
fn board(name: &'static str, page: PageId) -> Scene {
    let mut stand = Stand::new(page, SeatMode::Quantum).mfd(1, 1);
    stand.design_key = false;
    let (c, r) = (&mut stand.ship.controls, &mut stand.ship.readouts);
    c.quantum = is(QuantumPhase::Calibrating);
    c.proximity_assist = is(false);
    let flight = r.flight.as_mut().unwrap();
    (flight.altitude, flight.climb, flight.g) = (Some(12_400), Some(18), Some((12, 64)));
    r.quantum = Some(Quantum { calibration: 64, ..trip(100, 0, None) });
    for (_, light) in &mut r.warnings {
        *light = Warning::Nominal;
    }
    let mut state = State::default();
    enter_row(&mut state, page);
    let scene = Scene { name, stand, state };
    match main_page(page) {
        TRADE => scene.goods(&STANTON).goods_more(&[TradeKey::Down(Panel::Goods); 2]),
        _ => scene.goods(&[]),
    }
}

/// The page has been opened by hand.
fn enter_row(state: &mut State, page: PageId) {
    state.fifth = Some(main_page(page)).filter(|page| FIFTHS.contains(page));
}

fn trip(spool: u8, calibration: u8, destination: Option<&str>) -> Quantum {
    let destination = destination.map(String::from);
    Quantum { spool, calibration, destination, eta_seconds: None, metres: None }
}

/// Only Stanton, nothing raw and nothing illegal.
const STANTON: [TradeKey; 5] =
    [TradeKey::System, TradeKey::Raw, TradeKey::Raw, TradeKey::Illegal, TradeKey::Illegal];

impl Scene {
    fn ship(mut self, change: impl FnOnce(&mut ShipState)) -> Self {
        change(&mut self.stand.ship);
        self
    }

    fn controls(self, change: impl FnOnce(&mut Controls)) -> Self {
        self.ship(|ship| change(&mut ship.controls))
    }

    fn flight(self, change: impl FnOnce(&mut Flight)) -> Self {
        self.ship(|ship| change(ship.readouts.flight.as_mut().expect("it flies")))
    }

    fn player(self, change: impl FnOnce(&mut Player)) -> Self {
        self.ship(|ship| change(ship.readouts.player.as_mut().expect("somebody is there")))
    }

    fn day(mut self) -> Self {
        self.state.day();
        self
    }

    fn stand(mut self, change: impl FnOnce(Stand) -> Stand) -> Self {
        self.stand = change(self.stand);
        self
    }

    fn fifth(mut self, page: PageId) -> Self {
        self.state.fifth = Some(page);
        self
    }

    /// Number `mfd` of two.
    fn of_two(mut self, mfd: u32) -> Self {
        (self.stand.mfd, self.stand.in_use) = (mfd, 2);
        self
    }

    /// The prices of the boards, after these keys.
    fn goods(self, keys: &[TradeKey]) -> Self {
        self.stand(|stand| stand.prices(|uex| *uex = prices(), keys))
    }

    /// Presses more of them.
    fn goods_more(self, keys: &[TradeKey]) -> Self {
        self.stand(|mut stand| {
            for key in keys {
                stand.trade.press(*key);
                stand.trade.catch_up(&prices());
            }
            stand
        })
    }

    /// Opens the details of `name`, then presses these keys.
    fn details(self, name: &str, before: &[TradeKey], after: &[TradeKey]) -> Self {
        let mut scene = self.goods(before);
        let list = scene.stand.trade.list(Panel::Goods).expect("it has a list");
        let line = list.offers().iter().position(|offer| offer.name == name);
        let line = line.unwrap_or_else(|| panic!("{name} isn't on the list"));
        // The first press only chooses the line that is selected.
        for _ in 0..line {
            scene = scene.goods_more(&[TradeKey::Down(Panel::Goods)]);
        }
        scene.goods_more(&[TradeKey::Expand]).goods_more(after)
    }

    /// The line of the ores that is selected.
    fn ore(self, line: usize) -> Self {
        self.goods_more(&vec![TradeKey::Down(Panel::Ore); line])
    }

    /// How the updates of the prices are going. `kept` is whether there are any.
    fn updates(mut self, status: UexStatus, kept: bool) -> Self {
        let mut uex = UexData { status, ..prices() };
        if !kept {
            (uex.terminal_commodities, uex.fetched) = (Vec::new(), None);
        }
        self.stand.trade.catch_up(&uex);
        // The prices themselves come in by way of the filters.
        for key in [TradeKey::Mineral; 3] {
            if !kept {
                self.stand.trade.press(key);
                self.stand.trade.catch_up(&uex);
            }
        }
        self
    }

    fn alerts(self, alerts: &[(&str, Warning)]) -> Self {
        self.ship(|ship| {
            for (name, warning) in alerts {
                samples::light(ship, name, *warning);
            }
        })
    }

    /// In SCM, with the drive waiting.
    fn scm(self, mode: SeatMode) -> Self {
        let scene = self.standby();
        scene.controls(|c| (c.master_mode, c.seat_mode) = (is(MasterMode::Scm), Some(mode)))
    }

    fn standby(self) -> Self {
        self.drive(QuantumPhase::Standby, trip(0, 0, None))
    }

    fn drive(self, phase: QuantumPhase, trip: Quantum) -> Self {
        self.ship(|ship| {
            ship.controls.quantum = is(phase);
            ship.readouts.quantum = Some(trip);
        })
    }

    /// Low above a planet.
    fn near(self, altitude: i32, climb: i32, ground: i32) -> Self {
        self.flight(|flight| {
            flight.altitude = Some(altitude);
            flight.climb = Some(climb);
            flight.radar_altitude = Some(ground);
        })
    }

    fn tool(self, mode: SeatMode) -> Self {
        self.scm(mode).controls(|c| {
            c.last_tool = match mode {
                SeatMode::Salvage => Tool::Salvage,
                _ => Tool::Mining,
            }
        })
    }

    /// Nothing comes from the game.
    fn lost(self) -> Self {
        self.ship(|ship| *ship = ShipState::default())
    }

    /// A button has been held for this part of its time.
    fn holding(self, slot: u8, part: f64) -> Self {
        let held = |action: &GameAction| {
            let Press::Confirm { hold, .. } = action.press else { panic!() };
            (hold + CONFIRM_SETTLE).mul_f64(part)
        };
        self.stand(|stand| {
            let page = match stand.page {
                CurrentPage::Registered(page) => page,
                CurrentPage::Init => PageId::INIT,
            };
            let action = match (page, slot) {
                (SHIP, 0) => actions::ENGINE_POWER,
                (SHIP, 3) => actions::ALL_POWER,
                (SHIP, 10) => actions::SELF_DESTRUCT,
                (WORK, 11) => actions::JETTISON_VOLATILE,
                _ => return stand.hold_to_close(slot, held(&actions::EJECT)),
            };
            stand.hold(slot, action, held(&action))
        })
    }

    fn outcome(self, outcome: Outcome) -> Self {
        self.holding(11, 1.0).stand(|stand| stand.ended(outcome, Duration::from_millis(500)))
    }
}

// ---------------------------------------------------------------------------
// The boards.
// ---------------------------------------------------------------------------

const MINOR: Warning = Warning::Minor;
const MINOR_FLASH: Warning = Warning::MinorFlashing;
const MAJOR: Warning = Warning::Major;
const MAJOR_FLASH: Warning = Warning::MajorFlashing;
const OFF: Warning = Warning::Off;
const CRASH: &str = "PROX";
const MISSILE: &str = "MISL";
const HIT: &str = "HIT";
const SHIELDS: &str = "SHLD";
const RADAR: &str = "RADR";

fn boards() -> Vec<Scene> {
    let mut all = fly_boards();
    all.extend(fight_boards());
    all.extend(ship_boards());
    all.extend(price_boards());
    all.extend(work_boards());
    all.extend(other_boards());
    all
}

fn fly_boards() -> Vec<Scene> {
    let fly = |name| board(name, FLY);
    let near = |name| fly(name).near(3_200, 12, 900);
    let settings = |name| board(name, FLIGHT_SETTINGS);
    let turn = |name, heading| near(name).standby().flight(|flight| flight.heading = heading);
    use QuantumPhase::*;
    vec![
        near("b-Fly"),
        near("b-FlyReady").drive(Ready, trip(100, 100, None)),
        fly("b-FlyTravel")
            .drive(
                Traveling,
                Quantum {
                    eta_seconds: Some(272),
                    metres: Some(21.2e9),
                    ..trip(100, 64, Some("Hurston"))
                },
            )
            .ship(|ship| ship.trip_metres = Some(21.2e9 / 0.38))
            .flight(|flight| {
                (flight.speed, flight.quantum_fuel) = (78_000_000, Some(58));
                (flight.altitude, flight.climb) = (None, None);
            }),
        near("b-FlyDay").day(),
        board("b-Seat", FLY_SEAT).controls(|c| c.seat_mode = Some(SeatMode::Flight)),
        settings("b-Settings"),
        settings("b-SettingsDay").day().controls(|c| c.coupled = is(false)).flight(|flight| {
            (flight.speed, flight.g) = (412, Some((38, 64)));
        }),
        near("b-TwoFirst").standby().of_two(1).controls(|c| c.seat_mode = Some(SeatMode::Flight)),
        fly("b-AlertsSerious")
            .scm(SeatMode::Guns)
            .near(640, -48, 210)
            .flight(|flight| (flight.speed, flight.hydrogen_fuel) = (310, Some(12)))
            .ship(|ship| ship.readouts.shield_faces = vec![0; 4])
            .alerts(&[(CRASH, MAJOR), (MISSILE, MAJOR_FLASH), (HIT, MAJOR_FLASH), (SHIELDS, MAJOR)]),
        fly("b-FuelQuantum")
            .standby()
            .controls(|c| c.seat_mode = Some(SeatMode::Flight))
            .flight(|flight| {
                flight.quantum_fuel = Some(24);
                (flight.altitude, flight.climb) = (None, None);
            }),
        fly("b-PartsMoving").standby().near(180, -4, 62).flight(|flight| flight.speed = 38).controls(
            |c| {
                c.seat_mode = Some(SeatMode::Flight);
                (c.gear, c.vtol) = (is(Deploy::Moving), is(Deploy::Deployed));
            },
        ),
        turn("b-TurnNorth", 0),
        turn("b-TurnEast", 118),
        turn("b-TurnWest", 285).drive(Ready, trip(100, 100, Some("Hurston"))),
        fly("b-DriveWarming").drive(Spooling, trip(40, 0, None)),
        fly("b-DrivePick").drive(Spooled, trip(100, 0, None)),
        fly("b-DrivePoint").drive(Spooled, trip(100, 0, Some("Hurston"))),
        fly("b-DriveAlign").drive(Aligning, trip(100, 100, Some("ARC-L1 Wide Forest Station"))),
        fly("b-LostFly").lost(),
        settings("b-LostSettings").lost(),
        board("b-LostSeat", FLY_SEAT).lost(),
        settings("b-SettingsPart").flight(|flight| flight.g = None).controls(|c| {
            (c.cruise, c.wind_compensation) = (Reading::Unknown, Reading::Unknown);
            (c.light_amplification, c.stability) = (Reading::Unknown, Reading::Unknown);
        }),
        near("b-FlyLowFuel").scm(SeatMode::Flight).near(3_200, -12, 900).flight(|flight| {
            (flight.hydrogen_fuel, flight.quantum_fuel) = (Some(28), Some(12));
            flight.boost = Some(Boost { reserve: 9, low: true });
        }),
    ]
}

/// The guns of the boards that show how many there can be.
fn guns(count: usize) -> Vec<Gun> {
    let names = ["CF-337 Panther Repeater", "M6A Laser Cannon", "Attrition-5 Repeater"];
    let gun = |i: usize| Gun {
        name: names[i / 2 % 3].into(),
        powered: true,
        ready: i != 5,
        selected: !(2..4).contains(&i),
    };
    (0..count).map(gun).collect()
}

fn fight_boards() -> Vec<Scene> {
    let fight = |name| board(name, FIGHT).scm(SeatMode::Guns);
    let hull = |scene: Scene, hull, faces: &[u8]| {
        scene.ship(|ship| {
            ship.readouts.hull = Some(hull);
            ship.readouts.shield_faces = faces.to_vec();
        })
    };
    let armed = |scene: Scene, count| {
        scene.ship(|ship| ship.readouts.stores.as_mut().unwrap().guns = guns(count))
    };
    let radar = |scene: Scene, warning| scene.alerts(&[(RADAR, warning)]);
    let four = [100, 85, 60, 100];
    vec![
        radar(hull(fight("b-Fight"), 87, &[72, 100, 35, 90]), MAJOR).alerts(&[(HIT, MAJOR_FLASH)]),
        radar(hull(fight("b-FightDay"), 45, &[100, 85, 0, 60]), MINOR).day(),
        fight("b-TwoSecond").of_two(2),
        fight("b-AlertsSmall").flight(|flight| flight.hydrogen_fuel = Some(28)).alerts(&[
            (CRASH, MINOR),
            (MISSILE, MINOR),
            (HIT, MAJOR_FLASH),
            (SHIELDS, MINOR_FLASH),
        ]),
        fight("b-FuelFight").flight(|flight| flight.hydrogen_fuel = Some(28)),
        fight("b-FightQuiet"),
        radar(fight("b-FightTargeted"), MINOR),
        radar(fight("b-FightMissile"), MAJOR).alerts(&[(MISSILE, MAJOR)]),
        radar(hull(fight("b-FightHurt"), 22, &[0, 18, 0, 64]), MAJOR).alerts(&[(HIT, MAJOR_FLASH)]),
        hull(armed(fight("b-FightNoPower"), 3), 87, &[0; 4]).ship(|ship| {
            (ship.controls.shields, ship.controls.weapons) = (is(false), is(false));
            for gun in &mut ship.readouts.stores.as_mut().unwrap().guns {
                gun.powered = false;
            }
        }),
        radar(armed(fight("b-FightNoGuns"), 0), MINOR)
            .ship(|ship| ship.readouts.stores.as_mut().unwrap().group.clear()),
        radar(armed(fight("b-FightOne"), 1), MAJOR),
        hull(armed(fight("b-FightTwo"), 2), 45, &[64]),
        radar(hull(armed(fight("b-FightSix"), 6), 87, &[80, 20]), MAJOR),
        radar(hull(armed(fight("b-FightTen"), 10), 45, &[]), MINOR),
        radar(hull(armed(fight("b-FightTwelve"), 12), 22, &four), MAJOR)
            .alerts(&[(CRASH, MINOR)])
            .ship(|ship| {
                let stores = ship.readouts.stores.as_mut().unwrap();
                stores.group = "Every weapon on the port side".into();
            }),
        board("b-LostFight", FIGHT).lost(),
        board("b-SeatTurret", FIGHT_SEAT).controls(|c| c.seat_mode = Some(SeatMode::Turret)),
    ]
}

fn ship_boards() -> Vec<Scene> {
    let ship = |name| board(name, SHIP);
    let fuel = |scene: Scene, percent| scene.flight(|flight| flight.hydrogen_fuel = Some(percent));
    vec![
        ship("b-Ship"),
        ship("b-ShipHurt")
            .ship(|ship| {
                ship.readouts.hull = Some(41);
                ship.readouts.shield_faces = vec![0, 72, 18, 55];
            })
            .alerts(&[
                ("PWR", MINOR_FLASH),
                ("THR", MAJOR),
                ("COOL", MINOR),
                (SHIELDS, MINOR_FLASH),
                (CRASH, MINOR),
                (MISSILE, MAJOR),
                (HIT, MAJOR_FLASH),
            ]),
        ship("b-Hold").holding(10, 0.55),
        ship("b-HoldEngines").holding(0, 0.45),
        ship("b-HoldAllPower").holding(3, 0.7),
        fuel(ship("b-AlertsDay"), 12)
            .day()
            .ship(|ship| {
                ship.readouts.hull = Some(74);
                ship.readouts.shield_faces = vec![0; 4];
            })
            .alerts(&[(CRASH, MAJOR), (MISSILE, MAJOR), (HIT, MAJOR_FLASH), (SHIELDS, MAJOR)]),
        fuel(ship("b-FuelShip"), 28),
        fuel(ship("b-FuelHold"), 28).holding(3, 0.7),
        fuel(ship("b-FuelCritical"), 12),
        ship("b-PowerOff")
            .controls(|c| {
                (c.shields, c.weapons, c.all_power) = (is(false), is(false), is(false));
            })
            .ship(|ship| ship.readouts.shield_faces = vec![0; 4])
            .alerts(&[("WPN", OFF), (SHIELDS, OFF)]),
        ship("b-LostShip").lost(),
        ship("b-ShipSerious")
            .controls(|c| (c.all_power, c.weapons) = (is(false), is(false)))
            .ship(|ship| {
                ship.readouts.hull = Some(22);
                ship.readouts.shield_faces = vec![64, 0];
            })
            .alerts(&[
                ("PWR", MINOR),
                ("THR", MAJOR_FLASH),
                ("WPN", OFF),
                (SHIELDS, MINOR),
                ("COOL", MAJOR),
                ("QDRV", MINOR),
                (CRASH, MAJOR),
            ]),
        ship("b-ShipOneShield")
            .controls(|c| {
                (c.doors_open, c.doors_locked) = (Reading::Unknown, Reading::Unknown);
                (c.engines, c.weapons) = (Reading::Unknown, Reading::NotFitted);
            })
            .ship(|ship| {
                ship.readouts.shield_faces = vec![64];
                ship.readouts.warnings.retain(|(name, _)| !["WPN", "QDRV"].contains(name));
            }),
    ]
}

fn price_boards() -> Vec<Scene> {
    use TradeKey::*;
    let trade = |name| board(name, TRADE);
    let failed = |name, failure| trade(name).updates(UexStatus::Failed(failure), false);
    let down = |line| vec![Down(Panel::Goods); line];
    vec![
        trade("b-Trade"),
        trade("b-Details").details("Cobalt", &[System, Price, Mineral, Illegal, Illegal], &[]),
        board("b-Filters", FILTERS)
            .goods(&[System, Mineral, Raw, Raw])
            .goods_more(&down(2)),
        board("b-Planets", PLANETS)
            .goods(&[System, System, Place(2), Place(2), Place(5), Place(5)])
            .goods_more(&down(2)),
        trade("b-AlertsTrade")
            .goods_more(&down(8))
            .flight(|flight| flight.hydrogen_fuel = Some(12))
            .alerts(&[
                (CRASH, MINOR),
                (MISSILE, MAJOR_FLASH),
                (HIT, MAJOR_FLASH),
                (SHIELDS, MAJOR_FLASH),
            ]),
        trade("b-FuelTrade").day().flight(|flight| flight.hydrogen_fuel = Some(28)),
        trade("b-TradeLoading").updates(UexStatus::Loading, false),
        trade("b-TradeNoKey").updates(UexStatus::NoKey, false),
        failed("b-TradeRejected", Failure::KeyRejected),
        failed("b-TradeOffline", Failure::NoConnection),
        trade("b-TradeOld").updates(UexStatus::Failed(Failure::RateLimited), true),
        board("b-TradeNoMatch", FILTERS).goods(&[System, Refined, Raw]),
        board("b-PlanetsNoSystem", PLANETS)
            .goods(&[Raw, Raw, Illegal, Illegal])
            .goods_more(&down(2)),
        trade("b-DetailsNone").details("Quantainium", &STANTON, &[Size; 3]),
        trade("b-DetailsLoss").details("Cobalt", &STANTON, &[Place(3)]),
        trade("b-DetailsNobody").details(
            "Waste",
            &[Price, Raw, Raw, Illegal, Illegal],
            &[Price],
        ),
    ]
}

fn work_boards() -> Vec<Scene> {
    let work = |name| board(name, WORK).tool(SeatMode::Mining);
    let scan = |name| board(name, WORK).tool(SeatMode::Scan);
    let fuel = |scene: Scene| scene.flight(|flight| flight.hydrogen_fuel = Some(28));
    vec![
        work("b-WorkMining"),
        scan("b-WorkScanning").ore(3),
        board("b-WorkSalvage", WORK).tool(SeatMode::Salvage),
        board("b-WorkNoTool", WORK).tool(SeatMode::Flight),
        work("b-WorkHidden").goods_more(&[TradeKey::Ores]),
        work("b-WorkDay").day().ore(5),
        work("b-HoldVolatile").holding(11, 0.35),
        fuel(work("b-FuelWork")),
        // The finger has gone, but no answer has come.
        work("b-OutStandBy").holding(11, 1.0).stand(|mut stand| {
            let prompt = stand.held.prompt;
            stand.held = Held::default();
            stand.held.prompt = prompt;
            stand.now += Duration::from_secs(1);
            stand
        }),
        work("b-OutSent").outcome(Outcome::Accepted),
        work("b-OutNotSent").outcome(Outcome::Refused),
        work("b-OutNoAnswer").outcome(Outcome::NoAnswer),
        board("b-LostWork", WORK).lost(),
        board("b-SeatNone", WORK_SEAT).controls(|c| c.seat_mode = Some(SeatMode::Inactive)),
        scan("b-ScanRunning").stand(|stand| stand.scan(actions::SCAN_HOLD.mul_f64(0.45))),
        work("b-WorkPage2").ore(14).updates(UexStatus::Failed(Failure::NoConnection), true),
        work("b-WorkNoKey").updates(UexStatus::NoKey, false),
        work("b-WorkTurret")
            .controls(|c| (c.seat_mode, c.last_tool) = (Some(SeatMode::Turret), Tool::Salvage))
            .alerts(&[(CRASH, MINOR)]),
    ]
}

fn other_boards() -> Vec<Scene> {
    let foot = |name| board(name, ON_FOOT).controls(|c| c.seat_mode = None);
    let contract = |scene: Scene, contract: Option<(&str, Option<u32>)>| {
        scene.ship(|ship| {
            ship.readouts.contract = contract
                .map(|(title, seconds_left)| Contract { title: title.into(), seconds_left });
        })
    };
    let hurt = |name, health, oxygen, food, law: Option<&str>| {
        foot(name).player(|player| {
            (player.health, player.oxygen) = (Some(health), Some(oxygen));
            (player.food, player.water) = (Some(food), Some(22));
            (player.breathable, player.crime_stat) = (Some(false), Some(2));
            player.place = Some(Place { law: law.map(String::from), armistice: false });
        })
    };
    let start = |name, mfd| {
        let scene = board(name, PageId::INIT);
        scene.stand(|stand| stand.mfd(mfd, 1))
    };
    let all = |name| board(name, ALL_PAGES);
    vec![
        foot("b-OnFoot"),
        foot("b-OnFootDay").day(),
        foot("b-LostFoot").lost(),
        contract(foot("b-FootPart"), None).player(|player| {
            (player.food, player.breathable, player.place) = (None, None, None);
        }),
        contract(hurt("b-FootLow", 44, 38, 61, None), Some(("Clear the bunker", None))),
        contract(hurt("b-FootSerious", 18, 21, 8, Some("")), None).alerts(&[(HIT, MAJOR_FLASH)]),
        contract(foot("b-FootDown"), None)
            .player(|player| (player.health, player.oxygen) = (Some(0), Some(0)))
            .stand(|stand| stand.down(15)),
        board("b-SetUp", SET_UP),
        board("b-SetUpPressed", SET_UP).stand(|stand| stand.down(14)),
        start("b-Start", 1),
        start("b-StartHold", 2).holding(9, 0.6),
        all("b-AllPages").of_two(1),
        all("b-HoldClose").of_two(1).holding(4, 0.5),
        all("b-AllPagesLost").lost().fifth(ON_FOOT),
        board("b-Game", SWITCH_GAME),
        {
            let mut test = board("b-Test", TEST).stand(|stand| stand.down(12));
            for slot in [1, 2, 7] {
                test.state.turn(slot);
            }
            // Its script remembers them itself.
            let on = Kept::Number(test.state.on.into());
            test.stand.memory.of(Design::Futuristic).keep(vec![("test".into(), on)]);
            test
        },
        board("b-Blank", BLANK).alerts(&[(MISSILE, MINOR)]),
    ]
}

// ---------------------------------------------------------------------------
// The pictures of docs/futuristic-guide.md.
// ---------------------------------------------------------------------------

/// All with one MFD, and with the key for the design where there is one.
fn guide() -> Vec<Scene> {
    use TradeKey::*;
    let fly = |name| board(name, FLY).near(3_200, 12, 900);
    let work = |name, mode| board(name, WORK).tool(mode);
    let mut all = vec![
        board("start", PageId::INIT),
        board("all-pages", ALL_PAGES),
        fly("fly").scm(SeatMode::Flight),
        fly("day").scm(SeatMode::Flight).day(),
        fly("quantum").drive(QuantumPhase::Ready, trip(100, 100, Some("Hurston"))),
        board("travel", FLY)
            .drive(
                QuantumPhase::Traveling,
                Quantum {
                    eta_seconds: Some(272),
                    metres: Some(21.2e9),
                    ..trip(100, 100, Some("Hurston"))
                },
            )
            .ship(|ship| ship.trip_metres = Some(21.2e9 / 0.38))
            .flight(|flight| {
                (flight.speed, flight.quantum_fuel) = (78_000_000, Some(58));
                (flight.altitude, flight.climb) = (None, None);
            }),
        board("settings", FLIGHT_SETTINGS),
        board("seat", FLY_SEAT).scm(SeatMode::Flight),
        board("fight", FIGHT)
            .scm(SeatMode::Guns)
            .ship(|ship| ship.readouts.shield_faces = vec![72, 100, 35, 90])
            .alerts(&[(RADAR, MAJOR), (HIT, MAJOR_FLASH)]),
        board("ship", SHIP)
            .ship(|ship| ship.readouts.shield_faces = vec![72, 100, 18, 90])
            .alerts(&[("COOL", MINOR)]),
        fly("warnings").scm(SeatMode::Flight).ship(samples::all_warnings),
        board("faults", SHIP).ship(samples::faults),
        board("power-off", SHIP).holding(0, 0.6),
        board("hold", SHIP).holding(10, 0.6),
        work("mining", SeatMode::Mining).ore(4),
        board("ore-details", ORE).tool(SeatMode::Mining)
            .stand(|stand| stand.prices(|_| (), &[Down(Panel::Ore); 3])),
        work("scanning", SeatMode::Scan)
            .stand(|stand| stand.scan(actions::SCAN_HOLD.mul_f64(0.45))),
        work("salvage", SeatMode::Salvage),
        board("trade", TRADE).goods(&[System]).goods_more(&[Down(Panel::Goods); 2]),
        board("details", TRADE).details("Cobalt", &[System, Mineral], &[]),
        board("details-price", TRADE).details("Quantainium", &[System, Mineral], &[]),
        board("filters", FILTERS).goods(&[System, Mineral, Raw, Raw]),
        board("planets", PLANETS).goods(&[System, System, Place(2), Place(2), Place(5), Place(5)]),
        board("on-foot", ON_FOOT).controls(|c| c.seat_mode = None),
        board("set-up", SET_UP),
    ];
    for scene in &mut all {
        scene.stand.design_key = true;
    }
    all
}

// ---------------------------------------------------------------------------
// States that no board shows.
// ---------------------------------------------------------------------------

fn others() -> Vec<Scene> {
    let mut all = crowded();
    all.extend(extremes());
    all.extend(long_names());
    all.extend(touched());
    all.extend(one_ore());
    all
}

/// With all five alerts, and systems that aren't well.
fn in_trouble(scene: Scene) -> Scene {
    let every = [
        (CRASH, MAJOR), (MISSILE, MAJOR_FLASH), (HIT, MAJOR_FLASH), (SHIELDS, MINOR_FLASH),
        ("PWR", MAJOR_FLASH), ("THR", MINOR_FLASH), ("WPN", OFF), ("QDRV", MAJOR), ("COOL", MINOR),
        (RADAR, MAJOR),
    ];
    let scene = scene.alerts(&every).near(640, -48, 210);
    scene.flight(|flight| flight.hydrogen_fuel = Some(9))
}

/// The page of one ore with much and little to list, and two of them by day.
fn one_ore() -> Vec<Scene> {
    let ore = |name, it: &OreCase| {
        let scene = board(name, ORE).tool(SeatMode::Mining);
        let scene = scene.stand(|stand| stand.prices(it.prices, &it.keys));
        if it.alerts { in_trouble(scene) } else { scene }
    };
    let all = samples::one_ore();
    let mut scenes: Vec<_> = all.iter().map(|it| ore(it.name, it)).collect();
    for (name, like) in [("ore-day", "ore-scarce-and-less"), ("ore-day-end", "ore-at-the-end")] {
        let it = all.iter().find(|it| it.name == like).expect("there is such a state");
        scenes.push(ore(name, it).day());
    }
    scenes.push(board("ore-down", ORE).stand(|stand| stand.down(4).down(15)));
    scenes
}

/// All five alerts, on every page.
#[rustfmt::skip]
fn crowded() -> Vec<Scene> {
    let pages = [
        ("x-AlertsStart", PageId::INIT), ("x-AlertsAll", ALL_PAGES), ("x-AlertsFly", FLY),
        ("x-AlertsSettings", FLIGHT_SETTINGS), ("x-AlertsSeat", FLY_SEAT), ("x-AlertsFight", FIGHT),
        ("x-AlertsShip", SHIP), ("x-AlertsWork", WORK), ("x-AlertsTrade", TRADE),
        ("x-AlertsFilters", FILTERS), ("x-AlertsPlanets", PLANETS), ("x-AlertsFoot", ON_FOOT),
        ("x-AlertsSetUp", SET_UP), ("x-AlertsGame", SWITCH_GAME), ("x-AlertsTest", TEST),
        ("x-AlertsBlank", BLANK),
    ];
    let mut all: Vec<_> = pages.into_iter().map(|(name, page)| {
        in_trouble(board(name, page).tool(SeatMode::Mining)).of_two(2)
    }).collect();
    all[0].state = State::default();
    all
}

fn extremes() -> Vec<Scene> {
    use QuantumPhase::*;
    let fly = |name, speed, altitude, climb, ground, heading| {
        board(name, FLY).standby().near(altitude, climb, ground).flight(|flight| {
            (flight.speed, flight.heading) = (speed, heading);
        })
    };
    let far = Quantum { eta_seconds: Some(3_723), metres: Some(152.4e9), ..trip(100, 100, None) };
    let long = Some("Terra Gateway Refinery and Customs Station (Stanton)".to_string());
    // The game is there, but says nothing of a ship.
    let silent = |name, page| board(name, page).ship(|ship| {
        *ship = ShipState { linked: true, ..ShipState::default() };
    });
    // A ship that has none of what can be missing, and figures that aren't reported.
    let bare = |name, page| board(name, page).ship(|ship| {
        let c = &mut ship.controls;
        (c.gear, c.vtol, c.wings) = (Reading::NotFitted, Reading::NotFitted, Reading::NotFitted);
        (c.quantum, c.weapons, c.shields) = (Reading::NotFitted, Reading::NotFitted, Reading::NotFitted);
        let r = &mut ship.readouts;
        let flight = r.flight.as_mut().unwrap();
        (flight.boost, flight.quantum_fuel, flight.hydrogen_fuel) = (None, None, None);
        (flight.altitude, flight.climb, flight.g) = (None, None, None);
        (r.quantum, r.hull) = (None, None);
        r.shield_faces.clear();
        r.warnings.truncate(1);
        let stores = r.stores.as_mut().unwrap();
        (stores.decoys, stores.noise) = (None, None);
    });
    vec![
        fly("x-FlyFast", 1_288, 98_765, -1_234, 99_999, 111),
        fly("x-FlyDeep", 0, -1_250, 0, 0, 359),
        fly("x-FlyFar", 9_999, 1_234_567, 1_000, 123_456, 7).day(),
        fly("x-FlyEmpty", 88, 1_000, -8, 111, 200).flight(|flight| {
            (flight.hydrogen_fuel, flight.quantum_fuel) = (Some(0), Some(100));
            flight.boost = Some(Boost { reserve: 0, low: true });
        }),
        board("x-TripLong", FLY)
            .drive(Traveling, Quantum { destination: long.clone(), ..far.clone() })
            .ship(|ship| ship.trip_metres = Some(155e9))
            .flight(|flight| flight.speed = 283_000_000),
        board("x-TripNowhere", FLY)
            .drive(Traveling, Quantum { eta_seconds: None, metres: None, ..far.clone() }),
        board("x-TripLining", FLY).drive(Aligning, Quantum { destination: long.clone(), ..far.clone() }),
        board("x-TripPoint", FLY).drive(Spooled, Quantum { destination: long, ..far }),
        board("x-DriveCooling", FLY).day().drive(Cooldown, trip(0, 0, None)),
        board("x-DriveOff", FLY).drive(Off, trip(0, 0, None)),
        board("x-DriveReadyDay", FLY).near(3_200, 12, 900).day().drive(Ready, trip(100, 100, None)),
        board("x-FlyMoving", FLY).controls(|c| {
            (c.gear, c.vtol, c.wings) = (is(Deploy::Moving), is(Deploy::Moving), is(Deploy::Moving));
            c.master_mode = is(MasterMode::Stealth);
        }),
        board("x-SettingsNegative", FLIGHT_SETTINGS)
            .flight(|flight| (flight.g, flight.speed) = (Some((-34, 128)), 1_288)),
        board("x-SettingsTen", FLIGHT_SETTINGS)
            .flight(|flight| (flight.g, flight.speed) = (Some((-124, -128)), 1)),
        silent("x-SilentFly", FLY),
        silent("x-SilentFight", FIGHT),
        silent("x-SilentShip", SHIP),
        silent("x-SilentWork", WORK),
        silent("x-SilentFoot", ON_FOOT),
        silent("x-SilentSettings", FLIGHT_SETTINGS),
        bare("x-BareFly", FLY),
        bare("x-BareFight", FIGHT),
        bare("x-BareShip", SHIP),
        bare("x-BareSettings", FLIGHT_SETTINGS),
        board("x-HullOnly", SHIP).ship(|ship| ship.readouts.shield_faces.clear()),
        board("x-ShieldsOnly", SHIP).ship(|ship| ship.readouts.hull = None),
        board("x-HullGone", SHIP).day().ship(|ship| ship.readouts.hull = Some(0)),
        board("x-FaultsDay", SHIP).day().alerts(&[
            ("PWR", MAJOR_FLASH), ("THR", MINOR_FLASH), ("WPN", OFF), ("QDRV", MINOR_FLASH),
            ("COOL", MAJOR_FLASH), (SHIELDS, MINOR),
        ]),
        board("x-FootNobody", ON_FOOT).ship(|ship| {
            ship.readouts.contract = None;
            ship.readouts.player = Some(Player {
                health: None, oxygen: None, food: None, water: None, breathable: None,
                crime_stat: None, place: None,
            });
        }),
        board("x-FightDayMissile", FIGHT).day().scm(SeatMode::Guns).alerts(&[(RADAR, MAJOR)])
            .ship(|ship| {
                let stores = ship.readouts.stores.as_mut().unwrap();
                (stores.decoys, stores.noise) = (Some(0), Some(128));
                ship.readouts.shield_faces = vec![0];
            }),
    ]
}

/// Amounts of four digits and more, each third one almost gone.
fn many(uex: &mut UexData) {
    const SCU: [&str; 5] = ["9999", "12345", "123456", "8888", "1499999"];
    for (i, tc) in uex.terminal_commodities.iter_mut().enumerate() {
        (tc.prices.scu_sell, tc.prices.scu_buy) = (SCU[i % 5].into(), SCU[(i + 2) % 5].into());
        if i % 3 == 0 {
            (tc.prices.status_sell, tc.prices.status_buy) = (6, 2);
        }
    }
}

/// Each place has the longest name there is, and wants almost nothing.
fn long_places(uex: &mut UexData) {
    const LONG: [&str; 3] = [
        "Covalex Distribution Centre S1DC06",
        "microTech Logistics Depot S4LD13",
        "Area18 Trade and Development Division",
    ];
    for (tc, name) in uex.terminal_commodities.iter_mut().zip(LONG.into_iter().cycle()) {
        tc.prices.terminal_name = name.into();
        (tc.prices.status_sell, tc.prices.scu_sell) = (6, "123456".into());
    }
}

/// The longest place everywhere, and nothing that costs a million.
fn longest_place(uex: &mut UexData) {
    long_places(uex);
    for tc in &mut uex.terminal_commodities {
        tc.prices.terminal_name = "Area18 Trade and Development Division".into();
    }
    uex.terminal_commodities.retain(|tc| tc.sell_price() < 1_000_000);
}

/// The names of UEX, which can be long, and those of the game.
fn long_names() -> Vec<Scene> {
    use TradeKey::*;
    let real = |name, page, keys: &[TradeKey]| {
        board(name, page).tool(SeatMode::Mining).stand(|stand| stand.prices(|_| (), keys))
    };
    let down = |line| vec![Down(Panel::Goods); line];
    let ore = |line| vec![Down(Panel::Ore); line];
    let every = [Mineral, Refined, Refined, Raw, Raw, Harvest, Harvest, Illegal, Illegal, Buyable, Size];
    let hides = [Mineral, Mineral, Raw, Raw, Harvest, Harvest, Illegal, Illegal, Buyable, Buyable, Size, Size];
    vec![
        real("x-TradeReal", TRADE, &[]),
        real("x-TradeRealLong", TRADE, &down(1)),
        // The line you are on has almost no demand left.
        real("x-TradeRealLow", TRADE, &down(3)),
        real("x-TradeRealLowDay", TRADE, &down(3)).day(),
        // Almost none, and UEX doesn't know how many.
        real("x-TradeRealLowDash", TRADE, &[]).stand(|stand| {
            let unknown = |uex: &mut UexData| {
                for tc in uex.terminal_commodities.iter_mut().step_by(2) {
                    (tc.prices.status_sell, tc.prices.scu_sell) = (6, "0".into());
                }
            };
            stand.prices(unknown, &[])
        }),
        real("x-TradeRealBuy", TRADE, &[Price]),
        real("x-TradeRealHides", TRADE, &hides).day(),
        real("x-TradeRealOnly", TRADE, &every),
        real("x-TradeRealWait", TRADE, &hides)
            .stand(|mut stand| {
                let mut uex = samples::prices();
                uex.status = UexStatus::Failed(Failure::NoConnection);
                uex.fetched = Some(SystemTime::now() - Duration::from_secs(86_400 * 3));
                stand.trade.catch_up(&uex);
                stand
            }),
        real("x-DetailsReal", TRADE, &[&down(1)[..], &[Expand]].concat()),
        real("x-TradeMany", TRADE, &[]).stand(|stand| stand.prices(many, &down(3))),
        real("x-TradeManyDay", TRADE, &[]).day().stand(|stand| stand.prices(many, &[System])),
        real("x-DetailsMany", TRADE, &[]).stand(|stand| {
            stand.prices(many, &[&down(9)[..], &[Expand]].concat())
        }),
        // A long place and an amount that is almost gone, in one system.
        real("x-DetailsLong", TRADE, &[]).stand(|stand| {
            stand.prices(long_places, &[System, Expand])
        }),
        // The same in all systems: once with the longest place, and once with a short price.
        real("x-DetailsLongPlace", TRADE, &[]).stand(|stand| {
            stand.prices(longest_place, &[Expand])
        }),
        real("x-DetailsLongPlaceMillions", TRADE, &[]).day().stand(|stand| {
            stand.prices(longest_place, &[System, Expand])
        }),
        real("x-DetailsSellOnly", TRADE, &[&down(6)[..], &[Expand]].concat()).day(),
        board("x-DetailsNeither", TRADE).details("Waste", &[Price], &[Price, System, System, System, Size]),
        real("x-TradeLong", TRADE, &[]).stand(|stand| stand.prices(long_places, &[System])),
        real("x-DetailsRealMost", TRADE, &[&down(8)[..], &[Expand]].concat()).day(),
        real("x-FiltersReal", FILTERS, &hides),
        real("x-FiltersRealOnly", FILTERS, &every).day(),
        real("x-PlanetsReal", PLANETS, &[System, System, Place(0), Place(1), Place(1), Place(5)]),
        real("x-PlanetsNyx", PLANETS, &[System, System, System]),
        real("x-WorkReal", WORK, &[]),
        real("x-WorkSalvageReal", WORK, &[]).tool(SeatMode::Salvage),
        real("x-WorkScanDay", WORK, &[]).tool(SeatMode::Scan).day(),
        // Where to refine: several as good, nothing known, only bad ones, and no figures.
        real("x-WorkTie", WORK, &ore(8)),
        real("x-WorkNotKnown", WORK, &ore(1)),
        real("x-WorkNegative", WORK, &ore(14)),
        real("x-WorkNegativeDay", WORK, &ore(14)).day(),
        real("x-WorkNotLoaded", WORK, &[]).stand(|stand| stand.prices(|uex| uex.refineries = None, &[])),
        real("x-WorkLong", WORK, &[]).stand(|stand| stand.prices(samples::long_ways, &[])),
        board("x-FightLong", FIGHT).ship(|ship| {
            let stores = ship.readouts.stores.as_mut().unwrap();
            stores.group = "Every weapon on the port side and the two turrets".into();
            for gun in &mut stores.guns {
                gun.name = "Behring M7A Laser Cannon Mark II (Retaliator Edition)".into();
            }
            (stores.decoys, stores.noise) = (Some(1_024), Some(0));
        }),
        board("x-FootLong", ON_FOOT).ship(|ship| {
            let player = ship.readouts.player.as_mut().unwrap();
            (player.crime_stat, player.breathable) = (Some(5), Some(false));
            let law = Some("People\u{2019}s Alliance of Levski and Surrounding Territories".into());
            player.place = Some(game_mfd::ship::Place { law, armistice: false });
            ship.readouts.contract = Some(Contract {
                title: "Priority: deliver the medical supplies to Shepherd\u{2019}s Rest before dawn".into(),
                seconds_left: Some(360_005),
            });
        }),
    ]
}

/// Keys under the finger, holds that no board shows, and All pages as it will be.
fn touched() -> Vec<Scene> {
    let with_design = |name, page| {
        let mut scene = board(name, page).of_two(1);
        scene.stand.design_key = true;
        scene
    };
    let down = |name, page, slot| board(name, page).stand(|stand| stand.down(slot));
    let hold = |name, page, slot, action: GameAction, millis| {
        board(name, page).stand(|stand| stand.hold(slot, action, Duration::from_millis(millis)))
    };
    vec![
        with_design("x-AllPagesDesign", ALL_PAGES),
        with_design("x-AllPagesDesignDay", ALL_PAGES).day(),
        with_design("x-Start", PageId::INIT).day(),
        board("x-TestDay", TEST).day().stand(|stand| stand.down(3)),
        down("x-DownTab", FLY, 7),
        down("x-DownOpenTab", FLY, 5),
        down("x-DownToggle", FLY, 1),
        down("x-DownPage", FLY, 10),
        down("x-DownStop", FLY, 16).drive(QuantumPhase::Traveling, trip(100, 100, None)),
        hold("x-TapPower", SHIP, 1, actions::SHIELD_POWER, 200),
        hold("x-HoldWeapons", SHIP, 2, actions::WEAPON_POWER, 700).day(),
        hold("x-HoldSeat", SHIP, 15, actions::LEAVE_SEAT, 900),
        hold("x-HoldEject", SHIP, 11, actions::EJECT, 1_400).day(),
        hold("x-HoldDone", SHIP, 11, actions::EJECT, 1_600),
        hold("x-LetGo", SHIP, 10, actions::SELF_DESTRUCT, 1_000)
            .stand(|stand| stand.ended(Outcome::Cancelled, Duration::from_millis(80))),
        hold("x-NotConnected", SHIP, 10, actions::SELF_DESTRUCT, 1_600)
            .day()
            .stand(|stand| stand.ended(Outcome::NotConnected, Duration::from_millis(80))),
    ]
}

// ---------------------------------------------------------------------------
// The prices of the boards.
// ---------------------------------------------------------------------------

/// Where, for how much, how many SCU (0 if UEX doesn't know), and whether almost none
/// are left.
type Trades = (&'static str, i64, i64, bool);

fn prices() -> UexData {
    let mut rows = Vec::new();
    for (name, kinds, sell, buy) in GOODS {
        let is = |kind| i64::from(kinds.contains(kind));
        let commodity = Commodity {
            name: name.to_string(),
            is_mineral: is('m'),
            is_refined: is('r'),
            is_raw: is('w'),
            is_harvestable: is('h'),
            is_illegal: is('i'),
            is_refined_ore: is('o') == 1,
            is_buyable: i64::from(!buy.is_empty()),
            ..Default::default()
        };
        let mut add = |terminal: &str, prices: CommodityPricesAll| {
            let (name, system, planet, max_container_size) =
                *TERMINALS.iter().find(|(name, ..)| *name == terminal).expect("it is listed");
            rows.push(TerminalCommodity {
                prices: CommodityPricesAll { terminal_name: name.into(), ..prices },
                commodity: commodity.clone(),
                terminal: Some(Terminal {
                    name: name.into(),
                    star_system_name: system.into(),
                    planet_name: planet.map(String::from),
                    max_container_size,
                    ..Default::default()
                }),
            });
        };
        // Of equal prices, the one with the better level comes first.
        for (i, (terminal, price, scu, scarce)) in (0i64..).zip(*sell) {
            add(
                terminal,
                CommodityPricesAll {
                    price_sell: price.to_string(),
                    scu_sell: scu.to_string(),
                    status_sell: if *scarce { 6 } else { 1 + i.min(4) },
                    ..Default::default()
                },
            );
        }
        for (i, (terminal, price, scu, scarce)) in (0i64..).zip(*buy) {
            add(
                terminal,
                CommodityPricesAll {
                    price_buy: price.to_string(),
                    scu_buy: scu.to_string(),
                    status_buy: if *scarce { 2 } else { 7 - i.min(4) },
                    ..Default::default()
                },
            );
        }
    }
    let fetched = Some(SystemTime::now() - Duration::from_secs(190));
    UexData {
        terminal_commodities: rows,
        refineries: Some(Arc::new(samples::refineries())),
        fetched,
        status: UexStatus::Ready,
    }
}

/// Terminal, star system, planet, and the largest box it takes.
#[rustfmt::skip]
const TERMINALS: &[(&str, &str, Option<&str>, i64)] = &[
    ("ArcCorp 045", "Stanton", Some("ArcCorp"), 16),
    ("ArcCorp 141", "Stanton", Some("ArcCorp"), 16),
    ("TDD Area 18", "Stanton", Some("ArcCorp"), 32),
    ("ARC-L3", "Stanton", None, 32),
    ("CBD Lorville", "Stanton", Some("Hurston"), 32),
    ("HDMS-Oparei", "Stanton", Some("Hurston"), 8),
    ("HDMS-Edmond", "Stanton", Some("Hurston"), 8),
    ("HUR-L1", "Stanton", None, 32),
    ("HUR-L4", "Stanton", None, 32),
    ("TDD Orison", "Stanton", Some("Crusader"), 32),
    ("GrimHEX", "Stanton", Some("Crusader"), 16),
    ("Deakins Research", "Stanton", Some("Crusader"), 8),
    ("Shubin SCD-1", "Stanton", Some("Crusader"), 16),
    ("TDD New Babbage", "Stanton", Some("MicroTech"), 32),
    ("Rayari Cantwell", "Stanton", Some("MicroTech"), 8),
    ("Rayari Deltana", "Stanton", Some("MicroTech"), 8),
    ("Shubin SM0-10", "Stanton", Some("MicroTech"), 16),
    ("Shubin SM0-13", "Stanton", Some("MicroTech"), 16),
    ("Shubin SM0-22", "Stanton", Some("MicroTech"), 16),
    ("Nyx Gateway", "Stanton", None, 32),
    ("The Golden Riviera", "Pyro", None, 16),
    ("Sacren’s Plot", "Pyro", Some("Bloom"), 8),
    ("Shepherd’s Rest", "Pyro", Some("Bloom"), 8),
    ("Gaslight", "Pyro", None, 32),
    ("Megumi", "Pyro", None, 32),
    ("Jackson’s Swap", "Pyro", Some("Monox"), 8),
    ("Ashland", "Pyro", Some("Pyro V"), 8),
    ("Ruin Station", "Pyro", Some("Terminus"), 32),
    ("Levski", "Nyx", Some("Delamar"), 16),
];

/// Name, kinds (m mineral, r refined, w raw, h harvested, i illegal, o refined from an
/// ore), and where it is sold and bought, best first.
#[rustfmt::skip]
const GOODS: &[(&str, &str, &[Trades], &[Trades])] = &[
    ("Saldynium (Ore)", "m", &[("ArcCorp 045", 34000000, 0, false), ("Levski", 31000000, 0, false)], &[]),
    ("Luminalia Gift", "", &[("TDD Area 18", 5500000, 7, false), ("Ruin Station", 5000000, 2, false)], &[]),
    ("Year of the Rat Envelope", "", &[("Nyx Gateway", 2200000, 0, false), ("Ruin Station", 2000000, 0, false)], &[]),
    ("Hadanite", "mw", &[("CBD Lorville", 610000, 0, false), ("Ruin Station", 570000, 0, false)], &[]),
    ("Sadaryx", "m", &[("CBD Lorville", 500000, 0, false), ("Levski", 470000, 0, false)], &[]),
    ("Icepick Cryptokey", "", &[("TDD New Babbage", 390000, 0, false)], &[]),
    ("Funt Cryptokey", "", &[("CBD Lorville", 360000, 7, false)], &[]),
    ("Maze", "hi", &[("GrimHEX", 240000, 40, false), ("Jackson’s Swap", 230000, 12, false)], &[("Ashland", 151000, 6, false)]),
    ("Walesko Cryptokey", "", &[("CBD Lorville", 200000, 0, false)], &[]),
    ("Re-Authorizer", "", &[("CBD Lorville", 190000, 0, false)], &[]),
    ("Quantainium", "mro", &[("ArcCorp 141", 170000, 0, false), ("Megumi", 170000, 0, false), ("TDD New Babbage", 166000, 0, false)], &[]),
    ("Stileron", "mro", &[("Deakins Research", 150000, 0, false), ("Shepherd’s Rest", 140000, 0, false), ("CBD Lorville", 139000, 0, false)], &[]),
    ("Savrilium", "mro", &[("The Golden Riviera", 150000, 0, false), ("TDD Orison", 130000, 0, false), ("CBD Lorville", 126000, 0, false)], &[]),
    ("Neograph", "", &[("Rayari Cantwell", 100000, 21, false)], &[]),
    ("Atlasium", "", &[("HDMS-Oparei", 96000, 29, false), ("Ashland", 88000, 5, false)], &[("Rayari Deltana", 71000, 14, false)]),
    ("Riccite", "mro", &[("ArcCorp 141", 91000, 0, false), ("Gaslight", 88000, 0, false)], &[]),
    ("Partillium", "", &[("GrimHEX", 85000, 0, false)], &[]),
    ("Sunset Berries", "h", &[("Rayari Deltana", 82000, 11, false), ("Jackson’s Swap", 76000, 9, false)], &[]),
    ("Lindinium", "mro", &[("TDD Area 18", 51000, 0, false), ("Levski", 48000, 0, false)], &[]),
    ("Ouratite", "mro", &[("TDD New Babbage", 46000, 0, false), ("Ashland", 43000, 0, false)], &[]),
    ("Bexalite", "mro", &[("Sacren’s Plot", 34000, 0, false), ("TDD Orison", 33000, 0, false)], &[]),
    ("Borase", "mro", &[("Gaslight", 33000, 0, false), ("CBD Lorville", 31000, 0, false)], &[]),
    ("Gold", "mro", &[("TDD Area 18", 31000, 0, false), ("Levski", 30500, 0, false)], &[("Shubin SM0-13", 27900, 64, false), ("Ruin Station", 28400, 30, false)]),
    ("Taranite", "mro", &[("TDD New Babbage", 28000, 0, false), ("Megumi", 27500, 0, false)], &[]),
    ("Beryl", "mro", &[("HUR-L4", 22000, 0, false), ("TDD Orison", 21000, 0, false)], &[("HDMS-Edmond", 19600, 96, false)]),
    ("Cobalt", "mro", &[("Shubin SCD-1", 22000, 0, false), ("CBD Lorville", 20000, 0, false), ("TDD Orison", 20000, 0, false), ("TDD Area 18", 19000, 0, false), ("TDD New Babbage", 19000, 287, false), ("ARC-L3", 18600, 0, false), ("Ruin Station", 18200, 0, false)], &[("HDMS-Edmond", 18270, 110, false), ("HDMS-Oparei", 18270, 18, true), ("Shubin SM0-10", 19140, 258, false), ("Shubin SM0-13", 19140, 258, false), ("Shubin SM0-22", 19140, 258, false), ("HUR-L1", 19300, 40, false), ("ArcCorp 045", 19350, 77, false), ("Rayari Cantwell", 19400, 12, false)]),
    ("Tungsten", "mro", &[("Megumi", 12000, 0, false), ("HUR-L1", 11600, 0, false)], &[("ArcCorp 141", 9900, 210, false)]),
    ("Agricium", "mro", &[("ARC-L3", 11000, 0, false), ("Ashland", 10400, 0, false)], &[("Shubin SM0-10", 9200, 180, false)]),
    ("Titanium", "mro", &[("Megumi", 10000, 0, false), ("CBD Lorville", 9800, 0, false)], &[("HDMS-Edmond", 8300, 340, false)]),
    ("Diamond", "mro", &[("HUR-L1", 9700, 0, false), ("Levski", 9500, 0, false)], &[("Shubin SCD-1", 8800, 52, false)]),
    ("Laranite", "mro", &[("TDD Orison", 9200, 0, false), ("Gaslight", 9000, 0, false)], &[("ArcCorp 045", 7900, 160, false)]),
    ("Quartz", "mro", &[("TDD Area 18", 6400, 0, false)], &[("Shubin SM0-22", 5200, 400, false)]),
    ("Copper", "mro", &[("HUR-L4", 5900, 0, false), ("Ruin Station", 5700, 0, false)], &[("HDMS-Oparei", 4700, 260, false)]),
    ("Corundum", "mro", &[("ARC-L3", 5100, 0, false)], &[("Shubin SM0-13", 4200, 310, false)]),
    ("Aluminum", "mro", &[("CBD Lorville", 4300, 0, false), ("Levski", 4200, 0, false)], &[("ArcCorp 141", 3400, 520, false)]),
    ("Iron", "mro", &[("HUR-L1", 3900, 0, false)], &[("Shubin SCD-1", 3100, 700, false)]),
    ("Gold (Ore)", "mw", &[("ArcCorp 141", 14900, 0, false), ("Megumi", 14200, 0, false)], &[]),
    ("Copper (Raw)", "mw", &[("CBD Lorville", 2700, 0, false)], &[("Shubin SCD-1", 2100, 90, false)]),
    ("Medical Supplies", "", &[("CBD Lorville", 21300, 160, false), ("Shepherd’s Rest", 24100, 44, false)], &[("TDD New Babbage", 17600, 220, false), ("TDD Orison", 17900, 130, false)]),
    ("Agricultural Supplies", "", &[("HDMS-Edmond", 1500, 90, false), ("Sacren’s Plot", 1900, 60, false)], &[("TDD New Babbage", 1100, 600, false)]),
    ("Stims", "", &[("GrimHEX", 7600, 80, false), ("Ruin Station", 8100, 35, false)], &[("TDD Area 18", 6100, 140, false)]),
    ("Distilled Spirits", "", &[("TDD Orison", 5300, 210, false), ("Levski", 5600, 75, false)], &[("CBD Lorville", 4300, 95, false)]),
    ("Prota", "h", &[("Rayari Cantwell", 12800, 33, false), ("Shepherd’s Rest", 13900, 10, false)], &[]),
    ("Widow", "i", &[("GrimHEX", 38500, 55, false), ("Ruin Station", 41000, 70, false)], &[("Jackson’s Swap", 29900, 20, false)]),
    ("Neon", "i", &[("GrimHEX", 33000, 48, false), ("Ashland", 34200, 25, false)], &[("Jackson’s Swap", 25100, 9, true)]),
    ("Recycled Material Composite", "", &[("TDD Area 18", 8900, 320, false), ("TDD New Babbage", 8700, 210, false), ("CBD Lorville", 8500, 180, false), ("Megumi", 8200, 96, false)], &[]),
    ("Construction Materials", "", &[("TDD Orison", 2100, 640, false), ("Levski", 2000, 150, false), ("CBD Lorville", 1900, 420, false), ("Ruin Station", 1800, 75, false)], &[]),
    ("Waste", "", &[], &[("CBD Lorville", 60, 900, false), ("TDD Orison", 70, 800, false), ("Ruin Station", 65, 300, false)]),
];

