use std::time::Duration;

use bevy::prelude::*;

use super::centre::{ALERT_WIDTH, ALERTS_GAP, ALERTS_TOP};
use super::layout::{Horizontal, Vertical, slot_position};
use super::pen::{BLACK, CHAR, INSIDE, LINE, text_width};
use super::settings::{ColorClass, MfdSettings};
use crate::buttons::{ButtonKind, Face, GameAction, GameOutput};
use crate::canvas::{Canvas, Picture, Rgb, Seg, Shape};
use crate::design::{Design, Designs, draw_pictures};
use crate::f16::formats::{FormatKey, Formats};
use crate::f16::star_citizen::*;
use crate::f16::{self, CurrentPage, InitPage, Page, PageId, PageRegistry};
use crate::input::{BoundJoystick, MfdInput};
use crate::mfd_window::MfdWindow;
use crate::ship::{ALERTS, Controls, Flight, Reading, SeatMode, Warning};
use crate::telemetry::{ConfirmResult, Outcome, Ship, TelemetryHandle};
use crate::trade::tests::offers;
use crate::trade::{Panel, Trade};
use crate::winwing::SentAction;

mod kept;

/// One line of text on a picture.
#[derive(Debug, Clone, PartialEq)]
struct Text {
    text: String,
    x: f32,
    base: f32,
    color: Rgb,
}

fn written(picture: &Picture) -> Vec<Text> {
    let text = |shape: &Shape| match shape {
        Shape::Text { x, base, runs, .. } => {
            let run = &runs[0];
            Some(Text { text: run.text.clone(), x: *x, base: *base, color: run.color })
        }
        _ => None,
    };
    picture.shapes.iter().filter_map(text).collect()
}

/// The fill and the line of each box that goes round all from `left` to `right` at the
/// height `y`, but for the frame of the page.
fn around(picture: &Picture, [left, right]: [f32; 2], y: f32) -> Vec<(Option<Rgb>, Option<Rgb>)> {
    let rect = |shape: &Shape| match shape {
        Shape::Rect { x, y: top, w, h, fill, line, .. } => {
            let inside = *x <= left && right <= x + w && *top < y && y < top + h;
            inside.then_some((*fill, line.map(|(_, color)| color)))
        }
        _ => None,
    };
    picture.shapes.iter().skip(1).filter_map(rect).collect()
}

/// The boxes round a text.
fn round_text(picture: &Picture, text: &Text) -> Vec<(Option<Rgb>, Option<Rgb>)> {
    around(picture, [text.x, text.x + text_width(&text.text)], text.base - 1.0)
}

/// What stands where the label at `slot` has to be.
#[derive(Debug, Clone, PartialEq)]
struct Label {
    text: String,
    lit: bool,
    outlined: bool,
}

/// Its lines are joined, and an arrow is the letter for it.
fn label(picture: &Picture, slot: u8) -> Option<Label> {
    let pos = slot_position(slot);
    let (x, y) = (INSIDE + pos.x, INSIDE + pos.y);
    let made = |text: String, boxes: Vec<(Option<Rgb>, Option<Rgb>)>| Label {
        text,
        lit: boxes.iter().any(|(fill, _)| fill.is_some()),
        outlined: boxes.iter().any(|(_, line)| line.is_some()),
    };
    let all = written(picture);
    for count in [2, 1] {
        let high = count as f32 * LINE;
        // There is a border, and room of 5 above and below and of 7 at the sides.
        let top = match (pos.anchor.vertical, pos.anchor.horizontal) {
            (Vertical::Top, _) => y + 5.0,
            (_, Horizontal::Center) => y - 2.0 - 5.0 - high.ceil(),
            // Beside the screen, its middle is level with that of one line.
            _ => y - 2.0 - 5.0 - LINE / 2.0 - high / 2.0,
        };
        let line = |i: usize| {
            let base = top + 22.72 + LINE * i as f32;
            all.iter().find(|text| {
                let end = text.x + text.text.chars().count() as f32 * CHAR;
                let off = match pos.anchor.horizontal {
                    Horizontal::Left => text.x - (x + 8.0),
                    Horizontal::Right => end - (x - 2.0 - 8.0),
                    Horizontal::Center => (text.x + end) / 2.0 - x,
                };
                off.abs() <= 1.0 && (text.base - base).abs() <= 1.0
            })
        };
        let lines: Vec<&Text> = (0..count).filter_map(line).collect();
        if lines.len() < count {
            continue;
        }
        let words: Vec<_> = lines.iter().map(|text| text.text.as_str()).collect();
        let label = made(words.join("\n"), round_text(picture, lines[0]));
        assert_eq!(lines[0].color == BLACK, label.lit, "{label:?}");
        return Some(label);
    }
    let arrow = |shape: &Shape| {
        let Shape::Symbol { d, .. } = shape else { return None };
        let [Seg::Move(px, point), Seg::Line(_, base), ..] = d[..] else { return None };
        let there = (px - x).abs() < 30.0 && (point - (y - 21.0)).abs() < 25.0;
        let text = if point < base { "▲" } else { "▼" };
        there.then(|| made(text.into(), around(picture, [px, px], point)))
    };
    picture.shapes.iter().find_map(arrow)
}

fn shown(app: &mut App, window: Entity, slot: u8) -> Option<(String, bool)> {
    label(&picture(app, window), slot).map(|label| (label.text, label.lit))
}

/// Everything written on the screen of one window, line by line. The labels are there as
/// a whole too.
fn texts(app: &mut App, window: Entity) -> Vec<String> {
    let picture = picture(app, window);
    let lines = written(&picture).into_iter().map(|text| text.text);
    let labels = (0..20).filter_map(|slot| label(&picture, slot)).map(|label| label.text);
    lines.chain(labels).collect()
}

fn picture(app: &mut App, window: Entity) -> Picture {
    app.update();
    app.world().get::<Canvas>(window).unwrap().0.clone()
}

/// The pages of `registry` on one window, and the MFD that drives it.
fn app_with(registry: PageRegistry, page: PageId) -> (App, Entity) {
    let mut app = App::new();
    app.insert_resource(registry)
        .init_resource::<Ship>()
        .init_resource::<Design>()
        .init_resource::<Designs>()
        .init_resource::<crate::uex::UexData>()
        .init_resource::<Time<Real>>()
        .init_resource::<crate::input::ClaimedJoysticks>()
        .add_event::<MfdInput>()
        .add_event::<ConfirmResult>()
        .add_event::<AppExit>()
        .add_systems(
            Update,
            (
                crate::input::update_prompts,
                crate::input::handle_mfd_input,
                crate::trade::fill_lists,
                draw_pictures,
            )
                .chain(),
        );
    let window = add_mfd(&mut app, page);
    (app, window)
}

/// The real pages.
fn game(page: PageId) -> (App, Entity) {
    let mut registry = PageRegistry::default();
    f16::builtin::register_all(&mut registry);
    app_with(registry, page)
}

fn add_mfd(app: &mut App, page: PageId) -> Entity {
    let gamepad = app.world_mut().spawn(Name::new("mfd")).id();
    let window = MfdWindow { index: 1 };
    let bound = BoundJoystick { gamepad, name: "mfd".into() };
    let page = CurrentPage::Registered(page);
    let of_window = (window, page, InitPage(Page::new()), Formats::default(), bound);
    app.world_mut().spawn(of_window).id()
}

fn at_time(app: &mut App, millis: u64) {
    let mut time = Time::<Real>::default();
    time.advance_to(Duration::ZERO);
    time.advance_to(Duration::from_millis(millis));
    app.insert_resource(time);
}

fn ship(app: &mut App) -> Mut<'_, Ship> {
    app.world_mut().resource_mut::<Ship>()
}

fn set_fuel(app: &mut App, percent: u8) {
    let flight = Flight { hydrogen_fuel: Some(percent), ..Default::default() };
    ship(app).0.readouts.flight = Some(flight);
}

fn color(class: ColorClass) -> Rgb {
    MfdSettings::default().color(class)
}

#[test]
fn a_live_button_is_redrawn_when_the_ship_changes() {
    const PAGE: PageId = PageId("test_page");
    let live = ButtonKind::Live(|c| {
        let on = match c.lights {
            Reading::Is(on) => on,
            _ => return None,
        };
        let action = Some(GameAction::tap("v_lights"));
        Some(Face { label: "LIGHTS".into(), highlighted: on, action, goes_to: None, caption: None })
    });
    let mut registry = PageRegistry::default();
    let format = ButtonKind::Format(FormatKey::Slot(1));
    registry.register(PAGE, Page::new().with(3, live).with(7, format));
    let (mut app, window) = app_with(registry, PAGE);

    assert_eq!(shown(&mut app, window, 3), None);
    assert_eq!(shown(&mut app, window, 7), Some(("WPN".into(), false)));
    for on in [true, false] {
        ship(&mut app).0.controls.lights = Reading::Is(on);
        assert_eq!(shown(&mut app, window, 3), Some(("LIGHTS".into(), on)));
    }
    let formats = &mut *app.world_mut().get_mut::<Formats>(window).unwrap();
    formats.press(FormatKey::Slot(1), CurrentPage::Registered(PAGE));
    assert_eq!(shown(&mut app, window, 7), Some(("WPN".into(), true)));
}

/// A design draws in every frame, but nothing is painted for a picture like the last one.
#[test]
fn a_page_that_stays_as_it_is_is_not_a_change() {
    #[derive(Resource, Default)]
    struct Changes(usize);
    for page in [PageId::SYS, PG_ROOT, PG_NAV_OPS, PG_SHIP_OPS, PG_COMMODITY] {
        let (mut app, _) = game(page);
        app.init_resource::<Changes>().add_systems(
            Last,
            |canvases: Query<(), Changed<Canvas>>, mut changes: ResMut<Changes>| {
                changes.0 += canvases.iter().count();
            },
        );
        ship(&mut app).0 = crate::samples::ship(SeatMode::Flight);
        app.insert_resource(crate::samples::prices());
        for millis in 0..1_000 {
            at_time(&mut app, millis * 7);
            ship(&mut app).set_changed();
            app.update();
        }
        assert_eq!(app.world().resource::<Changes>().0, 1, "{page:?}");
    }
}

#[test]
fn the_design_key_shows_only_when_there_is_a_choice() {
    let (mut app, window) = game(PageId::SYS);
    app.insert_resource(Designs::of(&[Design::Classic]));
    assert_eq!(shown(&mut app, window, Design::SLOT), None);
    app.insert_resource(Designs::of(crate::design::tests::ALL_READY));
    let label = "DESIGN\nCLASSIC".to_string();
    assert_eq!(shown(&mut app, window, Design::SLOT), Some((label, false)));
}

/// The fill, the line and the letters of a warning light.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    fill: Option<Rgb>,
    border: Option<Rgb>,
    text: Rgb,
}

fn light(picture: &Picture, name: &str) -> Look {
    let all = written(picture);
    let text = all.iter().find(|text| text.text == name).unwrap();
    let boxes = round_text(picture, text);
    assert!(boxes.len() <= 1, "{boxes:?}");
    let (fill, border) = boxes.first().copied().unwrap_or_default();
    Look { fill, border, text: text.color }
}

/// The alerts lie between the lowest line that can be next to them and the
/// format row, and tell their severity by colour.
#[test]
fn alerts_have_a_place_and_a_colour_of_their_own() {
    let format_row = INSIDE + slot_position(5).y - LINE - 10.0;
    assert!(ALERTS_TOP + 32.0 <= format_row, "{format_row}");
    let places = ALERTS.len() as f32;
    let right = (728.0 + places * ALERT_WIDTH + (places - 1.0) * ALERTS_GAP) / 2.0;
    // ALL HEADS, with the padding and the border of a button.
    let last_button = slot_position(9).x - 5.0 * CHAR / 2.0 - 8.0;
    assert!(right <= last_button, "{right} {last_button}");

    let (mut app, window) = game(PG_NAV_OPS);
    let mut look = |warning| {
        ship(&mut app).0.readouts.warnings = vec![("MISL", warning)];
        light(&picture(&mut app, window), "MISL")
    };
    let (red, yellow) = (color(ColorClass::Negative), color(ColorClass::Highlight));
    let major = Look { fill: Some(red), border: Some(red), text: BLACK };
    assert_eq!(look(Warning::Major), major);
    assert_eq!(look(Warning::Minor), Look { fill: None, border: Some(yellow), text: yellow });
}

/// Only the lights that the game flashes do, and their names stay readable. They flash
/// twice a second by themselves, all in step, whenever they came on.
#[test]
fn a_launched_missile_flashes_and_a_lock_does_not() {
    let (mut app, window) = game(PG_NAV_OPS);
    let mut looks = |warning, times: &[u64]| -> Vec<Look> {
        ship(&mut app).0.readouts.warnings = vec![("MISL", warning)];
        let look = |millis: &u64| {
            at_time(&mut app, *millis);
            light(&picture(&mut app, window), "MISL")
        };
        times.iter().map(look).collect()
    };
    let (red, yellow) = (color(ColorClass::Negative), color(ColorClass::Highlight));
    let filled = Look { fill: Some(red), border: Some(red), text: BLACK };
    let outlined = Look { fill: None, border: Some(red), text: red };
    // The clock of a picture goes on in steps of a thirtieth of a second.
    let times = [0, 240, 270, 490, 510, 770];
    let flashing = [filled, filled, outlined, outlined, filled, outlined];
    assert_eq!(looks(Warning::MajorFlashing, &times), flashing);
    assert_eq!(looks(Warning::Major, &[0, 270]), [filled; 2]);
    let minor = Look { fill: None, border: Some(yellow), text: yellow };
    let unlit = Look { border: None, ..minor };
    assert_eq!(looks(Warning::MinorFlashing, &[0, 270]), [minor, unlit]);
    assert_eq!(looks(Warning::Minor, &[0, 270]), [minor; 2]);
}

#[test]
fn a_pair_that_changes_with_the_mode_is_captioned_only_then() {
    let (mut app, window) = game(PG_UTIL_OPS);
    let mut captioned = |mode| {
        ship(&mut app).0.controls.seat_mode = Some(mode);
        let shown = texts(&mut app, window);
        ["FOCUS", "SPACE"].map(|caption| shown.contains(&caption.to_string()))
    };
    assert_eq!(captioned(SeatMode::Scan), [true, false]);
    assert_eq!(captioned(SeatMode::Mining), [false, false]);
    assert_eq!(captioned(SeatMode::Salvage), [false, true]);
}

/// Pages that show nothing else of the ship get them too.
#[test]
fn a_missile_warning_comes_and_goes_on_every_page() {
    for page in [PG_WEAPON_OPS, PG_COMMODITY, PG_BINDS, PG_ROOT, PageId::SYS] {
        let (mut app, window) = game(page);
        let mut warned = |state| {
            ship(&mut app).0.readouts.warnings = vec![("THR", Warning::Major), ("MISL", state)];
            let shown = texts(&mut app, window);
            assert!(!shown.contains(&"THR".to_string()), "only urgent ones");
            shown.contains(&"MISL".to_string())
        };
        assert!(!warned(Warning::Nominal), "{page:?}");
        assert!(warned(Warning::Major), "{page:?}");
        assert!(!warned(Warning::Nominal), "{page:?}");

        let mut fuel_warned = |percent| {
            set_fuel(&mut app, percent);
            texts(&mut app, window).contains(&"FUEL".to_string())
        };
        assert!(!fuel_warned(31), "{page:?}");
        assert!(fuel_warned(30), "{page:?}");
        assert!(!fuel_warned(31), "{page:?}");
    }
}

/// Low fuel can stay on for long, so it may not hide the end of a list.
#[test]
fn a_list_ends_above_the_alerts() {
    let (mut app, window) = game(PG_COMMODITY);
    app.insert_resource(gold());
    set_fuel(&mut app, 10);
    let all = written(&picture(&mut app, window));
    let line = |words| all.iter().find(|text| text.text == words).unwrap();
    // 7 is what hangs below the line that letters stand on.
    let (end, light) = (line("PG 1/1").base + 7.0, line("FUEL").base - 23.0);
    assert!(end <= ALERTS_TOP && ALERTS_TOP < light, "{end} {light}");
}

#[test]
fn the_weapon_page_draws_the_radar_light() {
    let (mut app, window) = game(PG_WEAPON_OPS);
    assert!(!texts(&mut app, window).contains(&"RADR".to_string()));
    ship(&mut app).0.readouts.warnings = vec![(crate::ship::RADAR, Warning::Nominal)];
    assert!(texts(&mut app, window).contains(&"RADR".to_string()));
}

/// A light that comes on next to another doesn't push it aside.
#[test]
fn every_alert_keeps_its_place() {
    let (mut app, window) = game(PG_NAV_OPS);
    let mut place = |name: &str, lit: &[&'static str]| {
        set_fuel(&mut app, if lit.contains(&"FUEL") { 10 } else { 100 });
        ship(&mut app).0.readouts.warnings =
            lit.iter().map(|name| (*name, Warning::Major)).collect();
        let all = written(&picture(&mut app, window));
        let text = all.iter().find(|text| text.text == name).unwrap();
        // Its middle, counted in places from the first.
        let middle = text.x + text_width(name) / 2.0;
        (middle - 187.0) / (ALERT_WIDTH + ALERTS_GAP)
    };
    for (i, name) in ALERTS.into_iter().enumerate() {
        let alone = place(name, &[name]);
        assert_eq!(alone.floor(), i as f32, "{name}");
        assert_eq!(place(name, &ALERTS), alone, "{name}");
    }
}

/// The place that is furthest from `middle`, seen from there.
fn tip(d: &[Seg], middle: Vec2) -> Vec2 {
    let place = |seg: &Seg| match seg {
        Seg::Move(x, y) | Seg::Line(x, y) => Some(Vec2::new(*x, *y) - middle),
        _ => None,
    };
    // Its two corners at the end are as far away as each other.
    let places: Vec<Vec2> = d.iter().filter_map(place).collect();
    let far = places.iter().map(|place| place.length()).fold(0.0, f32::max);
    let corners: Vec<_> = places.iter().filter(|p| p.length() > far - 0.01).collect();
    corners.iter().copied().sum::<Vec2>() / corners.len() as f32
}

/// Empty is at the top, half at the lower right and full at the left.
#[test]
fn a_needle_turns_clockwise_from_the_top() {
    let (mut app, window) = game(PG_NAV_OPS);
    let mut needle = |percent, figure: &str| {
        set_fuel(&mut app, percent);
        let picture = picture(&mut app, window);
        let all = written(&picture);
        let name = if percent > 30 { "H2" } else { "H2 LOW" };
        assert!(all.iter().any(|text| text.text == name));
        // The figure ends to the left of the middle.
        let figure = all.iter().find(|text| text.text == figure).unwrap();
        let middle = Vec2::new(
            figure.x + text_width(&figure.text) + 5.0,
            figure.base.round() - 23.0 + 48.0,
        );
        let last = picture.shapes.iter().rev().find_map(|shape| match shape {
            Shape::Symbol { d, .. } if d.len() == 5 => {
                // The needle is the last line that begins at the middle.
                let Seg::Move(x, y) = d[0] else { return None };
                (Vec2::new(x, y).distance(middle) < 4.0).then(|| tip(d, middle))
            }
            _ => None,
        });
        last.expect("there is a needle") / 40.0
    };
    let diagonal = std::f32::consts::FRAC_1_SQRT_2;
    assert!(needle(0, "0").abs_diff_eq(Vec2::NEG_Y, 1e-4));
    assert!(needle(50, "50").abs_diff_eq(Vec2::splat(diagonal), 1e-4));
    assert!(needle(100, "100").abs_diff_eq(Vec2::NEG_X, 1e-4));
}

/// The heading is under the pointer: the ring and its letters turn the other
/// way, together.
#[test]
fn the_compass_turns_the_heading_to_the_top() {
    let (mut app, window) = game(PG_NAV_OPS);
    let mut north = |heading, figure: &str| {
        let flight = Flight { heading, hydrogen_fuel: Some(80), ..Default::default() };
        ship(&mut app).0.readouts.flight = Some(flight);
        let picture = picture(&mut app, window);
        let all = written(&picture);
        let middle_of = |words: &str| {
            let text = all.iter().find(|text| text.text == words).unwrap();
            let wide = text.text.chars().count() as f32 * CHAR;
            Vec2::new(text.x + wide / 2.0, text.base - 23.0 + LINE / 2.0)
        };
        let middle = middle_of(figure);
        let on_ring = Vec2::from_angle(-f32::from(heading).to_radians()).rotate(Vec2::NEG_Y);
        for (letter, degrees) in [("N", 0.0_f32), ("E", 90.0), ("S", 180.0), ("W", 270.0)] {
            let direction = Vec2::from_angle(degrees.to_radians()).rotate(on_ring);
            let from_middle = middle_of(letter) - middle;
            // Letters begin on whole pixels.
            assert!(from_middle.abs_diff_eq(direction * 58.0, 1.01), "{letter} {from_middle}");
        }
        // The ring has no mark where the letters are, and one at every 30 degrees else.
        let ring = picture.shapes.iter().find_map(|shape| match shape {
            Shape::Symbol { d, .. } if d.len() > 40 => Some(d),
            _ => None,
        });
        let marks = ring.unwrap().split(|seg| *seg == Seg::Close).skip(2).filter(|d| !d.is_empty());
        let mut angles: Vec<i32> = marks
            .map(|d| {
                let Seg::Move(x, y) = d[0] else { panic!("{d:?}") };
                let (Seg::Line(..), Seg::Line(ax, ay)) = (d[1], d[2]) else { panic!("{d:?}") };
                let mark = Vec2::new((x + ax) / 2.0, (y + ay) / 2.0) - middle;
                (on_ring.angle_to(mark).to_degrees().round() as i32).rem_euclid(360)
            })
            .collect();
        angles.sort();
        assert!(
            angles.iter().zip([30, 60, 120, 150, 210, 240, 300, 330]).all(|(a, b)| (a - b).abs() <= 1),
            "{angles:?}"
        );
        assert_eq!(angles.len(), 8);
        on_ring
    };
    assert!(north(0, "000").abs_diff_eq(Vec2::NEG_Y, 1e-4), "heading north, it is ahead");
    assert!(north(90, "090").abs_diff_eq(Vec2::NEG_X, 1e-4), "heading east, on the left");
    assert!(north(270, "270").abs_diff_eq(Vec2::X, 1e-4), "heading west, on the right");
}

/// A craft may have none of the three gauges. The row they stand in takes no room then.
#[test]
fn no_gauges_leave_no_hole_above_the_compass() {
    let (mut app, window) = game(PG_NAV_OPS);
    let mut compass = |hydrogen_fuel| {
        let flight = Flight { heading: 42, hydrogen_fuel, ..Default::default() };
        ship(&mut app).0.readouts.flight = Some(flight);
        let all = written(&picture(&mut app, window));
        all.iter().find(|text| text.text == "042").unwrap().base
    };
    // A gauge and the name below it.
    assert_eq!(compass(Some(80)) - compass(None), 126.0);
}

#[test]
fn a_needle_stops_at_the_end() {
    let (mut app, window) = game(PG_NAV_OPS);
    let mut drawn = |percent| {
        set_fuel(&mut app, percent);
        let mut picture = picture(&mut app, window);
        picture.shapes.retain(|shape| !matches!(shape, Shape::Text { .. }));
        picture
    };
    assert_eq!(drawn(200), drawn(100));
    assert_ne!(drawn(99), drawn(100));
}

#[test]
fn a_page_that_classic_does_not_have_stays_black() {
    let (mut app, window) = game(PageId("elsewhere"));
    assert_eq!(picture(&mut app, window), Picture::new(BLACK));
}

/// No panel is claimed there yet, so nobody is looking at a ship.
#[test]
fn the_start_screen_has_no_alerts() {
    let (mut app, window) = game(PG_NAV_OPS);
    ship(&mut app).0.readouts.warnings = vec![("MISL", Warning::Major)];
    assert!(texts(&mut app, window).contains(&"MISL".to_string()));
    app.world_mut().entity_mut(window).insert(CurrentPage::Init);
    assert!(!texts(&mut app, window).contains(&"MISL".to_string()));
}

#[test]
fn swap_shows_on_every_mfd_while_there_are_two() {
    let (mut app, first) = game(PG_NAV_OPS);
    let has_swap = |app: &mut App, window| texts(app, window).contains(&"SWAP".to_string());
    assert!(!has_swap(&mut app, first));
    let second = add_mfd(&mut app, PG_NAV_OPS);
    assert!(has_swap(&mut app, first) && has_swap(&mut app, second));
    let gamepad = gamepad_of(&app, second);
    app.world_mut().send_event(MfdInput::Unplugged { gamepad });
    assert!(!has_swap(&mut app, first));
}

fn gamepad_of(app: &App, window: Entity) -> Entity {
    app.world().get::<BoundJoystick>(window).unwrap().gamepad
}

fn press(app: &mut App, window: Entity, slot: u8, sent: Option<SentAction>) {
    let CurrentPage::Registered(page) = *app.world().get(window).unwrap() else { panic!("no page") };
    let gamepad = gamepad_of(app, window);
    let press = MfdInput::SlotPressed { gamepad, slot, alone: true, page: Some(page), sent };
    app.world_mut().send_event(press);
}

fn let_go(app: &mut App, window: Entity, slot: u8) {
    let gamepad = gamepad_of(app, window);
    app.world_mut().send_event(MfdInput::SlotReleased { gamepad, slot });
}

fn press_and_let_go(app: &mut App, window: Entity, slot: u8) {
    press(app, window, slot, None);
    let_go(app, window, slot);
}

/// What the button at `slot` sends right now, as if the read thread had sent it.
fn output(app: &App, page: PageId, slot: u8, handle: &TelemetryHandle) -> Option<SentAction> {
    let controls: Controls = app.world().resource::<Ship>().0.controls;
    let button = app.world().resource::<PageRegistry>().get(page).unwrap().get(slot).unwrap();
    button.output(&controls).map(|output| {
        let GameOutput::Action(action) = output else { panic!("{slot} isn't an action") };
        SentAction { press: handle.press(action), action, at: std::time::Instant::now() }
    })
}

#[test]
fn the_prompt_says_what_letting_go_does_only_while_it_does() {
    let (mut app, window) = game(PG_SHIP_OPS);
    let sent = output(&app, PG_SHIP_OPS, 4, &TelemetryHandle::recording().0).unwrap();
    let centre = |app: &mut App, millis| {
        at_time(app, millis);
        let all = texts(app, window);
        let lines = ["LET GO TO", "CANCEL", "STAND BY", "REL", "COMMAND SENT", "NO DATA"];
        all.into_iter().filter(|t| lines.contains(&t.as_str())).collect::<Vec<_>>()
    };
    assert_eq!(centre(&mut app, 0), ["NO DATA"]);
    press(&mut app, window, 4, Some(sent));
    assert_eq!(centre(&mut app, 5000), ["LET GO TO", "CANCEL"]);
    assert_eq!(centre(&mut app, 6600), ["STAND BY"]);
    let result = ConfirmResult { press: sent.press, outcome: Outcome::Accepted };
    app.world_mut().send_event(result);
    assert_eq!(centre(&mut app, 6700), ["REL", "COMMAND SENT"]);
    assert_eq!(centre(&mut app, 8800), ["NO DATA"]);
}

/// Gold at a gateway, sold there and bought there.
fn gold() -> crate::uex::UexData {
    use crate::uex::{Terminal, TerminalCommodity, UexData, UexStatus};
    let row = serde_json::json!({
        "terminal_name": "Pyro Gateway (Nyx)", "price_sell": 31000, "status_sell": 6, "scu_sell": 40,
        "price_buy": 29000, "status_buy": 7, "scu_buy": 250000,
    });
    let mut tc = TerminalCommodity {
        prices: serde_json::from_value(row).unwrap(),
        commodity: Default::default(),
        terminal: Some(Terminal { star_system_name: "Nyx".into(), ..Default::default() }),
    };
    tc.commodity.name = "Gold".into();
    tc.commodity.is_refined_ore = true;
    UexData {
        refineries: None,
        terminal_commodities: vec![tc],
        fetched: Some(std::time::SystemTime::now()),
        status: UexStatus::Ready,
    }
}

/// Gold under so many names.
fn golds(count: usize) -> crate::uex::UexData {
    let mut uex = gold();
    let one = uex.terminal_commodities.remove(0);
    uex.terminal_commodities.extend((0..count).map(|i| {
        let mut tc = one.clone();
        tc.commodity.name = format!("Gold {i:02}");
        tc
    }));
    uex
}

fn trade(app: &mut App, window: Entity) -> Mut<'_, Trade> {
    app.world_mut().get_mut::<Trade>(window).unwrap()
}

#[test]
fn the_commodity_page_shows_what_its_own_buttons_select() {
    let (mut app, window) = game(PG_COMMODITY);
    assert!(texts(&mut app, window).contains(&"LOADING".to_string()));
    app.insert_resource(gold());
    let has = |app: &mut App, wanted: &[&str]| {
        let shown = texts(app, window);
        for text in wanted {
            assert!(shown.iter().any(|s| s.trim() == *text), "{text} not in {shown:?}");
        }
    };
    has(&mut app, &["BEST\nSELL", "LINE", "DMND", "GOLD", "PYRO GATEWAY", "N", "40", "31,000"]);
    has(&mut app, &["PG 1/1", "FETCHED 0 MIN AGO"]);
    // A warning has a place of its own, and hides nothing.
    ship(&mut app).0.readouts.warnings = vec![("MISL", Warning::Major)];
    has(&mut app, &["MISL", "GOLD", "31,000", "PG 1/1"]);
    ship(&mut app).0.readouts.warnings.clear();
    press_and_let_go(&mut app, window, 19);
    has(&mut app, &["BEST\nBUY", "STOCK", "250K", "29,000"]);
    press_and_let_go(&mut app, window, 17);
    has(&mut app, &["EXP", "SELL AT", "BUY AT", "2,000", "MARGIN PER SCU", "1/1"]);
    press_and_let_go(&mut app, window, 17);
    app.update();
    // The arrows move the line down and up again.
    trade(&mut app, window).list_mut(Panel::Goods).unwrap().refill(offers(0..5), false);
    for (slot, line) in [(1, 1), (1, 2), (0, 1)] {
        press_and_let_go(&mut app, window, slot);
        app.update();
        assert_eq!(trade(&mut app, window).list(Panel::Goods).unwrap().line(), line);
    }
}

/// CNTL and PLNT open a page each, and the same button goes back.
#[test]
fn the_pages_below_the_prices_go_back_up_with_the_same_button() {
    let (mut app, window) = game(PG_COMMODITY);
    app.insert_resource(gold());
    for (slot, below) in [(15, PG_COMMODITY_CONTROL), (16, PG_COMMODITY_PLANETS)] {
        for to in [below, PG_COMMODITY] {
            press_and_let_go(&mut app, window, slot);
            app.update();
            let page = *app.world().get::<CurrentPage>(window).unwrap();
            assert_eq!(page, CurrentPage::Registered(to));
            let lit = shown(&mut app, window, slot).unwrap().1;
            assert_eq!(lit, to == below, "highlighted while open");
        }
    }
}

/// The same two buttons move the line and work the salvage tools.
#[test]
fn the_ore_line_moves_with_buttons_that_salvage_takes_over() {
    let (mut app, window) = game(PG_UTIL_OPS);
    app.insert_resource(golds(5));
    app.update();
    let telemetry = TelemetryHandle::recording().0;
    let mode = |app: &mut App, mode| ship(app).0.controls.seat_mode = Some(mode);
    // Pressed in one mode and let go in another. Gives what was sent.
    let work = |app: &mut App, slot, [down, up]: [SeatMode; 2]| {
        mode(app, down);
        let sent = output(app, PG_UTIL_OPS, slot, &telemetry);
        press(app, window, slot, sent);
        app.update();
        mode(app, up);
        let_go(app, window, slot);
        app.update();
        sent.map(|sent| sent.action.name)
    };
    let lines = |app: &mut App| {
        let trade = trade(app, window);
        [Panel::Ore, Panel::Goods].map(|panel| trade.list(panel).unwrap().line())
    };
    let (mining, salvage) = (SeatMode::Mining, SeatMode::Salvage);
    for (slot, modes, sent, line) in [
        (13, [mining; 2], None, 1),
        (13, [mining; 2], None, 2),
        (14, [mining; 2], None, 1),
        (13, [salvage; 2], Some("v_salvage_cycle_modifiers_right"), 1),
        (14, [salvage; 2], Some("v_salvage_focus_right"), 1),
        (13, [salvage, mining], Some("v_salvage_cycle_modifiers_right"), 1),
    ] {
        assert_eq!(work(&mut app, slot, modes), sent, "{slot} in {modes:?}");
        assert_eq!(lines(&mut app), [line, 0], "{slot} in {modes:?}");
    }
    mode(&mut app, mining);
    assert_eq!(shown(&mut app, window, 14), Some(("▲".into(), false)));
    assert_eq!(shown(&mut app, window, 13), Some(("▼".into(), false)));
    mode(&mut app, salvage);
    assert_eq!(shown(&mut app, window, 14), Some(("RIGHT".into(), false)));
}

/// Hidden, the prices take their arrows along, and nothing turns the page.
#[test]
fn a_button_hides_the_ore_prices_and_shows_them_again() {
    let (mut app, window) = game(PG_UTIL_OPS);
    app.insert_resource(golds(99));
    ship(&mut app).0.controls.seat_mode = Some(SeatMode::Mining);
    app.update();
    let gamepad = gamepad_of(&app, window);
    let toggle = |app: &mut App| {
        press(app, window, 16, None);
        app.update();
        let_go(app, window, 16);
        app.update();
    };
    // The button is lit, the list is there, and the page that GAIN leads to.
    let state = |app: &mut App| {
        app.world_mut().send_event(MfdInput::GainDownPressed { gamepad });
        app.update();
        let all = texts(app, window);
        let list = ["REFINED ORE", "LINE"].map(|text| all.contains(&text.to_string()));
        let trade = trade(app, window);
        let page = trade.list(Panel::Ore).unwrap().page(super::trade_text::LINES);
        (shown(app, window, 16).unwrap(), list, page)
    };
    assert_eq!(state(&mut app), (("ORES".into(), true), [true; 2], 1));
    toggle(&mut app);
    assert_eq!(state(&mut app), (("ORES".into(), false), [false; 2], 1));
    ship(&mut app).0.controls.seat_mode = Some(SeatMode::Salvage);
    assert_eq!(shown(&mut app, window, 16), Some(("AXIS".into(), false)));
    ship(&mut app).0.controls.seat_mode = Some(SeatMode::Mining);
    toggle(&mut app);
    assert_eq!(state(&mut app), (("ORES".into(), true), [true; 2], 2));
}

#[test]
fn the_ore_prices_make_way_for_the_salvage_tools() {
    let (mut app, window) = game(PG_UTIL_OPS);
    app.insert_resource(gold());
    let mut has_ore = |mode| {
        ship(&mut app).0.controls.seat_mode = Some(mode);
        let shown = texts(&mut app, window);
        ["REFINED ORE", "GOLD", "LINE"].map(|text| shown.contains(&text.to_string()))
    };
    assert_eq!(has_ore(SeatMode::Mining), [true; 3]);
    assert_eq!(has_ore(SeatMode::Salvage), [false; 3]);
}

#[test]
fn a_button_is_outlined_while_it_is_held() {
    let (mut app, window) = game(PG_NAV_OPS);
    let outlined = |app: &mut App| -> Vec<u8> {
        let picture = picture(app, window);
        let outlined = |slot: &u8| label(&picture, *slot).is_some_and(|label| label.outlined);
        (0..20).filter(outlined).collect()
    };
    assert_eq!(outlined(&mut app), [0; 0]);
    press(&mut app, window, 7, None);
    press(&mut app, window, 12, None);
    assert_eq!(outlined(&mut app), [7, 12]);
    let_go(&mut app, window, 12);
    assert_eq!(outlined(&mut app), [7]);
}

#[test]
fn star_citizen_on_the_games_page_goes_back_to_the_last_format() {
    let (mut app, window) = game(PageId::GAMES);
    press_and_let_go(&mut app, window, 0);
    app.update();
    let last = app.world().get::<Formats>(window).unwrap().current();
    assert_eq!(*app.world().get::<CurrentPage>(window).unwrap(), CurrentPage::Registered(last));
}
