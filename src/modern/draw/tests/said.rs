//! The sentences and words that a player acts on, written out.

use super::*;
use crate::actions::*;
use crate::canvas::Shape;
use crate::input::{HoldPrompt, HoldStage};
use crate::ship::{
    Boost, Flight, MasterMode, Place, Player, Quantum, QuantumPhase as Phase, Reading,
};
use crate::telemetry::CONFIRM_SETTLE;
use crate::uex::UexData;

const MS: fn(u64) -> Duration = Duration::from_millis;

/// Whether all of these are on the screen, and none of the others.
fn check(stand: &Stand, name: &str, says: &[&str], never: &[&str]) {
    let texts: Vec<_> = said(stand).into_iter().map(|it| it.text).collect();
    for text in says {
        assert!(texts.iter().any(|it| it == text), "{name} doesn't say {text}: {texts:?}");
    }
    for text in never {
        assert!(!texts.iter().any(|it| it == text), "{name} says {text}");
    }
}

/// Everything that is said in the centre during a hold.
fn centre(stand: &Stand) -> Vec<String> {
    let inside = |it: &Text| it.x0 > 100.0 && it.x1 < 668.0 && it.y0 > 230.0 && it.y1 < 520.0;
    // A legend at the side reaches in, but doesn't begin there.
    let middle = |it: &Text| ((it.x0 + it.x1) / 2.0 - 384.0).abs() < 1.0;
    said(stand).into_iter().filter(|it| inside(it) && middle(it)).map(|it| it.text).collect()
}

#[test]
fn a_hold_has_its_own_title_and_says_what_letting_go_does() {
    for (page, slot, action, title, note, let_go) in [
        (sc::PG_SHIP_OPS, 9, EJECT, "EJECT", None, "CANCEL"),
        (sc::PG_SHIP_OPS, 4, SELF_DESTRUCT, "SELF DESTRUCT", None, "CANCEL"),
        (sc::PG_NAV_OPS, 10, LEAVE_SEAT, "SHIP SEAT EXIT", None, "CANCEL"),
        (
            sc::PG_UTIL_OPS,
            9,
            JETTISON_VOLATILE,
            "JETTISON CARGO",
            Some("ONLY THE VOLATILE CARGO"),
            "CANCEL",
        ),
        (sc::PG_SHIP_OPS, 11, ALL_POWER, "ALL POWER OFF", None, "TURN ALL ON"),
        (sc::PG_SHIP_OPS, 12, SHIELD_POWER, "SHIELD POWER OFF", None, "TURN ON"),
        (sc::PG_SHIP_OPS, 13, ENGINE_POWER, "ENGINE POWER OFF", None, "TURN ON"),
        (sc::PG_SHIP_OPS, 14, WEAPON_POWER, "WEAPON POWER OFF", None, "TURN ON"),
    ] {
        let held = |time| Stand::new(page, SeatMode::Mining).hold(slot, action, time);
        let mut says = vec!["KEEP HOLDING".to_string(), title.into()];
        says.extend(note.map(String::from));
        says.push(format!("LET GO TO {let_go}"));
        assert_eq!(centre(&held(MS(500))), says);
        assert_eq!(centre(&held(MS(2_000))), [title, "STAND BY"]);
        for (outcome, result, why) in [
            (Outcome::Accepted, "SENT", "CHECK YOUR SHIP"),
            (Outcome::NotConnected, "NOT SENT", "NO CONNECTION"),
            (Outcome::TooSoon, "NOT SENT", "TOO SOON"),
            (Outcome::Refused, "NOT SENT", "GAME REFUSED"),
            (Outcome::NoAnswer, "NO ANSWER", "MAY HAVE BEEN SENT"),
        ] {
            let ended = held(MS(2_000)).ended(outcome, MS(500));
            assert_eq!(centre(&ended), [title, result, why]);
        }
        if let_go == "CANCEL" {
            let ended = held(MS(500)).ended(Outcome::Cancelled, MS(500));
            assert_eq!(centre(&ended), [title, "CANCELLED", "NOTHING WAS SENT"]);
        }
    }
    let close = Stand::new(PageId::ROOT, SeatMode::Flight).hold_to_close(10, MS(500));
    assert_eq!(centre(&close), ["KEEP HOLDING", "CLOSE APP", "LET GO TO CANCEL"]);
}

/// The switches of the scripts turn the power on only with a short press.
#[test]
fn a_switch_only_says_what_letting_go_still_does() {
    let strict = SHIELD_POWER.tap_within(POWER_TAP);
    let held = |ms| Stand::new(sc::PG_SHIP_OPS, SeatMode::Flight).hold(12, strict, MS(ms));
    assert_eq!(centre(&held(200)).last().unwrap(), "LET GO TO TURN ON");
    assert_eq!(centre(&held(350)).last().unwrap(), "LET GO TO CANCEL");
    let ended = |ms| centre(&held(ms).ended(Outcome::Cancelled, MS(100)));
    // It may have been a tap, so nothing is said, or it surely was none.
    let nothing = centre(&Stand::new(sc::PG_SHIP_OPS, SeatMode::Flight));
    assert_eq!(ended(200), nothing);
    assert_eq!(ended(350), nothing);
    assert_eq!(ended(600), ["SHIELD POWER OFF", "CANCELLED", "NOTHING WAS SENT"]);
}

/// Between letting go and the answer.
#[test]
fn a_hold_that_was_let_go_early_is_not_said_to_go_on() {
    let let_go = |action, held| {
        let mut stand = Stand::new(sc::PG_SHIP_OPS, SeatMode::Flight).hold(4, action, held);
        let prompt = stand.held.prompt.take().unwrap();
        let stage = HoldStage::Due { at: stand.now };
        stand.held = Default::default();
        stand.held.prompt = Some(HoldPrompt { stage, ..prompt });
        stand
    };
    assert_eq!(centre(&let_go(SELF_DESTRUCT, MS(700))), ["SELF DESTRUCT"]);
    // A tap that turns the power on leaves the page as it is.
    let page = |stand: &Stand| draw(&stand.seen(), Light::Standard);
    let calm = Stand::new(sc::PG_SHIP_OPS, SeatMode::Flight);
    assert!(page(&let_go(SHIELD_POWER, MS(200))) == page(&calm));
}

/// The widths of the boxes at the bezel on the left that fill during a hold.
fn filled_stripes(stand: &Stand) -> Vec<f32> {
    let shapes = draw(&stand.seen(), Light::Standard).shapes;
    let bar = |shape: &Shape| match shape {
        Shape::Rect { x: 20.0, y, w: 12.0, h, fill: Some(_), .. } if *y == 589.0 => Some(*h),
        _ => None,
    };
    shapes.iter().filter_map(bar).collect()
}

#[test]
fn a_hold_fills_the_stripes_of_its_own_button_only() {
    let held = |ms| Stand::new(sc::PG_SHIP_OPS, SeatMode::Flight).hold(4, SELF_DESTRUCT, MS(ms));
    let [short, long] = [500, 1_000].map(|ms| filled_stripes(&held(ms)));
    assert!(short.len() == 1 && long.len() == 1 && short[0] < long[0], "{short:?} {long:?}");
    // On another page this is another button. The hold goes on, and so does its bar.
    let mut elsewhere = held(1_000);
    elsewhere.page = CurrentPage::Registered(sc::PG_BINDS);
    assert_eq!(filled_stripes(&elsewhere), [0.0; 0]);
    assert!(says(&elsewhere, "SELF DESTRUCT") && says(&elsewhere, "LET GO TO CANCEL"));
    // Not even if that one has to be held too.
    let held = |ms| Stand::new(sc::PG_SHIP_OPS, SeatMode::Mining).hold(9, EJECT, MS(ms));
    let bars = |mut stand: Stand, page| {
        stand.page = CurrentPage::Registered(page);
        let bar =
            |shape: &Shape| matches!(shape, Shape::Rect { y: 736.0, h: 12.0, fill: Some(_), .. });
        draw(&stand.seen(), Light::Standard).shapes.iter().filter(|it| bar(it)).count()
    };
    assert_eq!(bars(held(1_000), sc::PG_SHIP_OPS), 1);
    assert_eq!(bars(held(1_000), sc::PG_UTIL_OPS), 0);
}

#[test]
fn the_stripes_of_a_hold_and_its_bar_fill_together() {
    let bar = |ms| {
        let stand = Stand::new(sc::PG_SHIP_OPS, SeatMode::Flight).hold(4, SELF_DESTRUCT, MS(ms));
        let shapes = draw(&stand.seen(), Light::Standard).shapes;
        let bar = |shape: &Shape| match shape {
            Shape::Rect { x: 240.0, y: 368.0, w, fill: Some(_), .. } => Some(*w / 288.0),
            _ => None,
        };
        shapes.iter().find_map(bar).unwrap_or(0.0)
    };
    assert_eq!(bar(0), 0.0);
    // The hold and the moment after it that is needed to be sure.
    let whole = (CONFIRM_HOLD + CONFIRM_SETTLE).as_millis() as f32;
    for ms in [400, 800, 1_200] {
        assert!((bar(ms) - ms as f32 / whole).abs() < 0.03, "{} at {ms}", bar(ms));
    }
}

#[test]
fn an_alert_means_what_the_game_means() {
    use Warning::*;
    for (name, warning, means) in [
        ("PROX", Minor, "CLOSING"),
        ("PROX", Major, "IMPACT"),
        ("MISL", Minor, "LOCKING"),
        ("MISL", Major, "LOCKED"),
        ("MISL", MajorFlashing, "INBOUND"),
        ("HIT", MajorFlashing, "FIRED AT"),
        ("SHLD", MinorFlashing, "MISFIRE"),
        ("SHLD", Major, "DOWN"),
        ("SHLD", MajorFlashing, "TOO HOT"),
    ] {
        let stand = stand(PageId::EMPTY).ship(|ship| {
            ship.readouts.warnings.retain(|(it, _)| *it == name);
            ship.readouts.warnings[0].1 = warning;
        });
        let words: Vec<_> = said(&stand).into_iter().map(|it| it.text).collect();
        assert_eq!(words, [name, means]);
    }
    for (percent, words) in
        [(31, &[][..]), (30, &["FUEL", "LOW"]), (16, &["FUEL", "LOW"]), (15, &["FUEL", "CRITICAL"])]
    {
        let stand = stand(PageId::EMPTY).ship(|ship| {
            ship.readouts.flight.as_mut().unwrap().hydrogen_fuel = Some(percent);
        });
        let said: Vec<_> = said(&stand).into_iter().map(|it| it.text).collect();
        assert_eq!(said, words, "{percent}");
    }
}

#[test]
fn a_light_means_what_the_game_means() {
    use Warning::*;
    for (name, warning, means) in [
        ("PWR", Minor, "TOO LOW"),
        ("PWR", Major, "NO POWER"),
        ("PWR", MinorFlashing, "MISFIRE"),
        ("PWR", MajorFlashing, "TOO HOT"),
        ("THR", Minor, "DEGRADED"),
        ("THR", Major, "FAILED"),
        ("WPN", Off, "OFF"),
        ("WPN", MinorFlashing, "MISFIRE"),
        ("SHLD", Minor, "ONE DOWN"),
        ("SHLD", Major, "DOWN"),
        ("COOL", Major, "FAILED"),
        ("QDRV", Minor, "BOOST FAIL"),
        ("QDRV", Major, "FAILED"),
        ("QDRV", MajorFlashing, "BREAKING"),
    ] {
        let stand = stand(sc::PG_SHIP_OPS).ship(|ship| {
            for light in &mut ship.readouts.warnings {
                light.1 = if light.0 == name { warning } else { Nominal };
            }
        });
        // On the line of the light and in the same frame, above the row of pages.
        let texts = said(&stand);
        let listed = |it: &&Text| it.y0 > 448.0 && it.y1 < 690.0 && it.x1 < 640.0;
        let light = texts.iter().filter(listed).find(|it| it.text == name).unwrap();
        let beside = texts.iter().find(|it| {
            (it.y1 - light.y1).abs() < 6.0 && it.x0 > light.x1 && it.x1 < light.x0 + 254.0
        });
        assert_eq!(beside.map(|it| it.text.as_str()), Some(means), "{name} {warning:?}");
    }
    for (warning, means) in [(Minor, "TARGETED"), (Major, "HOSTILE")] {
        let stand = stand(sc::PG_WEAPON_OPS).ship(|ship| {
            let radar = ship.readouts.warnings.iter_mut().find(|(name, _)| *name == "RADR");
            radar.unwrap().1 = warning;
        });
        check(&stand, "the radar", &["RADR", means], &[]);
    }
}

/// What NAV says about the next press of QD is what that press does.
#[test]
fn nav_tells_the_next_step_of_a_trip() {
    const ALL: [&str; 6] =
        ["PRESS QD FOR", "QUANTUM MODE", "FLIGHT MODE", "PRESS QD", "TO GO", "TO ABORT"];
    let (flight, quantum) = (SeatMode::Flight, SeatMode::Quantum);
    let to = Some("Hurston");
    for (phase, mode, to, hero, asks, does) in [
        (
            Phase::Spooling,
            flight,
            None,
            "SPOOLING",
            &["PRESS QD FOR", "QUANTUM MODE"][..],
            Some(QUANTUM_MODE),
        ),
        (Phase::Spooling, quantum, None, "SPOOLING", &[], None),
        (
            Phase::Spooled,
            flight,
            None,
            "WARM",
            &["PRESS QD FOR", "QUANTUM MODE"],
            Some(QUANTUM_MODE),
        ),
        (Phase::Spooled, quantum, None, "DRIVE WARM", &[], None),
        (Phase::Calibrating, quantum, to, "CALIBRATING", &[], None),
        (Phase::Ready, quantum, to, "READY", &["PRESS QD", "TO GO"], Some(QUANTUM_GO)),
        (Phase::Aligning, quantum, to, "ALIGN", &["PRESS QD", "TO ABORT"], Some(QUANTUM_GO)),
        (Phase::Traveling, quantum, to, "ARRIVE IN", &["PRESS QD", "TO ABORT"], Some(QUANTUM_GO)),
        (
            Phase::Cooldown,
            quantum,
            None,
            "COOLING",
            &["PRESS QD FOR", "FLIGHT MODE"],
            Some(FLIGHT_MODE),
        ),
        (Phase::Cooldown, flight, None, "COOLING", &[], None),
    ] {
        let stand = Stand::new(sc::PG_NAV_OPS, mode).ship(|ship| {
            ship.controls.quantum = Reading::Is(phase);
            ship.readouts.quantum = Some(Quantum {
                spool: 71,
                calibration: 38,
                destination: to.map(Into::into),
                eta_seconds: Some(134),
                metres: None,
            });
        });
        let name = format!("{phase:?}, {mode:?}");
        let never: Vec<_> = ALL.into_iter().filter(|text| !asks.contains(text)).collect();
        check(&stand, &name, &[&[hero][..], asks].concat(), &never);
        if let Some(does) = does {
            assert_eq!(quantum_step(&stand.ship.controls), Some(does), "{name}");
        }
        // The larger figure is the one that is waited for.
        let size =
            |text: &str| said(&stand).iter().find(|it| it.text == text).map(|it| it.y1 - it.y0);
        match hero {
            "SPOOLING" => assert!(size("71") > Some(60.0), "{name}"),
            "CALIBRATING" => {
                assert!(size("38") > Some(60.0) && size("71") < Some(30.0), "{name}");
            }
            "ARRIVE IN" => assert!(size("2:14") > Some(50.0), "{name}"),
            _ => {}
        }
    }
}

#[test]
fn a_page_says_that_there_is_no_data_only_when_there_is_none() {
    const NO_DATA: &str = "NO DATA";
    let nothing = |page| stand(page).ship(|ship| *ship = ShipState::default());
    let pages = [
        sc::PG_NAV_OPS,
        sc::PG_FLIGHT_CONTROLS,
        sc::PG_WEAPON_OPS,
        sc::PG_SHIP_OPS,
        sc::PG_PLAYER_OPS,
    ];
    for page in pages {
        assert!(says(&nothing(page), NO_DATA) && !says(&stand(page), NO_DATA), "{page:?}");
    }
    // A player of whom nothing is known, and a number of shields that there isn't.
    let nobody = Player {
        health: None,
        oxygen: None,
        food: None,
        water: None,
        breathable: None,
        crime_stat: None,
        place: None,
    };
    let empty = nobody.clone();
    let player = nothing(sc::PG_PLAYER_OPS).ship(|ship| ship.readouts.player = Some(empty));
    assert!(says(&player, NO_DATA));
    let known = Player { crime_stat: Some(0), ..nobody };
    let player = nothing(sc::PG_PLAYER_OPS).ship(|ship| ship.readouts.player = Some(known));
    check(&player, "a crime stat", &["CRIME", "0"], &[NO_DATA]);
    for (faces, none) in [(1, false), (2, false), (3, true), (4, false), (5, true)] {
        let ship = nothing(sc::PG_SHIP_OPS).ship(|it| it.readouts.shield_faces = vec![50; faces]);
        assert_eq!(says(&ship, NO_DATA), none, "{faces} shields");
    }
    // A trip without a flight.
    let trip = stand(sc::PG_NAV_OPS).ship(|ship| ship.readouts.flight = None);
    check(&trip, "a trip", &["TO", "HURSTON", "DISTANCE", "42.0 GM"], &[NO_DATA]);
}

#[test]
fn the_figures_of_the_flight_have_their_own_names() {
    let flight = Flight {
        speed: 211,
        altitude: Some(4_321),
        climb: Some(-17),
        radar_altitude: Some(652),
        heading: 123,
        hydrogen_fuel: Some(71),
        quantum_fuel: Some(62),
        boost: Some(Boost { reserve: 53, low: false }),
        g: Some((-14, 65)),
    };
    let stand = |page, climb, altitude| {
        let flight = Flight { climb: Some(climb), altitude, ..flight.clone() };
        self::stand(page).ship(|ship| {
            ship.controls.master_mode = Reading::Is(MasterMode::Nav);
            ship.readouts.flight = Some(flight);
        })
    };
    let nav = stand(sc::PG_NAV_OPS, -17, Some(4_321));
    let texts = said(&nav);
    let at =
        |text: &str| texts.iter().find(|it| it.text == text).unwrap_or_else(|| panic!("{text}"));
    // Each stands beside its name or below it.
    for (name, figure) in [
        ("SPD M/S", "211"),
        ("ALT M", "4,321"),
        ("GROUND M", "652"),
        ("CLIMB", "-17 M/S"),
        ("H2", "71"),
        ("QF", "62"),
        ("BOOST", "53"),
    ] {
        let (name, figure) = (at(name), at(figure));
        assert!((figure.x0 - name.x0).abs() < 170.0 && figure.y1 >= name.y1 - 6.0, "{name:?}");
        assert!(figure.y1 - name.y1 < 160.0, "{name:?} {figure:?}");
    }
    assert!(says(&nav, "123"));
    assert!(says(&stand(sc::PG_NAV_OPS, 0, Some(1)), "+0 M/S"));
    // Without an up there is no climbing.
    assert!(!says(&stand(sc::PG_NAV_OPS, 5, None), "CLIMB"));
    let cntl = stand(sc::PG_FLIGHT_CONTROLS, 0, None);
    check(&cntl, "CNTL", &["G NOW", "-1.4", "G PEAK", "6.5", "SPEED", "211 M/S"], &[]);
    let unknown = cntl.ship(|ship| ship.readouts.flight.as_mut().unwrap().g = None);
    assert_eq!(said(&unknown).iter().filter(|it| it.text == "- -").count(), 2);
}

/// The figure round the ship is that of the shield on that side.
#[test]
fn each_shield_is_on_its_own_side() {
    let stand = stand(sc::PG_SHIP_OPS).ship(|ship| {
        // Front, back, left and right.
        ship.readouts.shield_faces = vec![91, 82, 73, 64];
        ship.readouts.hull = Some(55);
    });
    let texts = said(&stand);
    let place = |text: &str| {
        let it = texts.iter().find(|it| it.text == text).unwrap();
        ((it.x0 + it.x1) / 2.0, (it.y0 + it.y1) / 2.0)
    };
    let hull = place("55");
    let (front, back, left, right) = (place("91"), place("82"), place("73"), place("64"));
    assert!(front.1 < hull.1 && back.1 > hull.1 && left.0 < hull.0 && right.0 > hull.0);
    assert!(front.0 == 384.0 && back.0 == 384.0 && left.1 == right.1);
}

#[test]
fn a_player_on_foot_is_told_the_truth() {
    let plyr = |breathable, law: Option<&str>, armistice| {
        let law = law.map(String::from);
        stand(sc::PG_PLAYER_OPS).ship(|ship| {
            ship.readouts.player = Some(Player {
                health: Some(91),
                oxygen: Some(82),
                food: Some(73),
                water: Some(64),
                breathable: Some(breathable),
                crime_stat: Some(3),
                place: Some(Place { law, armistice }),
            });
        })
    };
    let safe = plyr(true, Some("Hurston Dynamics"), true);
    check(&safe, "good air", &["SAFE", "YES", "HURSTON DYNAMICS", "3"], &["UNSAFE", "NO"]);
    let bad = plyr(false, None, false);
    check(&bad, "bad air", &["UNSAFE", "NO", "NONE"], &["SAFE", "YES"]);
    check(&plyr(true, Some(""), false), "a law without a name", &["UNKNOWN"], &["NONE"]);
    // Each figure below its name.
    let texts = said(&safe);
    let at = |text: &str| texts.iter().find(|it| it.text == text).unwrap();
    for (name, figure) in [("HEALTH", "91"), ("O2", "82"), ("FOOD", "73"), ("WATER", "64")] {
        let (name, figure) = (at(name), at(figure));
        assert!((name.x0 - figure.x0).abs() < 220.0 && (name.y1 - figure.y1).abs() < 45.0);
        assert!((name.x0 < 384.0) == (figure.x0 < 384.0), "{name:?} {figure:?}");
    }
    let unnamed = stand(sc::PG_PLAYER_OPS)
        .ship(|ship| ship.readouts.contract.as_mut().unwrap().title = " ".into());
    check(&unnamed, "a contract", &["CONTRACT", "UNNAMED"], &[]);
}

/// How the guns are, and how many of those in the group fire.
#[test]
fn wpn_counts_only_the_guns_that_fire() {
    let stand = stand(sc::PG_WEAPON_OPS).ship(|ship| {
        let stores = ship.readouts.stores.as_mut().unwrap();
        let gun = |selected, powered, ready| crate::ship::Gun {
            name: "Omnisky III Cannon".into(),
            selected,
            powered,
            ready,
        };
        stores.guns = vec![
            gun(true, true, true),
            gun(true, false, true),
            gun(true, true, false),
            gun(false, true, true),
        ];
        (stores.decoys, stores.noise) = (Some(17), Some(5));
    });
    check(&stand, "WPN", &["1 OF 3 READY", "OFF", "RDY", "DECOY", "17", "NOISE", "5"], &[]);
    assert_eq!(said(&stand).iter().filter(|it| it.text == "RDY").count(), 2);
    // White are those in the group, and green the one of them that fires.
    let white = draw(&stand.seen(), Light::Standard).shapes;
    let data = Ink::Data.at(Light::Standard);
    let gun = |it: &&Shape| matches!(it, Shape::Rect { x: 160.0, w, fill: Some(c), .. } if *c == data && *w > 300.0);
    assert_eq!(white.iter().filter(gun).count(), 3);
    assert_eq!(blocks(&stand, Ink::Go), 1);
    assert_eq!(colours(&stand, "1 OF 3 READY"), [data]);
}

/// Each switch on WPN shows its own setting.
#[test]
fn the_switches_of_wpn_are_told_apart() {
    for on in [true, false] {
        let stand = stand(sc::PG_WEAPON_OPS).ship(|ship| {
            ship.controls.staggered_fire = Reading::Is(on);
            ship.controls.precision_lines = Reading::Is(!on);
        });
        let told = |slot| screen(&stand.seen(), Light::Standard).legends[&slot].told();
        let word = |on| if on { "on" } else { "off" };
        assert_eq!(told(18), format!("STAGGER [{}]", word(on)));
        assert_eq!(told(4), format!("PREC LINE [{}]", word(!on)));
    }
}

/// What is earned or lost with a commodity, what it is, and that there is no trade in it.
#[test]
fn the_detail_of_a_commodity_is_true() {
    use crate::trade::TradeKey::*;
    let trade = |sell: &'static str, buy: &'static str, raw| {
        move |uex: &mut UexData| {
            uex.terminal_commodities.truncate(1);
            let row = &mut uex.terminal_commodities[0];
            (row.prices.price_sell, row.prices.price_buy) = (sell.into(), buy.into());
            (row.prices.status_sell, row.prices.status_buy) = (3, 3);
            let it = &mut row.commodity;
            (it.is_mineral, it.is_harvestable, it.is_illegal) = (0, 0, 1);
            (it.is_raw, it.is_refined) = (raw, 1 - raw);
        }
    };
    let on =
        |sell, buy, raw, keys: &[_]| stand(sc::PG_COMMODITY).prices(trade(sell, buy, raw), keys);
    let earned = on("900", "250", 1, &[Expand]);
    let never = ["LOSS PER SCU", "NOT FOR SALE", "NOBODY BUYS IT"];
    check(&earned, "a margin", &["650", "MARGIN PER SCU", "RAW, ILLEGAL"], &never);
    let lost = on("250", "900", 0, &[Expand]);
    check(&lost, "a loss", &["-650", "LOSS PER SCU", "REFINED, ILLEGAL"], &["MARGIN PER SCU"]);
    // Without both there is no margin, so it says the price that there is, and where.
    let there = earned.trade.goods.offers()[0].clone();
    let place = format!("{}, {}", there.terminal, there.system).to_uppercase();
    let unwanted = on("0", "900", 0, &[Price, Expand]);
    let never = ["MARGIN PER SCU", "LOSS PER SCU", "NOT FOR SALE", "SELL PRICE PER SCU"];
    let says = ["NOBODY BUYS IT", "900", "BUY PRICE PER SCU", &place];
    check(&unwanted, "what nobody buys", &says, &never);
    let sold_out = on("250", "0", 0, &[Expand]);
    let never = ["MARGIN PER SCU", "LOSS PER SCU", "NOBODY BUYS IT", "BUY PRICE PER SCU"];
    let says = ["NOT FOR SALE", "250", "SELL PRICE PER SCU", &place];
    check(&sold_out, "what nobody sells", &says, &never);
    let elsewhere = on("250", "0", 0, &[Expand, System, System, System, Size]);
    let never = ["SELL PRICE PER SCU", "BUY PRICE PER SCU", "MARGIN PER SCU", "NOT TRADED"];
    check(&elsewhere, "what is not traded there", &["NOT TRADED HERE IN 32 SCU"], &never);
}

/// BUYABLE has no button and no meaning while the list is about buying, so it isn't
/// counted then either.
#[test]
fn a_filter_that_does_nothing_is_not_counted() {
    use crate::trade::TradeKey::*;
    let filters = |keys: &[_]| {
        let stand = stand(sc::PG_COMMODITY).prices(|_| (), keys);
        screen(&stand.seen(), Light::Standard).legends[&15].told()
    };
    assert_eq!(filters(&[Raw, Buyable]), "FILTERS 2 [page]");
    assert_eq!(filters(&[Raw, Buyable, Price]), "FILTERS 1 [page]");
}

/// How many boxes filled with `ink` there are.
fn blocks(stand: &Stand, ink: Ink) -> usize {
    let ink = ink.at(Light::Standard);
    let is = |shape: &&Shape| matches!(shape, Shape::Rect { fill: Some(it), .. } if *it == ink);
    draw(&stand.seen(), Light::Standard).shapes.iter().filter(is).count()
}

/// The colour in which `text` is on the screen.
fn colours(stand: &Stand, text: &str) -> Vec<crate::canvas::Rgb> {
    let run = |shape: &Shape| match shape {
        Shape::Text { runs, .. } if runs[0].text == text => Some(runs[0].color),
        _ => None,
    };
    draw(&stand.seen(), Light::Standard).shapes.iter().filter_map(run).collect()
}

#[test]
fn a_switch_is_filled_while_it_is_on() {
    let nav = |on| stand(sc::PG_NAV_OPS).ship(|ship| ship.controls.lights = Reading::Is(on));
    assert_eq!([true, false].map(|on| blocks(&nav(on), Ink::Lit)), [1, 0]);
}

/// Each power switch shows its own system.
#[test]
fn the_power_switches_are_told_apart() {
    for one in 0..4 {
        let stand = stand(sc::PG_SHIP_OPS).ship(|ship| {
            let c = &mut ship.controls;
            for (i, it) in [&mut c.weapons, &mut c.engines, &mut c.shields, &mut c.all_power]
                .into_iter()
                .enumerate()
            {
                *it = Reading::Is(i == one);
            }
        });
        let legends = screen(&stand.seen(), Light::Standard).legends;
        for (i, (slot, name)) in
            [(14, "WPN"), (13, "ENG"), (12, "SHIELD"), (11, "ALL")].into_iter().enumerate()
        {
            let on = if i == one { "on" } else { "off" };
            assert_eq!(legends[&slot].told(), format!("{name} PWR [hold, {on}]"));
        }
        assert_eq!(blocks(&stand, Ink::Lit), 1);
    }
}

/// The part of the ring that is low is on the side of its shield.
#[test]
fn each_part_of_the_ring_is_on_its_own_side() {
    for side in 0..4 {
        let stand = stand(sc::PG_SHIP_OPS).ship(|ship| {
            ship.readouts.shield_faces = vec![100; 4];
            ship.readouts.shield_faces[side] = 20;
        });
        let low = |shape: &Shape| match shape {
            Shape::Path { line: Some(line), .. } => {
                line.width == 22.0 && line.color == Ink::Caution.at(Light::Standard)
            }
            _ => false,
        };
        let shapes = draw(&stand.seen(), Light::Standard).shapes;
        let [x0, y0, x1, y1] = shape_box(shapes.iter().find(|it| low(it)).unwrap());
        let (x, y) = ((x0 + x1) / 2.0 - 384.0, (y0 + y1) / 2.0 - 234.0);
        // Front, back, left and right.
        assert!([y < -90.0, y > 90.0, x < -90.0, x > 90.0][side], "{side}: {x} {y}");
    }
}

/// The scales run the way that they do in every cockpit.
#[test]
fn the_scales_run_the_right_way() {
    let at = |stand: &Stand, text: &str| {
        let it = said(stand).into_iter().find(|it| it.text == text);
        let it = it.unwrap_or_else(|| panic!("no {text}"));
        ((it.x0 + it.x1) / 2.0, (it.y0 + it.y1) / 2.0)
    };
    let nav = |phase| {
        stand(sc::PG_NAV_OPS).ship(|ship| {
            ship.controls.quantum = Reading::Is(phase);
            let flight = ship.readouts.flight.as_mut().unwrap();
            (flight.heading, flight.altitude) = (42, Some(8_240));
        })
    };
    let tape = nav(Phase::Aligning);
    assert!(at(&tape, "N").0 < at(&tape, "02").0 && at(&tape, "02").0 < at(&tape, "06").0);
    assert!(at(&tape, "300").1 < at(&tape, "150").1);
    assert!(at(&tape, "9,000").1 < at(&tape, "7,500").1);
    // On the card, east is a quarter to the right of north.
    let card = nav(Phase::Standby);
    let [north, east, south, west] = ["N", "E", "S", "W"].map(|it| at(&card, it));
    assert!(north.0 < 384.0 && north.1 < 292.0 && east.0 > 384.0 && east.1 < 292.0);
    assert!(south.0 > 384.0 && south.1 > 292.0 && west.0 < 384.0 && west.1 > 292.0);
}

/// What flashes is dark for a part of the time, and what doesn't never is.
#[test]
fn only_what_flashes_flashes() {
    // A light, and an alert.
    for (page, name) in [(sc::PG_SHIP_OPS, "PWR"), (sc::PG_NAV_OPS, "MISL")] {
        for (warning, flashes) in [
            (Warning::Major, false),
            (Warning::Minor, false),
            (Warning::MajorFlashing, true),
            (Warning::MinorFlashing, true),
        ] {
            let at = |ms| {
                let mut stand = stand(page).ship(|ship| {
                    let mut warnings = ship.readouts.warnings.iter_mut();
                    warnings.find(|it| it.0 == name).unwrap().1 = warning;
                });
                stand.now = MS(ms);
                assert!(says(&stand, name));
                draw(&stand.seen(), Light::Standard)
            };
            assert_eq!(at(100) != at(700), flashes, "{name} {warning:?}");
            assert!(at(100) == at(900));
        }
    }
}

/// Which of the two is about to be gone.
#[test]
fn wpn_tells_the_shields_from_the_hull() {
    let stand = stand(sc::PG_WEAPON_OPS).ship(|ship| {
        (ship.readouts.shield_level, ship.readouts.hull) = (Some(91), Some(72));
    });
    let texts = said(&stand);
    let x = |text: &str| texts.iter().find(|it| it.text == text).unwrap().x0;
    assert!(x("SHIELDS") < x("91") && x("91") < x("HULL") && x("HULL") < x("72"));
}

#[test]
fn guns_that_are_left_out_are_counted() {
    let wpn = |count| {
        stand(sc::PG_WEAPON_OPS).ship(|ship| {
            let guns = &mut ship.readouts.stores.as_mut().unwrap().guns;
            *guns = vec![guns[0].clone(); count];
        })
    };
    let shown = |count| said(&wpn(count)).iter().filter(|it| it.text == "RDY").count();
    assert_eq!([3, 10, 11, 14].map(shown), [3, 10, 9, 9]);
    assert!(says(&wpn(11), "+2 MORE") && says(&wpn(14), "+5 MORE"));
    assert!(!says(&wpn(10), "+0 MORE"));
}

#[test]
fn the_page_for_testing_names_the_button() {
    for slot in 0..20 {
        let stand = stand(PageId::TEST).down(slot);
        check(&stand, "TEST", &["BUTTON", &slot.to_string()], &["PRESS ANY"]);
    }
}

/// The mode that a turret or a missile puts the seat in, which no button here sets.
#[test]
fn the_page_of_modes_names_the_one_that_is_on() {
    for (mode, word) in [
        (Some(SeatMode::Flight), "FLIGHT"),
        (Some(SeatMode::Guns), "GUNS"),
        (Some(SeatMode::Turret), "TURRET"),
        (Some(SeatMode::Missile), "MISSILES"),
        (Some(SeatMode::Scan), "SCANNING"),
        (Some(SeatMode::Mining), "MINING"),
        (Some(SeatMode::Quantum), "QUANTUM"),
        (Some(SeatMode::Refuel), "REFUELING"),
        (Some(SeatMode::Salvage), "SALVAGE"),
        (Some(SeatMode::Inactive), "NO MODE"),
        (None, "NOT REPORTED"),
    ] {
        let modes = stand(sc::PG_SEAT_MODE).ship(|ship| ship.controls.seat_mode = mode);
        check(&modes, "MODE", &[word], &[]);
    }
}

type Row = crate::uex::TerminalCommodity;

/// TRDE with prices for one commodity, whose only row is `change`d, after `keys`.
fn market(change: impl FnOnce(&mut Row), keys: &[crate::trade::TradeKey]) -> Stand {
    let prices = |uex: &mut UexData| {
        uex.terminal_commodities.truncate(1);
        let row = &mut uex.terminal_commodities[0];
        (row.prices.price_sell, row.prices.price_buy) = ("900".into(), "250".into());
        (row.prices.status_sell, row.prices.status_buy) = (3, 3);
        (row.prices.scu_sell, row.prices.scu_buy) = ("77".into(), "55".into());
        change(row);
    };
    stand(sc::PG_COMMODITY).prices(prices, keys)
}

#[test]
fn the_list_says_whether_it_is_about_buying() {
    use crate::trade::TradeKey::*;
    let sell = market(|_| (), &[]);
    check(&sell, "selling", &["SELL AT", "DMND", "77", "900"], &["BUY AT", "STOCK", "250"]);
    let buy = market(|_| (), &[Price]);
    check(&buy, "buying", &["BUY AT", "STOCK", "55", "250"], &["SELL AT", "DMND", "900"]);
    // Each price in the detail is below the name of its side.
    let detail = said(&market(|_| (), &[Expand]));
    let y = |text: &str| detail.iter().find(|it| it.text == text).unwrap().y1;
    assert!(y("SELL AT") < y("900") && y("900") < y("BUY AT") && y("BUY AT") < y("250"));
    assert!(y("SELL AT") < y("77") && y("77") < y("BUY AT") && y("BUY AT") < y("55"));
}

/// What stands above the list is about the line that is selected, wherever that is.
#[test]
fn the_answer_is_the_selected_line_in_full() {
    use crate::modern::figures::money;
    use crate::trade::{Panel, TradeKey::*};
    let mut unknown = 0;
    for before in [vec![], vec![Price], vec![System], vec![System, System, Price]] {
        for line in [0, 1, 2, 10, 11, 13] {
            let keys = [before.clone(), vec![Down(Panel::Goods); line]].concat();
            let stand = stand(sc::PG_COMMODITY).prices(|_| (), &keys);
            let on = &stand.trade.goods.offers()[line];
            let name = on.name.replace("Ammunition - Size ", "Ammo S").to_uppercase();
            let place = on.terminal.replace(&format!(" ({})", on.system), "").to_uppercase();
            let place = match before.contains(&System) {
                true => place,
                false => format!("{place}, {}", on.system.to_uppercase()),
            };
            unknown += usize::from(on.amount.is_none());
            let amount = on.amount.map_or("-".into(), |it| format!("{} SCU", money(it)));
            let word = if before.contains(&Price) { "STOCK" } else { "DMND" };
            // Between the legends at the top and the names of the columns.
            let said: Vec<_> = said(&stand)
                .into_iter()
                .filter(|it| it.x0 > 100.0 && it.y0 > 92.0 && it.y1 < 218.0)
                .map(|it| it.text)
                .collect();
            let mut said: Vec<_> = said.iter().map(String::as_str).collect();
            let price = money(on.price);
            let mut all = [&name, word, &amount, &price, "PER SCU", &place];
            said.sort();
            all.sort();
            assert_eq!(said, all, "{keys:?}");
        }
    }
    assert!(unknown > 0, "no sample has an unknown amount");
}

/// A name or a place is as long as UEX makes it. What the list cuts is in the answer.
#[test]
fn long_names_are_whole_in_the_answer() {
    use crate::trade::TradeKey::*;
    let (name, place) =
        ("Re-Authorizer Cryptokey (Recalled)", "Area18 Trade and Development Division");
    let long = |amount: &'static str, price: &'static str, keys: &[_]| {
        let change = |row: &mut Row| {
            row.commodity.name = name.into();
            row.prices.terminal_name = place.into();
            row.terminal.as_mut().unwrap().name = place.into();
            (row.prices.price_sell, row.prices.price_buy) = (price.into(), "0".into());
            (row.prices.scu_sell, row.prices.status_sell) = (amount.into(), 6);
        };
        market(change, keys)
    };
    let (name, place) = (name.to_uppercase(), place.to_uppercase());
    let list = long("9170", "34913568", &[]);
    let system = list.trade.goods.offers()[0].system.to_uppercase();
    let whole = format!("{place}, {system}");
    check(&list, "the list", &[&name, &whole, "9,170 SCU", "34,913,568"], &[]);
    // Beside the price there is less room. The star system stands in the table anyway.
    let detail = long("9170", "190000", &[Expand]);
    check(&detail, "the detail", &[&name, &place, "190,000", &system], &[&whole]);
}

/// Nothing is selected in an empty list, so nothing is said about it.
#[test]
fn without_a_list_there_is_no_answer() {
    use crate::trade::TradeKey::*;
    let gone = |uex: &mut UexData| uex.terminal_commodities.clear();
    for stand in [
        stand(sc::PG_COMMODITY).prices(gone, &[]),
        stand(sc::PG_COMMODITY).prices(gone, &[Price, Raw]),
        stand(sc::PG_COMMODITY).prices(|uex| *uex = UexData::default(), &[]),
    ] {
        check(&stand, "an empty list", &[], &["PER SCU", "DMND", "STOCK", "-"]);
    }
}

/// What stands above the ore prices, between the legends at the sides, from the top down.
fn ore_answer(stand: &Stand) -> Vec<String> {
    let mut all: Vec<_> = said(stand)
        .into_iter()
        .filter(|it| it.x0 > 150.0 && it.x1 < 660.0 && it.y0 > 92.0 && it.y1 < 262.0)
        .collect();
    all.sort_by_key(|it| ((it.y0 + it.y1) as i32 / 24, it.x0 as i32));
    all.into_iter().map(|it| it.text).collect()
}

/// On UTIL it says where to sell the ore of the selected line, and where to refine it.
#[test]
fn the_answer_of_an_ore_names_the_best_refinery() {
    use crate::trade::{Panel, TradeKey::Down};
    use crate::uex::Refineries;
    let on = |bonuses: Option<&[(&str, &str, i64)]>, line| {
        let prices = |uex: &mut UexData| {
            uex.refineries = bonuses.map(|bonuses| {
                let mut all = Refineries::default();
                for (place, system, bonus) in bonuses {
                    all.add("Quantainium", place, system, *bonus);
                }
                std::sync::Arc::new(all)
            });
        };
        stand(sc::PG_UTIL_OPS).prices(prices, &vec![Down(Panel::Ore); line])
    };
    let sell = ["QUANTAINIUM", "DMND", "-", "173,040", "PER SCU", "SELL", "RUIN STATION, PYRO"];
    let refine = |stand: &Stand| {
        let mut said = ore_answer(stand);
        let rest = said.split_off(sell.len());
        assert_eq!(said, sell);
        rest
    };
    let one: &[_] = &[("MIC-L5", "Stanton", 6), ("Levski", "Nyx", 2)];
    assert_eq!(refine(&on(Some(one), 0)), ["REFINE", "MIC-L5, STANTON", "+6"]);
    // Of those that are as good it names the one in the star system where the ore sells.
    let two: &[_] = &[("ARC-L1", "Stanton", 7), ("Orbituary", "Pyro", 7), ("HUR-L1", "Stanton", 7)];
    assert_eq!(refine(&on(Some(two), 0)), ["REFINE", "ORBITUARY, PYRO", "3 AT +7"]);
    assert_eq!(refine(&on(Some(&[]), 0)), ["REFINE", "NOT KNOWN"]);
    assert_eq!(refine(&on(None, 0)), ["REFINE", "NO DATA"]);
    // Less than usual is amber, and no frame is around it. 0 is as usual.
    let caution = Ink::Caution.at(Light::Standard);
    let framed = |stand: &Stand| {
        let is =
            |it: &Shape| matches!(it, Shape::Rect { line: Some((_, c)), .. } if *c == caution);
        draw(&stand.seen(), Light::Standard).shapes.iter().any(is)
    };
    for (bonus, says, amber) in [(-3, "-3", true), (0, "0", false), (3, "+3", false)] {
        let stand = on(Some(&[("Levski", "Nyx", bonus)]), 0);
        assert_eq!(refine(&stand), ["REFINE", "LEVSKI, NYX", says]);
        assert_eq!(colours(&stand, says)[0] == caution, amber, "{bonus}");
        assert!(!framed(&stand), "{bonus}");
    }
    // It goes along with the line.
    let next = ore_answer(&on(Some(one), 1));
    assert_eq!(next[0], "STILERON");
    assert_eq!(next[next.len() - 2..], ["REFINE", "NOT KNOWN"]);
}

/// The page of one ore, after these keys. Bexalite is the fourth of the list.
fn one_ore(change: impl FnOnce(&mut UexData), keys: &[crate::trade::TradeKey]) -> Stand {
    use crate::trade::{Panel, TradeKey::Down};
    let keys = [&[Down(Panel::Ore); 3], keys].concat();
    Stand::new(sc::PG_UTIL_ORE, SeatMode::Mining).prices(change, &keys)
}

/// The answer names where the two lines are, and each list says how far down its line is.
#[test]
fn the_page_of_one_ore_says_where_its_two_lines_are() {
    use crate::trade::TradeKey::{RefineAt, SellAt};
    let (sell, refine) = (SellAt { up: false }, RefineAt { up: false });
    let keys = ["SELL", "REFINE", "DETAIL"];
    let first = one_ore(|_| (), &[]);
    check(&first, "the best", &keys, &["LINE"]);
    check(&first, "the best", &["BEXALITE", "47,689", "PER SCU", "6,550 SCU"], &[]);
    check(&first, "the best", &["RUIN STATION, PYRO", "MIC-L5, STANTON", "+11"], &[]);
    check(&first, "the best", &["SELL AT  1/7", "REFINE AT  1/20", "DMND", "PRICE", "YIELD"], &[]);
    let moved = one_ore(|_| (), &[sell, sell, refine]);
    check(&moved, "both moved", &["CBD LORVILLE, STANTON", "9,170 SCU", "MIC-L2, STANTON"], &[]);
    check(&moved, "both moved", &["SELL AT  3/7", "REFINE AT  2/20"], &["RUIN STATION, PYRO"]);
    // The first of three that are as good, the third, and the one after them.
    let tie = |times| {
        let agricium = [crate::trade::TradeKey::Down(crate::trade::Panel::Ore); 5];
        one_ore(|_| (), &[&agricium[..], &vec![refine; times]].concat())
    };
    check(&tie(0), "a tie", &["3 AT +7", "MIC-L1, STANTON"], &[]);
    check(&tie(2), "a tie", &["3 AT +7", "LEVSKI, NYX"], &[]);
    check(&tie(3), "below a tie", &["-1", "HUR-L2, STANTON"], &["3 AT +7", "1 AT -1"]);
}

#[test]
fn the_page_of_one_ore_says_what_is_missing() {
    use crate::trade::TradeKey::{RefineAt, SellAt};
    let nothing = |uex: &mut UexData| uex.refineries = Some(Default::default());
    let none = one_ore(nothing, &[]);
    check(&none, "nothing known", &["REFINE AT", "NOT KNOWN", "SELL AT  1/7"], &["YIELD", "NO DATA"]);
    let not_loaded = one_ore(|uex| uex.refineries = None, &[]);
    check(&not_loaded, "not loaded", &["REFINE AT", "NO DATA"], &["YIELD", "NOT KNOWN"]);
    // One that nothing is known about, below all of the others.
    let last = one_ore(|_| (), &[RefineAt { up: false }; 19]);
    check(&last, "the last", &["REFINE AT  20/20", "TERRA GATEWAY, STANTON", "-"], &["NOT KNOWN"]);
    let one = one_ore(|uex| crate::samples::buyers(uex, 1), &[]);
    check(&one, "one buyer", &["SELL AT", "REFINE AT  1/20"], &["SELL AT  1/1"]);
    let many = one_ore(|uex| crate::samples::buyers(uex, 27), &[SellAt { up: false }; 26]);
    check(&many, "many buyers", &["SELL AT  27/27", "RAYARI OUTPOST 27, NYX"], &[]);
    // A price is whole, however long it is.
    let dear = one_ore(|uex| {
        for tc in &mut uex.terminal_commodities {
            tc.prices.price_sell = "34913568".into();
        }
    }, &[]);
    let whole = said(&dear).into_iter().filter(|it| it.text == "34,913,568").count();
    assert_eq!(whole, 1 + 5);
    let empty = one_ore(|uex| *uex = UexData::default(), &[]);
    check(&empty, "no prices", &["DETAIL"], &["SELL AT", "REFINE AT", "PER SCU", "SELL", "REFINE"]);
}

/// Less than usual is amber, also where the line is.
#[test]
fn a_poor_yield_is_amber() {
    let refine = crate::trade::TradeKey::RefineAt { up: false };
    let caution = Ink::Caution.at(Light::Standard);
    let seen = |times| colours(&one_ore(|uex| {
        let mut refineries = crate::uex::Refineries::default();
        for (place, bonus) in [("Levski", 2), ("Checkmate", -3)] {
            refineries.add("Bexalite", place, "Nyx", bonus);
        }
        uex.refineries = Some(std::sync::Arc::new(refineries));
    }, &vec![refine; times]), "-3");
    assert_eq!(seen(0), [caution]);
    // The line is on it, so the answer has it too.
    assert_eq!(seen(1), [caution; 2]);
}

/// The longest place loses its end, and never its star system.
#[test]
fn a_long_way_keeps_the_letter_of_its_star_system() {
    let said = ore_answer(&stand(sc::PG_UTIL_OPS).prices(crate::samples::long_ways, &[]));
    let at = said.iter().position(|it| it == "SELL").unwrap() + 1;
    assert!(said[at].starts_with("AREA18 TRADE AND DEVELOPMENT DIV"), "{said:?}");
    assert_eq!(said[at + 1..], ["S", "REFINE", "TERRA GATEWAY, STANTON", "3 AT +12"]);
}

/// A shop that is nearly full or nearly empty, in a colour. No frame is around it.
#[test]
fn what_is_scarce_is_marked() {
    use crate::trade::TradeKey::*;
    let caution = Ink::Caution.at(Light::Standard);
    let frames = |stand: &Stand| {
        let is =
            |it: &&Shape| matches!(it, Shape::Rect { line: Some((_, c)), .. } if *c == caution);
        draw(&stand.seen(), Light::Standard).shapes.iter().filter(is).count()
    };
    for (sell, buy) in [(3, 3), (6, 3), (3, 2), (6, 2)] {
        let status = |row: &mut Row| (row.prices.status_sell, row.prices.status_buy) = (sell, buy);
        let detail = market(status, &[Expand]);
        assert_eq!(frames(&detail), 0);
        assert_eq!(colours(&detail, "77")[0] == caution, sell == 6);
        assert_eq!(colours(&detail, "55")[0] == caution, buy == 2);
        // In the list the only line is the one that is picked. The answer says the same.
        let list = market(status, &[Price]);
        assert_eq!(frames(&list), 0);
        for amount in ["55", "55 SCU"] {
            assert_eq!(colours(&list, amount)[0] == caution, buy == 2, "{amount}");
        }
    }
    // Of the others on the first page of the list, the amount is in the same colour.
    let list = stand(sc::PG_COMMODITY).prices(|_| (), &[]);
    let offers = list.trade.goods.offers();
    let amber = |amount: &str| colours(&list, amount).contains(&caution);
    let scarce: Vec<_> = offers[1..10].iter().filter(|it| it.scarce).collect();
    assert!(!scarce.is_empty() && scarce.len() < 9);
    assert!(scarce.iter().all(|it| amber(&crate::modern::figures::short(it.amount.unwrap()))));
    assert_eq!(frames(&list), 0);
}

/// The words for what the player has chosen.
#[test]
fn the_choices_are_said_as_they_are() {
    use crate::trade::{Panel, TradeKey::*};
    let trde = |keys: &[_]| stand(sc::PG_COMMODITY).prices(|_| (), keys);
    check(&trde(&[Mineral, Raw, Raw]), "TRDE", &["ONLY MINERAL, NO RAW"], &[]);
    check(&trde(&[System, Place(0)]), "one planet", &["ONLY ARCCORP", "1 OF 4"], &[]);
    let two = trde(&[System, Place(0), Place(0)]);
    check(&two, "all but one", &["NO ARCCORP", "3 OF 4"], &[]);
    // What may be the reason that there is no trade.
    let only_sold = |keys: &[_]| market(|row| row.prices.price_buy = "0".into(), keys);
    check(&only_sold(&[Expand]), "anywhere", &["NOT FOR SALE"], &[]);
    let pick = market(|_| (), &[]).trade.goods.offers()[0].system.clone();
    let there = crate::trade::SYSTEMS.iter().position(|(name, _)| *name == pick).unwrap() + 1;
    let keys = [vec![Expand], vec![System; there], vec![Size]].concat();
    check(&only_sold(&keys), "here", &["NOT FOR SALE HERE IN 32 SCU"], &["NOT FOR SALE"]);
    // The letter is there unless the system is picked.
    assert!(says(&trde(&[]), "P") && !says(&trde(&[System, System]), "P"));
    // Where the picked line is.
    let place = |keys: &[_]| {
        let said = said(&trde(keys));
        said.into_iter().map(|it| it.text).find(|it| it.contains('/')).unwrap()
    };
    let down = Down(Panel::Goods);
    assert!(place(&[down; 9]).starts_with("PAGE 1/") && place(&[down; 10]).starts_with("PAGE 2/"));
    assert!(place(&[Expand]).starts_with("1/") && place(&[down, Expand]).starts_with("2/"));
    let picked = |keys: &[_]| {
        let stand = trde(keys);
        let shapes = draw(&stand.seen(), Light::Standard).shapes;
        let filled = |ink: Ink| {
            let ink = ink.at(Light::Standard);
            shapes.iter().filter_map(move |shape| match shape {
                Shape::Rect { x, y, w, h, fill: Some(it), .. } if *it == ink => {
                    Some([*x, *y, *w, *h])
                }
                _ => None,
            })
        };
        let lines: Vec<_> = filled(Ink::Chosen).collect();
        let [[x, y, _, h]] = lines[..] else { panic!("{lines:?}") };
        // Its bright edge is right beside it.
        assert!(filled(Ink::Key).any(|it| it == [x - 3.0, y, 6.0, h]));
        let name = &stand.trade.goods.offers()[keys.len()].name;
        // The answer has it too, above the list.
        let start = &name.to_uppercase()[..5];
        let name = said(&stand).into_iter().rfind(|it| it.text.starts_with(start));
        name.is_some_and(|name| f64::from(y) < name.y0 && name.y1 < f64::from(y + h))
    };
    assert!(picked(&[]) && picked(&[down]) && picked(&[down; 3]));
    let filters = stand(sc::PG_COMMODITY_CONTROL);
    let count = filters.trade.goods.offers().len().to_string();
    check(&filters, "FILTERS", &[&count, "COMMODITIES", "FIT YOUR CHOICES"], &[]);
}

/// Why there are no prices, or no new ones.
#[test]
fn what_is_wrong_with_the_prices_is_said() {
    use crate::trade::TradeKey::*;
    use crate::uex::{Failure::*, UexStatus::*};
    const ALL: [&str; 11] = [
        "NO UEX KEY",
        "KEY REJECTED",
        "NO CONNECTION",
        "UEX BLOCKED",
        "RATE LIMITED",
        "UEX ERROR",
        "LOADING",
        "NO MATCHES",
        "NO PRICES",
        "NO ORE PRICES",
        "NOTHING FITS YOUR CHOICES",
    ];
    let only = |stand: &Stand, says: &[&str]| {
        let never: Vec<_> = ALL.into_iter().filter(|it| !says.contains(it)).collect();
        check(stand, &format!("{says:?}"), says, &never);
    };
    for page in [sc::PG_COMMODITY, sc::PG_COMMODITY_CONTROL, sc::PG_UTIL_OPS] {
        for (status, word) in [
            (NoKey, "NO UEX KEY"),
            (Failed(KeyRejected), "KEY REJECTED"),
            (Failed(NoConnection), "NO CONNECTION"),
            (Failed(Blocked), "UEX BLOCKED"),
            (Failed(RateLimited), "RATE LIMITED"),
            (Failed(UexError), "UEX ERROR"),
        ] {
            let none = |uex: &mut UexData| *uex = UexData { status, ..Default::default() };
            only(&stand(page).prices(none, &[]), &[word]);
            let old = stand(page).prices(|uex| uex.status = status, &[]);
            only(&old, &[word]);
            assert!(says(&old, "FETCHED 3 MIN AGO"));
        }
        only(&stand(page).prices(|uex| *uex = UexData::default(), &[]), &["LOADING"]);
        // Nothing to list, without and with a choice. That one is only about TRDE.
        let gone = |uex: &mut UexData| uex.terminal_commodities.clear();
        let ore = page == sc::PG_UTIL_OPS;
        let none = if ore { "NO ORE PRICES" } else { "NO PRICES" };
        only(&stand(page).prices(gone, &[]), &[none]);
        for choice in [Raw, Size, System] {
            let chosen = stand(page).prices(gone, &[choice]);
            match ore {
                true => only(&chosen, &[none]),
                false => only(&chosen, &["NO MATCHES", "NOTHING FITS YOUR CHOICES"]),
            }
        }
        // The list can be empty because the last prices are old, so that is there too.
        let old = |uex: &mut UexData| {
            uex.terminal_commodities.clear();
            uex.status = Failed(KeyRejected);
        };
        let old = stand(page).prices(old, &[]);
        only(&old, &[none, "KEY REJECTED"]);
        assert!(says(&old, "FETCHED 3 MIN AGO"));
        let mut older = stand(page);
        older.trade.age = Some(crate::trade::Age::Hours(2));
        assert!(says(&older, "FETCHED 2 H AGO"));
    }
}

/// Whatever the game sends, a picture has only so much in it.
#[test]
fn no_value_makes_a_picture_without_an_end() {
    let long = "Wide ".repeat(20_000);
    let far =
        [i32::MIN, i32::MIN + 1, -10_000, -9_999, -1, 0, 9_999, 10_000, i32::MAX - 1, i32::MAX];
    let mut most = 0;
    let mut look = |stand: Stand| {
        let shapes = draw(&stand.seen(), Light::Standard).shapes;
        most = most.max(shapes.len());
        for text in texts(&shapes) {
            let short: String = text.text.chars().take(210).collect();
            assert_eq!(short, text.text, "at {:.0}, {:.0}", text.x0, text.y1);
        }
    };
    for phase in [Phase::Standby, Phase::Traveling, Phase::Calibrating] {
        for (i, metres) in far.into_iter().enumerate() {
            let space = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX, -1.0][i % 5];
            look(stand(sc::PG_NAV_OPS).ship(|ship| {
                ship.controls.quantum = Reading::Is(phase);
                ship.readouts.flight = Some(Flight {
                    speed: metres,
                    altitude: Some(metres),
                    climb: Some(metres),
                    radar_altitude: (i % 2 == 0).then_some(metres),
                    heading: [0, 359, 360, 40_000, u16::MAX][i % 5],
                    hydrogen_fuel: Some(u8::MAX),
                    quantum_fuel: Some(u8::MAX),
                    boost: Some(Boost { reserve: u8::MAX, low: true }),
                    g: Some((metres, metres)),
                });
                ship.readouts.quantum = Some(Quantum {
                    spool: u8::MAX,
                    calibration: u8::MAX,
                    destination: Some(long.clone()),
                    eta_seconds: Some(u32::MAX),
                    metres: Some(space),
                });
            }));
        }
    }
    look(stand(sc::PG_FLIGHT_CONTROLS).ship(|ship| {
        let flight = ship.readouts.flight.as_mut().unwrap();
        (flight.speed, flight.g) = (i32::MIN, Some((i32::MIN, i32::MAX)));
    }));
    look(stand(sc::PG_WEAPON_OPS).ship(|ship| {
        let stores = ship.readouts.stores.as_mut().unwrap();
        stores.guns = vec![stores.guns[0].clone(); 50_000];
        stores.guns[0].name = long.clone();
        stores.group = long.clone();
        (stores.decoys, stores.noise) = (Some(u32::MAX), Some(u32::MAX));
        (ship.readouts.shield_level, ship.readouts.hull) = (Some(u8::MAX), Some(u8::MAX));
    }));
    look(stand(sc::PG_WEAPON_OPS).ship(|ship| {
        let stores = ship.readouts.stores.as_mut().unwrap();
        stores.guns.truncate(2);
        (stores.guns[0].name, stores.guns[1].name) =
            ("W".repeat(90_000), format!("{} Cannon", "W".repeat(90_000)));
    }));
    look(stand(sc::PG_SHIP_OPS).ship(|ship| {
        ship.readouts.shield_faces = vec![u8::MAX; 50_000];
        ship.readouts.hull = Some(u8::MAX);
    }));
    look(stand(sc::PG_PLAYER_OPS).ship(|ship| {
        let player = ship.readouts.player.as_mut().unwrap();
        (player.health, player.crime_stat) = (Some(u8::MAX), Some(u32::MAX));
        player.place = Some(Place { law: Some(long.clone()), armistice: true });
        let contract = ship.readouts.contract.as_mut().unwrap();
        (contract.title, contract.seconds_left) = (long.clone(), Some(u32::MAX));
    }));
    assert!((60..400).contains(&most), "{most}");
}
