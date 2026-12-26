//! What a page has given is kept, and no page ever shows or does something old for it.
//!
//! The other tests ask every page each time, and fail if what was kept isn't what it gives.
//! See `strict` in `kept.rs`. Only those in here leave out what the app does.

use std::time::Duration;

use crate::actions;
use crate::bench::device;
use crate::buttons::GameOutput;
use crate::classic::settings::{MfdSettings, PALETTES};
use crate::design::Design::{self, Classic, Futuristic, Modern};
use crate::design::Designs;
use crate::f16::formats::{FormatKey, Formats};
use crate::f16::{CurrentPage, PageId, star_citizen as sc};
use crate::futuristic::{self, Look, pages as fp};
use crate::input::{Held, MfdInput, Scan};
use crate::modern::Light;
use crate::ship::{Deploy, Reading, SeatMode};
use crate::stand::Stand;

use super::super::host::Host;
use super::super::kept::{Answer, View};
use super::super::pages;
use super::super::{Button, Kept, Memories, Own, Scripts};
use super::Folder;
use super::app::App;
use super::same::{Dice, hands, ship, trade};

const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// How often a second there is another time in `Seen::now`, for what moves.
const STEPS: u32 = 30;
const NAMES: [&str; 5] = ["Classic", "Modern", "Futuristic", "Mine", "Another"];

/// What an MFD keeps for each design.
#[derive(Default)]
struct Settings {
    classic: MfdSettings,
    light: Light,
    futuristic: futuristic::State,
}

impl Settings {
    fn own(&self, design: Design) -> Own<'_> {
        match design {
            Classic => Own::Classic(&self.classic),
            Modern => Own::Modern(self.light),
            Futuristic => Own::Futuristic(&self.futuristic),
        }
    }
}

/// All that a page can be asked with.
struct Place {
    stand: Stand,
    settings: Settings,
    names: usize,
    on: usize,
}

impl Place {
    fn new(page: PageId) -> Self {
        Self { stand: Stand::new(page, SeatMode::Flight), settings: Settings::default(), names: 3, on: 0 }
    }

    /// What the page gives, asked for as the app does: first for the buttons, then to draw.
    fn ask(&self, host: &mut Host, design: Design, drawing: bool) -> Answer {
        let CurrentPage::Registered(page) = self.stand.page else { panic!("no page") };
        let (seen, own) = (self.stand.seen(), self.settings.own(design));
        let view = View { seen: &seen, own: &own, designs: &NAMES[..self.names], on: self.on };
        host.answer(page, &view, drawing).unwrap_or_else(|| panic!("{page:?} works")).clone()
    }

    /// Changes one thing, or nothing.
    fn change(&mut self, d: &mut Dice, pages: &[(&str, PageId)]) -> &'static str {
        let (stand, settings) = (&mut self.stand, &mut self.settings);
        let other = ship(d);
        match d.roll(20) {
            0 => { stand.ship.controls = other.controls; "controls" }
            1 => { stand.ship.readouts = other.readouts; "readouts" }
            2 => { stand.ship.readouts.flight = other.readouts.flight; "flight" }
            3 => { stand.ship.readouts.warnings = other.readouts.warnings; "warnings" }
            4 => { stand.ship.linked ^= true; "linked" }
            5 => { stand.ship.trip_metres = d.maybe(|d| d.roll(1_000_000_000_000) as f64); "trip" }
            6 => {
                let scan = stand.held.scan;
                stand.held = Held::default();
                stand.held.scan = scan;
                for _ in 0..d.roll(3) {
                    stand.held.press(d.roll(20) as u8, stand.page, false);
                }
                "down"
            }
            7 | 8 => {
                let mut moved = std::mem::replace(stand, Stand::new(PageId::ROOT, SeatMode::Flight));
                moved.held = Held::default();
                *stand = hands(moved, d, Some(4));
                "hold"
            }
            9 => {
                let since = stand.now - Duration::from_millis(d.roll(5000));
                stand.held.scan = d.maybe(|_| Scan { since, until: since + actions::SCAN_HOLD });
                "scan"
            }
            10 => {
                let ores = [fp::WORK, fp::ORE, sc::PG_UTIL_OPS, sc::PG_UTIL_ORE];
                let ores = ores.iter().any(|ore| stand.page == CurrentPage::Registered(*ore));
                stand.trade = trade(d, ores, 9);
                "trade"
            }
            11 => {
                let mut memory = Memories::default();
                for design in [Classic, Modern, Futuristic] {
                    memory.of(design).keep(vec![("test".into(), Kept::Number(d.roll(1 << 10) as f64))]);
                }
                stand.memory = memory;
                "memory"
            }
            12 => {
                settings.classic.palette_idx = d.roll(PALETTES.len() as u64) as usize;
                settings.light = d.of(&[Light::Night, Light::Standard, Light::Day]);
                settings.futuristic.look = d.of(&[Look::Night, Look::Day]);
                settings.futuristic.fifth = d.of(&[None, Some(fp::TRADE), Some(fp::ON_FOOT)]);
                settings.futuristic.last = d.of(&[None, Some(fp::FIGHT), Some(fp::ON_FOOT)]);
                "look"
            }
            13 => { stand.mfd = 1 + d.roll(2) as u32; "mfd" }
            14 => { stand.in_use = 1 + d.roll(3) as usize; "in use" }
            15 => { stand.design_key ^= true; "design key" }
            16 => {
                if d.roll(4) == 0 {
                    stand.formats = Formats::at_start(1 + d.roll(2) as u32, 2);
                }
                stand.formats.press(FormatKey::Slot(d.roll(3) as usize), CurrentPage::Registered(sc::PG_ROOT));
                "row"
            }
            17 => {
                stand.page = CurrentPage::Registered(pages[d.roll(pages.len() as u64) as usize].1);
                "page"
            }
            18 => {
                match d.roll(2) {
                    0 => self.names = d.of(&[3, 4, 5]),
                    _ => self.on = d.roll(3) as usize,
                }
                "designs"
            }
            _ => "nothing",
        }
    }
}

/// As in the app itself, and not as strict as in the other tests.
fn as_in_the_app(design: Design) -> Host {
    let mut host = Host::of_app(None, design);
    host.kept.strict = false;
    host
}

/// Goes from one state to the next, which differs in one thing, and asks a page that has kept
/// nothing beside it. `STEPS` is how many there are, if not some thousands.
fn walk(design: Design) {
    let steps: u64 = std::env::var("STEPS").map_or(4_000, |steps| steps.parse().unwrap());
    let (mut host, mut fresh) = (as_in_the_app(design), as_in_the_app(design));
    let mut d = Dice(0x9E37_79B9_7F4A_7C15);
    let pages = pages::all(design);
    let mut place = Place::new(pages[0].1);
    for n in 0..steps {
        let what = place.change(&mut d, pages);
        place.stand.now += d.of(&[Duration::ZERO, FRAME, FRAME, 2 * FRAME, 6 * FRAME]);
        let at = || format!("step {n}, {what}, {:?}", place.stand.page);
        fresh.kept.forget();
        let new = place.ask(&mut fresh, design, true);
        let buttons = place.ask(&mut host, design, false);
        // The drawing can be for other fingers.
        let buttons = Answer { drawing: new.drawing.clone(), ..buttons };
        assert!(buttons == new, "{}: the buttons {:?} aren't {:?}", at(), buttons.buttons, new.buttons);
        assert!(place.ask(&mut host, design, true) == new, "{}: another drawing", at());
    }
    assert!(host.kept.runs < fresh.kept.runs, "nothing is kept");
    // Something that isn't compared makes a page look like that, and it is never old then.
    assert!(!host.kept.has_restless(), "a page gives something else though nothing is new");
}

#[test]
fn no_page_of_classic_is_ever_old() {
    walk(Classic);
}

#[test]
fn no_page_of_modern_is_ever_old() {
    walk(Modern);
}

#[test]
fn no_page_of_futuristic_is_ever_old() {
    walk(Futuristic);
}

/// How often the page is asked in the last of these seconds.
fn runs(host: &mut Host, design: Design, place: &mut Place, seconds: u32) -> u32 {
    let mut before = 0;
    for frame in 0..seconds * 60 {
        if frame == (seconds - 1) * 60 {
            before = host.kept.runs;
        }
        place.stand.now += FRAME;
        place.ask(host, design, false);
        place.ask(host, design, true);
    }
    host.kept.runs - before
}

/// In our own pages, nothing looks at the clock while nothing moves.
#[test]
fn a_page_rests_while_nothing_is_new() {
    for design in [Classic, Modern, Futuristic] {
        let mut host = as_in_the_app(design);
        for (name, page) in pages::all(design) {
            let runs = runs(&mut host, design, &mut Place::new(*page), 3);
            assert!(runs <= 2, "{design:?}: {name} is asked {runs} times a second");
        }
    }
}

#[test]
fn what_moves_is_asked_for_each_picture() {
    let mut host = as_in_the_app(Futuristic);
    let mut place = Place::new(fp::FLY);
    place.stand.ship.controls.gear = Reading::Is(Deploy::Moving);
    assert_eq!(runs(&mut host, Futuristic, &mut place, 2), STEPS, "a key that fades");
    place.stand.ship.controls.gear = Reading::Is(Deploy::Deployed);
    assert!(runs(&mut host, Futuristic, &mut place, 3) <= 2, "and then it rests");

    let mut place = Place::new(fp::SHIP);
    let is_it = |button: &Option<Button>| {
        let sends = button.as_ref().and_then(|button| button.sends);
        matches!(sends, Some(GameOutput::Action(action)) if action.name == actions::SELF_DESTRUCT.name)
    };
    let slot = place.ask(&mut host, Futuristic, false).buttons.iter().position(is_it).expect("it is there");
    place.stand = place.stand.hold(slot as u8, actions::SELF_DESTRUCT, Duration::ZERO);
    assert_eq!(runs(&mut host, Futuristic, &mut place, 1), STEPS, "a hold that fills");

    let mut place = Place::new(fp::WORK);
    place.stand.ship = Stand::new(fp::WORK, SeatMode::Scan).ship;
    let before = place.ask(&mut host, Futuristic, true);
    let since = place.stand.now;
    place.stand.held.scan = Some(Scan { since, until: since + actions::SCAN_HOLD });
    assert!(place.ask(&mut host, Futuristic, true) != before, "a scan shows at once");
    assert_eq!(runs(&mut host, Futuristic, &mut place, 2), STEPS, "a scan that runs");
    place.stand.held.scan = None;
    let after = place.ask(&mut host, Futuristic, true);
    assert_eq!(after.buttons, before.buttons, "and it is over at once");
    assert!(!host.kept.has_restless());
}

/// The app asks for the buttons and for the drawing in each frame. That is one run at most.
#[test]
fn a_frame_asks_only_once() {
    let folder = Folder::new();
    folder.write(Futuristic, "fly", "return { draw = function(g, seen) g.rect(seen.seconds, 0, 9, 9, 0) end }");
    let mut host = Host::of_app(Some(folder.0.clone()), Futuristic);
    host.kept.strict = false;
    assert_eq!(runs(&mut host, Futuristic, &mut Place::new(fp::FLY), 2), STEPS);
}

/// Futuristic with this work in `draw` of Fly, which has to put something in `x`.
fn with_work(work: &str) -> (Host, Folder) {
    let page = format!(
        "local n, held = 0, nil
        local function F(seen) return seen.seconds * 50 end
        return {{ draw = function(g, seen) {work} g.rect(x % 700, 0, 9, 9, 0) end }}"
    );
    let folder = Folder::new();
    folder.write(Futuristic, "fly", page);
    let mut host = Host::of_app(Some(folder.0.clone()), Futuristic);
    host.kept.strict = false;
    (host, folder)
}

/// However a page looks at the clock, each picture is the one that it would draw now.
#[test]
fn every_look_at_the_clock_counts() {
    for (work, most) in [
        ("local x = 5", 2),
        ("local x = seen.seconds * 50", STEPS),
        ("local x = table.clone(seen).seconds * 50", STEPS),
        ("held = held or seen local x = held.seconds * 50", STEPS),
        ("local x = F(seen)", STEPS),
        ("local x = if seen.lit then 50 else 0", 8),
        ("local x = 0 for _, v in seen do if type(v) == 'number' then x += v end end", 2),
    ] {
        let ((mut host, _one), (mut fresh, _two)) = (with_work(work), with_work(work));
        let mut place = Place::new(fp::FLY);
        for frame in 0..300 {
            place.stand.now += FRAME;
            fresh.kept.forget();
            let new = place.ask(&mut fresh, Futuristic, true);
            assert!(place.ask(&mut host, Futuristic, true) == new, "{work}: frame {frame}");
        }
        let runs = runs(&mut host, Futuristic, &mut place, 1);
        assert!(runs <= most, "{work}: {runs} times a second");
        assert!(!host.kept.has_restless(), "{work}");
    }
}

/// A script shouldn't, but it still moves then.
#[test]
fn a_page_that_keeps_something_itself_is_always_asked() {
    for work in [
        "n += 1 local x = n",
        "n += 1 local x = n // 45 % 2 * 50",
        "count = (count or 0) + 1 local x = count",
        // This one changes when the page has long been left alone.
        "n += 1 local x = n // 65 * 50",
    ] {
        let (mut host, _folder) = with_work(work);
        assert_eq!(runs(&mut host, Futuristic, &mut Place::new(fp::FLY), 12), STEPS, "{work}");
        assert!(host.kept.has_restless(), "{work}");
    }
}

/// The picture says safe, and the button has to say the same at once. Here the script changes
/// what it keeps while it draws, when the buttons are already known.
#[test]
fn a_button_does_not_lag_behind_the_picture() {
    let page = r#"local armed = true
        return {
          buttons = function(seen) return { L1 = if armed then { action = "v_lights" } else {}, L2 = {} } end,
          draw = function(g, seen, buttons)
            if buttons.L2.down then armed = false end
            g.rect(if armed then 1 else 500, 0, 9, 9, 0)
          end,
        }"#;
    for frames in [10, 200] {
        let folder = Folder::new();
        folder.write(Futuristic, "all_pages", page);
        let mut app = App::with(folder.scripts(), Futuristic.into(), Designs::default());
        app.program.scripts.not_strict();
        for _ in 0..frames {
            let _ = app.frame(16);
        }
        let sends = |app: &App| app.program.snapshots.sends(&device("a"), 0).0.is_some();
        assert!(sends(&app));
        app.press(0, 1);
        let _ = app.frame(16);
        // The time goes on in steps of two frames.
        for _ in 0..2 {
            let _ = app.frame(16);
        }
        assert!(!sends(&app), "after {frames} frames");
    }
}

/// Two whole apps with the same presses, ships and prices. One of them keeps nothing.
/// `APPS` is how many such pairs there are.
#[test]
fn an_app_does_the_same_as_one_that_keeps_nothing() {
    let pairs: u64 = std::env::var("APPS").map_or(3, |pairs| pairs.parse().unwrap());
    let folder = Folder::new();
    for (name, below) in [("One", "futuristic"), ("Two", "futuristic"), ("Three", "modern")] {
        let about = format!("return {{ api = 1, name = \"{name}\", based_on = \"{below}\" }}");
        folder.own(name, "design", &about);
    }
    folder.own("Two", "fly", r#"return {
        buttons = function(seen)
          return {
            L1 = { remember = { n = (seen.memory.n or 0) + 1 } }, L2 = { page = "trade" }, L3 = { app = "swap" },
            L4 = { app = "next_design" }, R1 = { control = "gear" },
          }
        end,
        draw = function(g, seen, buttons)
          g.rect((seen.memory.n or 0) % 700, 0, 9, if buttons.L1.down then 50 else 9, 0)
          g.text(3, 300, "left", { { text = table.concat(seen.designs) .. seen.design, size = 20, color = 0 } })
        end,
      }"#);
    let folder = &folder;
    std::thread::scope(|all| (0..pairs).for_each(|seed| drop(all.spawn(move || go_along(folder, seed)))));
}

fn go_along(folder: &Folder, seed: u64) {
    let mut apps = [(); 2].map(|_| {
        let scripts = Scripts::within().with_own(&[folder.0.join("designs")]);
        let app = App::with(scripts, Futuristic.into(), Designs::default());
        app.program.scripts.not_strict();
        app
    });
    let mut d = Dice(0x9E37_79B9_7F4A_7C15 ^ (seed * 7919 + 1));
    let mut down = Vec::new();
    for n in 0..1500 {
        let (what, mfd, slot) = (d.roll(16), d.roll(2) as usize, d.roll(20) as u8);
        let (mut ship, trade, new) = (ship(&mut d), trade(&mut d, true, 5), d.roll(12));
        ship.linked = true;
        let gap = d.of(&[0, 8, 16, 33, 1000]);
        let lets_go = if what < 5 {
            down.push((mfd, slot));
            None
        } else {
            (what < 9 && !down.is_empty()).then(|| down.remove(0))
        };
        for (i, app) in apps.iter_mut().enumerate() {
            let forget = |app: &App| if i == 1 { app.program.scripts.forget() };
            match new {
                0 => app.program.ship = ship.clone(),
                1 => app.program.mfds[mfd].trade = trade.clone(),
                _ => {}
            }
            app.now += gap;
            forget(app);
            let panel = app.panels[mfd];
            match (what, lets_go) {
                (0..5, _) => app.press(mfd, slot),
                (_, Some((mfd, slot))) => app.release(mfd, slot),
                (9, _) => drop(app.input(MfdInput::DayPressed { panel })),
                (10, _) => drop(app.input(MfdInput::NightPressed { panel })),
                (11, _) => drop(app.input(MfdInput::GainUpPressed { panel })),
                (12, _) => drop(app.input(MfdInput::GainDownPressed { panel })),
                _ => {}
            }
            forget(app);
            let _ = app.frame(0);
        }
        let [kept, fresh] = &apps;
        for (mfd, name) in ["a", "b"].into_iter().enumerate() {
            let at = format!("app {seed}, step {n}, MFD {mfd}, {:?}", kept.page(mfd));
            assert_eq!(kept.page(mfd), fresh.page(mfd), "{at}");
            assert!(kept.program.mfds[mfd].picture == fresh.program.mfds[mfd].picture, "{at}");
            for slot in 0..20 {
                let sends = |app: &App| app.program.snapshots.sends(&device(name), slot).0;
                assert_eq!(sends(kept), sends(fresh), "{at}, slot {slot}");
            }
        }
    }
}

/// The other tests would find such a page.
#[test]
#[should_panic = "gives something else though nothing is new"]
fn a_strict_app_stops_at_a_page_that_changes() {
    let (mut host, _folder) = with_work("n += 1 local x = n");
    host.kept.strict = true;
    runs(&mut host, Futuristic, &mut Place::new(fp::FLY), 1);
}

/// What is kept goes with the files.
#[test]
fn a_new_file_is_asked_at_once() {
    let folder = Folder::new();
    let page = |x: u32| format!("return {{ draw = function(g) g.rect({x}, 0, 9, 9, 0) end }}");
    folder.write(Futuristic, "fly", page(1));
    let mut host = Host::of_app(Some(folder.0.clone()), Futuristic);
    host.kept.strict = false;
    let place = Place::new(fp::FLY);
    let old = place.ask(&mut host, Futuristic, true);
    folder.write(Futuristic, "fly", page(200));
    std::thread::sleep(Duration::from_millis(550));
    assert!(place.ask(&mut host, Futuristic, true) == old, "not before the app looks");
    assert!(host.refresh());
    assert!(place.ask(&mut host, Futuristic, true) != old);
}

/// As above, but with a whole frame of the app.
#[test]
fn the_app_leaves_a_page_alone_while_nothing_is_new() {
    let scripts = Scripts::within();
    let mut app = App::with(scripts, Futuristic.into(), Designs::default());
    app.program.scripts.not_strict();
    let _ = app.frame(16);
    let runs = |app: &App| app.program.scripts.runs(Futuristic);
    for _ in 0..180 {
        let _ = app.frame(16);
    }
    let before = runs(&app);
    for _ in 0..60 {
        let _ = app.frame(16);
    }
    assert!(runs(&app) - before <= 4, "{} runs a second for two MFDs", runs(&app) - before);
}
