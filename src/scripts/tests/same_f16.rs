//! As in [`same`](super::same), for the pages of Classic and Modern.
//!
//! What the scripts do otherwise, on purpose:
//!
//! - Any other button ends a hold, as in Futuristic.
//! - EXIT is a hold.
//! - A power switch turns something on with a press, and is a hold only to turn it off. It is
//!   blank if the ship lacks what it is for.
//! - The switches of the test page belong to one MFD, not to all of them.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::actions::{self, may_be_on, power_press};
use crate::buttons::{ButtonKind, GameOutput, Slots};
use crate::canvas::{Picture, Rgb, Shape};
use crate::classic::settings::{MfdSettings, PALETTES};
use crate::classic::{self, trade_text};
use crate::design::Design;
use crate::f16::formats::FormatKey;
use crate::f16::{self, CurrentPage, PageId, star_citizen as sc};
use crate::futuristic;
use crate::modern::{self, Light};
use crate::input::{Held, HoldStage};
use crate::seen::{Ask, Mine, Seen};
use crate::ship::{Controls, Reading, SeatMode};
use crate::stand::Stand;
use crate::trade::Panel;

use super::super::buttons::NAMES;
use super::super::{Kept, Memories, Own};
use super::same::{Dice, after, apart, hands, in_parts, let_go, ours, ship, strict, trade, with_go};

/// What both designs have to say about a page.
struct Look<'a> {
    own: Own<'a>,
    /// How many lines are on a page of a list.
    lines: fn(Panel) -> usize,
    scripted: Picture,
    built_in: Picture,
}

/// The switches of the test page, one bit for each.
const TEST: &str = "test";

fn make(page: PageId, d: &mut Dice, lines: fn(Panel) -> usize) -> Stand {
    let mut stand = Stand::new(page, SeatMode::Flight);
    stand.ship = ship(d);
    let in_use = 1 + d.roll(4) as u32;
    stand = stand.mfd(1 + d.roll(in_use.into()) as u32, in_use);
    // Another row than the one at the start.
    for _ in 0..d.roll(4) {
        let pages = [
            sc::PG_NAV_OPS, sc::PG_WEAPON_OPS, sc::PG_SHIP_OPS, sc::PG_UTIL_OPS, sc::PG_PLAYER_OPS,
            sc::PG_COMMODITY, sc::PG_BINDS,
        ];
        let key = if d.roll(2) == 0 { FormatKey::Pick(d.of(&pages)) } else { FormatKey::Slot(d.roll(3) as usize) };
        stand.formats.press(key, CurrentPage::Registered(sc::PG_ROOT));
    }
    stand.formats.come_back(page);
    stand.design_key = d.roll(3) > 0;
    stand.now = Duration::from_millis(60_000 + d.roll(10_000) + d.of(&[0, 0, 86_400_000, 8_640_000_000]));
    stand = hands(stand, d, None);
    match page {
        // EXIT has an outline while it is held, now that it is a hold.
        PageId::ROOT if stand.held.is_held(10, stand.page) => stand.held = Held::default(),
        // The labels here reach a letter into the middle, where the bar of a hold from another
        // page has its ends.
        sc::PG_BINDS | PageId::GAMES if stand.held.prompt.is_some_and(|prompt| prompt.stage == HoldStage::Holding) => {
            stand.held.prompt = None;
        }
        _ => {}
    }
    if d.roll(3) == 0 {
        let since = stand.now - Duration::from_millis(d.roll(5300));
        stand.held.scan = Some(crate::input::Scan { since, until: since + actions::SCAN_HOLD });
    }
    if page == PageId::TEST {
        let on = d.roll(1 << 10);
        for (slot, button) in &mut stand.registry.get_mut(page).unwrap().buttons {
            if let ButtonKind::Toggle { selected, .. } = button {
                *selected = on & 1 << slot != 0;
            }
        }
        for design in [Design::Classic, Design::Modern] {
            stand.memory.of(design).keep(vec![(TEST.into(), Kept::Number(on as f64))]);
        }
    }
    if [sc::PG_UTIL_OPS, sc::PG_UTIL_ORE].contains(&page) {
        stand.trade = trade(d, true, lines(Panel::Ore));
    } else if [sc::PG_COMMODITY, sc::PG_COMMODITY_CONTROL, sc::PG_COMMODITY_PLANETS].contains(&page) {
        stand.trade = trade(d, false, lines(Panel::Goods));
    }
    // A ship that lacks something has no switch for it, and so a page of its own.
    if page == sc::PG_SHIP_OPS {
        let c = &mut stand.ship.controls;
        for power in [&mut c.engines, &mut c.shields, &mut c.weapons, &mut c.all_power] {
            if *power == Reading::NotFitted {
                *power = Reading::Unknown;
            }
        }
    }
    stand
}

/// What the buttons of the ship page should send, in place of the holds that are built in.
fn with_power(mut slots: Slots, c: &Controls) -> Slots {
    let any = [c.engines, c.shields, c.weapons].iter().any(|state| may_be_on(*state));
    for (slot, state, may_be, group) in [
        (11, c.all_power, any, actions::ALL_POWER),
        (12, c.shields, may_be_on(c.shields), actions::SHIELD_POWER),
        (13, c.engines, may_be_on(c.engines), actions::ENGINE_POWER),
        (14, c.weapons, may_be_on(c.weapons), actions::WEAPON_POWER),
    ] {
        slots.outputs.insert(slot, GameOutput::Action(power_press(state, may_be, group).unwrap()));
    }
    slots
}

fn test_bits(memory: &Memories, design: Design) -> u64 {
    let on = memory.get(design).iter().find(|(name, _)| *name == TEST);
    on.map_or(0, |(_, on)| if let Kept::Number(on) = on { *on as u64 } else { panic!("{on:?}") })
}

fn check(page: PageId, modern: bool, part: u64, count: u64) {
    let mut d = Dice(0x9E37_79B9_7F4A_7C15 + part);
    for _ in 0..20 {
        d.roll(2);
    }
    let my = futuristic::State::default();
    for n in (0..count).map(|n| format!("{part}/{n}")) {
        let lines = if modern { modern::lines } else { |_| trade_text::LINES };
        let stand = make(page, &mut d, lines);
        let seen = Seen { scripts: ours(), ..stand.seen() };
        let settings = MfdSettings { palette_idx: d.roll(PALETTES.len() as u64) as usize };
        let light = d.of(&[Light::Night, Light::Standard, Light::Day]);
        let mut look = if modern {
            let (scripted, built_in) = (modern::draw(&seen, light), modern::built_in(&seen, light));
            Look { own: Own::Modern(light), lines, scripted, built_in }
        } else {
            let (scripted, built_in) = (classic::draw(&seen, &settings), classic::built_in(&seen, &settings));
            Look { own: Own::Classic(&settings), lines, scripted, built_in }
        };
        // Now that EXIT is a hold, Modern has stripes beside it.
        if modern && page == PageId::ROOT {
            for picture in [&mut look.scripted, &mut look.built_in] {
                picture.shapes.push(Shape::Rect {
                    x: 650.0, y: 580.0, w: 118.0, h: 90.0,
                    radii: [0.0; 4], fill: Some(Rgb(0, 0, 0)), line: None,
                });
            }
        }
        let drawing = ours().draw(&seen, &look.own).expect("the script works");
        if modern && page == PageId::ROOT {
            // The pages have two arrows, and EXIT its stripes.
            let paths = drawing.page.iter().filter(|shape| matches!(shape, Shape::Path { .. }));
            assert_eq!(paths.count(), 3, "state {n}");
        }
        the_same(&stand, &seen, &look, &my, &n);
    }
}

fn the_same(stand: &Stand, seen: &Seen, look: &Look, my: &futuristic::State, n: &str) {
    let (own, controls) = (&look.own, &seen.ship.controls);
    let CurrentPage::Registered(id) = stand.page else { unreachable!() };
    let page = seen.buttons.unwrap();

    let slots = ours().slots(seen, own).expect("the script works");
    let mut built_in = strict(f16::slots(page, controls));
    if id == sc::PG_SHIP_OPS {
        built_in = with_power(built_in, controls);
    }
    built_in.rests = with_go(&built_in);
    let sorted = |slots: &Slots| BTreeMap::from_iter(slots.outputs.clone());
    assert_eq!(sorted(&slots), sorted(&built_in), "state {n}");
    assert_eq!(slots, built_in, "state {n}");

    for (slot, name) in (0..).zip(NAMES) {
        let kind = page.buttons.get(&slot);
        let button = ours().button(seen, own, slot).unwrap();
        let closes = button.as_ref().is_some_and(|button| button.closes_app);
        assert_eq!(closes, matches!(kind, Some(ButtonKind::Exit { .. })), "state {n}, {name}");
        match kind {
            // A hold, which `closes` is about.
            Some(ButtonKind::Exit { .. }) => continue,
            // Blank with only one MFD or design, and the app has nothing to do then.
            Some(ButtonKind::Format(FormatKey::Swap)) if !seen.can_swap() => {
                assert_eq!(button, None);
                continue;
            }
            Some(ButtonKind::Design) if !seen.design_key => {
                assert_eq!(button, None);
                continue;
            }
            Some(ButtonKind::Toggle { .. }) => {
                let mut memory = seen.memory.clone();
                let (mut at, mut trade, mut formats, mut futuristic) =
                    (seen.page, seen.trade.clone(), *seen.formats, my.clone());
                let mut mine = Mine {
                    page: &mut at,
                    trade: &mut trade,
                    formats: &mut formats,
                    futuristic: &mut futuristic,
                    memory: &mut memory,
                };
                assert_eq!(let_go(seen, own, slot, false, &mut mine), Ask::Nothing);
                let bits = |memory| test_bits(memory, own.design());
                assert_eq!(bits(&memory), bits(seen.memory) ^ 1 << slot, "state {n}, {name}");
                continue;
            }
            _ => {}
        }
        // The press of what sends an action has done so.
        let sends = matches!(built_in.outputs.get(&slot), Some(GameOutput::Action(_)));
        let script = after(seen, my, |mine| let_go(seen, own, slot, sends, mine));
        let app = after(seen, my, |mine| match kind.cloned() {
            Some(mut kind) => f16::release(&mut kind, sends, controls, mine),
            None => Ask::Nothing,
        });
        assert_eq!(script, app, "state {n}, {name}");
    }

    for (up, by) in [(true, -1), (false, 1)] {
        let script = after(seen, my, |mine| {
            let wish = ours().gain(seen, own, up).expect("the script works");
            wish.map_or(Ask::Nothing, |wish| wish.grant(own.design(), seen.scripts, mine))
        });
        let app = after(seen, my, |mine| {
            if let Some(panel) = page.shown_panel(controls) {
                mine.trade.turn(panel, by, (look.lines)(panel));
            }
            Ask::Nothing
        });
        assert_eq!(script, app, "state {n}, GAIN up {up}");
    }

    // The app rounds slanted lines in another place, a few pixels of each. Nobody can see it.
    let (count, most) = apart(&look.scripted, &look.built_in);
    if count > 60 || most > 8 {
        if let Ok(folder) = std::env::var("APART") {
            for (name, picture) in [("script", &look.scripted), ("app", &look.built_in)] {
                let n = n.replace('/', "-");
                let picture = crate::canvas::paint(picture, 1.0);
                let mut file = format!("P6 {} {} 255\n", picture.width(), picture.height()).into_bytes();
                file.extend(picture.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
                let design = own.design().name();
                std::fs::write(format!("{folder}/{design}-{}-{n}-{name}.ppm", id.0), file).unwrap();
            }
        }
        panic!("state {n}: {count} pixels by {most}, {:?}", seen.held);
    }
}

fn same(page: PageId, modern: bool) {
    in_parts(|part, count| check(page, modern, part, count));
}

macro_rules! same {
    ($($name:ident: $page:expr,)*) => {$(
        mod $name {
            use super::*;
            #[test]
            fn in_classic() {
                same($page, false);
            }
            #[test]
            fn in_modern() {
                same($page, true);
            }
        }
    )*};
}

same! {
    root_is_the_same: PageId::ROOT,
    sys_is_the_same: PageId::SYS,
    the_test_page_is_the_same: PageId::TEST,
    the_blank_page_is_the_same: PageId::EMPTY,
    games_is_the_same: PageId::GAMES,
    the_menu_is_the_same: sc::PG_ROOT,
    nav_is_the_same: sc::PG_NAV_OPS,
    flight_controls_are_the_same: sc::PG_FLIGHT_CONTROLS,
    seat_modes_below_nav_are_the_same: sc::PG_SEAT_MODE,
    weapons_are_the_same: sc::PG_WEAPON_OPS,
    seat_modes_below_weapons_are_the_same: sc::PG_WEAPON_SEAT_MODE,
    ship_is_the_same: sc::PG_SHIP_OPS,
    util_is_the_same: sc::PG_UTIL_OPS,
    seat_modes_below_util_are_the_same: sc::PG_UTIL_SEAT_MODE,
    the_page_of_one_ore_is_the_same: sc::PG_UTIL_ORE,
    player_is_the_same: sc::PG_PLAYER_OPS,
    trade_is_the_same: sc::PG_COMMODITY,
    filters_are_the_same: sc::PG_COMMODITY_CONTROL,
    planets_are_the_same: sc::PG_COMMODITY_PLANETS,
    binds_are_the_same: sc::PG_BINDS,
}

/// The states above give the ship every group of power.
#[test]
fn a_switch_for_what_the_ship_lacks_is_blank() {
    let mut stand = Stand::new(sc::PG_SHIP_OPS, SeatMode::Flight);
    stand.ship.controls.shields = Reading::NotFitted;
    let seen = Seen { scripts: ours(), ..stand.seen() };
    let settings = MfdSettings::default();
    for own in [Own::Classic(&settings), Own::Modern(Light::Night)] {
        let slots = ours().slots(&seen, &own).unwrap();
        assert_eq!([11, 12, 13, 14].map(|slot| slots.outputs.contains_key(&slot)), [true, false, true, true]);
    }
    assert_ne!(classic::draw(&seen, &settings), classic::built_in(&seen, &settings));
    assert_ne!(modern::draw(&seen, Light::Day), modern::built_in(&seen, Light::Day));
}
