//! That each switch and each gauge shows what it is named after, and how bad it is.

use super::cases::switches;
use super::*;
use crate::canvas::{Rgb, Shape};
use crate::ship::{Boost, Controls, Deploy, Player, Reading, Readouts};

fn colour(ink: Ink) -> Rgb {
    ink.at(Light::Standard)
}

type Set<T> = fn(&mut Controls, Reading<T>);
/// A page, a slot, and what the legend there says.
type Told<'a> = &'a [(&'a str, u8, &'a str)];

/// Every legend on the pages with switches, by its page and slot.
fn legends(change: &dyn Fn(&mut Controls)) -> Vec<(&'static str, u8, String)> {
    let mut all = Vec::new();
    for (name, page) in [
        ("NAV", sc::PG_NAV_OPS),
        ("CNTL", sc::PG_FLIGHT_CONTROLS),
        ("WPN", sc::PG_WEAPON_OPS),
        ("SHIP", sc::PG_SHIP_OPS),
        ("UTIL", sc::PG_UTIL_OPS),
    ] {
        let stand = stand(page).ship(|ship| {
            switches(ship, Reading::Is(false), Reading::Is(Deploy::Retracted));
            change(&mut ship.controls);
        });
        let legends = screen(&stand.seen(), Light::Standard).legends;
        all.extend(legends.into_iter().map(|(slot, it)| (name, slot, it.told())));
    }
    all
}

/// What is on the screen when everything is off but `change`, and wasn't before.
fn changed(change: &dyn Fn(&mut Controls)) -> Vec<(&'static str, u8, String)> {
    let before = legends(&|_| ());
    legends(change).into_iter().filter(|it| !before.contains(it)).collect()
}

/// With one switch on and all the others off, only the legend of that one changes.
#[test]
fn each_switch_shows_its_own_state() {
    let switches: [(Set<bool>, Told); 23] = [
        (|c, on| c.lights = on, &[("NAV", 4, "LIGHTS [on]"), ("UTIL", 18, "LIGHTS [on]")]),
        (|c, on| c.coupled = on, &[("CNTL", 0, "COUPLED [on]")]),
        (|c, on| c.stability = on, &[("CNTL", 1, "STABILITY [on]")]),
        (|c, on| c.command_behaviour = on, &[("CNTL", 2, "COMMAND [on]")]),
        (|c, on| c.esp = on, &[("CNTL", 3, "ESP [on]")]),
        (|c, on| c.light_amplification = on, &[("CNTL", 4, "LIGHT AMP [on]")]),
        (|c, on| c.proximity_assist = on, &[("CNTL", 10, "PROX ASSIST [on]")]),
        (|c, on| c.cruise = on, &[("CNTL", 11, "CRUISE [on]")]),
        (|c, on| c.speed_limiter = on, &[("CNTL", 14, "SPEED LIMIT [on]")]),
        (|c, on| c.g_safe = on, &[("CNTL", 17, "G SAFE [on]")]),
        (|c, on| c.wind_compensation = on, &[("CNTL", 18, "WIND COMP [on]")]),
        (|c, on| c.gravity_compensation = on, &[("CNTL", 19, "GRAVITY COMP [on]")]),
        (|c, on| c.precision_lines = on, &[("WPN", 4, "PREC LINE [on]")]),
        (|c, on| c.staggered_fire = on, &[("WPN", 18, "STAGGER [on]")]),
        (|c, on| c.gimbals_locked = on, &[("WPN", 19, "GIMBAL FIXED [2 of 2]")]),
        (|c, on| c.lag_pips = on, &[("WPN", 3, "PIPPER LAG GROUP [4 of 4]")]),
        (|c, on| c.single_pips = on, &[("WPN", 3, "PIPPER LEAD EACH GUN [2 of 4]")]),
        (|c, on| c.doors_open = on, &[("SHIP", 0, "DOORS OPEN [2 of 2]")]),
        (|c, on| c.doors_locked = on, &[("SHIP", 1, "LOCKS LOCKED [2 of 2]")]),
        (|c, on| c.weapons = on, &[("SHIP", 14, "WPN PWR [hold, on]")]),
        (|c, on| c.engines = on, &[("SHIP", 13, "ENG PWR [hold, on]")]),
        (|c, on| c.shields = on, &[("SHIP", 12, "SHIELD PWR [hold, on]")]),
        (|c, on| c.all_power = on, &[("SHIP", 11, "ALL PWR [hold, on]")]),
    ];
    for (set, expected) in switches {
        let expected: Vec<_> = expected.iter().map(|&(p, slot, it)| (p, slot, it.into())).collect();
        assert_eq!(changed(&|c| set(c, Reading::Is(true))), expected);
    }
    let parts: [(Set<Deploy>, u8, [&str; 2]); 3] = [
        (|c, it| c.gear = it, 0, ["GEAR DOWN", "GEAR MOVING"]),
        (|c, it| c.wings = it, 1, ["WINGS OUT", "WINGS MOVING"]),
        (|c, it| c.vtol = it, 2, ["VTOL ON", "VTOL MOVING"]),
    ];
    for (set, slot, [there, moving]) in parts {
        let told = |it| changed(&|c| set(c, Reading::Is(it)));
        assert_eq!(told(Deploy::Deployed), [("NAV", slot, format!("{there} [2 of 2]"))]);
        assert_eq!(told(Deploy::Moving), [("NAV", slot, format!("{moving} [moving of 2]"))]);
    }
}

/// How high the cells of GEAR are filled, from the top one's edge on.
#[test]
fn the_cells_of_a_setting_are_filled_as_it_is() {
    let filled = |gear| {
        let nav = stand(sc::PG_NAV_OPS).ship(|ship| {
            ship.controls.gear = gear;
            ship.controls.wings = Reading::Unknown;
        });
        let shapes = draw(&nav.seen(), Light::Standard).shapes;
        let key = colour(Ink::Key);
        let cell = |shape: &Shape| match shape {
            Shape::Rect { x, y, h, fill: Some(it), .. }
                if *x < 40.0 && *y < 200.0 && *it == key =>
            {
                Some((*y, *y + *h))
            }
            _ => None,
        };
        shapes.iter().filter_map(cell).collect::<Vec<_>>()
    };
    let [up, down, moving] = [Deploy::Retracted, Deploy::Deployed, Deploy::Moving].map(|it| {
        let filled = filled(Reading::Is(it));
        assert_eq!(filled.len(), 1);
        filled[0]
    });
    assert!(up.1 < down.0, "{up:?} {down:?}");
    assert!(moving.0 > up.0 && moving.0 < up.1 && moving.1 > down.0 && moving.1 < down.1);
    assert!(filled(Reading::Unknown).is_empty());
}

/// The colours in which `text` is on the screen.
fn ink_of_text(shapes: &[Shape], text: &str) -> Vec<Rgb> {
    let run = |shape: &Shape| match shape {
        Shape::Text { runs, .. } if runs[0].text == text => Some(runs[0].color),
        _ => None,
    };
    shapes.iter().filter_map(run).collect()
}

/// The box in `ink` round `text`: whether there is one that is filled, and one that isn't.
fn boxes_round(shapes: &[Shape], text: &str, ink: Ink) -> [bool; 2] {
    let ink = colour(ink);
    let it = texts(shapes).into_iter().find(|it| it.text == text).unwrap();
    let round = |shape: &&Shape| {
        let [x0, y0, x1, y1] = shape_box(shape);
        x0 < it.x0 && x1 > it.x1 && y0 < it.y0 && y1 > it.y1
    };
    let round: Vec<_> = shapes.iter().filter(round).collect();
    let filled = |it: &&Shape| matches!(it, Shape::Rect { fill: Some(c), .. } if *c == ink);
    let framed = |it: &&Shape| matches!(it, Shape::Rect { line: Some((_, c)), .. } if *c == ink);
    [round.iter().any(filled), round.iter().any(framed)]
}

/// How much of the bar below `name` is filled, in percent, and in which colour.
fn bar_of(shapes: &[Shape], name: &str) -> (f32, Option<Rgb>) {
    let it = texts(shapes).into_iter().find(|it| it.text == name).unwrap();
    let rule = colour(Ink::Rule);
    let below = |y: f32| f64::from(y) > it.y1 && f64::from(y) < it.y1 + 60.0;
    let frame = shapes.iter().find_map(|shape| match shape {
        Shape::Rect { x, y, w, h, line: Some((_, c)), .. }
            if *c == rule && below(*y) && (f64::from(*x) - it.x0).abs() < 9.0 =>
        {
            Some((*x, *y, *w, *h))
        }
        _ => None,
    });
    let (x, y, w, h) = frame.unwrap_or_else(|| panic!("no bar below {name}"));
    let fill = shapes.iter().find_map(|shape| match shape {
        Shape::Rect { x: fx, y: fy, w, h: fh, fill: Some(c), .. }
            if (*fx, *fy, *fh) == (x, y, h) =>
        {
            Some((*w, *c))
        }
        _ => None,
    });
    fill.map_or((0.0, None), |(filled, c)| (filled / w * 100.0, Some(c)))
}

type Fill = fn(&mut Readouts, u8);

fn player(readouts: &mut Readouts) -> &mut Player {
    readouts.player.as_mut().unwrap()
}

/// Each gauge has the figure and the length of its own value, turns yellow and red at its
/// own limits, and then says so.
#[test]
fn each_gauge_shows_its_own_value_and_how_bad_it_is() {
    let gauges: [(PageId, &str, Fill, u8, u8); 8] = [
        (sc::PG_NAV_OPS, "H2", |r, it| r.flight.as_mut().unwrap().hydrogen_fuel = Some(it), 30, 15),
        (sc::PG_NAV_OPS, "QF", |r, it| r.flight.as_mut().unwrap().quantum_fuel = Some(it), 30, 15),
        (sc::PG_WEAPON_OPS, "SHIELDS", |r, it| r.shield_level = Some(it), 25, 0),
        (sc::PG_WEAPON_OPS, "HULL", |r, it| r.hull = Some(it), 50, 25),
        (sc::PG_PLAYER_OPS, "HEALTH", |r, it| player(r).health = Some(it), 50, 25),
        (sc::PG_PLAYER_OPS, "O2", |r, it| player(r).oxygen = Some(it), 50, 25),
        (sc::PG_PLAYER_OPS, "FOOD", |r, it| player(r).food = Some(it), 25, 10),
        (sc::PG_PLAYER_OPS, "WATER", |r, it| player(r).water = Some(it), 25, 10),
    ];
    for (page, name, _, _, _) in gauges {
        let fill = gauges.iter().find(|it| it.1 == name).unwrap();
        for percent in [99, fill.3 + 1, fill.3, fill.4 + 1, fill.4, 0] {
            let stand = stand(page).ship(|ship| {
                // All the others are full.
                for (_, _, set, _, _) in gauges {
                    set(&mut ship.readouts, 100);
                }
                fill.2(&mut ship.readouts, percent);
            });
            let shapes = draw(&stand.seen(), Light::Standard).shapes;
            let case = format!("{name} {percent}");
            let (named, ink) = match percent {
                it if it <= fill.4 => (Ink::Black, Ink::Warning),
                it if it <= fill.3 => (Ink::Caution, Ink::Caution),
                _ => (Ink::Dim, Ink::Data),
            };
            assert_eq!(ink_of_text(&shapes, name)[0], colour(named), "{case}");
            let round = boxes_round(&shapes, name, ink);
            assert_eq!(round, [named == Ink::Black, named == Ink::Caution], "{case}");
            assert!(ink_of_text(&shapes, &percent.to_string()).contains(&colour(ink)), "{case}");
            let (filled, bar) = bar_of(&shapes, name);
            // A little is there down to the last percent.
            assert!((filled - f32::from(percent)).abs() < 2.0, "{case}: {filled}");
            assert_eq!(bar, (percent > 0).then_some(colour(ink)), "{case}");
            let low = ["LOW", "CRITICAL", "DOWN"].iter().any(|word| says(&stand, word));
            assert_eq!(low, percent <= fill.3, "{case}");
        }
    }
}

/// The game says when the boost is low.
#[test]
fn boost_is_low_when_the_game_says_so() {
    for (low, ink) in [(true, Ink::Caution), (false, Ink::Dim)] {
        let stand = stand(sc::PG_NAV_OPS).ship(|ship| {
            let flight = ship.readouts.flight.as_mut().unwrap();
            flight.boost = Some(Boost { reserve: 40, low });
            (flight.hydrogen_fuel, flight.quantum_fuel) = (Some(90), Some(90));
        });
        let shapes = draw(&stand.seen(), Light::Standard).shapes;
        assert_eq!(ink_of_text(&shapes, "BOOST"), [colour(ink)]);
        assert_eq!(says(&stand, "LOW"), low);
    }
}

/// SHIP says it at the figure: yellow in a frame or beside its name, and black on red.
#[test]
fn ship_shows_how_bad_each_shield_and_the_hull_are() {
    let ship = |shields: [u8; 4], hull| {
        let stand = stand(sc::PG_SHIP_OPS).ship(|ship| {
            (ship.readouts.shield_faces, ship.readouts.hull) = (shields.into(), Some(hull));
        });
        draw(&stand.seen(), Light::Standard).shapes
    };
    for side in 0..4 {
        for (percent, ink, round) in [
            (26, Ink::Data, [false, false]),
            (25, Ink::Caution, [false, true]),
            (0, Ink::Black, [true, false]),
        ] {
            let mut shields = [99; 4];
            shields[side] = percent;
            let shapes = ship(shields, 100);
            let text = percent.to_string();
            assert_eq!(ink_of_text(&shapes, &text), [colour(ink)], "{side} {percent}");
            let line = if percent == 0 { Ink::Warning } else { Ink::Caution };
            assert_eq!(boxes_round(&shapes, &text, line), round, "{side} {percent}");
        }
    }
    for (hull, name, named, ink) in [
        (51, "HULL", Ink::Dim, Ink::Data),
        (50, "HULL LOW", Ink::Caution, Ink::Caution),
        (25, "HULL LOW", Ink::Warning, Ink::Black),
    ] {
        let shapes = ship([99; 4], hull);
        assert_eq!(ink_of_text(&shapes, name), [colour(named)]);
        assert_eq!(ink_of_text(&shapes, &hull.to_string()), [colour(ink)]);
        let filled = boxes_round(&shapes, &hull.to_string(), Ink::Warning)[0];
        assert_eq!(filled, hull == 25);
    }
    // Each part of the ring is as long as its shield is strong, from 80 degrees on.
    let wide = |percent| {
        let shapes = ship([percent, 99, 99, 99], 100);
        let arc = shapes.iter().find(|shape| match shape {
            Shape::Path { line: Some(line), .. } => line.width == 22.0,
            _ => false,
        });
        let [x0, _, x1, _] = shape_box(arc.unwrap());
        x1 - x0
    };
    let [full, half, tenth] = [100, 50, 10].map(wide);
    assert!(half > full * 0.45 && half < full * 0.7, "{full} {half}");
    assert!(tenth < full * 0.35, "{full} {tenth}");
}

#[test]
fn air_that_kills_is_marked() {
    for (breathable, word, ink) in [(true, "SAFE", Ink::Data), (false, "UNSAFE", Ink::Caution)] {
        let stand = stand(sc::PG_PLAYER_OPS)
            .ship(|ship| player(&mut ship.readouts).breathable = Some(breathable));
        let shapes = draw(&stand.seen(), Light::Standard).shapes;
        assert_eq!(ink_of_text(&shapes, word), [colour(ink)]);
        assert_eq!(boxes_round(&shapes, word, Ink::Caution), [false, !breathable]);
    }
}
