//! The scripts beside the pages that are built in, in many made-up states: the same picture,
//! the same buttons, and the same after each of them.
//!
//! `STATES` is how many states there are for each page, if not a few hundred.

use std::collections::HashSet;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime};

use crate::buttons::{GameAction, GameOutput, Press, Slots};
use crate::canvas::{Picture, paint};
use crate::design::Design;
use crate::f16::{CurrentPage, PageId};
use crate::futuristic::pages;
use crate::input::{Held, HoldStage, Scan};
use crate::seen::{Ask, Mine, Seen};
use crate::ship::*;
use crate::telemetry::Outcome;
use crate::trade::{Panel, Trade, TradeKey};
use crate::uex::{Failure, Refineries, UexData, UexStatus};
use crate::{actions, futuristic, samples, stand};

use super::super::buttons::NAMES;
use super::super::{Kept, Memories, Own, Scripts};

/// The scripts of the app. Each thread has its own, so that none waits for another.
pub fn ours() -> &'static Scripts {
    thread_local! {
        static OURS: &'static Scripts = {
            let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts");
            Box::leak(Box::new(Scripts::in_folder(folder.as_ref())))
        };
    }
    OURS.with(|ours| *ours)
}

fn states() -> u64 {
    std::env::var("STATES").map_or(300, |states| states.parse().unwrap())
}

pub(super) struct Dice(pub(super) u64);
impl Dice {
    pub(super) fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
    pub(super) fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len() as u64) as usize]
    }
    pub(super) fn maybe<T>(&mut self, make: impl FnOnce(&mut Self) -> T) -> Option<T> {
        (self.roll(3) > 0).then(|| make(self))
    }
    fn reading<T: Copy>(&mut self, all: &[T]) -> Reading<T> {
        match self.roll(6) {
            0 => Reading::Unknown,
            1 => Reading::NotFitted,
            _ => Reading::Is(self.of(all)),
        }
    }
    /// A number as often small as large.
    fn metres(&mut self, max: u32) -> i32 {
        let size = 10u64.pow(self.roll(max.into()) as u32 + 1);
        let n = self.roll(size) as i32;
        if self.roll(3) == 0 { -n } else { n }
    }
    fn percent(&mut self) -> u8 {
        self.roll(101) as u8
    }
}

/// Texts from the game, of any length. None has a line break: there the built-in pages of
/// Classic would write over their next line, and the scripts don't.
const TEXTS: [&str; 16] = [
    "\u{2003}wide\u{2009}thin", "no\u{a0}break at all, and quite a long one", "a, b. . .",
    "Two  spaces ", " tab\tand\u{a0}no break", "a\u{301}e\u{308} 語語 ▒", "ß ŉ ǆ", "50% %d %1 (x) [y]",
    "MMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMM", ".................................................",
    "Hurston", "Übergroße Raumstation mit Straße 12", "", "L1", "Everus Harbor above Hurston A",
    "Recover the lost cargo of the freighter Kern and bring it to the station above microTech",
];

pub(super) fn ship(d: &mut Dice) -> ShipState {
    use QuantumPhase as Q;
    use SeatMode as S;
    let mut ship = samples::ship(S::Flight);
    let parts = [Deploy::Retracted, Deploy::Moving, Deploy::Deployed];
    let c = &mut ship.controls;
    (c.gear, c.wings, c.vtol) = (d.reading(&parts), d.reading(&parts), d.reading(&parts));
    c.lights = d.reading(&[true, false]);
    c.master_mode =
        d.reading(&[MasterMode::Nav, MasterMode::Scm, MasterMode::Stealth, MasterMode::Smp]);
    c.quantum = d.reading(&[
        Q::Off, Q::Standby, Q::Spooling, Q::Spooled, Q::Calibrating, Q::Ready, Q::Aligning,
        Q::Traveling, Q::Cooldown,
    ]);
    (c.last_tool, c.was_scanning) = (d.of(&[Tool::Mining, Tool::Salvage]), d.roll(4) == 0);
    c.seat_mode = d.maybe(|d| d.of(&[
        S::Inactive, S::Flight, S::Guns, S::Turret, S::Missile, S::Scan, S::Mining, S::Quantum,
        S::Refuel, S::Salvage,
    ]));
    for setting in [
        &mut c.doors_open, &mut c.doors_locked, &mut c.engines, &mut c.shields, &mut c.weapons,
        &mut c.all_power, &mut c.coupled, &mut c.esp, &mut c.gravity_compensation, &mut c.g_safe,
        &mut c.cruise, &mut c.speed_limiter, &mut c.proximity_assist, &mut c.stability,
        &mut c.wind_compensation, &mut c.command_behaviour, &mut c.light_amplification,
        &mut c.gimbals_locked, &mut c.lag_pips, &mut c.single_pips, &mut c.precision_lines,
        &mut c.staggered_fire,
    ] {
        *setting = d.reading(&[true, false]);
    }
    ship.linked = d.roll(8) > 0;
    ship.readouts.flight = d.maybe(|d| Flight {
        speed: d.metres(9),
        radar_altitude: d.maybe(|d| d.metres(5)),
        altitude: d.maybe(|d| d.metres(8)),
        climb: d.maybe(|d| d.metres(5)),
        boost: d.maybe(|d| Boost { reserve: d.percent(), low: d.roll(2) == 0 }),
        heading: d.roll(360) as u16,
        hydrogen_fuel: d.maybe(Dice::percent),
        quantum_fuel: d.maybe(Dice::percent),
        g: d.maybe(|d| (d.metres(3), d.metres(3))),
    });
    ship.readouts.player = d.maybe(|d| Player {
        health: d.maybe(Dice::percent),
        oxygen: d.maybe(Dice::percent),
        food: d.maybe(Dice::percent),
        water: d.maybe(Dice::percent),
        breathable: d.maybe(|d| d.roll(2) == 0),
        crime_stat: d.maybe(|d| { let n = d.of(&[6, 6, 2_000_000_000]); d.roll(n) as u32 }),
        place: d.maybe(|d| Place { law: d.maybe(|d| d.of(&TEXTS).into()), armistice: d.roll(2) == 0 }),
    });
    ship.readouts.contract = d.maybe(|d| Contract {
        title: d.of(&TEXTS).to_string(),
        seconds_left: d.maybe(|d| d.metres(6).unsigned_abs()),
    });
    // Nothing at all.
    if d.roll(8) == 0 {
        (ship.readouts.player, ship.readouts.contract) = (None, None);
    }
    ship.readouts.quantum = d.maybe(|d| Quantum {
        spool: d.percent(),
        calibration: d.percent(),
        destination: d.maybe(|d| {
            d.of(&TEXTS).to_string()
        }),
        eta_seconds: d.maybe(|d| d.metres(6).unsigned_abs()),
        metres: d.maybe(|d| {
            let size = d.of(&[3, 6, 9, 12]);
            d.roll(10u64.pow(size)) as f64 * 1.37
        }),
    });
    // Often most of them are well, and sometimes the ship has no panel or lacks a light.
    let (panel, well) = (d.roll(10) > 0, d.of(&[2, 8, 40, 1000]));
    ship.readouts.warnings.retain(|_| panel && d.roll(12) > 0);
    for (_, warning) in &mut ship.readouts.warnings {
        use Warning::*;
        let wrong = d.of(&[Off, Minor, MinorFlashing, Major, MajorFlashing]);
        *warning = if d.roll(well) > 1 { Nominal } else { wrong };
    }
    let whole = d.roll(3) == 0;
    let percent = |d: &mut Dice| match d.roll(4) {
        _ if whole => 100,
        0 => d.of(&[0, 100]),
        _ => d.percent(),
    };
    ship.readouts.hull = d.maybe(percent);
    let faces = d.of(&[0, 1, 1, 2, 3, 4, 4, 4]);
    ship.readouts.shield_faces = (0..faces).map(|_| percent(d)).collect();
    ship.readouts.shield_level = (faces > 0).then(|| percent(d));
    let guns = d.of(&[0, 1, 2, 3, 6, 8, 9, 10, 11, 14]);
    ship.readouts.stores = d.maybe(|d| Stores {
        group: d.of(&TEXTS).into(),
        guns: (0..guns).map(|_| {
            let [powered, ready, selected] = [(); 3].map(|()| d.roll(3) > 0);
            Gun { name: d.of(&TEXTS).into(), powered, ready, selected }
        }).collect(),
        decoys: d.maybe(|d| { let n = d.of(&[200, 200, 5_000]); d.roll(n) as u32 }),
        noise: d.maybe(|d| d.roll(200) as u32),
    });
    ship
}

/// What holds send, and how long they take.
const HOLDS: [(GameAction, u64); 10] = [
    (actions::SELF_DESTRUCT, 2100), (actions::SHIELD_POWER, 1500), (actions::WEAPON_POWER, 1500),
    (actions::SHIELD_POWER.tap_within(actions::POWER_TAP), 1500), (actions::ALL_POWER.tap_within(actions::POWER_TAP), 1500),
    (actions::LEAVE_SEAT, 2000), (actions::EJECT, 2000), (actions::ENGINE_POWER, 1000),
    (actions::ALL_POWER, 1000), (actions::JETTISON_VOLATILE, 2000),
];

/// What the pilot is pressing, holding, or has just let go. `exit` is the button that closes
/// the app, if there is one.
pub(super) fn hands(mut stand: stand::Stand, d: &mut Dice, exit: Option<u8>) -> stand::Stand {
    for _ in 0..d.roll(3) {
        stand = stand.down(d.roll(20) as u8);
    }
    // One from another page: only what came of it is still said here.
    if d.roll(4) == 0 {
        let ((action, hold), slot) = (d.of(&HOLDS), d.roll(20) as u8);
        stand = stand.hold(slot, action, Duration::from_millis(d.roll(hold)));
    } else if let Some(exit) = exit && d.roll(12) == 0 {
        stand = stand.hold_to_close(exit, Duration::from_millis(d.roll(2000)));
    }
    if stand.held.prompt.is_some() && d.roll(3) == 0 {
        let ago = d.of(&[250, 2200]);
        let outcome = d.of(&[
            Outcome::Cancelled, Outcome::Cancelled, Outcome::Accepted, Outcome::NotConnected,
            Outcome::TooSoon, Outcome::Refused, Outcome::NoAnswer,
        ]);
        stand = stand.ended(outcome, Duration::from_millis(d.roll(ago)));
    }
    stand
}

/// A page of Futuristic with anything that doesn't have to do with prices.
fn on(page: PageId, d: &mut Dice) -> (stand::Stand, futuristic::State) {
    let mut stand = stand::Stand::new(page, SeatMode::Flight);
    stand.ship = ship(d);
    stand.ship.trip_metres = d.maybe(|d| d.roll(1_000_000_000_000) as f64);
    stand.mfd = 1 + d.roll(2) as u32;
    stand.in_use = 1 + d.roll(2) as usize;
    stand.now = Duration::from_millis(60_000 + d.roll(10_000));
    stand = hands(stand, d, Some(4));
    // Set up has nothing to hold, and its long keys would reach below the well. Only what
    // came of a hold on another page can still be said there.
    if page == pages::SET_UP && stand.held.prompt.is_some_and(|prompt| prompt.stage == HoldStage::Holding) {
        stand.held = Held::default();
    }
    if d.roll(3) == 0 {
        let since = stand.now - Duration::from_millis(d.roll(5000));
        stand.held.scan = Some(Scan { since, until: since + actions::SCAN_HOLD });
    }
    let fifth = [None, Some(pages::TRADE), Some(pages::ON_FOOT), Some(pages::SET_UP)];
    let look = d.of(&[futuristic::Look::Night, futuristic::Look::Day]);
    let last = [None, Some(pages::FIGHT), Some(pages::ON_FOOT)];
    let on = if page == pages::TEST { d.roll(1 << 10) as u32 } else { 0 };
    stand.memory.of(Design::Futuristic).keep(vec![("test".into(), Kept::Number(on.into()))]);
    (stand, futuristic::State { fifth: d.of(&fifth), last: d.of(&last), look, on })
}

fn prices(page: PageId, d: &mut Dice) -> (stand::Stand, futuristic::State) {
    let (mut stand, my) = on(page, d);
    let ores = [pages::WORK, pages::ORE].contains(&page);
    stand.trade = trade(d, ores, if ores { 9 } else { 11 });
    (stand, my)
}

/// Prices as they could be, and what a pilot may have looked up in them: the ores, or the
/// goods. `lines` are on a page of that list.
pub(super) fn trade(d: &mut Dice, ores: bool, lines: usize) -> Trade {
    use Panel::{Goods, Ore};
    use TradeKey::*;
    let mut uex = samples::prices();
    let few = d.roll(4) == 0;
    uex.terminal_commodities.retain(|_| !few || d.roll(20) == 0);
    for tc in &mut uex.terminal_commodities {
        if d.roll(6) == 0 {
            tc.prices.terminal_name = d.of(&[
                "Area18 Trade and Development Division", "Übergroße Raumstation Straße 12",
                "Pyro Gateway (Stanton)", "Covalex Distribution Centre S1DC06", "L1",
                "Hurston Dynamics Showroom and Trade Depot for Refined Minerals Lorville",
                "Administration of the Commodity Exchange at the Orison Industrial Platform",
            ]).to_string();
        }
        if d.roll(4) == 0 {
            (tc.prices.status_sell, tc.prices.status_buy) = (1 + d.roll(7) as i64, 1 + d.roll(7) as i64);
        }
        if d.roll(4) == 0 {
            let size = d.of(&[10, 10_000, 1_000_000, 100_000_000]);
            (tc.prices.scu_sell, tc.prices.scu_buy) = (d.roll(size).to_string(), d.roll(size).to_string());
        }
        if d.roll(8) == 0 {
            let size = d.of(&[100, 100_000, 10_000_000, 1_000_000_000]);
            (tc.prices.price_sell, tc.prices.price_buy) = (d.roll(size).to_string(), d.roll(size).to_string());
        }
    }
    // One long place everywhere, where few things can be bought.
    if d.roll(4) == 0 {
        let place = d.of(&[
            "Area18 Trade and Development Division",
            "Hurston Dynamics Showroom and Trade Depot for Refined Minerals Lorville",
            "Hurston Dynamics Showroom and Trade Depot for Refined Minerals",
            "Administration of the Commodity Exchange at the Orison Industrial Platform",
            "Administration of the Commodity Exchange at the Orison Platform",
        ]);
        let few = d.roll(2) == 0;
        for tc in &mut uex.terminal_commodities {
            tc.prices.terminal_name = place.to_string();
            if few {
                tc.prices.price_buy = "0".into();
            }
        }
    }
    // A place has only one price for something.
    let mut known = HashSet::new();
    uex.terminal_commodities.retain(|tc| {
        let system = tc.terminal.as_ref().map(|terminal| terminal.star_system_name.clone());
        known.insert((tc.commodity.name.clone(), tc.prices.terminal_name.clone(), system))
    });
    // Names that hardly fit, or don't.
    let longer = d.of(&["", " (Ore)", " Composite", " of the Second Quality, Unsorted"]);
    for tc in &mut uex.terminal_commodities {
        tc.commodity.name += longer;
    }
    if let 1.. = d.roll(8) {
        let mut refineries = Refineries::default();
        let (few, longer_place) = (d.of(&[1, 1, 3, 12]), d.of(&["", " Refinement Centre of the Belt"]));
        // Sometimes there is only this one.
        let one = (d.roll(5) == 0).then(|| samples::yields().next().unwrap().1);
        for (ore, place, system, bonus) in samples::yields() {
            if one.is_some_and(|one| place != one) || one.is_none() && d.roll(few) > 0 {
                continue;
            }
            let bonus = if d.roll(4) == 0 { d.roll(20) as i64 - 10 } else { bonus };
            refineries.add(&format!("{ore}{longer}"), &format!("{place}{longer_place}"), system, bonus);
        }
        uex.refineries = Some(Arc::new(refineries));
    }
    let ago = d.of(&[0, 50, 59 * 60, 3 * 3600, 5000 * 3600]);
    uex.fetched = Some(SystemTime::now() - Duration::from_secs(ago));
    uex.status = d.of(&[
        UexStatus::Ready, UexStatus::Ready, UexStatus::Ready, UexStatus::Loading, UexStatus::NoKey,
        UexStatus::Failed(Failure::NoConnection), UexStatus::Failed(Failure::KeyRejected),
        UexStatus::Failed(Failure::Blocked), UexStatus::Failed(Failure::RateLimited),
        UexStatus::Failed(Failure::UexError),
    ]);
    if d.roll(12) == 0 {
        uex = UexData { status: uex.status, ..Default::default() };
    }
    let mut trade = Trade::default();
    trade.catch_up(&uex);
    let of_goods = [
        System, System, Price, Mineral, Refined, Raw, Harvest, Illegal, Buyable, Size, Expand, Expand,
        Up(Goods), Down(Goods), Down(Goods), Down(Goods), Place(0), Place(1), Place(2),
        Place(3), Place(4), Place(5), Reset,
    ];
    let sell = [true, false, false].map(|up| SellAt { up });
    let refine = [true, false, false, false].map(|up| RefineAt { up });
    let other = d.of(&[System, Price, Mineral, Buyable, Size, Place(1)]);
    let of_ores = [&sell[..], &refine, &[Up(Ore), Down(Ore), Down(Ore), OneOre { open: false }, other, other]].concat();
    for _ in 0..d.roll(14) {
        let key = if ores { d.of(&of_ores) } else { d.of(&of_goods) };
        match d.roll(8) {
            0 => trade.turn(if ores { Ore } else { Goods }, d.of(&[-1, 1, 1]), lines),
            _ => trade.press(key),
        }
        trade.catch_up(&uex);
    }
    if ores && d.roll(8) == 0 {
        trade.press(Ores);
    }
    // Fewer than before, with the line on one that may be gone.
    if d.roll(5) == 0 {
        uex.terminal_commodities.retain(|_| d.roll(3) == 0);
        trade.catch_up(&uex);
    }
    trade
}

/// All that a release can change, in words.
pub(super) fn after(seen: &Seen, my: &futuristic::State, act: impl FnOnce(&mut Mine) -> Ask) -> String {
    let (mut page, mut trade, mut formats) = (seen.page, seen.trade.clone(), *seen.formats);
    let (mut futuristic, mut memory) = (my.clone(), seen.memory.clone());
    let ask = act(&mut Mine {
        page: &mut page,
        trade: &mut trade,
        formats: &mut formats,
        futuristic: &mut futuristic,
        memory: &mut memory,
    });
    // The scripts remember the switches of the test page, and the app has them in its state.
    let kept = |memory: &Memories| {
        let test = memory.get(Design::Futuristic).iter().find(|(name, _)| *name == "test");
        test.map(|(_, on)| on.clone())
    };
    if let Some(Kept::Number(on)) = kept(&memory).filter(|on| Some(on) != kept(seen.memory).as_ref()) {
        futuristic.on = on as u32;
        memory = seen.memory.clone();
    }
    format!("{ask:?} {page:?} {formats:?} {futuristic:?} {memory:?} {trade:?}")
}

/// What the script does when the button is let go.
pub(super) fn let_go(seen: &Seen, own: &Own, slot: u8, sent: bool, mine: &mut Mine) -> Ask {
    let button = seen.scripts.button(seen, own, slot).expect("the script works");
    let wish = button.and_then(|button| button.wish_after(sent));
    wish.map_or(Ask::Nothing, |wish| wish.grant(own.design(), seen.scripts, mine))
}

/// How many pixels of the two aren't the same, and by how much of 255 the furthest.
pub(super) fn apart(a: &Picture, b: &Picture) -> (usize, u8) {
    if a == b {
        return (0, 0);
    }
    let (a, b) = (paint(a, 1.0), paint(b, 1.0));
    let pixels = a.data().chunks_exact(4).zip(b.data().chunks_exact(4)).filter(|(a, b)| a != b);
    let by = pixels.map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap());
    by.fold((0, 0), |(count, most), by| (count + 1, most.max(by)))
}

/// A hold in a script is as strict as it can be, also where the page of the app isn't.
pub(super) fn strict(mut slots: Slots) -> Slots {
    for output in slots.outputs.values_mut() {
        if let GameOutput::Action(action @ GameAction { press: Press::Confirm { .. }, .. }) = output {
            *action = action.alone();
        }
    }
    slots
}

type Make = fn(PageId, &mut Dice) -> (stand::Stand, futuristic::State);

/// Does `work` in parts at once, each with its number and how many states it has to look at.
///
/// With those of the other tests, only half as many run as there are cores. Scripts have
/// a limit in time, and would run into it if they had to wait for a core.
pub(super) fn in_parts(work: impl Fn(u64, u64) + Sync) {
    const PARTS: u64 = 4;
    static RUNNING: Mutex<usize> = Mutex::new(0);
    static DONE: Condvar = Condvar::new();
    struct Turn;
    impl Turn {
        fn wait() -> Self {
            let most = std::thread::available_parallelism().map_or(1, |cores| (cores.get() / 2).max(1));
            let mut running = DONE.wait_while(RUNNING.lock().unwrap(), |running| *running >= most).unwrap();
            *running += 1;
            Self
        }
    }
    impl Drop for Turn {
        fn drop(&mut self) {
            *RUNNING.lock().unwrap() -= 1;
            DONE.notify_one();
        }
    }
    std::thread::scope(|scope| {
        for part in 0..PARTS {
            let work = &work;
            scope.spawn(move || {
                let _turn = Turn::wait();
                work(part, states().div_ceil(PARTS));
            });
        }
    });
}

fn same_as_futuristic(page: PageId, make: Make) {
    in_parts(|part, count| some_are_the_same(page, make, part, count));
}

fn some_are_the_same(page: PageId, make: Make, part: u64, count: u64) {
    let mut d = Dice(0x9E37_79B9_7F4A_7C15 + part);
    // The first rolls of dice that are nearly the same are too.
    for _ in 0..20 {
        d.roll(2);
    }
    for n in (0..count).map(|n| format!("{part}/{n}")) {
        let (stand, my) = make(page, &mut d);
        let seen = Seen { scripts: ours(), ..stand.seen() };
        let own = Own::Futuristic(&my);
        let slots = ours().slots(&seen, &own).expect("the script works");
        let built_in = futuristic::slots(&seen, &my);
        assert_eq!(slots, Slots { rests: with_go(&built_in), ..built_in }, "state {n}");
        for (slot, name) in (0..).zip(NAMES) {
            for sent in [false, true] {
                let script = after(&seen, &my, |mine| let_go(&seen, &own, slot, sent, mine));
                let app = after(&seen, &my, |mine| {
                    let deed = futuristic::deed(&seen, &my, slot, sent);
                    deed.map_or(Ask::Nothing, |deed| futuristic::act(deed, mine))
                });
                assert_eq!(script, app, "state {n}, {name}, sent {sent}");
            }
            let button = ours().button(&seen, &own, slot).unwrap();
            let closes = button.is_some_and(|button| button.closes_app);
            assert_eq!(closes, futuristic::closes(&seen, &my, slot), "state {n}, {name}");
        }
        for (up, by) in [(true, -1), (false, 1)] {
            let script = after(&seen, &my, |mine| {
                let wish = ours().gain(&seen, &own, up).expect("the script works");
                wish.map_or(Ask::Nothing, |wish| wish.grant(Design::Futuristic, seen.scripts, mine))
            });
            let app = after(&seen, &my, |mine| {
                let CurrentPage::Registered(page) = seen.page else { return Ask::Nothing };
                if let Some((panel, lines)) = futuristic::list(page, seen.ship, seen.trade) {
                    mine.trade.turn(panel, by, lines);
                }
                Ask::Nothing
            });
            assert_eq!(script, app, "state {n}, GAIN up {up}");
        }
        assert!(ours().draw(&seen, &own).is_some(), "state {n}: the script works");
        let (script, app) = (futuristic::draw(&seen, &my), futuristic::built_in(&seen, &my));
        // The two draw in another order.
        let other: Vec<_> = script.shapes.iter().filter(|shape| !app.shapes.contains(shape)).collect();
        assert_eq!(apart(&script, &app), (0, 0), "state {n}: {other:?}, {:?}", seen.held);
    }
}

/// The drive always rests, whatever the script says.
pub(super) fn with_go(slots: &Slots) -> HashSet<u8> {
    let go = |output: &GameOutput| *output == GameOutput::Action(actions::QUANTUM_GO);
    let go = slots.outputs.iter().filter(|(_, output)| go(output)).map(|(slot, _)| *slot);
    slots.rests.iter().copied().chain(go).collect()
}

macro_rules! same {
    ($($name:ident: $page:ident with $make:ident,)*) => {$(
        #[test]
        fn $name() {
            same_as_futuristic(pages::$page, $make);
        }
    )*};
}

same! {
    all_pages_is_the_same: ALL_PAGES with on,
    switch_game_is_the_same: SWITCH_GAME with on,
    the_blank_screen_is_the_same: BLANK with on,
    the_test_page_is_the_same: TEST with on,
    fly_is_the_same: FLY with on,
    flight_settings_are_the_same: FLIGHT_SETTINGS with on,
    seat_modes_below_fly_are_the_same: FLY_SEAT with on,
    seat_modes_below_fight_are_the_same: FIGHT_SEAT with on,
    seat_modes_below_work_are_the_same: WORK_SEAT with on,
    on_foot_is_the_same: ON_FOOT with on,
    set_up_is_the_same: SET_UP with on,
    fight_is_the_same: FIGHT with on,
    ship_is_the_same: SHIP with on,
    trade_is_the_same: TRADE with prices,
    filters_are_the_same: FILTERS with prices,
    planets_are_the_same: PLANETS with prices,
    work_is_the_same: WORK with prices,
    the_page_of_one_ore_is_the_same: ORE with prices,
}
