//! What holds for every page in every state: what the buttons send, where they are, and
//! that no word leaves its place.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use bevy::prelude::World;

use crate::actions::*;
use crate::buttons::{GameAction, GameOutput, Press};
use crate::canvas::{Align, Picture, Shape, drawn_width};
use crate::f16::formats::Formats;
use crate::f16::star_citizen as sc;
use crate::f16::{CurrentPage, PageId};
use crate::input::HoldStage;
use crate::seen::{Ask, Mine, Seen};
use crate::ship::*;
use crate::stand::Stand;
use crate::telemetry::Outcome;
use crate::trade::{Panel, SIZES, Trade, TradeKey};
use crate::uex::{UexData, UexStatus};

use super::keys::{Deed, Key, Kind, keys};
use super::look::*;
use super::pages::*;
use super::{Look, State, closes, deed, draw, slots};
use super::{holds, label};

pub(super) const EVERY_PAGE: [PageId; 19] = [
    PageId::INIT,
    ALL_PAGES,
    SWITCH_GAME,
    BLANK,
    TEST,
    FLY,
    FLIGHT_SETTINGS,
    FLY_SEAT,
    FIGHT,
    FIGHT_SEAT,
    SHIP,
    WORK,
    ORE,
    WORK_SEAT,
    TRADE,
    FILTERS,
    PLANETS,
    ON_FOOT,
    SET_UP,
];

pub(super) const MODES: [Option<SeatMode>; 11] = [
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

pub(super) const DRIVES: [QuantumPhase; 9] = [
    QuantumPhase::Off,
    QuantumPhase::Standby,
    QuantumPhase::Spooling,
    QuantumPhase::Spooled,
    QuantumPhase::Calibrating,
    QuantumPhase::Ready,
    QuantumPhase::Aligning,
    QuantumPhase::Traveling,
    QuantumPhase::Cooldown,
];

const STATES: [Reading<bool>; 4] =
    [Reading::Unknown, Reading::NotFitted, Reading::Is(true), Reading::Is(false)];

/// Everything that can be on or off is `state`.
pub(super) fn all(c: &mut Controls, state: Reading<bool>) {
    let part = match state {
        Reading::Unknown => Reading::Unknown,
        Reading::NotFitted => Reading::NotFitted,
        Reading::Is(true) => Reading::Is(Deploy::Deployed),
        Reading::Is(false) => Reading::Is(Deploy::Retracted),
    };
    (c.gear, c.vtol, c.wings) = (part, part, part);
    for one in [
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
        *one = state;
    }
}

/// The controls in every way that a key can depend on.
fn every_controls() -> Vec<Controls> {
    let mut every = Vec::new();
    for state in STATES {
        for seat_mode in MODES {
            for tool in [Tool::Mining, Tool::Salvage, Tool::Scan] {
                let mut c = Controls {
                    seat_mode,
                    last_tool: tool,
                    was_scanning: tool == Tool::Scan,
                    ..Default::default()
                };
                all(&mut c, state);
                every.push(c);
            }
        }
        let drives = DRIVES.map(Reading::Is).into_iter();
        for quantum in drives.chain([Reading::Unknown, Reading::NotFitted]) {
            let modes = [MasterMode::Nav, MasterMode::Scm, MasterMode::Stealth, MasterMode::Smp];
            let modes = modes.map(Reading::Is).into_iter();
            for master_mode in modes.chain([Reading::Unknown, Reading::NotFitted]) {
                let mut c = Controls { quantum, master_mode, ..Default::default() };
                all(&mut c, state);
                every.push(c);
            }
        }
    }
    every
}

pub(super) fn stand(page: PageId) -> Stand {
    Stand::new(page, SeatMode::Flight)
}

/// Every page with every one of those, and what else makes a difference to its keys.
fn for_every_state(mut look: impl FnMut(PageId, &Stand, &State)) {
    let every = every_controls();
    for page in EVERY_PAGE {
        let my = State::default();
        for controls in &every {
            let stand = stand(page).ship(|ship| ship.controls = *controls);
            look(page, &stand, &my);
            if page == WORK {
                look(page, &stand.scan(Duration::from_secs(2)), &my);
            }
        }
        for (mfd, in_use) in [(1, 1), (1, 2), (2, 2)] {
            for fifth in FIFTHS.map(Some).into_iter().chain([None]) {
                let mut stand = stand(page).mfd(mfd, in_use);
                stand.design_key = in_use == 1;
                look(page, &stand, &State { fifth, ..State::default() });
            }
        }
        for keys in presses() {
            look(page, &stand(page).prices(|_| (), &keys), &my);
        }
        look(page, &stand(page).prices(|uex| *uex = UexData::default(), &[]), &my);
        if page == ORE {
            for it in crate::samples::one_ore() {
                look(page, &stand(page).prices(it.prices, &it.keys), &my);
            }
        }
    }
}

/// Settings of the prices.
pub(super) fn presses() -> Vec<Vec<TradeKey>> {
    use TradeKey::*;
    let filters = [Mineral, Refined, Raw, Harvest, Illegal, Buyable];
    let mut all = vec![
        vec![Expand],
        vec![Price],
        vec![Price, Expand],
        vec![Down(Panel::Goods), Expand],
        vec![Ores],
        vec![Down(Panel::Ore); 9],
        vec![Down(Panel::Goods); 40],
        // Nothing is left.
        vec![Raw, Refined, Illegal],
    ];
    all.extend((1..4).map(|times| vec![System; times]));
    let places = [Place(0), Place(1), Place(1)];
    all.extend((1..4).map(|times| [&vec![System; times][..], &places].concat()));
    all.extend(filters.map(|key| vec![key]));
    all.extend(filters.map(|key| vec![key, key]));
    all.extend((1..=SIZES.len()).map(|times| vec![Size; times]));
    all
}

fn page_of(stand: &Stand) -> PageId {
    match stand.page {
        CurrentPage::Init => PageId::INIT,
        CurrentPage::Registered(page) => page,
    }
}

pub(super) fn flat(key: &Key) -> String {
    key.name.replace('\n', " ")
}

/// The one key that says something and does nothing: which of the two marks comes next
/// can't be told.
fn says_only(page: PageId, seen: &Seen, slot: u8) -> bool {
    let marks = page == FIGHT && slot == 16;
    let is_scan = seen.ship.controls.tool() == Some(Tool::Scan);
    let scan = page == WORK && slot == 14 && is_scan && seen.held.scan.is_some();
    // These light up while they are pressed.
    let test = page == TEST && slot >= 10 && slot != 16;
    (marks && seen.ship.controls.single_pips == Reading::Unknown) || scan || test
}

#[test]
fn a_button_acts_exactly_if_it_has_a_label() {
    for_every_state(|page, stand, my| {
        let seen = stand.seen();
        let (keys, slots) = (keys(&seen, my), slots(&seen, my));
        assert!(keys.iter().all(|(slot, _)| slot < 20));
        for slot in 0..20 {
            let output = slots.outputs.get(&slot);
            let sent = matches!(output, Some(GameOutput::Action(_)));
            let deed = deed(&seen, my, slot, sent);
            let acts = output.is_some() || deed.is_some() || closes(&seen, my, slot);
            let at = format!("{page:?} {slot}");
            match keys.get(slot) {
                Some(key) => {
                    assert!(!key.name.trim().is_empty(), "{at}");
                    assert_eq!(acts, !says_only(page, &seen, slot), "{at} {}", flat(key));
                }
                None => assert!(!acts && !slots.rests.contains(&slot), "{at}"),
            }
        }
    });
}

/// All the names that `action` can send.
fn names(action: &GameAction) -> Vec<&'static str> {
    match action.press {
        Press::Confirm { tap: Some(tap), .. } => vec![action.name, tap],
        _ => vec![action.name],
    }
}

const POWERS: [GameAction; 4] = [ALL_POWER, SHIELD_POWER, ENGINE_POWER, WEAPON_POWER];

/// The app has sent each of these before, and it can still do all that it could.
#[test]
fn every_action_is_known_and_none_is_missing() {
    let (mut sent, mut buttons) = (BTreeSet::new(), BTreeSet::new());
    for_every_state(|page, stand, my| {
        for (slot, output) in slots(&stand.seen(), my).outputs {
            match output {
                GameOutput::VJoy(button) => {
                    assert!(VBUTTONS.contains(&button), "{button}");
                    buttons.insert(button);
                }
                GameOutput::Action(action) => {
                    // On, by itself, is what letting go of a power key early sends.
                    let is_on = POWERS.iter().any(|power| {
                        action == GameAction::tap(names(power)[1])
                    });
                    assert!(is_known(&action) || is_on, "{page:?} {slot}: {action:?}");
                    sent.extend(names(&action));
                }
            }
        }
    });
    assert_eq!(buttons, VBUTTONS.iter().copied().collect());
    let switches = SWITCHES.iter().flat_map(|s| [s.on, s.off, s.toggle]);
    let known: BTreeSet<_> = ACTIONS.iter().flat_map(names).chain(switches).collect();
    assert_eq!(sent, known);
}

/// The name of a slot: the side, and the button on it, from the left or the top.
pub(super) fn place(slot: u8) -> String {
    match slot {
        0..5 => format!("L{}", slot + 1),
        5..10 => format!("B{}", slot - 4),
        10..15 => format!("R{}", 15 - slot),
        _ => format!("T{}", 20 - slot),
    }
}

#[test]
fn scan_sends_nothing_while_a_scan_runs() {
    let scan = GameOutput::Action(SCAN);
    let my = State::default();
    let idle = Stand::new(WORK, SeatMode::Scan);
    assert_eq!(slots(&idle.seen(), &my).outputs.get(&14), Some(&scan));
    let runs = idle.scan(Duration::from_secs(2));
    let keys = keys(&runs.seen(), &my);
    assert_eq!(keys.get(14).map(flat).as_deref(), Some("Scan"), "it stays on the screen");
    let sent = slots(&runs.seen(), &my).outputs;
    assert!(!sent.contains_key(&14) && !sent.values().any(|output| *output == scan));
    // The others go on.
    assert_eq!(sent.get(&19), Some(&GameOutput::Action(PING)));
}

/// While the game says nothing about the marks, a press would be a guess.
#[test]
fn aim_marks_send_nothing_while_they_are_unknown() {
    let my = State::default();
    let of = |state| {
        let stand = stand(FIGHT).ship(|ship| ship.controls.single_pips = state);
        slots(&stand.seen(), &my).outputs.get(&16).copied()
    };
    assert_eq!(of(Reading::Unknown), None);
    assert_eq!(of(Reading::Is(true)), Some(GameOutput::Action(PIP_FOR_GROUP)));
    assert_eq!(of(Reading::Is(false)), Some(GameOutput::Action(PIP_FOR_EACH)));
}

/// The four that nothing undoes, or that throw you out, are strict. The power switches
/// are not, so that two of them can be pressed at once, and only ever turn on with a tap.
#[test]
fn holds_are_strict_where_it_matters() {
    for_every_state(|page, stand, my| {
        for (slot, output) in slots(&stand.seen(), my).outputs {
            let GameOutput::Action(action) = output else { continue };
            let Press::Confirm { .. } = action.press else {
                let held = [EJECT, SELF_DESTRUCT, LEAVE_SEAT, JETTISON_VOLATILE].map(|a| a.name);
                assert!(!held.contains(&action.name), "{page:?} {slot}");
                assert!(!action.name.ends_with("_off") || !action.name.contains("v_power_set"));
                continue;
            };
            let power = POWERS.iter().find(|power| power.name == action.name);
            assert_eq!(action, match power {
                Some(power) => power.tap_within(POWER_TAP),
                None => action.alone(),
            });
        }
    });
}

/// Whatever a release puts under the finger, the second press of a double one reaches
/// nothing in the game: the key rests, unless what comes there sends nothing either.
#[test]
fn a_double_press_sends_nothing_twice() {
    let lasts = [FLY, FIGHT, SHIP, WORK, TRADE, ON_FOOT, SET_UP];
    let double = |page, stand: &Stand, my: &State| {
        let (keys, now) = (keys(&stand.seen(), my), slots(&stand.seen(), my));
        for (slot, key) in keys.iter() {
            let Some(Deed::Open(to)) = key.deed else { continue };
            let there = Stand { page: CurrentPage::Registered(to), ..stand_like(stand) };
            let mut then = my.clone();
            then.opens(to);
            let then = slots(&there.seen(), &then);
            let rests = now.rests.contains(&slot) || now.rest_after && !then.rest_after;
            assert!(!then.outputs.contains_key(&slot) || rests, "{page:?} {slot}, to {to:?}");
        }
    };
    for_every_state(double);
    for page in EVERY_PAGE {
        for last in lasts {
            double(page, &stand(page), &State { last: Some(last), ..State::default() });
        }
    }
}

/// How a button is used, by what it does. Every one is in one of the three.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Use {
    /// Again and again, so that a press can come after the page has changed.
    Often,
    /// One press of it can hurt.
    Hurts,
    Calm,
    /// A press alone does nothing, or only turns something on.
    Hold,
}

fn used(page: PageId, key: &Key) -> Use {
    use TradeKey::*;
    match (key.sends, key.deed) {
        _ if key.is_held() => Use::Hold,
        (Some(GameOutput::VJoy(button)), _) => match button {
            VBUTTON_RESPAWN | VBUTTON_PLAYER_EXIT_SEAT | VBUTTON_JUMP => Use::Hurts,
            VBUTTON_PIT_MENU => Use::Calm,
            _ => Use::Often,
        },
        (Some(GameOutput::Action(action)), _) => {
            let is = |names: &[&GameAction]| names.iter().any(|known| known.name == action.name);
            let of = |switches: &[&Switch]| {
                switches.iter().any(|s| [s.on, s.off, s.toggle].contains(&action.name))
            };
            let [one, two, three] = &MINING_MODULES;
            if is(&[
                &PING, &SCAN, &SCAN_FOCUS_UP, &SCAN_FOCUS_DOWN, one, two, three, &SALVAGE_WIDER,
                &SALVAGE_NARROWER, &SALVAGE_HEAD_MODULE, &SALVAGE_LEFT_MODULE,
                &SALVAGE_RIGHT_MODULE, &SALVAGE_STRUCTURAL_MODULE, &SPEED_LIMIT_UP,
                &SPEED_LIMIT_DOWN, &FLASHLIGHT, &WIPE_VISOR,
            ]) {
                return Use::Often;
            }
            // From Fly it starts the drive. Among the seat modes it is one of them.
            let quantum = page == FLY && key.name.starts_with("Quantum");
            // The groups turn on by a tap, which hurts nobody.
            let hurts = is(&[&QUANTUM_GO, &HELMET])
                || key.name == "Master"
                || of(&[&GEAR, &VTOL, &WINGS, &DOORS, &LOCKS, &CRUISE, &GRAVITY_COMPENSATION,
                    &G_SAFE, &COUPLED, &STABILITY]);
            if quantum || hurts { Use::Hurts } else { Use::Calm }
        }
        (
            None,
            Some(Deed::Trade(
                Up(_) | Down(_) | System | Size | Mineral | Refined | Raw | Harvest | Illegal
                | Buyable | Place(_) | Price | SellAt { .. } | RefineAt { .. },
            )),
        ) => Use::Often,
        _ => Use::Calm,
    }
}

/// Where a hand goes on pressing, there is nothing that hurts, whatever page comes. And a
/// button that is kept down is nowhere a hold.
///
/// The second pair of keys on the page of one ore is the exception. It is beside the list it
/// moves, where Fly and Work have keys that hurt. So nothing that sends something works
/// for half a second after that page, and nothing on it sends anything.
#[test]
fn dangerous_buttons_are_where_no_hand_goes_on_pressing() {
    const HOT: [u8; 8] = [0, 1, 19, 14, 13, 12, 11, 10];
    let kept_down = [
        GameOutput::VJoy(VBUTTON_ENGINE_MAX),
        GameOutput::VJoy(VBUTTON_SHIELDS_MAX),
        GameOutput::VJoy(VBUTTON_WEAPONS_MAX),
        GameOutput::Action(SPEED_LIMIT_UP),
        GameOutput::Action(SPEED_LIMIT_DOWN),
        GameOutput::Action(SCAN),
    ];
    let (mut kept, mut held) = (BTreeSet::new(), BTreeSet::new());
    for_every_state(|page, stand, my| {
        let slots = slots(&stand.seen(), my);
        for (slot, key) in keys(&stand.seen(), my).iter() {
            let at = format!("{page:?} {slot} {}", flat(key));
            match used(page, key) {
                Use::Often if page == ORE && [3, 4].contains(&slot) => {
                    assert!(slots.rest_after && slots.outputs.is_empty(), "{at}");
                }
                Use::Often if page == TRADE || page == FILTERS || page == PLANETS => {
                    assert!(HOT.contains(&slot) || slot == 18, "{at}");
                }
                Use::Often => assert!(HOT.contains(&slot), "{at}"),
                Use::Hurts => assert!(!HOT.contains(&slot), "{at}"),
                Use::Hold => _ = held.insert(slot),
                Use::Calm => {}
            }
            if key.sends.is_some_and(|output| kept_down.contains(&output)) {
                kept.insert(slot);
            }
        }
    });
    assert!(!kept.is_empty() && !held.is_empty());
    assert!(kept.is_disjoint(&held), "{kept:?} {held:?}");
}

/// The button that opens a page is lit there, and goes back.
#[test]
fn the_button_that_opens_a_page_closes_it() {
    let open = |kind| {
        matches!(kind, Kind::Page { open: true } | Kind::Tab { open: true })
    };
    let mut opened = 0;
    for_every_state(|page, stand, my| {
        for (slot, key) in keys(&stand.seen(), my).iter() {
            let Some(Deed::Open(to)) = key.deed else { continue };
            // Those that go up, and those that send something and then go back.
            if open(key.kind) || key.sends.is_some() || page == SWITCH_GAME {
                continue;
            }
            opened += 1;
            let mut next = State { ..my.clone() };
            next.opens(to);
            let there = Stand { page: CurrentPage::Registered(to), ..stand_like(stand) };
            let keys = keys(&there.seen(), &next);
            let from_all = page == ALL_PAGES && FIFTHS.contains(&to);
            // These are opened on the left, and have their tab below.
            let slot = if from_all { 9 } else { slot };
            let back = keys.get(slot).unwrap_or_else(|| panic!("{page:?} {slot} {to:?}"));
            assert!(open(back.kind), "{page:?} {slot}: {to:?}");
            let above = if from_all || main_page(to) == to { ALL_PAGES } else { main_page(to) };
            assert_eq!(back.deed, Some(Deed::Open(above)), "{page:?} {slot}: {to:?}");
        }
    });
    assert!(opened > 1_000);
}

/// The same ship and prices on another stand, with its details closed.
fn stand_like(stand: &Stand) -> Stand {
    let mut trade = stand.trade.clone();
    if trade.expanded {
        trade.press(TradeKey::Expand);
    }
    let mut like = Stand::new(page_of(stand), SeatMode::Flight).ship(|ship| *ship = stand.ship.clone());
    (like.trade, like.mfd, like.in_use) = (trade, stand.mfd, stand.in_use);
    like
}

// ---------------------------------------------------------------------------
// The drawing.
// ---------------------------------------------------------------------------

/// A box: left, top, right and bottom.
pub(super) type Box = [f64; 4];

/// The words of a picture, each with the box round its capitals.
pub(super) fn texts(picture: &Picture) -> Vec<(String, Box)> {
    let text = |shape: &Shape| {
        let Shape::Text { x, base, align, runs } = shape else { return None };
        let w = f64::from(drawn_width(runs));
        let x = f64::from(*x)
            - match align {
                Align::Left => 0.0,
                Align::Center => w / 2.0,
                Align::Right => w,
            };
        let base = f64::from(*base);
        let high = runs.iter().map(|run| f64::from(run.size)).fold(0.0, f64::max) * 0.72;
        let text: String = runs.iter().map(|run| run.text.as_str()).collect();
        (!text.is_empty()).then_some((text, [x, base - high, x + w, base]))
    };
    picture.shapes.iter().filter_map(text).collect()
}

fn within(a: Box, b: Box) -> bool {
    a[0] >= b[0] && a[1] >= b[1] && a[2] <= b[2] && a[3] <= b[3]
}

fn overlap(a: Box, b: Box) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// The ship as it is when everything has the longest name and the largest figure.
fn at_its_worst(ship: &mut ShipState) {
    let r = &mut ship.readouts;
    for (_, warning) in &mut r.warnings {
        *warning = Warning::Major;
    }
    let flight = r.flight.as_mut().expect("the sample ship flies");
    (flight.speed, flight.heading) = (9_999, 359);
    (flight.altitude, flight.climb) = (Some(99_949), Some(-9_999));
    flight.radar_altitude = Some(88_888);
    (flight.g, flight.hydrogen_fuel) = (Some((-128, 128)), Some(4));
    r.quantum = Some(Quantum {
        spool: 100,
        calibration: 100,
        destination: Some("Terra Gateway Refinery and Customs Station (Stanton)".into()),
        eta_seconds: Some(35_999),
        metres: Some(888.8e9),
    });
    let stores = r.stores.as_mut().expect("the sample ship has guns");
    stores.group = "Every weapon on the port side and the two turrets".into();
    for gun in &mut stores.guns {
        gun.name = "Behring M7A Laser Cannon Mark II (Retaliator Edition)".into();
    }
    (stores.decoys, stores.noise) = (Some(1_024), Some(1_024));
    let player = r.player.as_mut().expect("there is a pilot");
    (player.crime_stat, player.breathable) = (Some(5), Some(false));
    let law = Some("People\u{2019}s Alliance of Levski and Surrounding Territories".into());
    player.place = Some(crate::ship::Place { law, armistice: false });
    r.contract = Some(Contract {
        title: "Priority: deliver the medical supplies to Shepherd\u{2019}s Rest".into(),
        seconds_left: Some(360_005),
    });
}

/// The states in which something is drawn in another way. Fewer than those of the keys:
/// a picture takes longer.
fn drawn() -> Vec<(PageId, Stand, State)> {
    let mut all_of_them = Vec::new();
    for page in EVERY_PAGE {
        let mut add = |stand: Stand| all_of_them.push((page, stand, State::default()));
        for mode in MODES.into_iter().flatten() {
            let new = || Stand::new(page, mode);
            add(new());
            add(new().ship(at_its_worst));
            add(new().prices(|uex| *uex = UexData::default(), &[]));
        }
        for state in STATES {
            add(stand(page).ship(|ship| {
                all(&mut ship.controls, state);
                ship.controls.master_mode = Reading::Is(MasterMode::Stealth);
            }));
        }
        add(stand(page).ship(|ship| *ship = ShipState::default()));
        add(stand(page).ship(|ship| *ship = ShipState { linked: true, ..Default::default() }));
        for drive in DRIVES {
            for worst in [false, true] {
                add(stand(page).ship(|ship| {
                    if worst {
                        at_its_worst(ship);
                    }
                    ship.controls.quantum = Reading::Is(drive);
                    ship.trip_metres = Some(900e9);
                }));
            }
        }
        for count in 0..=12 {
            add(stand(page).ship(|ship| {
                crate::samples::guns(ship, count);
                if count % 2 == 0 {
                    at_its_worst(ship);
                }
            }));
        }
        if [WORK, TRADE, FILTERS, PLANETS].contains(&page) {
            for keys in presses() {
                add(Stand::new(page, SeatMode::Mining).prices(|_| (), &keys));
            }
            // As late and as broken as it gets.
            add(Stand::new(page, SeatMode::Mining).prices(|uex| {
                uex.status = UexStatus::Failed(crate::uex::Failure::NoConnection);
            }, &[]));
        }
        // The longest way to sell and to refine, beside keys of either length.
        if page == WORK {
            for mode in [SeatMode::Mining, SeatMode::Scan, SeatMode::Flight] {
                for bonus in [12, -12] {
                    add(Stand::new(page, mode).prices(|uex| long_ways(uex, bonus), &[]));
                }
                add(Stand::new(page, mode).prices(|uex| uex.refineries = None, &[]));
            }
        }
        if page == ORE {
            for it in crate::samples::one_ore() {
                add(stand(page).prices(it.prices, &it.keys));
                add(stand(page).ship(at_its_worst).prices(it.prices, &it.keys));
            }
        }
        add(Stand::new(page, SeatMode::Scan).scan(Duration::from_secs(2)));
        for (action, slot) in [(EJECT, 11), (ALL_POWER, 3), (SHIELD_POWER, 1)] {
            for held in [100, 700, 1_800] {
                add(stand(page).hold(slot, action, Duration::from_millis(held)));
            }
            for outcome in [Outcome::Accepted, Outcome::NotConnected, Outcome::NoAnswer] {
                let done = stand(page).hold(slot, action, Duration::from_millis(1_800));
                add(done.ended(outcome, Duration::from_millis(500)));
            }
        }
    }
    all_of_them
}

/// The best refineries of [`crate::samples::long_ways`], but with another bonus.
fn long_ways(uex: &mut UexData, bonus: i64) {
    crate::samples::long_ways(uex);
    if bonus < 0 {
        refined(uex, &[("Terra Gateway", "Stanton", bonus), ("Stanton Gateway", "Pyro", bonus)]);
    }
}

/// These are the refineries of which something is known, for every ore.
fn refined(uex: &mut UexData, bonuses: &[(&str, &str, i64)]) {
    let mut all = crate::uex::Refineries::default();
    for tc in uex.terminal_commodities.iter().filter(|tc| tc.commodity.is_refined_ore) {
        for (place, system, bonus) in bonuses {
            all.add(&tc.commodity.name, place, system, *bonus);
        }
    }
    uex.refineries = Some(std::sync::Arc::new(all));
}

/// The box that a key covers.
pub(super) fn covered(slot: u8, key: &Key, sides: [f64; 2]) -> Box {
    let len = if slot < 5 { sides[0] } else { sides[1] };
    let [x, y, w, h] = label::plate(slot, key, len);
    [x, y, x + w, y + h]
}

#[test]
fn no_word_leaves_its_place() {
    for (page, stand, my) in drawn() {
        let seen = stand.seen();
        let (picture, keys) = (draw(&seen, &my), keys(&seen, &my));
        let sides = draw::sides(&seen);
        let plates: Vec<_> = keys.iter().map(|(slot, key)| covered(slot, key, sides)).collect();
        let texts = texts(&picture);
        let mode = stand.ship.controls.seat_mode;
        for (i, (text, at)) in texts.iter().enumerate() {
            let say = format!("{page:?} {mode:?} {text:?} {at:.0?}");
            assert!(
                at[0] >= BEZEL && at[1] >= BEZEL && at[2] <= SIZE - BEZEL && at[3] <= SIZE - BEZEL,
                "{say} is off the screen"
            );
            // On a key it is all on it, or else it stays clear of it.
            for plate in &plates {
                let on = within(*at, *plate);
                let near = [plate[0] - 4.0, plate[1] - 4.0, plate[2] + 4.0, plate[3] + 4.0];
                assert!(on || !overlap(*at, near), "{say} on a key {plate:.0?}");
            }
            for (other, there) in &texts[i + 1..] {
                assert!(!overlap(*at, *there), "{say} on {other:?} {there:.0?}");
            }
        }
        // And in the room that its own key has for words.
        for (slot, key) in keys.iter() {
            if matches!(key.kind, Kind::Tab { .. }) {
                continue;
            }
            let len = if slot < 5 { sides[0] } else { sides[1] };
            let [x, y, w, h] = label::room(slot, key, len);
            let mut pen = super::pen::Pen::new(&NIGHT, NIGHT.ground, stand.now);
            label::label(&mut pen, slot, key, len, holds::Finger::default());
            for (text, at) in self::texts(&pen.picture) {
                let inside = at[0] >= x - 0.5 && at[2] <= x + w + 0.5 && at[1] >= y && at[3] <= y + h;
                // On the left and the right that is up to the mark. The other end is free.
                let gap = if slot < 5 { x + w - at[2] } else { at[0] - x };
                assert!(inside && (gap >= 4.0), "{page:?} {slot} {text:?} {at:.0?} in {x} {y} {w} {h}");
            }
        }
    }
}

/// Where nothing is to be pressed, the screen shows no key, and the other way round.
#[test]
fn a_key_is_drawn_at_each_button_that_has_one() {
    for (page, stand, my) in drawn() {
        let seen = stand.seen();
        let keys = keys(&seen, &my);
        let picture = draw(&seen, &my);
        for slot in 0..20 {
            // The middle of the edge at this button.
            let c = CENTRES[usize::from(slot % 5)];
            let (x, y) = match slot {
                0..5 => (1.0, c),
                5..10 => (c, SIZE - 1.0),
                10..15 => (SIZE - 1.0, SIZE - c - 2.0),
                _ => (SIZE - c - 2.0, 1.0),
            };
            let drawn = picture.shapes.iter().any(|shape| match shape {
                Shape::Rect { x: left, y: top, w, h, fill: Some(_), .. } => {
                    let [left, top, w, h] = [left, top, w, h].map(|v| f64::from(*v));
                    left <= x && x <= left + w && top <= y && y <= top + h
                }
                _ => false,
            });
            assert_eq!(drawn, keys.get(slot).is_some(), "{page:?} {slot}");
        }
    }
}

/// The two looks differ in nothing but the colours, and the same state is always the same
/// picture.
#[test]
fn day_is_night_in_other_colours() {
    let shape = |shape: &Shape| match shape {
        Shape::Rect { x, y, w, h, radii, line, .. } => {
            format!("{x} {y} {w} {h} {radii:?} {:?}", line.map(|(width, _)| width))
        }
        Shape::Path { d, line, clip, .. } => {
            format!("{d:?} {:?} {clip:?}", line.map(|line| line.width))
        }
        Shape::Symbol { .. } => unreachable!("only Classic has these"),
        Shape::Text { x, base, align, runs } => {
            let runs: Vec<_> =
                runs.iter().map(|run| (&run.text, run.font, run.size, run.spacing)).collect();
            format!("{x} {base} {align:?} {runs:?}")
        }
    };
    for (page, stand, night) in drawn() {
        let seen = stand.seen();
        let mut day = night.clone();
        day.day();
        let (dark, light) = (draw(&seen, &night), draw(&seen, &day));
        assert_eq!(dark, draw(&seen, &night));
        assert_eq!(dark == light, page == BLANK, "{page:?}");
        let [dark, light] = [dark, light].map(|p| p.shapes.iter().map(shape).collect::<Vec<_>>());
        assert_eq!(dark, light, "{page:?}");
    }
}

/// A key whose setting changes says it in the same place.
#[test]
fn words_stand_still_when_a_setting_changes() {
    let mut seen_before: BTreeMap<(&str, u8, String, usize), Vec<f64>> = BTreeMap::new();
    for_every_state(|page, stand, my| {
        let seen = stand.seen();
        let sides = draw::sides(&seen);
        // The keys of Work are longer while there is no tool.
        let long = sides[0] as usize;
        for (slot, key) in keys(&seen, my).iter() {
            if key.value.is_none() || matches!(key.kind, Kind::Tab { .. }) {
                continue;
            }
            let mut pen = super::pen::Pen::new(&NIGHT, NIGHT.ground, stand.now);
            label::label(&mut pen, slot, key, long as f64, holds::Finger::default());
            let bases: Vec<_> = texts(&pen.picture).iter().map(|(_, at)| at[3]).collect();
            let before = seen_before.entry((page.0, slot, flat(key), long)).or_insert(bases.clone());
            assert_eq!(before.first(), bases.first(), "{page:?} {slot} {key:?}");
        }
    });
}

// ---------------------------------------------------------------------------
// The pages.
// ---------------------------------------------------------------------------

/// Each key follows its own reading, and none follows another's.
#[test]
fn a_key_shows_the_reading_that_it_is_named_after() {
    fn on(reading: &mut Reading<bool>) {
        *reading = Reading::Is(true);
    }
    fn out(reading: &mut Reading<Deploy>) {
        *reading = Reading::Is(Deploy::Deployed);
    }
    type Turn = fn(&mut Controls);
    let readings: [(Turn, &[&str]); 25] = [
        (|c| out(&mut c.gear), &["Gear"]),
        (|c| out(&mut c.vtol), &["VTOL"]),
        (|c| out(&mut c.wings), &["Wings"]),
        // On Fly and on Work.
        (|c| on(&mut c.lights), &["Lights", "Lights"]),
        (|c| on(&mut c.doors_open), &["Doors"]),
        (|c| on(&mut c.doors_locked), &["Locks"]),
        // While one of them is on, there is something for All power to turn off.
        (|c| on(&mut c.engines), &["Engines", "All power"]),
        (|c| on(&mut c.shields), &["Shields", "All power"]),
        (|c| on(&mut c.weapons), &["Weapons", "All power"]),
        (|c| on(&mut c.all_power), &["All power"]),
        (|c| on(&mut c.coupled), &["Coupled"]),
        (|c| on(&mut c.esp), &["ESP"]),
        (|c| on(&mut c.gravity_compensation), &["Gravity compensation"]),
        (|c| on(&mut c.g_safe), &["G-force safety"]),
        (|c| on(&mut c.cruise), &["Cruise mode"]),
        (|c| on(&mut c.speed_limiter), &["Speed limiter"]),
        (|c| on(&mut c.proximity_assist), &["Proximity assist"]),
        (|c| on(&mut c.stability), &["Stability assist"]),
        (|c| on(&mut c.wind_compensation), &["Wind compensation"]),
        (|c| on(&mut c.command_behaviour), &["Command behavior"]),
        (|c| on(&mut c.light_amplification), &["Light amplification"]),
        (|c| on(&mut c.gimbals_locked), &["Gimbals"]),
        (|c| on(&mut c.lag_pips), &["Aim by"]),
        (|c| on(&mut c.single_pips), &["Aim marks"]),
        (|c| on(&mut c.precision_lines), &["Precision lines"]),
    ];
    let stagger: (Turn, &[&str]) = (|c| on(&mut c.staggered_fire), &["Stagger"]);
    for (turn, wanted) in readings.into_iter().chain([stagger]) {
        let mut changed = Vec::new();
        for page in EVERY_PAGE {
            let keys_with = |turn: Turn| {
                let stand = stand(page).ship(|ship| {
                    all(&mut ship.controls, Reading::Is(false));
                    turn(&mut ship.controls);
                });
                keys(&stand.seen(), &State::default())
            };
            let (before, after) = (keys_with(|_| {}), keys_with(turn));
            let differ = after.iter().filter(|(slot, key)| before.get(*slot) != Some(*key));
            changed.extend(differ.map(|(_, key)| flat(key)));
        }
        assert_eq!(changed, wanted);
    }
}

/// It has a bar for each design that is ready, and names this one.
#[test]
fn the_design_key_shows_which_of_them_this_is() {
    use crate::design::Design;
    let mut stand = Stand::new(ALL_PAGES, SeatMode::Flight);
    stand.design_key = true;
    let keys = keys(&stand.seen(), &State::default());
    let key = keys.get(Design::SLOT).expect("there is a choice");
    let Kind::Choice { n, lit } = key.kind else { panic!("it is a choice") };
    assert_eq!(n, Design::READY.len());
    let lit = lit.and_then(|i| Design::READY.get(i)).copied();
    assert_eq!(lit, Some(Design::Futuristic).filter(|design| Design::READY.contains(design)));
    assert_eq!(key.value.as_deref(), Some("Futuristic"));
    stand.design_key = false;
    assert_eq!(super::keys::keys(&stand.seen(), &State::default()).get(Design::SLOT), None);
}

/// Every page of the other designs.
const OTHERS: [PageId; 20] = [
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

/// From every page of the other designs there is one here, and back from every one here.
#[test]
fn each_page_has_one_in_the_other_designs() {
    let mut registry = crate::f16::PageRegistry::default();
    crate::f16::builtin::register_all(&mut registry);
    assert_eq!(registry.pages_mut().count(), OTHERS.len());
    for from in OTHERS {
        assert!(registry.get(from).is_some(), "{from:?}");
        let mut my = State::default();
        let page = enter(&mut my, from);
        assert!(EVERY_PAGE.contains(&page) && page != PageId::INIT, "{from:?}: {page:?}");
        assert_eq!(my.fifth, Some(main_page(page)).filter(|page| FIFTHS.contains(page)));
    }
    for page in &EVERY_PAGE[1..] {
        for pressed in [false, true] {
            let to = leave(*page, pressed);
            assert!(registry.get(to).is_some(), "{page:?}: {to:?}");
        }
    }
    // The key is there again, to go on to the next design.
    assert_eq!(leave(ALL_PAGES, true), PageId::SYS);
}

#[test]
fn close_app_is_a_hold_on_the_two_pages_that_have_it() {
    for_every_state(|page, stand, my| {
        let seen = stand.seen();
        let closing: Vec<_> = (0..20).filter(|slot| closes(&seen, my, *slot)).collect();
        let wanted = match page {
            PageId::INIT => vec![9],
            ALL_PAGES => vec![4],
            _ => vec![],
        };
        assert_eq!(closing, wanted, "{page:?}");
        for slot in closing {
            assert_eq!(deed(&seen, my, slot, false), None, "letting go does nothing");
            assert!(!slots(&seen, my).outputs.contains_key(&slot));
        }
    });
}

/// A key rests if its press or release puts another in its place.
#[test]
fn keys_that_change_places_rest() {
    let rests = |page, mode| {
        let stand = Stand::new(page, mode);
        let mut rests: Vec<_> = slots(&stand.seen(), &State::default()).rests.into_iter().collect();
        rests.sort();
        rests
    };
    assert_eq!(rests(FLY, SeatMode::Flight), [16, 17]);
    for page in [FLY_SEAT, FIGHT_SEAT, WORK_SEAT] {
        assert_eq!(rests(page, SeatMode::Flight), [0, 1, 2, 3, 4, 13, 14, 17, 18, 19]);
    }
    assert_eq!(rests(WORK, SeatMode::Flight), [2, 3, 4]);
    assert_eq!(rests(ALL_PAGES, SeatMode::Flight), [0, 1, 2, 10]);
    assert_eq!(rests(SWITCH_GAME, SeatMode::Flight), [0]);
    assert!(rests(SHIP, SeatMode::Flight).is_empty() && rests(FIGHT, SeatMode::Flight).is_empty());
    let my = State::default();
    let swap = deed(&stand(ALL_PAGES).seen(), &my, 10, false);
    assert_eq!(swap, Some(Deed::Ask(Ask::Swap)));
    assert_eq!(deed(&stand(ALL_PAGES).mfd(1, 1).seen(), &my, 10, false), None);
}

/// The fifth button has the page that was picked, then the one that is open, and until
/// then two MFDs share out the first two.
#[test]
fn the_fifth_button_has_the_page_that_was_picked() {
    let fifth = |page, mfd, in_use, picked| {
        let stand = stand(page).mfd(mfd, in_use);
        super::keys::fifth(&stand.seen(), &State { fifth: picked, ..State::default() })
    };
    assert_eq!(fifth(FLY, 1, 1, None), TRADE);
    assert_eq!(fifth(FLY, 1, 2, None), ON_FOOT);
    assert_eq!(fifth(FLY, 2, 2, None), TRADE);
    assert_eq!(fifth(TRADE, 1, 2, None), TRADE);
    assert_eq!(fifth(FILTERS, 1, 2, None), TRADE);
    assert_eq!(fifth(SET_UP, 2, 2, None), SET_UP);
    for page in [FLY, ON_FOOT] {
        assert_eq!(fifth(page, 2, 2, Some(SET_UP)), SET_UP);
    }
}

/// Does these deeds on an MFD that has `page` and `trade`, one after the other. What is
/// left of it, and what the last one asks.
fn after(page: PageId, trade: Trade, deeds: &[Deed]) -> (PageId, Trade, State, Ask) {
    let mut world = World::new();
    let parts = (CurrentPage::Registered(page), trade, Formats::default(), State::default());
    let mfd = world.spawn(parts).id();
    let mut ask = Ask::Nothing;
    for deed in deeds {
        let mut query =
            world.query::<(&mut CurrentPage, &mut Trade, &mut Formats, &mut State)>();
        let (page, trade, formats, futuristic) = query.get_mut(&mut world, mfd).unwrap();
        ask = super::act(*deed, &mut Mine { page, trade, formats, futuristic });
    }
    let mfd = world.entity(mfd);
    let CurrentPage::Registered(page) = *mfd.get::<CurrentPage>().unwrap() else {
        panic!("it has a page");
    };
    let (trade, my) = (mfd.get::<Trade>().unwrap(), mfd.get::<State>().unwrap());
    (page, trade.clone(), my.clone(), ask)
}

#[test]
fn deeds_leave_the_mfd_as_they_should() {
    let expanded = || stand(TRADE).prices(|_| (), &[TradeKey::Expand]).trade;
    assert!(expanded().expanded);
    // The details close behind another page, but not behind one of their own keys.
    let (page, trade, my, ask) = after(TRADE, expanded(), &[Deed::Open(SHIP)]);
    assert_eq!((page, trade.expanded, ask), (SHIP, false, Ask::Nothing));
    assert_eq!((my.last(), my.fifth), (SHIP, None));
    assert!(after(TRADE, expanded(), &[Deed::Trade(TradeKey::Price)]).1.expanded);
    // Below a page, that is the page to come back to. All pages is none to come back to.
    let plain = || stand(TRADE).trade;
    let way = [Deed::Open(FILTERS), Deed::Open(ALL_PAGES), Deed::Open(SWITCH_GAME)];
    let (page, _, my, _) = after(FLY, plain(), &way);
    assert_eq!((page, my.last(), my.fifth), (SWITCH_GAME, TRADE, Some(TRADE)));
    // The other MFD gets the page that was open before All pages, without its details.
    let way = [Deed::Open(FIGHT), Deed::Open(ALL_PAGES), Deed::Ask(Ask::Swap)];
    let (page, trade, _, ask) = after(ALL_PAGES, expanded(), &way);
    assert_eq!((page, trade.expanded, ask), (FIGHT, false, Ask::Swap));
    assert!(!after(ALL_PAGES, expanded(), &way[2..]).1.expanded);
    // The switches are off when the test page opens, and each turns itself.
    let turns = [Deed::Open(TEST), Deed::Test(3), Deed::Test(9), Deed::Test(3), Deed::Test(0)];
    let my = after(ALL_PAGES, plain(), &turns).2;
    let on: Vec<_> = (0..20).filter(|slot| my.is_on(*slot)).collect();
    assert_eq!(on, [0, 9]);
    let again = [&turns[..], &[Deed::Open(ALL_PAGES), Deed::Open(TEST)]].concat();
    assert_eq!(after(ALL_PAGES, plain(), &again).2.on, 0);
    for ask in [Ask::Claim, Ask::NextDesign] {
        assert_eq!(after(ALL_PAGES, plain(), &[Deed::Ask(ask)]).3, ask);
    }
}

#[test]
fn what_goes_along_with_a_swap() {
    let mut one = State { fifth: Some(TRADE), look: Look::Day, last: Some(FLY), on: 1 };
    let mut two = State { fifth: Some(SET_UP), look: Look::Night, last: Some(SHIP), on: 0 };
    one.swap(&mut two);
    assert_eq!((one.fifth, one.last, one.look), (Some(SET_UP), Some(SHIP), Look::Day));
    assert_eq!((two.fifth, two.last, two.look), (Some(TRADE), Some(FLY), Look::Night));
}

/// GAIN turns the list that is on the screen, and nothing where there is none.
#[test]
fn gain_turns_the_list_that_is_there() {
    let list = |page, mode, keys: &[TradeKey]| {
        let stand = Stand::new(page, mode).prices(|_| (), keys);
        super::list(page, &stand.ship, &stand.trade)
    };
    for page in EVERY_PAGE {
        let wanted = match page {
            TRADE => Some((Panel::Goods, super::trade::LINES)),
            WORK => Some((Panel::Ore, super::work::LINES)),
            // It goes to the next ore.
            ORE => Some((Panel::OneOre, 1)),
            _ => None,
        };
        assert_eq!(list(page, SeatMode::Mining, &[]), wanted, "{page:?}");
    }
    assert_eq!(list(WORK, SeatMode::Salvage, &[]), None);
    assert_eq!(list(WORK, SeatMode::Mining, &[TradeKey::Ores]), None);
}

// ---------------------------------------------------------------------------
// The holds.
// ---------------------------------------------------------------------------

/// Everything that a picture says.
fn words_of(stand: &Stand) -> Vec<String> {
    texts(&draw(&stand.seen(), &State::default())).into_iter().map(|(text, _)| text).collect()
}

fn says(stand: &Stand, text: &str) -> bool {
    words_of(stand).iter().any(|words| words == text)
}

pub(super) const EVERY_OUTCOME: [Outcome; 6] = [
    Outcome::Accepted,
    Outcome::NoAnswer,
    Outcome::Refused,
    Outcome::NotConnected,
    Outcome::TooSoon,
    Outcome::Cancelled,
];

#[test]
fn a_hold_says_sent_only_when_it_was_sent() {
    let millis = Duration::from_millis;
    let holds = [(EJECT, 11), (SELF_DESTRUCT, 10), (LEAVE_SEAT, 15), (ENGINE_POWER, 0)];
    for (action, slot) in holds {
        let held = |time| stand(SHIP).hold(slot, action, millis(time));
        for time in [0, 400, 900, 1_600, 9_000] {
            let stand = held(time);
            for result in ["Sent", "Not sent", "No answer"] {
                assert!(!says(&stand, result), "{} after {time} ms", action.name);
            }
        }
        assert!(says(&held(1_600), "Stand by") && !says(&held(900), "Stand by"));
        for outcome in EVERY_OUTCOME {
            let stand = held(1_600).ended(outcome, millis(100));
            let results = ["Sent", "Not sent", "No answer", "Stand by"];
            let shown: Vec<_> = results.into_iter().filter(|text| says(&stand, text)).collect();
            let wanted: &[&str] = match outcome {
                Outcome::Accepted => &["Sent"],
                Outcome::NoAnswer => &["No answer"],
                // It was let go early, and the page is back.
                Outcome::Cancelled => &[],
                _ => &["Not sent"],
            };
            assert_eq!(shown, wanted, "{} {outcome:?}", action.name);
        }
    }
}

/// The colour is at the stop when the hold is, and not before.
#[test]
fn the_colour_runs_as_far_as_the_hold_has_come() {
    let run = |stand: &Stand| {
        let (seen, my) = (stand.seen(), State::default());
        holds::finger(&seen, 11, keys(&seen, &my).get(11).expect("Eject is there")).run
    };
    let held = |millis| stand(SHIP).hold(11, EJECT, Duration::from_millis(millis));
    // The step that the time goes in.
    let near = |is: Option<f64>, part: f64| is.is_some_and(|is| (is - part).abs() < 0.03);
    let whole = 1_550.0;
    for time in [0, 100, 775, 1_500] {
        let part = f64::from(time as u32) / whole;
        assert!(near(run(&held(time)), part), "{time} {:?}", run(&held(time)));
    }
    assert!(run(&held(1_500)).is_some_and(|part| part < 1.0));
    assert_eq!(run(&held(1_600)), Some(1.0));
    // Let go: it runs back from where it was, and is gone.
    let back = |ago| held(775).ended(Outcome::Cancelled, Duration::from_millis(ago));
    assert!(run(&back(40)).is_some_and(|part| part < 0.5 && part > 0.2));
    assert_eq!(run(&back(300)), None);
    assert_eq!(run(&stand(SHIP).down(11)), None);
    // The other keys have nothing to do with it, even one that does the same.
    let (held, my) = (held(775), State::default());
    let seen = held.seen();
    let keys = keys(&seen, &my);
    let eject = keys.get(11).unwrap();
    for (slot, key) in keys.iter().filter(|(slot, _)| *slot != 11) {
        assert_eq!(holds::finger(&seen, slot, key).run, None, "{slot}");
        assert_eq!(holds::finger(&seen, 11, key).run, None, "{slot}");
        assert_eq!(holds::finger(&seen, slot, eject).run, None, "{slot}");
    }
}

/// Work says where to sell the ore that you are on, and where to refine it.
#[test]
fn an_ore_says_where_to_refine_it() {
    let work = |bonuses: &[(&str, &str, i64)]| {
        Stand::new(WORK, SeatMode::Mining).prices(|uex| refined(uex, bonuses), &[])
    };
    // The words of the two lines below the price, and the amber bar.
    let ways = |stand: &Stand| {
        let picture = draw(&stand.seen(), &State::default());
        let mut said: Vec<_> = texts(&picture)
            .into_iter()
            .filter(|(_, at)| at[0] > 140.0 && at[2] < 600.0 && at[1] > 205.0 && at[3] < 280.0)
            .collect();
        said.sort_by_key(|(_, at)| (at[1] as i32 / 20, at[0] as i32));
        let bars = picture.shapes.iter().filter(|shape| {
            matches!(shape, Shape::Rect { w, fill: Some(fill), .. } if *w == 4.0 && *fill == NIGHT.warn)
        });
        (said.into_iter().map(|(text, _)| text).collect::<Vec<_>>(), bars.count())
    };
    let sell = ["Sell at", "Ruin Station, Pyro", "Refine at"];
    let says = |stand: &Stand, refine: &[&str], bars| {
        let (said, seen) = ways(stand);
        assert_eq!(said, [&sell[..], refine].concat());
        assert_eq!(seen, bars, "{refine:?}");
    };
    says(&work(&[("MIC-L5", "Stanton", 6), ("Levski", "Nyx", 2)]), &["MIC-L5, Stanton", "+6"], 0);
    let equal = [("ARC-L1", "Stanton", 7), ("Orbituary", "Pyro", 7), ("HUR-L1", "Stanton", 7)];
    says(&work(&equal), &["Orbituary, Pyro", "3 at +7"], 0);
    says(&work(&[("Levski", "Nyx", 0)]), &["Levski, Nyx", "0"], 0);
    // Only this one is less than usual, with a true minus sign.
    says(&work(&[("Levski", "Nyx", -2)]), &["Levski, Nyx", "−2"], 1);
    says(&work(&[]), &["Not known"], 0);
    let none = Stand::new(WORK, SeatMode::Mining).prices(|uex| uex.refineries = None, &[]);
    says(&none, &["Not loaded"], 0);
}

/// The page of one ore, after these keys. Bexalite is the fourth of the list.
fn one_ore(change: impl FnOnce(&mut UexData), keys: &[TradeKey]) -> Stand {
    let keys = [&[TradeKey::Down(Panel::Ore); 3], keys].concat();
    Stand::new(ORE, SeatMode::Mining).prices(change, &keys)
}

/// The answer names where the two lines are, and each list says how far down its line is.
#[test]
fn the_page_of_one_ore_says_where_its_two_lines_are() {
    let (sell, refine) = (TradeKey::SellAt { up: false }, TradeKey::RefineAt { up: false });
    let check = |stand: &Stand, wanted: &[&str], never: &[&str]| {
        for text in wanted {
            assert!(says(stand, text), "no {text}: {:?}", words_of(stand));
        }
        for text in never {
            assert!(!says(stand, text), "{text}");
        }
    };
    let first = ["Bexalite", "Ruin Station, Pyro", "MIC-L5, Stanton", "6,550 SCU", "+11"];
    check(&one_ore(|_| (), &[]), &first, &[]);
    check(&one_ore(|_| (), &[]), &["Sell at, 1 of 7", "Refine at, 1 of 20", "Sell", "Refine"], &[]);
    let moved = one_ore(|_| (), &[sell, sell, refine]);
    check(&moved, &["CBD Lorville, Stanton", "MIC-L2, Stanton", "9,170 SCU"], &first[1..4]);
    check(&moved, &["Sell at, 3 of 7", "Refine at, 2 of 20"], &[]);
    let tie = |times| {
        one_ore(|_| (), &[&[TradeKey::Down(Panel::Ore); 5][..], &vec![refine; times]].concat())
    };
    check(&tie(2), &["3 at +7", "Levski, Nyx"], &[]);
    check(&tie(3), &["HUR-L2, Stanton", "−1"], &["3 at +7", "1 at −1"]);
    let last = one_ore(|_| (), &[refine; 19]);
    check(&last, &["Terra Gateway, Stanton", "Refine at, 20 of 20"], &["Not known"]);
    // What is missing is said in one line, and has no keys.
    let nothing = one_ore(|uex| uex.refineries = Some(Default::default()), &[]);
    check(&nothing, &["Refine at", "Not known", "Sell"], &["Yield", "Refine"]);
    let not_loaded = one_ore(|uex| uex.refineries = None, &[]);
    check(&not_loaded, &["Not loaded"], &["Yield", "Refine", "Not known"]);
    let one = one_ore(|uex| crate::samples::buyers(uex, 1), &[]);
    check(&one, &["Sell at", "Refine at, 1 of 20", "Refine"], &["Sell", "Sell at, 1 of 1"]);
    let many = one_ore(|uex| crate::samples::buyers(uex, 27), &[sell; 26]);
    check(&many, &["Sell at, 27 of 27", "Rayari Outpost 27, Nyx"], &[]);
}

/// One bar stands beside all of the refineries that give less than usual, not beside those
/// of which nothing is known. The answer has one of its own.
#[test]
fn one_bar_stands_beside_the_poor_refineries() {
    let bars = |stand: &Stand| {
        let picture = draw(&stand.seen(), &State::default());
        let bar = |shape: &Shape| match shape {
            Shape::Rect { y, w: 4.0, h, fill: Some(fill), .. } if *fill == NIGHT.warn => Some((*y, *h)),
            _ => None,
        };
        picture.shapes.iter().filter_map(bar).collect::<Vec<_>>()
    };
    let down = |times| {
        one_ore(|uex| {
            let mut all = crate::uex::Refineries::default();
            for (place, bonus) in [("A", 2), ("B", 0), ("C", -3), ("D", -4), ("E", -5)] {
                all.add("Bexalite", place, "Nyx", bonus);
            }
            all.add("Gold", "F", "Nyx", 1);
            uex.refineries = Some(std::sync::Arc::new(all));
        }, &vec![TradeKey::RefineAt { up: false }; times])
    };
    // Two of the first four, and only the first of the next.
    let one = bars(&down(0));
    assert!(one.len() == 1 && one[0].1 == 2.0 * 32.0 - 6.0, "{one:?}");
    let next = bars(&down(4));
    assert_eq!(next.len(), 2);
    assert!(next.iter().any(|(_, high)| *high == 32.0 - 6.0), "{next:?}");
}

/// The place is cut before the letter of its star system is.
#[test]
fn a_long_way_keeps_its_star_system() {
    let long = Stand::new(WORK, SeatMode::Mining).prices(crate::samples::long_ways, &[]);
    let said = words_of(&long);
    assert!(said.iter().any(|it| it.starts_with("Area18 Trade and D") && it.ends_with("…, S")));
    assert!(said.iter().any(|it| it == "Terra Gateway, S"), "{said:?}");
}

/// Almost none left: the number alone, with amber behind it. The other amounts have none.
#[test]
fn a_scarce_amount_stands_alone_on_amber() {
    use crate::trade::TradeKey::*;
    let ambers = |stand: &Stand| {
        let picture = draw(&stand.seen(), &State::default());
        let amber = Some(NIGHT.warn);
        let is_amber = |shape: &&Shape| matches!(shape, Shape::Rect { fill, .. } if *fill == amber);
        picture.shapes.iter().filter(is_amber).count()
    };
    for (level, plates) in [(1, 0), (5, 0), (6, 11)] {
        for (scu, word) in [("0", "–"), ("9170", "9,170")] {
            let all = |uex: &mut UexData| {
                for tc in &mut uex.terminal_commodities {
                    (tc.prices.status_sell, tc.prices.scu_sell) = (level, scu.into());
                }
            };
            let stand = Stand::new(TRADE, SeatMode::Flight).prices(all, &[]);
            assert_eq!(words_of(&stand).iter().filter(|text| *text == word).count(), 11);
            assert_eq!(ambers(&stand), plates, "level {level}, {scu} SCU");
            // Dark on it, on the chosen line too.
            let picture = draw(&stand.seen(), &State::default());
            let dark = picture.shapes.iter().filter(|shape| {
                let Shape::Text { runs, .. } = shape else { return false };
                runs[0].text == word && runs[0].color == NIGHT.on_warn
            });
            assert!(plates == 0 || dark.count() == plates, "level {level}, {scu} SCU");
            let stand = Stand::new(TRADE, SeatMode::Flight).prices(all, &[Expand]);
            assert_eq!(ambers(&stand) > 0, plates > 0, "details, level {level}, {scu} SCU");
        }
    }
}

/// Let go halfway, a hold still waits for the answer. The page is back at once, and says
/// nothing of a hold that came to nothing.
#[test]
fn letting_go_halfway_never_says_stand_by() {
    let millis = Duration::from_millis;
    let mut stand = stand(SHIP).hold(11, EJECT, millis(700));
    let prompt = stand.held.prompt.unwrap();
    let (since, whole) = (prompt.since, prompt.hold);
    // Up to the last moment before the end.
    for at in [millis(690), whole * 9 / 10, whole - millis(1)] {
        stand.held.prompt.as_mut().unwrap().stage = HoldStage::Due { at: since + at };
        assert_eq!(holds::busy(&stand.seen()), None, "{at:?} of {whole:?}");
        assert!(says(&stand, "Hull") && !says(&stand, "Stand by"));
    }
    stand.held.prompt.as_mut().unwrap().stage = HoldStage::Due { at: since + whole };
    assert!(says(&stand, "Stand by"));
}

/// Close app was held to the end: the full ring stays until the app is gone.
#[test]
fn the_app_closes_without_a_word() {
    let long = Duration::from_secs(9);
    let mut stand = stand(ALL_PAGES).hold_to_close(4, long);
    let before = words_of(&stand);
    let prompt = stand.held.prompt.as_mut().unwrap();
    prompt.stage = HoldStage::Due { at: prompt.since + prompt.hold };
    assert!(matches!(holds::busy(&stand.seen()), Some(holds::Busy::Holding { part: 1.0, .. })));
    assert_eq!(words_of(&stand), before);
    assert!(!says(&stand, "Stand by"));
}

/// A trip that no ship can make: the figure would leave its column.
#[test]
fn an_absurd_distance_is_left_out() {
    let left = |metres| {
        let trip = |ship: &mut ShipState| {
            ship.controls.quantum = Reading::Is(QuantumPhase::Traveling);
            ship.readouts.quantum.as_mut().expect("there is a trip").metres = Some(metres);
        };
        says(&stand(FLY).ship(trip), "Left to go")
    };
    assert!(left(888.8e9) && !left(1e13) && !left(1e300));
}

/// The first moments of a power key may still be a tap, which turns it on.
#[test]
fn a_tap_of_a_power_key_never_says_off() {
    let held = |millis| stand(SHIP).hold(1, SHIELD_POWER, Duration::from_millis(millis));
    let off = |stand: &Stand| {
        words_of(stand).iter().any(|text| text.contains("off") || text.contains("Turning"))
    };
    assert!(!off(&held(100)) && !off(&held(250)));
    assert!(off(&held(500)));
}
