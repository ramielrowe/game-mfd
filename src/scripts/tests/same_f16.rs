//! As in [`same`](super::same), for the pages of Classic and Modern.
//!
//! What the scripts do otherwise, on purpose: the switches of the test page belong to one MFD,
//! not to all of them.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::actions;
use crate::buttons::{AppKey, ButtonKind, GameOutput, Slots};
use crate::canvas::{Picture, Shape};
use crate::classic::settings::{MfdSettings, PALETTES};
use crate::classic::{self, trade_text};
use crate::design::Design;
use crate::f16::formats::FormatKey;
use crate::f16::{self, CurrentPage, PageId, star_citizen as sc};
use crate::futuristic;
use crate::modern::{self, Light};
use crate::input::HoldStage;
use crate::seen::{Ask, Mine, Seen};
use crate::ship::SeatMode;
use crate::stand::Stand;
use crate::trade::Panel;

use super::super::buttons::NAMES;
use super::super::{Kept, Memories, Own};
use super::same::{Dice, after, apart, hands, in_parts, let_go, ours, ship, trade, with_go};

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
    stand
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
        let look = if modern {
            let (scripted, built_in) = (modern::draw(&seen, light), modern::built_in(&seen, light));
            Look { own: Own::Modern(light), lines, scripted, built_in }
        } else {
            let (scripted, built_in) = (classic::draw(&seen, &settings), classic::built_in(&seen, &settings));
            Look { own: Own::Classic(&settings), lines, scripted, built_in }
        };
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
    let mut built_in = f16::slots(page, controls);
    built_in.rests = with_go(&built_in);
    let sorted = |slots: &Slots| BTreeMap::from_iter(slots.outputs.clone());
    assert_eq!(sorted(&slots), sorted(&built_in), "state {n}");
    assert_eq!(slots, built_in, "state {n}");

    for (slot, name) in (0..).zip(NAMES) {
        let kind = page.buttons.get(&slot);
        let button = ours().button(seen, own, slot).unwrap();
        let closes = button.as_ref().is_some_and(|button| button.closes_app);
        assert_eq!(closes, matches!(kind, Some(ButtonKind::App(AppKey::Close))), "state {n}, {name}");
        match kind {
            // A hold, which `closes` is about.
            Some(ButtonKind::App(AppKey::Close)) => continue,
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
