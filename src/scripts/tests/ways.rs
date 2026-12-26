//! The ways between the pages of a design and the one of the app, what a press does
//! meanwhile, and what a design that goes wrong can't do.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::time::Duration;

use crate::actions;
use crate::bench::device;
use crate::buttons::{GameAction, GameOutput};
use crate::design::Design::{self, Classic, Futuristic, Modern};
use crate::design::Designs;
use crate::f16::{CurrentPage, PageId, star_citizen as sc};
use crate::futuristic::pages;
use crate::input::MfdInput;
use crate::program::{Go, Program};
use crate::ship::Reading;

use super::super::copy::copy_to;
use super::super::files::Files;
use super::super::{Kept, Scripts, index};
use super::Folder;
use super::app::App;
use super::own::{ALONE, APP, BACK, EXIT, ON_FUTURISTIC, app, called, own, page, wait, why, wrongs};

const FLY: CurrentPage = CurrentPage::Registered(pages::FLY);
const HOME: CurrentPage = CurrentPage::Registered(pages::ALL_PAGES);
/// L1 sends something at once.
const SENDS: &str = "return { draw = print, buttons = function() return { L1 = { action = 'v_starmap' } } end }";

/// Whether L1 of the first panel sends something, and whether it rests.
fn l1(app: &App) -> (bool, bool) {
    let (output, rests) = app.program.snapshots.sends(&device("a"), 0);
    (output.is_some(), rests)
}

/// So long that nothing rests any more.
fn rested() {
    std::thread::sleep(Duration::from_millis(550));
}

fn names(scripts: &Scripts) -> Vec<&str> {
    scripts.names(Classic).0.split_off(Design::READY.len())
}

/// Frames for so long. Whether the app has closed.
fn frames(app: &mut App, long: u64) -> bool {
    (0..long / 20).any(|_| app.frame(20) == Go::Close)
}

/// The finger can be on its way to the name of a design.
#[test]
fn a_page_that_is_back_by_itself_rests() {
    let folder = Folder::new();
    folder.own("alone", "design", ALONE).own("alone", "first", SENDS);
    let mut app = app(&folder, "alone");
    let _ = app.frame(16);
    folder.own("alone", "first", "return {");
    wait();
    let _ = app.frame(16);
    assert_eq!(app.page(0), APP);
    folder.own("alone", "first", SENDS);
    wait();
    let _ = app.frame(16);
    assert_eq!((app.page(0), l1(&app)), (called(&app, "first"), (true, true)));
    rested();
    let _ = app.frame(16);
    assert_eq!(l1(&app), (true, false));
}

/// The files are the same then.
#[test]
fn a_slow_page_that_gets_another_chance_rests_too() {
    let folder = Folder::new();
    folder.own("alone", "design", ALONE).own("alone", "first", SENDS);
    let mut app = app(&folder, "alone");
    let _ = app.frame(16);
    let first = app.page(0);
    app.program.scripts.painted(Classic, first, Duration::from_secs(1));
    let _ = app.frame(16);
    assert_eq!(app.page(0), APP);
    std::thread::sleep(Duration::from_millis(2100));
    let _ = app.frame(16);
    assert_eq!((app.page(0), l1(&app)), (first, (true, true)));
}

#[test]
fn the_page_above_one_that_is_gone_rests() {
    let folder = Folder::new();
    let design = r#"return { api = 1, based_on = "futuristic", pages = { notes = { above = "fly" } } }"#;
    folder.own("mine", "design", design).own("mine", "notes", &page("fly"));
    let mut app = app(&folder, "mine");
    app.program.mfds[0].page = called(&app, "notes");
    let _ = app.frame(16);
    std::fs::remove_dir_all(folder.0.join("designs/mine")).unwrap();
    wait();
    let _ = app.frame(16);
    assert_eq!((app.page(0), l1(&app).1), (FLY, true));
}

/// In the frame in which it fails, and before the picture is there.
#[test]
fn a_page_that_nothing_can_show_does_nothing() {
    let folder = Folder::new();
    // The app has a page with this name, but not for this design.
    let broken = "return { draw = print, buttons = function(seen) if seen.seconds > 1.2 then error('no') end return {} end }";
    folder.own("alone", "design", "return { api = 1, looks = 'classic', home = 'nav' }").own("alone", "nav", broken);
    let mut app = app(&folder, "alone");
    let _ = app.frame(16);
    app.program.show(app.program.next_buttons(Duration::from_millis(1500)), |_| None);
    assert!(app.program.scripts.is_lost(app.page(0)));
    for slot in 0..20 {
        assert_eq!(app.program.snapshots.sends(&device("a"), slot).0, None);
    }
}

/// The script fails only when it draws a finger, and the page below it has other buttons.
#[test]
fn the_buttons_are_those_of_the_page_that_is_drawn() {
    let folder = Folder::new();
    let broken = r#"return { buttons = function() return { L1 = { vjoy = 96 } } end,
      draw = function(g, seen, buttons) if buttons.L1.down then error("no") end end }"#;
    folder.own("mine", "design", r#"return { api = 1, based_on = "futuristic" }"#).own("mine", "all_pages", broken);
    let mut app = app(&folder, "mine");
    app.program.scripts.not_strict();
    for _ in 0..100 {
        let _ = app.frame(16);
    }
    let first = CurrentPage::Registered(pages::ALL_PAGES);
    let sends = |app: &App| app.program.snapshots.sends(&device("a"), 0).0;
    assert_eq!((app.page(0), sends(&app)), (first, Some(GameOutput::VJoy(96))));
    let mfd = &mut app.program.mfds[0];
    mfd.held.press(0, mfd.page, true);
    let _ = app.frame(16);
    assert_eq!(app.page(0), first);
    assert_ne!(sends(&app), Some(GameOutput::VJoy(96)));
}

#[test]
fn one_frame_is_enough_to_leave_a_broken_page() {
    let folder = Folder::new();
    let broken = "return { draw = function(g, seen) if seen.seconds > 1.2 then error('no') end end }";
    folder.own("alone", "design", ALONE).own("alone", "first", broken);
    let mut app = app(&folder, "alone");
    let _ = app.frame(16);
    assert_eq!(app.page(0), called(&app, "first"));
    app.now = 1500;
    let _ = app.frame(16);
    assert_eq!(app.page(0), APP);
    assert_eq!(app.program.snapshots.page_of(&device("a")), Some(PageId::APP));
    assert!(format!("{:?}", app.program.mfds[0].picture).contains("GAME MFD"));
    // A press that was for the page before it chooses no other design.
    app.tap(0, 0);
    assert_eq!((app.page(0), app.program.design, app.program.scripts.on().is_some()), (APP, Classic, true));
    app.tap(0, 2);
    let _ = app.frame(500);
    app.tap(0, 2);
    assert_eq!((app.page(0), app.program.design), (HOME, Futuristic));
}

#[test]
fn the_files_wait_until_no_button_is_down() {
    let folder = Folder::new();
    folder.own("mine", "design", ON_FUTURISTIC).own("mine", "all_pages", &page("trade"));
    let mut app = app(&folder, "mine");
    let load = |app: &App| app.program.scripts.load(Futuristic, HOME);
    app.press(1, 1);
    let before = load(&app);
    folder.own("mine", "all_pages", &page("fly"));
    wait();
    let _ = app.frame(16);
    assert_eq!(load(&app), before);
    app.release(1, 1);
    let _ = app.frame(16);
    assert!(load(&app) != before);
}

#[test]
fn only_exit_closes_the_app_and_the_knob_ends_that() {
    for (slot, knob, closes) in [(EXIT, false, true), (EXIT, true, false), (BACK, false, false), (0, false, false), (12, false, false)] {
        let mut app = App::with(Scripts::default(), Futuristic.into(), Designs::default());
        app.knob(0, 2100);
        app.press(0, slot);
        let mut closed = frames(&mut app, 1000);
        if knob {
            let panel = app.panels[0];
            let _ = app.input(MfdInput::KnobPressed { panel });
        }
        closed |= frames(&mut app, 1000);
        assert_eq!(closed, closes, "{slot}");
    }
}

#[test]
fn the_page_of_the_app_leaves_nothing_behind() {
    let mut app = App::with(Scripts::default(), Futuristic.into(), Designs::default());
    app.tap(0, 0);
    let trade = app.page(0);
    app.knob(0, 2100);
    assert_eq!(app.program.mfds[0].away.map(|away| CurrentPage::Registered(away.page)), Some(trade));
    app.knob(0, 100);
    assert_eq!((app.page(0), app.program.mfds[0].away), (HOME, None));
    app.knob(0, 2100);
    app.tap(0, 1);
    assert_eq!((app.program.design, app.program.mfds[0].away), (Modern, None));
}

/// An MFD that gets the page of the app gets the way back too.
#[test]
fn the_way_back_goes_along_with_a_swap() {
    let folder = Folder::new();
    let swap = "return { draw = print, buttons = function() return { L1 = { app = 'swap' } } end }";
    folder.own("mine", "design", ON_FUTURISTIC).own("mine", "fly", swap);
    let mut app = app(&folder, "mine");
    app.tap(0, 0);
    let trade = app.page(0);
    app.knob(0, 2100);
    app.program.mfds[1].page = FLY;
    let _ = app.frame(16);
    app.tap(1, 0);
    assert_eq!((app.page(0), app.page(1)), (FLY, APP));
    app.tap(1, BACK);
    assert_eq!(app.page(1), trade);
}

#[test]
fn an_unplugged_knob_is_not_held() {
    let mut app = App::with(Scripts::default(), Futuristic.into(), Designs::default());
    let panel = app.panels[0];
    let _ = app.input(MfdInput::KnobPressed { panel });
    let _ = app.input(MfdInput::Unplugged { panel });
    frames(&mut app, 3000);
    assert_eq!(app.page(0), HOME);
}

/// The knob was up again long ago, but the app didn't get to it.
#[test]
fn a_short_press_on_the_knob_stays_short_if_the_app_was_busy() {
    let mut app = App::with(Scripts::default(), Futuristic.into(), Designs::default());
    app.tap(0, 0);
    let panel = app.panels[0];
    let _ = app.input(MfdInput::KnobPressed { panel });
    let _ = app.frame(2100);
    let _ = app.input(MfdInput::RootPressed { panel });
    assert_eq!(app.page(0), HOME);
}

/// It has the colours of Classic, so the keys for them change those.
#[test]
fn day_on_the_page_of_the_app_is_the_one_of_classic() {
    let mut app = App::with(Scripts::default(), Futuristic.into(), Designs::default());
    let _ = app.frame(16);
    app.knob(0, 2100);
    let before = app.program.mfds[0].picture.clone();
    let (panel, look) = (app.panels[0], app.program.mfds[0].futuristic.look);
    let _ = app.input(MfdInput::DayPressed { panel });
    let _ = app.frame(16);
    assert!(app.program.mfds[0].picture != before);
    assert!(app.program.mfds[0].futuristic.look == look);
}

/// A script can say anything, at any length. It counts neither against the memory of a script nor
/// against its time.
#[test]
fn an_error_is_short() {
    let folder = Folder::new();
    folder.own("alone", "design", ALONE).own("alone", "second", "error(string.rep('ä ', 1000000))");
    folder.own("alone", "first", "return { draw = function() error(string.rep('abcde ', 400000)) end }");
    let mut app = app(&folder, "alone");
    let _ = app.frame(16);
    assert_eq!((app.page(0), wrongs(&app).len()), (APP, 2));
    for wrong in wrongs(&app) {
        assert!(wrong.chars().count() < 400 && wrong.starts_with("first.luau:1: ") | wrong.starts_with("second.luau:1: "), "{wrong}");
    }
    let picture = format!("{:?}", app.program.mfds[0].picture);
    let is_said = |text: &&str| ["ABCDE", "Ä Ä"].iter().any(|said| text.to_uppercase().contains(said));
    let said: Vec<_> = picture.split('"').skip(1).step_by(2).filter(is_said).collect();
    assert!(said.len() > 4 && said.iter().all(|text| text.chars().count() <= 24), "{said:?}");
}

#[test]
fn an_error_without_a_file_says_the_page() {
    let folder = Folder::new();
    folder.own("mine", "design", ON_FUTURISTIC).own("mine", "all_pages", &page("nothing"));
    let mut app = app(&folder, "mine");
    let _ = app.frame(16);
    assert_eq!(wrongs(&app), ["all_pages: L1: there is no page nothing"]);
}

/// The computer may have been busy.
#[test]
fn files_that_took_too_long_get_another_chance() {
    let folder = Folder::new();
    folder.own("mine", "design", ON_FUTURISTIC).own("mine", "trade", "while true do end");
    let mut app = app(&folder, "mine");
    let load = |app: &App| app.program.scripts.load(Futuristic, HOME);
    let first = load(&app);
    assert!(wrongs(&app)[0].contains("too long"), "{:?}", wrongs(&app));
    wait();
    let _ = app.frame(16);
    assert_eq!(load(&app), first, "not at once");
    std::thread::sleep(Duration::from_millis(2100));
    let _ = app.frame(16);
    let second = load(&app);
    assert!(second != first);
    for more in [true, false] {
        std::thread::sleep(Duration::from_millis(2600));
        let before = load(&app);
        let _ = app.frame(16);
        assert_eq!(load(&app) != before, more, "three are enough");
    }
}

#[test]
fn a_design_can_have_another_folder_and_there_is_still_room() {
    let folder = Folder::new();
    let designs = folder.0.join("designs");
    for name in 'a'..='g' {
        folder.own(&name.to_string(), "design", "return { api = 1, based_on = 'modern' }");
    }
    let mut app = App::with(folder.own_scripts(), Classic.into(), Designs::default());
    app.knob(0, 2100);
    let load = |app: &App| app.program.scripts.load(Classic, APP);
    let before = load(&app);
    for name in 'a'..='g' {
        std::fs::rename(designs.join(name.to_string()), designs.join(format!("new {name}"))).unwrap();
    }
    wait();
    let _ = app.frame(16);
    assert_eq!(names(&app.program.scripts).len(), 7);
    assert!(load(&app) != before, "a press on the page of the app was for another design");
    // What was left out can come later.
    folder.own("one more", "design", "return { api = 1, based_on = 'modern' }");
    wait();
    let _ = app.frame(16);
    assert_eq!(names(&app.program.scripts).len(), 7);
    std::fs::remove_dir_all(designs.join("new a")).unwrap();
    wait();
    let _ = app.frame(16);
    assert!(names(&app.program.scripts).contains(&"one more"));
}

/// The one that was on last time is there, however many there are now, and is on at the start.
#[test]
fn the_start_finds_the_design_of_last_time() {
    let folder = Folder::new();
    let named = "return { api = 1, name = 'Another name', based_on = 'modern' }";
    for name in ["b", "c", "d", "e", "f", "g", "z"] {
        folder.own(name, "design", named);
    }
    folder.own("z", "design", "return { api = 1, name = 'The last one', based_on = 'modern' }");
    let designs = Designs::default().with_own([folder.0.join("designs")]).kept_in([folder.0.join("design.txt")]);
    let scripts = folder.own_scripts();
    designs.save(&own(&scripts, "z"));
    folder.own("a", "design", named);
    let program = Program::new(designs);
    let on = program.scripts.own().iter().find(|own| Some(own.place) == program.scripts.on()).expect("one is on");
    assert_eq!((on.folder.as_str(), program.design), ("z", Modern));
    let folders: Vec<_> = program.scripts.own().iter().map(|own| own.folder.as_str()).collect();
    assert_eq!(folders, ["a", "b", "c", "d", "e", "f", "z"]);
}

#[test]
fn no_two_names_look_the_same() {
    let folder = Folder::new();
    let named = |name: &str| format!("return {{ api = 1, based_on = 'modern', name = {name:?} }}");
    folder
        .own("a", "design", &named("Same"))
        .own("b", "design", &named("SAME"))
        .own("c", "design", &named("a"))
        .own("d", "design", &named("classic"))
        .own("a long name for a design 1", "design", &named("X"))
        .own("a long name for a design 2", "design", &named("X"));
    let scripts = folder.own_scripts();
    let mut names = names(&scripts);
    names.sort();
    assert_eq!(names, ["a", "a 2", "a long name for a 2", "a long name for a de", "b", "d"]);
}

#[cfg(target_os = "linux")]
#[test]
fn folders_that_only_a_computer_can_tell_apart() {
    let folder = Folder::new();
    folder.own("Mine", "design", ON_FUTURISTIC).own("mine", "design", ON_FUTURISTIC);
    let mut scripts = folder.own_scripts();
    assert_eq!(scripts.own().len(), 1);
    assert_eq!(scripts.own()[0].folder, "Mine");
    std::fs::remove_dir_all(folder.0.join("designs/Mine")).unwrap();
    wait();
    assert!(scripts.refresh());
    let folders: Vec<_> = scripts.own().iter().map(|own| own.folder.as_str()).collect();
    assert_eq!(folders, ["mine"]);
    // A space at the end is lost in the file that keeps the choice.
    folder.own(" two ", "design", ON_FUTURISTIC);
    let designs = Designs::default().kept_in([folder.0.join("design.txt")]);
    let scripts = folder.own_scripts();
    designs.save(&own(&scripts, " two "));
    assert_eq!(designs.load(&scripts), own(&scripts, " two "));
}

#[cfg(target_os = "linux")]
#[test]
fn a_link_is_the_file_behind_it() {
    let folder = Folder::new();
    folder.own("mine", "design", ON_FUTURISTIC);
    let (real, link) = (folder.0.join("real.luau"), folder.0.join("designs/mine/trade.luau"));
    std::fs::write(&real, page("fly")).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    // This one says that it is empty, and has hardly an end.
    std::os::unix::fs::symlink("/proc/self/pagemap", folder.0.join("designs/mine/fly.luau")).unwrap();
    let mut app = app(&folder, "mine");
    assert_eq!(wrongs(&app).len(), 1);
    assert!(wrongs(&app)[0].contains("fly.luau"), "{:?}", wrongs(&app));
    std::fs::write(&real, "return {").unwrap();
    wait();
    let _ = app.frame(16);
    assert_eq!(wrongs(&app).len(), 2);
}

/// Its file has changed since the last look.
#[test]
fn a_design_is_turned_on_as_it_is_now() {
    let folder = Folder::new();
    folder.own("mine", "design", ON_FUTURISTIC);
    let scripts = folder.own_scripts();
    let mine = own(&scripts, "mine");
    let mut app = App::with(scripts, Futuristic.into(), Designs::default());
    folder.own("mine", "design", "return { api = 1, based_on = 'modern' }");
    app.knob(0, 2100);
    app.tap(0, 3);
    assert_eq!((app.program.scripts.on(), app.program.design), (mine.own, Modern));
    // The pages that stand for All pages there, on the MFD with the button and on the other one.
    assert_eq!((app.page(0), app.page(1)), (CurrentPage::Registered(PageId::SYS), CurrentPage::Registered(PageId::ROOT)));
    // It has none of the pages of Futuristic.
    assert!(app.program.scripts.is_lost(FLY));
}

#[test]
fn the_page_before_can_be_one_that_a_design_has_not_got() {
    let folder = Folder::new();
    folder
        .own("alone", "design", "return { api = 1, looks = 'futuristic', home = 'switch_game' }")
        .own("alone", "switch_game", "return { draw = print, buttons = function(seen) return { L1 = { page = seen.last.game } } end }");
    let mut app = app(&folder, "alone");
    let _ = app.frame(16);
    assert_eq!((wrongs(&app), app.page(0)), (vec![], called(&app, "switch_game")));
}

#[test]
fn what_says_what_a_design_is_has_its_limits() {
    let pages = |n: usize| {
        let pages: Vec<_> = (0..n).map(|i| format!("p{i} = {{}}")).collect();
        format!("return {{ api = 1, based_on = 'modern', pages = {{ {} }} }}", pages.join(", "))
    };
    // None of them has a file, and that is another matter.
    assert!(!why(&pages(50)).contains("there can be 50"));
    assert!(why(&pages(51)).contains("there can be 50"));
    for name in ["os", "loadstring", "require", "collectgarbage", "math.random"] {
        let why = why(&format!("return {{ api = 1, based_on = 'modern', name = {name} and 5 or {{}} }}"));
        assert!(why.contains("table"), "{name}: {why}");
    }
}

/// A file of a person counts for the design below it, and for no other one.
#[test]
fn which_file_a_name_means() {
    let folder = Folder::new();
    folder.own("mine", "keys", "return {}");
    let files = Files { app: None, own: Some(folder.0.join("designs/mine")), below: Some(Futuristic) };
    let full = |name: &str, from: Option<&str>| files.full(name, from).map_err(|_| ());
    assert_eq!(full("keys", None).unwrap(), "keys");
    assert_eq!(full("keys", Some("futuristic")).unwrap(), "keys");
    assert_eq!(full("keys", Some("common")).unwrap(), "common/keys");
    assert_eq!(full("keys", Some("modern")).unwrap(), "modern/keys");
    assert_eq!(full("trade", None).unwrap(), "futuristic/trade");
    for name in ["other/keys", "../keys", "common/../keys", "/keys", "common/keys/x", "Keys", ""] {
        assert!(full(name, None).is_err(), "{name}");
    }
}

#[test]
fn a_copy_says_what_comes_of_it() {
    let folder = Folder::new();
    let designs: PathBuf = folder.0.join("designs");
    for name in 'a'..='g' {
        let said = copy_to(&designs, "classic", &name.to_string()).unwrap();
        assert!(said.contains("is a choice of the DESIGN button"), "{said}");
    }
    assert!(copy_to(&designs, "classic", "A").unwrap_err().contains("is there already"));
    assert!(copy_to(&designs, "classic", "h").unwrap().contains("room for seven designs"));
}

/// The pages in Rust step in, and nothing there may be easier to do by mistake.
#[test]
fn the_page_behind_a_broken_script_is_as_strict() {
    for design in [Classic, Modern] {
        let folder = Folder::new();
        folder.write(design, "root", "return {").write(design, "ship", "return {");
        let mut app = App::with(folder.scripts(), design.into(), Designs::default());
        let _ = app.frame(16);
        assert!(wrongs(&app).iter().any(|wrong| wrong.contains("root.luau")), "{:?}", wrongs(&app));
        assert_eq!(app.page(0), CurrentPage::Registered(PageId::ROOT));
        // EXIT.
        app.press(0, 10);
        assert!(!frames(&mut app, 500));
        let panel = app.panels[0];
        assert!(app.input(MfdInput::SlotReleased { panel, slot: 10 }) != Go::Close);
        assert!(!frames(&mut app, 3000), "it was let go");
        app.press(0, 10);
        assert!(frames(&mut app, 2000), "it was held");

        app.program.mfds[0].page = CurrentPage::Registered(sc::PG_SHIP_OPS);
        let mut sends = |shields| {
            app.program.ship.controls.shields = shields;
            let _ = app.frame(16);
            [4, 9, 12].map(|slot| match app.program.snapshots.sends(&device("a"), slot).0 {
                Some(GameOutput::Action(action)) => Some(action),
                _ => None,
            })
        };
        let last = [actions::SELF_DESTRUCT, actions::EJECT].map(|action| Some(action.alone()));
        let off = actions::SHIELD_POWER.tap_within(actions::POWER_TAP);
        for (shields, switch) in [
            (Reading::Is(true), Some(off)),
            (Reading::Is(false), Some(GameAction::tap("v_power_set_shields_on"))),
            (Reading::NotFitted, None),
        ] {
            assert_eq!(sends(shields), [last[0], last[1], switch]);
        }
        assert!(wrongs(&app).iter().any(|wrong| wrong.contains("ship.luau")), "{:?}", wrongs(&app));
    }
}

/// The page has just come under the finger. It counts when that pressed, not when it let go.
#[test]
fn a_press_on_a_page_that_has_just_come_chooses_nothing() {
    let folder = Folder::new();
    let broken = "return { draw = function(g, seen) if seen.seconds > 1.2 then error('no') end end }";
    folder.own("alone", "design", ALONE).own("alone", "first", broken);
    // FORGET, and a design.
    for slot in [7, 2] {
        let mut app = app(&folder, "alone");
        app.program.mfds[0].memory.of(Classic).keep(vec![("a".into(), Kept::Number(1.0))]);
        let which = app.program.scripts.which(Classic);
        app.program.mfds[0].memory.of(which).keep(vec![("a".into(), Kept::Number(1.0))]);
        app.now = 1500;
        let _ = app.frame(16);
        assert_eq!(app.page(0), APP);
        app.press(0, slot);
        assert!(!frames(&mut app, 700));
        app.release(0, slot);
        let _ = app.frame(16);
        let keeps = |app: &App| app.program.mfds[0].memory.get(which).iter().count();
        assert_eq!((app.page(0), app.program.design, keeps(&app)), (APP, Classic, 1), "{slot}");
        app.tap(0, slot);
        assert!(keeps(&app) == 0 || app.program.design == Futuristic, "{slot}");
    }
}

/// Four frames a second are few, but they aren't a stall.
#[test]
fn the_knob_takes_as_long_with_slow_frames() {
    let mut app = App::with(Scripts::default(), Classic.into(), Designs::default());
    let panel = app.panels[0];
    let _ = app.input(MfdInput::KnobPressed { panel });
    let _ = app.frame(0);
    let took = (1..40).find(|_| {
        let _ = app.frame(200);
        app.page(0) == APP
    });
    assert_eq!(took, Some(10));
}

/// Such as a program for text on Windows does.
#[test]
fn a_file_can_begin_with_a_mark() {
    let folder = Folder::new();
    folder.own("mine", "design", &format!("\u{feff}{ON_FUTURISTIC}")).own("mine", "trade", &format!("\u{feff}{}", page("fly")));
    let app = app(&folder, "mine");
    assert_eq!(wrongs(&app), [""; 0]);
}

/// `GAME_MFD_LUA` is typed by hand.
#[test]
fn what_is_no_folder_with_designs_does_not_count() {
    let has = |value: &OsStr| Scripts::named(value).hosts[index(Classic)].is_some();
    for off in ["off", "Off", "OFF"] {
        assert!(!has(off.as_ref()), "{off}");
    }
    let folder = Folder::new();
    for wrong in ["on", "0", "no/such/folder"].map(OsStr::new).into_iter().chain([folder.0.as_os_str()]) {
        assert!(has(wrong), "{wrong:?}");
    }
    folder.write(Modern, "root", SENDS);
    assert!(!has(folder.0.as_os_str()) && Scripts::named(folder.0.as_os_str()).hosts[index(Modern)].is_some());
}

/// The app was started in the folder of the program, say, and the first place is above it.
#[test]
fn the_folder_can_come_in_any_of_its_places() {
    let folder = Folder::new();
    let places = [folder.0.join("here/designs"), folder.0.join("designs")];
    let mut scripts = Scripts::default().with_own(&places);
    assert!(scripts.own().is_empty());
    folder.own("mine", "design", ON_FUTURISTIC);
    wait();
    assert!(scripts.refresh());
    assert_eq!(names(&scripts), ["Mine"]);
}

/// The one that is on stays.
#[test]
fn designs_that_come_back_do_not_make_too_many() {
    let folder = Folder::new();
    for name in 'a'..='g' {
        folder.own(&name.to_string(), "design", ON_FUTURISTIC);
    }
    let mut scripts = folder.own_scripts();
    let (here, away) = (folder.0.join("designs/a"), folder.0.join("away"));
    std::fs::rename(&here, &away).unwrap();
    wait();
    assert!(scripts.refresh());
    folder.own("z", "design", ON_FUTURISTIC);
    wait();
    assert!(scripts.refresh());
    let folders = |scripts: &Scripts| scripts.own().iter().map(|own| own.folder.clone()).collect::<String>();
    assert_eq!(folders(&scripts), "bcdefgz");
    let last = own(&scripts, "z");
    scripts.put_on(last.own);
    std::fs::rename(&away, &here).unwrap();
    wait();
    assert!(scripts.refresh());
    assert_eq!(folders(&scripts), "abcdefz");
}

/// Nobody has seen the page before the end of the frame in which the other one was lost.
#[test]
fn a_slow_frame_takes_nothing_from_that_time() {
    let folder = Folder::new();
    let broken = "return { draw = function(g, seen) if seen.seconds > 1.2 then error('no') end end }";
    folder.own("alone", "design", ALONE).own("alone", "first", broken);
    let mut app = app(&folder, "alone");
    app.now = 1500;
    let _ = app.frame(16);
    assert_eq!(app.page(0), APP);
    // That one took so long.
    let _ = app.frame(600);
    app.tap(0, 2);
    assert_eq!((app.page(0), app.program.design), (APP, Classic));
    let _ = app.frame(500);
    app.tap(0, 2);
    assert_eq!(app.program.design, Futuristic);
}
