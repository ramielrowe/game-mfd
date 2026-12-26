//! A trial: compares the pages of the scripts in `GAME_MFD_LUA` with those that are built
//! in, in many made-up states.
//!
//! `lua_trial compare <count>`, `compare-futuristic <count>`, `compare-trade <count>` or
//! `time`

use std::time::{Duration, Instant, SystemTime};

use game_mfd::actions;
use game_mfd::buttons::ButtonKind;
use game_mfd::canvas::paint;
use game_mfd::classic;
use game_mfd::classic::settings::{MfdSettings, PALETTES};
use game_mfd::design::Design;
use game_mfd::f16::{self, CurrentPage, PageId, star_citizen as sc};
use game_mfd::futuristic;
use game_mfd::lua;
use game_mfd::seen::{Mine, Seen};
use game_mfd::ship::*;
use game_mfd::trade::{Panel, Trade, TradeKey};
use game_mfd::uex::{Failure, UexData, UexStatus};

#[allow(dead_code)]
#[path = "pictures/samples.rs"]
mod samples;
#[allow(dead_code)]
#[path = "pictures/stand.rs"]
mod stand;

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

/// Where letting go of a button leads, and what it asks for.
fn release(mut kind: ButtonKind, stand: &stand::Stand, seen: &Seen) -> String {
    let (mut page, mut trade, mut formats) = (seen.page, stand.trade.clone(), *seen.formats);
    let mut futuristic = futuristic::State::default();
    let mut mine = Mine {
        page: &mut page,
        trade: &mut trade,
        formats: &mut formats,
        futuristic: &mut futuristic,
    };
    let ask = f16::release(&mut kind, false, &seen.ship.controls, &mut mine);
    format!("{ask:?} {page:?} {formats:?}")
}

fn compare(count: u64) {
    let (mut lists, mut pixels, mut worst, mut strongest) = (0, 0, 0, 0);
    let mut apart = 0f32;
    let mut d = Dice(0x9E37_79B9_7F4A_7C15);
    for n in 0..count {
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
        let seen = stand.seen();

        assert!(lua::draw(&seen, &settings).is_some(), "the script has to be there");
        let (theirs, ours) = (classic::draw(&seen, &settings), classic::built_in(&seen, &settings));
        if theirs.shapes.len() != ours.shapes.len() {
            let i = theirs.shapes.iter().zip(&ours.shapes).position(|(a, b)| format!("{a:.1?}") != format!("{b:.1?}"));
            println!("state {n}: {:?}\n{:?}\n{:?}", i.map(|i| (&theirs.shapes[i], &ours.shapes[i])), seen.held, seen.ship.readouts.quantum);
            println!("{:?}", seen.ship.readouts.flight);
            panic!("another number of shapes");
        }
        for (a, b) in theirs.shapes.iter().zip(&ours.shapes) {
            use game_mfd::canvas::Shape::{Rect, Text};
            match (a, b) {
                (Text { x, base, runs, .. }, Text { x: x2, base: base2, runs: runs2, .. }) => {
                    assert_eq!(runs, runs2, "state {n}");
                    apart = apart.max((x - x2).abs()).max((base - base2).abs());
                }
                (Rect { .. }, _) => assert_eq!(a, b, "state {n}"),
                _ => {}
            }
        }
        lists += u64::from(theirs != ours);
        // Every one of them, not only those whose lists differ.
        let (a, b) = (paint(&theirs, 1.0), paint(&ours, 1.0));
        let differ = a.data().chunks_exact(4).zip(b.data().chunks_exact(4)).filter(|(a, b)| a != b);
        let differ = differ.map(|(a, b)| {
            let step = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            strongest = strongest.max(step);
        }).count();
        pixels += u64::from(differ > 0);
        worst = worst.max(differ);

        let page = seen.buttons.unwrap();
        let sends = lua::slots(Design::Classic, &seen).unwrap();
        assert_eq!(sends, f16::slots(page, &seen.ship.controls), "state {n}");
        for slot in 0..20 {
            let script = lua::button(Design::Classic, &seen, slot).unwrap();
            // A key that isn't there does nothing, as does one that the ship has no use for.
            let nothing = || ButtonKind::Static { label: String::new() };
            let script = release(script.unwrap_or_else(nothing), &stand, &seen);
            let built_in = page.buttons.get(&slot).cloned().unwrap_or_else(nothing);
            // SWAP with only one MFD is blank, and the app has nobody to swap with.
            if slot == 5 && !seen.can_swap() { continue }
            assert_eq!(script, release(built_in, &stand, &seen), "state {n}, slot {slot}");
        }
    }
    println!("{count} states: what the buttons send and where they lead is the same in all");
    println!("lists of shapes that differ at all: {lists}");
    println!("pictures that differ: {pixels}, by {worst} pixels at most, and those by {strongest} of 255");
    println!("a text is off by {apart} of a pixel at most");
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

/// What GAIN has done to the prices, by the script and as it is built in.
fn same_gain(seen: &Seen, my: &futuristic::State, built_in: &futuristic::keys::Keys, up: bool) {
    let after = |turn: &dyn Fn(&mut Mine)| {
        let (mut page, mut trade, mut formats) = (seen.page, seen.trade.clone(), *seen.formats);
        let mut futuristic = my.clone();
        turn(&mut Mine {
            page: &mut page,
            trade: &mut trade,
            formats: &mut formats,
            futuristic: &mut futuristic,
        });
        format!("{page:?} {trade:?} {futuristic:?}")
    };
    let deed = lua::gain(seen, my, built_in, up).expect("the script has to be there");
    let script = after(&|mine| {
        futuristic::act(deed.clone().expect("GAIN does something"), mine);
    });
    let app = after(&|mine| mine.trade.turn(Panel::Goods, if up { -1 } else { 1 }, 11));
    assert_eq!(script, app);
}

fn compare_futuristic(what: &str, count: u64) {
    let make = if what == "Trade" { trade } else { fly };
    let (mut lists, mut pixels, mut worst) = (0, 0, 0);
    let (mut listed, mut detailed) = (0, 0);
    let mut d = Dice(0x9E37_79B9_7F4A_7C15);
    for n in 0..count {
        let (stand, my) = make(&mut d);
        let seen = stand.seen();
        let built_in = futuristic::keys::keys(&seen, &my);
        let keys = lua::keys(&seen, &my, &built_in).expect("the script has to be there");
        assert!(lua::draw_futuristic(&seen, &my, &built_in).is_some(), "state {n}");
        if what == "Trade" {
            for up in [true, false] {
                same_gain(&seen, &my, &built_in, up);
            }
            let trade = lua::trade_of(&seen);
            listed += u64::from(trade.0 && !trade.1);
            detailed += u64::from(trade.1);
        }
        // `rests`, `sends` and what a release does, with and without a press that was sent.
        for slot in 0..20 {
            let does = |keys: &futuristic::keys::Keys| {
                keys.get(slot).map(|k| (k.sends, k.rests, k.closes_app, k.deed.clone()))
            };
            assert_eq!(does(&keys), does(&built_in), "state {n}, slot {slot}");
        }
        let (theirs, ours) = (futuristic::draw(&seen, &my), futuristic::built_in(&seen, &my));
        if theirs != ours {
            if lists == 0 {
                let i = theirs.shapes.iter().zip(&ours.shapes).position(|(a, b)| a != b);
                let both = i.map(|i| (&theirs.shapes[i], &ours.shapes[i]));
                println!("state {n}, {} and {} shapes: {both:?}", theirs.shapes.len(), ours.shapes.len());
                println!("{:?} {:?}", seen.ship.readouts.flight, seen.ship.readouts.quantum);
            }
            lists += 1;
        }
        let (a, b) = (paint(&theirs, 1.0), paint(&ours, 1.0));
        let differ = a.data().chunks_exact(4).zip(b.data().chunks_exact(4)).filter(|(a, b)| a != b);
        let differ = differ.count();
        pixels += u64::from(differ > 0);
        worst = worst.max(differ);
    }
    println!("{count} states of {what}: what the keys do is the same in all");
    if what == "Trade" {
        println!("{listed} with a list, {detailed} with details, the rest with neither");
    }
    println!("lists of shapes that differ at all: {lists}");
    println!("pictures that differ: {pixels}, by {worst} pixels at most");
}

fn time_futuristic(what: &str, page: PageId, goods: usize, keys: &[TradeKey]) {
    let stand = stand::Stand::new(page, SeatMode::Quantum);
    // As many kinds of goods, with names of their own.
    let more = |uex: &mut UexData| {
        let some = std::mem::take(&mut uex.terminal_commodities);
        for i in 0..goods.div_ceil(40) {
            uex.terminal_commodities.extend(some.iter().cloned().map(|mut tc| {
                if i > 0 {
                    tc.commodity.name = format!("{} {i}", tc.commodity.name);
                }
                tc
            }));
        }
    };
    let stand = stand.prices(more, keys);
    let (seen, my) = (stand.seen(), futuristic::State::default());
    let report = |what: &str, work: &dyn Fn()| {
        let mut times: Vec<_> = (0..5000).map(|_| {
            let start = Instant::now();
            work();
            start.elapsed()
        }).collect();
        times.sort();
        println!("{what:28} median {:?}, 99% {:?}, worst {:?}", times[2500], times[4950], times[4999]);
    };
    println!("{what}, with {} kinds of goods in the prices:", lua::goods_of(&seen));
    report("keys, script", &|| drop(futuristic::slots(&seen, &my)));
    report("list of shapes, script", &|| drop(futuristic::draw(&seen, &my)));
    report("list of shapes, built in", &|| drop(futuristic::built_in(&seen, &my)));
    let picture = futuristic::draw(&seen, &my);
    println!("{} shapes", picture.shapes.len());
    report("painting them", &|| drop(paint(&picture, 1.0)));
}

fn time() {
    let stand = stand::Stand::new(sc::PG_NAV_OPS, SeatMode::Quantum);
    let (seen, settings) = (stand.seen(), MfdSettings::default());
    let report = |what: &str, work: &dyn Fn()| {
        let mut times: Vec<_> = (0..5000).map(|_| {
            let start = Instant::now();
            work();
            start.elapsed()
        }).collect();
        times.sort();
        println!("{what:28} median {:?}, 99% {:?}, worst {:?}", times[2500], times[4950], times[4999]);
    };
    report("buttons, script", &|| drop(lua::slots(Design::Classic, &seen).unwrap()));
    report("buttons, built in", &|| {
        drop(f16::slots(seen.buttons.unwrap(), &seen.ship.controls));
    });
    report("list of shapes, script", &|| drop(classic::draw(&seen, &settings)));
    report("list of shapes, built in", &|| drop(classic::built_in(&seen, &settings)));
    let picture = classic::draw(&seen, &settings);
    println!("{} shapes", picture.shapes.len());
    report("painting them", &|| drop(paint(&picture, 1.0)));
}

fn main() {
    let _: PageId = sc::PG_NAV_OPS;
    let args: Vec<_> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("compare") => compare(args[2].parse().unwrap()),
        Some("compare-futuristic") => compare_futuristic("Fly", args[2].parse().unwrap()),
        Some("compare-trade") => compare_futuristic("Trade", args[2].parse().unwrap()),
        _ => {
            time();
            time_futuristic("Fly", futuristic::pages::FLY, 40, &[]);
            time_futuristic("Trade", futuristic::pages::TRADE, 40, &[]);
            time_futuristic("Trade", futuristic::pages::TRADE, 200, &[]);
            time_futuristic("Details", futuristic::pages::TRADE, 200, &[TradeKey::Expand]);
        }
    }
}
