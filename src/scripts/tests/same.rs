//! The scripts beside the pages that are built in, in many made-up states: the same picture,
//! the same buttons, and the same after each of them.
//!
//! `STATES` is how many states there are for each page, if not a few hundred.

use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use crate::buttons::{GameAction, GameOutput, Press, Slots};
use crate::canvas::{Picture, paint};
use crate::classic::settings::{MfdSettings, PALETTES};
use crate::design::Design;
use crate::f16::{self, CurrentPage, star_citizen as sc};
use crate::seen::{Ask, Mine, Seen};
use crate::ship::*;
use crate::trade::{Panel, Trade, TradeKey};
use crate::uex::{Failure, UexData, UexStatus};
use crate::{actions, classic, futuristic, samples, stand};

use super::super::buttons::NAMES;
use super::super::{Own, Scripts};

/// The scripts of the app.
pub fn ours() -> &'static Scripts {
    static OURS: OnceLock<Scripts> = OnceLock::new();
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts");
    OURS.get_or_init(|| Scripts::in_folder(folder.as_ref()))
}

fn states() -> u64 {
    std::env::var("STATES").map_or(300, |states| states.parse().unwrap())
}

struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len() as u64) as usize]
    }
    fn maybe<T>(&mut self, make: impl FnOnce(&mut Self) -> T) -> Option<T> {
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

fn ship(d: &mut Dice) -> ShipState {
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
    c.seat_mode = d.maybe(|d| d.of(&[
        S::Inactive, S::Flight, S::Guns, S::Turret, S::Missile, S::Scan, S::Mining, S::Quantum,
        S::Refuel, S::Salvage,
    ]));
    ship.readouts.flight = d.maybe(|d| Flight {
        speed: d.metres(9),
        radar_altitude: d.maybe(|d| d.metres(5)),
        altitude: d.maybe(|d| d.metres(8)),
        climb: d.maybe(|d| d.metres(5)),
        boost: d.maybe(|d| Boost { reserve: d.percent(), low: d.roll(2) == 0 }),
        heading: d.roll(360) as u16,
        hydrogen_fuel: d.maybe(Dice::percent),
        quantum_fuel: d.maybe(Dice::percent),
        g: None,
    });
    ship.readouts.quantum = d.maybe(|d| Quantum {
        spool: d.percent(),
        calibration: d.percent(),
        destination: d.maybe(|d| {
            d.of(&["Hurston", "Übergroße Raumstation mit Straße 12", "", "L1", "Everus Harbor above Hurston A"])
                .to_string()
        }),
        eta_seconds: d.maybe(|d| d.metres(6).unsigned_abs()),
        metres: d.maybe(|d| {
            let size = d.of(&[3, 6, 9, 12]);
            d.roll(10u64.pow(size)) as f64 * 1.37
        }),
    });
    for name in ["PROX", "MISL", "HIT", "SHLD"] {
        let state = d.of(&[Warning::Nominal, Warning::Minor, Warning::Major, Warning::MajorFlashing]);
        samples::light(&mut ship, name, state);
    }
    ship
}

fn fly(d: &mut Dice) -> (stand::Stand, futuristic::State) {
    let mut stand = stand::Stand::new(futuristic::pages::FLY, SeatMode::Flight);
    stand.ship = ship(d);
    stand.ship.trip_metres = d.maybe(|d| d.roll(1_000_000_000_000) as f64);
    stand.mfd = 1 + d.roll(2) as u32;
    stand.in_use = 1 + d.roll(2) as usize;
    stand.now = Duration::from_millis(60_000 + d.roll(10_000));
    for _ in 0..d.roll(3) {
        stand = stand.down(d.roll(20) as u8);
    }
    // One from another page: only what came of it is still said here.
    if d.roll(5) == 0 {
        stand = stand.hold(10, actions::LEAVE_SEAT, Duration::from_millis(1700));
    }
    let fifth = [None, Some(futuristic::pages::ON_FOOT), Some(futuristic::pages::SET_UP)];
    let look = d.of(&[futuristic::Look::Night, futuristic::Look::Day]);
    (stand, futuristic::State { fifth: d.of(&fifth), look, ..Default::default() })
}

/// Prices as they could be, and what a pilot may have looked up in them.
fn trade(d: &mut Dice) -> (stand::Stand, futuristic::State) {
    use Panel::Goods;
    use TradeKey::*;
    let (mut stand, my) = fly(d);
    stand.page = CurrentPage::Registered(futuristic::pages::TRADE);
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
    // Names that hardly fit, or don't.
    let longer = d.of(&["", " (Ore)", " Composite", " of the Second Quality, Unsorted"]);
    for tc in &mut uex.terminal_commodities {
        tc.commodity.name += longer;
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
    stand.trade = Trade::default();
    stand.trade.catch_up(&uex);
    for _ in 0..d.roll(14) {
        let key = d.of(&[
            System, System, Price, Mineral, Refined, Raw, Harvest, Illegal, Buyable, Size, Expand,
            Expand, Up(Goods), Down(Goods), Down(Goods), Down(Goods), Place(0), Place(1), Place(2),
        ]);
        match d.roll(8) {
            0 => stand.trade.turn(Goods, d.of(&[-1, 1, 1]), 11),
            _ => stand.trade.press(key),
        }
        stand.trade.catch_up(&uex);
    }
    // Fewer than before, with the line on one that may be gone.
    if d.roll(5) == 0 {
        uex.terminal_commodities.retain(|_| d.roll(3) == 0);
        stand.trade.catch_up(&uex);
    }
    (stand, my)
}

/// All that a release can change, in words.
fn after(seen: &Seen, my: &futuristic::State, act: impl FnOnce(&mut Mine) -> Ask) -> String {
    let (mut page, mut trade, mut formats) = (seen.page, seen.trade.clone(), *seen.formats);
    let (mut futuristic, mut memory) = (my.clone(), seen.memory.clone());
    let ask = act(&mut Mine {
        page: &mut page,
        trade: &mut trade,
        formats: &mut formats,
        futuristic: &mut futuristic,
        memory: &mut memory,
    });
    format!("{ask:?} {page:?} {formats:?} {futuristic:?} {memory:?} {trade:?}")
}

/// What the script does when the button is let go.
fn let_go(seen: &Seen, own: &Own, slot: u8, sent: bool, mine: &mut Mine) -> Ask {
    let button = seen.scripts.button(seen, own, slot).expect("the script works");
    let wish = button.and_then(|button| button.wish_after(sent));
    wish.map_or(Ask::Nothing, |wish| wish.grant(own.design(), mine))
}

/// How many pixels of the two aren't the same, and by how much of 255 the furthest.
fn apart(a: &Picture, b: &Picture) -> (usize, u8) {
    if a == b {
        return (0, 0);
    }
    let (a, b) = (paint(a, 1.0), paint(b, 1.0));
    let pixels = a.data().chunks_exact(4).zip(b.data().chunks_exact(4)).filter(|(a, b)| a != b);
    let by = pixels.map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap());
    by.fold((0, 0), |(count, most), by| (count + 1, most.max(by)))
}

/// A hold in a script is as strict as it can be, also where the page of the app isn't.
fn strict(mut slots: Slots) -> Slots {
    for output in slots.outputs.values_mut() {
        if let GameOutput::Action(action @ GameAction { press: Press::Confirm { .. }, .. }) = output {
            *action = action.alone();
        }
    }
    slots
}

fn same_as_futuristic(make: fn(&mut Dice) -> (stand::Stand, futuristic::State)) {
    let mut d = Dice(0x9E37_79B9_7F4A_7C15);
    for n in 0..states() {
        let (stand, my) = make(&mut d);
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
                wish.map_or(Ask::Nothing, |wish| wish.grant(Design::Futuristic, mine))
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
        let (script, app) = (futuristic::draw(&seen, &my), futuristic::built_in(&seen, &my));
        assert_eq!(apart(&script, &app), (0, 0), "state {n}");
        assert!(ours().draw(&seen, &own).is_some(), "state {n}: the script works");
    }
}

/// The drive always rests, whatever the script says.
fn with_go(slots: &Slots) -> std::collections::HashSet<u8> {
    let go = |output: &GameOutput| *output == GameOutput::Action(actions::QUANTUM_GO);
    let go = slots.outputs.iter().filter(|(_, output)| go(output)).map(|(slot, _)| *slot);
    slots.rests.iter().copied().chain(go).collect()
}

#[test]
fn fly_is_the_same() {
    same_as_futuristic(fly);
}

#[test]
fn trade_is_the_same() {
    same_as_futuristic(trade);
}

#[test]
fn nav_is_the_same() {
    let mut d = Dice(0x9E37_79B9_7F4A_7C15);
    let my = futuristic::State::default();
    for n in 0..states() {
        let mut stand = stand::Stand::new(sc::PG_NAV_OPS, SeatMode::Flight);
        stand.ship = ship(&mut d);
        stand.in_use = 1 + d.roll(2) as usize;
        stand.now = Duration::from_millis(60_000 + d.roll(1000));
        for _ in 0..d.roll(3) {
            stand = stand.down(d.roll(20) as u8);
        }
        if d.roll(5) == 0 {
            stand = stand.hold(10, actions::LEAVE_SEAT, Duration::from_millis(d.roll(2000)));
        }
        let settings = MfdSettings { palette_idx: d.roll(PALETTES.len() as u64) as usize };
        let seen = Seen { scripts: ours(), ..stand.seen() };
        let own = Own::Classic(&settings);
        let page = seen.buttons.unwrap();
        let slots = ours().slots(&seen, &own).expect("the script works");
        let built_in = strict(f16::slots(page, &seen.ship.controls));
        assert_eq!(slots, Slots { rests: with_go(&built_in), ..built_in }, "state {n}");
        for (slot, name) in (0..).zip(NAMES) {
            // SWAP with only one MFD is blank, and the app has nobody to swap with.
            if name == "B1" && !seen.can_swap() {
                continue;
            }
            let script = after(&seen, &my, |mine| let_go(&seen, &own, slot, false, mine));
            let app = after(&seen, &my, |mine| {
                let Some(mut button) = page.buttons.get(&slot).cloned() else { return Ask::Nothing };
                f16::release(&mut button, false, &seen.ship.controls, mine)
            });
            // What sends an action does nothing more in either.
            assert_eq!(script, app, "state {n}, {name}");
        }
        let (script, app) = (classic::draw(&seen, &settings), classic::built_in(&seen, &settings));
        // The app rounds a slanted line in another place, which nobody can see.
        let (count, most) = apart(&script, &app);
        assert!(count <= 12 && most <= 8, "state {n}: {count} pixels by {most}");
        assert!(ours().draw(&seen, &own).is_some(), "state {n}: the script works");
    }
}
