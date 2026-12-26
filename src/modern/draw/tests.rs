use std::time::Duration;

use super::*;
use crate::actions;
use crate::buttons::{ButtonKind, Face, GameAction, GameOutput, Press};
use crate::f16::{PageId, slots};
use crate::modern::alerts::cause;
use crate::modern::look::*;
use crate::ship::{ALERTS, SeatMode, ShipState, Warning};
use crate::stand::Stand;
use crate::telemetry::Outcome;

mod cases;
mod faults;
pub(crate) mod kept;
mod said;
mod states;

use cases::{PAGES, every_case};
use faults::{Text, faults, line_meets, shape_box, texts};

fn stand(page: PageId) -> Stand {
    Stand::new(page, SeatMode::Flight)
}

/// Every text on the screen of `stand`.
fn said(stand: &Stand) -> Vec<Text> {
    texts(&draw(&stand.seen(), Light::Standard).shapes)
}

fn says(stand: &Stand, text: &str) -> bool {
    said(stand).iter().any(|it| it.text == text)
}

#[test]
fn every_page_draws_with_and_without_data() {
    for page in PAGES {
        for ship in [None, Some(ShipState::default())] {
            let stand = stand(page).ship(|it| *it = ship.unwrap_or(it.clone()));
            assert!(stand.seen().buttons.is_some(), "{page:?}");
            draw(&stand.seen(), Light::Standard);
        }
    }
}

#[test]
fn each_light_looks_different() {
    let stand = stand(sc::PG_NAV_OPS);
    let [night, standard, day] =
        [Light::Night, Light::Standard, Light::Day].map(|light| draw(&stand.seen(), light));
    assert!(night != standard && standard != day && day != night);
}

#[test]
fn the_same_state_is_drawn_the_same_every_time() {
    for page in PAGES {
        let once = || draw(&stand(page).seen(), Light::Standard);
        assert_eq!(once(), once(), "{page:?}");
    }
}

/// Whether a press of the button at `slot` does anything, by what the app does with it.
fn acts(stand: &Stand, slot: u8) -> bool {
    let seen = stand.seen();
    let does = |face: Face| face.action.is_some() || face.goes_to.is_some();
    let Some(button) = seen.buttons.and_then(|page| page.get(slot)) else { return false };
    match button {
        ButtonKind::Static { .. } => false,
        ButtonKind::Live(face) => face(&seen.ship.controls).is_some_and(does),
        ButtonKind::LiveOrTrade(face, key) => match face(&seen.ship.controls) {
            Some(face) => does(face),
            None => seen.trade.works(*key),
        },
        ButtonKind::Trade(key) => seen.trade.works(*key),
        ButtonKind::Format(key) => seen.formats.face(*key, seen.can_swap()).is_some(),
        ButtonKind::Design => seen.design_key,
        _ => true,
    }
}

#[test]
fn the_buttons_with_a_legend_are_those_that_do_something() {
    let mut seen = 0;
    every_case(|name, stand| {
        seen += 1;
        let legends = screen(&stand.seen(), Light::Standard).legends;
        for slot in 0..20 {
            assert_eq!(legends.contains_key(&slot), acts(stand, slot), "{name}, slot {slot}");
        }
    });
    assert!(seen > 1000, "{seen}");
}

#[test]
fn a_legend_stays_where_it_is_during_a_hold() {
    let legends = |stand: &Stand| screen(&stand.seen(), Light::Standard).legends;
    let before = legends(&stand(sc::PG_SHIP_OPS));
    let held = stand(sc::PG_SHIP_OPS).hold(4, actions::SELF_DESTRUCT, Duration::from_millis(500));
    assert_eq!(legends(&held), before);
}

#[test]
fn the_page_for_binding_names_the_numbers_that_it_sends() {
    let stand = stand(sc::PG_BINDS);
    let legends = screen(&stand.seen(), Light::Standard).legends;
    let sent = slots(stand.seen().buttons.unwrap(), &stand.ship.controls).outputs;
    assert!(sent.len() > 10);
    for (slot, output) in sent {
        let GameOutput::VJoy(number) = output else { panic!("{output:?} at {slot}") };
        let says = legends[&slot].told();
        assert_eq!(says.split(' ').next(), Some(&*number.to_string()), "slot {slot}: {says}");
    }
}

/// No word on another one, on the line of a box or outside the glass.
#[test]
fn every_text_has_its_own_room() {
    let mut found = Vec::new();
    every_case(|name, stand| {
        for fault in faults(&draw(&stand.seen(), Light::Standard).shapes) {
            if !found.iter().any(|(it, _)| *it == fault) {
                found.push((fault, name.to_string()));
            }
        }
    });
    let show = found.iter().take(40).map(|(fault, name)| format!("\n{fault}   [{name}]"));
    assert!(found.is_empty(), "{} faults{}", found.len(), show.collect::<String>());
}

/// The frame of a button that is down meets nothing in the centre and no other legend.
#[test]
fn the_frame_of_a_button_that_is_down_has_its_own_room() {
    // A mark, a rail or an arrow that belongs to the buttons.
    let at_bezel = |[x0, y0, x1, y1]: [f64; 4]| x1 < 56.0 || x0 > 712.0 || y1 < 34.0 || y0 > 734.0;
    let mut frames = 0;
    every_case(|name, stand| {
        if stand.held.is_held(0, stand.page) || stand.held.prompt.is_some() {
            return;
        }
        let up = draw(&stand.seen(), Light::Standard).shapes;
        for slot in screen(&stand.seen(), Light::Standard).legends.into_keys() {
            let mut held = crate::input::Held::default();
            held.scan = stand.held.scan;
            held.press(slot, stand.page, false);
            let seen = stand.seen();
            let down = draw(&Seen { held: &held, ..seen }, Light::Standard).shapes;
            // On the test page the centre changes too.
            if stand.page == CurrentPage::Registered(PageId::TEST) {
                continue;
            }
            let new: Vec<_> = down.iter().filter(|it| !up.contains(it)).collect();
            assert!(new.len() == 1, "{name}, slot {slot}: {new:?}");
            frames += 1;
            for other in up.iter().filter(|it| !at_bezel(shape_box(it))) {
                assert!(!line_meets(new[0], other, 0.0), "{name}, slot {slot}: {other:?}");
            }
        }
    });
    assert!(frames > 10_000, "{frames}");
}

/// The alerts and everything else, which are drawn before them.
fn with_alerts_apart(stand: &Stand) -> [Vec<crate::canvas::Shape>; 2] {
    let mut page = draw(&stand.seen(), Light::Standard).shapes;
    // Each is a box and two words.
    let alerts = page.split_off(page.len() - 3 * stand.ship.readouts.alerts().len());
    [page, alerts]
}

#[test]
fn nothing_else_enters_the_row_of_the_alerts() {
    every_case(|name, stand| {
        let [page, alerts] = with_alerts_apart(stand);
        for shape in &page {
            let [x0, y0, x1, y1] = shape_box(shape);
            let apart = x1 < ALERT_X - 3.5
                || x0 > ALERT_END + 3.5
                || y1 < ALERT_Y - 3.5
                || y0 > ALERT_FOOT + 3.5;
            assert!(apart, "{name}: {shape:?}");
        }
        for shape in &alerts {
            let [x0, y0, x1, y1] = shape_box(shape);
            let inside = x0 >= ALERT_X && x1 <= ALERT_END && y0 >= ALERT_Y && y1 <= ALERT_FOOT;
            assert!(inside, "{name}: {shape:?}");
        }
    });
}

#[test]
fn an_alert_comes_and_goes_without_moving_anything() {
    for page in PAGES {
        let lit = |on: bool| {
            stand(page).ship(|ship| {
                for (name, warning) in &mut ship.readouts.warnings {
                    if ["PROX", "MISL", "HIT"].contains(name) {
                        *warning = if on { Warning::Major } else { Warning::Nominal };
                    }
                }
            })
        };
        let [with, alerts] = with_alerts_apart(&lit(true));
        let [without, none] = with_alerts_apart(&lit(false));
        assert_eq!((alerts.len(), none.len()), (9, 0));
        assert_eq!(with, without, "{page:?}");
    }
}

#[test]
fn each_alert_has_its_place_and_says_what_it_means() {
    use Warning::*;
    for (place, name) in ALERTS.into_iter().enumerate() {
        for warning in [Minor, MinorFlashing, Major, MajorFlashing] {
            let mut g = Pen::new(Light::Standard);
            let mut readouts = ShipState::default().readouts;
            // The one for fuel comes from the gauges, and this shows them all the same.
            readouts.warnings = vec![(name, warning)];
            alerts(&mut g, &readouts);
            if name == "FUEL" || readouts.alerts().is_empty() {
                continue;
            }
            let texts = texts(&g.finish().shapes);
            let middle = ALERT_X + place as f64 * (ALERT_W + ALERT_GAP) + ALERT_W / 2.0;
            let words: Vec<_> = texts.iter().map(|it| it.text.as_str()).collect();
            assert_eq!(words, [name, cause(name, warning)]);
            assert!(!words[1].is_empty() && words[1] != words[0], "{name} {warning:?}");
            assert!(texts.iter().all(|it| ((it.x0 + it.x1) / 2.0 - middle).abs() < 0.1));
        }
    }
}

#[test]
fn a_gauge_that_is_low_and_the_alert_say_the_same() {
    for (tank, from) in [("H2", 160.0), ("QF", 316.0)] {
        for percent in 0..=100 {
            let stand = stand(sc::PG_NAV_OPS).ship(|ship| {
                let flight = ship.readouts.flight.as_mut().unwrap();
                let (low, fine) = (Some(percent), Some(88));
                let hydrogen = tank == "H2";
                flight.hydrogen_fuel = if hydrogen { low } else { fine };
                flight.quantum_fuel = if hydrogen { fine } else { low };
            });
            let words = said(&stand);
            let is_word = |it: &&Text| ["LOW", "CRITICAL"].contains(&it.text.as_str());
            let word = |gauge: bool| {
                let at = |it: &&Text| (it.y1 < ALERT_Y) == gauge;
                words.iter().filter(is_word).find(at)
            };
            let [gauge, alert] = [word(true), word(false)];
            assert_eq!(gauge.map(|it| &it.text), alert.map(|it| &it.text), "{tank} {percent}");
            assert!(gauge.is_none_or(|it| it.x0 > from && it.x1 < from + 140.0));
            assert_eq!(gauge.is_some(), percent <= 30);
        }
    }
}

/// A figure that counts stays where it is, and so does everything round it, until it
/// becomes a worry.
#[test]
fn a_figure_that_changes_moves_nothing() {
    for page in [sc::PG_SHIP_OPS, sc::PG_WEAPON_OPS, sc::PG_PLAYER_OPS] {
        let mut stand = stand(page);
        let mut places = |percent: u8| {
            let readouts = &mut stand.ship.readouts;
            (readouts.hull, readouts.shield_level) = (Some(percent), Some(percent));
            readouts.shield_faces.fill(percent);
            let player = readouts.player.as_mut().unwrap();
            for it in [&mut player.health, &mut player.oxygen, &mut player.food, &mut player.water]
            {
                *it = Some(percent);
            }
            let shapes = draw(&stand.seen(), Light::Standard).shapes;
            let place = |shape: &crate::canvas::Shape| match shape {
                crate::canvas::Shape::Text { x, base, align, runs } => {
                    Some((*x, *base, *align, runs[0].size))
                }
                _ => None,
            };
            shapes.iter().filter_map(place).collect::<Vec<_>>()
        };
        for calm in [51..=100, 26..=50] {
            let first = places(*calm.start());
            for percent in calm {
                assert_eq!(places(percent), first, "{page:?} at {percent}");
            }
        }
    }
}

/// Every hold there is, with the page and the button that begins it.
fn holds() -> Vec<(PageId, u8, GameAction)> {
    let mut holds = Vec::new();
    for page in PAGES {
        let stand = Stand::new(page, SeatMode::Mining);
        let outputs = slots(stand.seen().buttons.unwrap(), &stand.ship.controls).outputs;
        let mut slots: Vec<_> = outputs.into_iter().collect();
        slots.sort_by_key(|(slot, _)| *slot);
        for (slot, output) in slots {
            if let GameOutput::Action(action) = output
                && matches!(action.press, Press::Confirm { .. })
            {
                holds.push((page, slot, action));
            }
        }
    }
    holds
}

const RESULTS: [&str; 5] = ["SENT", "NOT SENT", "NO ANSWER", "CANCELLED", "STAND BY"];

/// Which of the results is on the screen.
fn result(stand: &Stand) -> Option<&'static str> {
    RESULTS.into_iter().find(|result| says(stand, result))
}

#[test]
fn every_hold_says_what_it_is_and_what_letting_go_does() {
    let ms = Duration::from_millis;
    let holds = holds();
    assert_eq!(holds.len(), 9, "{holds:?}");
    for (page, slot, action) in holds {
        let Press::Confirm { tap, .. } = action.press else { unreachable!() };
        // Only a short press turns something on.
        let held = if tap.is_some() { ms(200) } else { ms(600) };
        let mut stand = Stand::new(page, SeatMode::Mining).hold(slot, action, held);
        let words = said(&stand);
        // The name of the action is for the game, not for the player.
        assert!(words.iter().all(|it| !it.text.contains(action.name)), "{action:?}");
        assert!(says(&stand, "KEEP HOLDING"), "{action:?}");
        assert_eq!(says(&stand, "LET GO TO CANCEL"), tap.is_none(), "{action:?}");
        let on = says(&stand, "LET GO TO TURN ON") || says(&stand, "LET GO TO TURN ALL ON");
        assert_eq!(on, tap.is_some(), "{action:?}");
        assert_eq!(result(&stand), None);
        for _ in ["with everything known", "with nothing known"] {
            let shapes = draw(&stand.seen(), Light::Standard).shapes;
            assert_eq!(faults(&shapes), [""; 0], "{action:?}");
            stand.ship.controls = Default::default();
        }
    }
}

#[test]
fn a_hold_is_only_said_to_be_sent_when_it_was() {
    let ms = Duration::from_millis;
    for (page, slot, action) in holds() {
        let held = |time| Stand::new(page, SeatMode::Mining).hold(slot, action, time);
        assert_eq!(result(&held(ms(1_700))), Some("STAND BY"), "{action:?}");
        for (outcome, says_it) in [
            (Outcome::Accepted, "SENT"),
            (Outcome::NotConnected, "NOT SENT"),
            (Outcome::TooSoon, "NOT SENT"),
            (Outcome::Refused, "NOT SENT"),
            (Outcome::NoAnswer, "NO ANSWER"),
        ] {
            let stand = held(ms(1_700)).ended(outcome, ms(200));
            assert_eq!(result(&stand), Some(says_it), "{action:?}");
            assert!(!says(&stand, "KEEP HOLDING"));
            assert_eq!(faults(&draw(&stand.seen(), Light::Standard).shapes), [""; 0]);
        }
        // Letting go of a power switch sends something else, and what came of that isn't
        // known, so nothing is said.
        let Press::Confirm { tap, .. } = action.press else { unreachable!() };
        let let_go = held(ms(400)).ended(Outcome::Cancelled, ms(200));
        let cancelled = tap.is_none().then_some("CANCELLED");
        assert_eq!(result(&let_go), cancelled, "{action:?}");
        assert_eq!(says(&let_go, "NOTHING WAS SENT"), tap.is_none());
        assert_eq!(result(&held(ms(400)).ended(Outcome::Cancelled, ms(1_500))), None);
    }
}

#[test]
fn a_scan_says_how_long_it_still_runs() {
    let after = |ms| {
        let stand = Stand::new(sc::PG_UTIL_OPS, SeatMode::Scan).scan(Duration::from_millis(ms));
        said(&stand).into_iter().find(|it| it.text.ends_with(" SEC")).map(|it| it.text)
    };
    assert_eq!(after(0).as_deref(), Some("5 SEC"));
    assert_eq!(after(4_500).as_deref(), Some("1 SEC"));
    assert_eq!(after(5_000), None);
}
