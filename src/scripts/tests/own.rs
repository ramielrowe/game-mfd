//! Designs that a person makes: how they stand on those of the app, and what happens when
//! they come, change, fail and go.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::buttons::AppKey;
use crate::classic::settings::MfdSettings;
use crate::design::Design::{self, Classic, Futuristic, Modern};
use crate::design::{Choice, Designs};
use crate::f16::{CurrentPage, PageId, star_citizen as sc};
use crate::futuristic::{self, pages};
use crate::modern::Light;
use crate::program::Go;
use crate::seen::Seen;
use crate::ship::SeatMode;
use crate::stand::Stand;

use super::super::copy::copy_to;
use super::super::files::{self, WITHIN};
use super::super::{Kept, Own, Scripts, Which};
use super::Folder;
use super::app::App;

pub(super) const APP: CurrentPage = CurrentPage::Registered(PageId::APP);
/// On the page of the app.
pub(super) const BACK: u8 = 5;
const FORGET: u8 = 7;
pub(super) const EXIT: u8 = 9;

pub(super) const ON_FUTURISTIC: &str = r#"return { api = 1, name = "Mine", based_on = "futuristic" }"#;
pub(super) const ALONE: &str = r#"return { api = 1, looks = "classic", home = "first", pages = { first = {}, second = {} } }"#;
/// A page where L1 opens the page `to`, and L2 counts.
pub(super) fn page(to: &str) -> String {
    format!(
        "return {{
          draw = function(g, seen) g.rect(0, 0, 100, 100, 0xffffff) end,
          buttons = function(seen) return {{
            L1 = {{ page = '{to}' }}, L2 = {{ remember = {{ count = (seen.memory.count or 0) + 1 }} }},
          }} end,
        }}"
    )
}

/// Waits until the files are looked at again.
pub(super) fn wait() {
    std::thread::sleep(Duration::from_millis(600));
}

/// The one in this folder.
pub(super) fn own(scripts: &Scripts, folder: &str) -> Choice {
    let all = Designs::default().all(scripts);
    let place = scripts.own().iter().position(|own| own.folder == folder).expect("it is there");
    all[Design::READY.len() + place].clone()
}

/// The app with the design in this folder on.
pub(super) fn app(folder: &Folder, design: &str) -> App {
    let scripts = folder.own_scripts();
    let choice = own(&scripts, design);
    App::with(scripts, choice, Designs::default())
}

pub(super) fn wrongs(app: &App) -> Vec<String> {
    app.program.scripts.wrongs(app.program.design)
}

/// What is wrong with a design that has this in its `design.luau`.
pub(super) fn why(design: &str) -> String {
    let folder = Folder::new();
    folder.own("mine", "design", design);
    let mut scripts = folder.own_scripts();
    let choice = own(&scripts, "mine");
    scripts.put_on(choice.own);
    scripts.wrongs(choice.looks).join("\n")
}

/// The page with this name of the design that is on.
pub(super) fn called(app: &App, name: &str) -> CurrentPage {
    CurrentPage::Registered(app.program.scripts.about(|about| about.called(name)).unwrap().unwrap())
}

#[test]
fn all_scripts_are_in_the_program() {
    let within: BTreeSet<_> = WITHIN.iter().map(|(name, _)| name.to_string()).collect();
    assert_eq!(within.len(), WITHIN.len(), "each once");
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts");
    let mut there = BTreeSet::new();
    for design in ["classic", "modern", "futuristic", "common"] {
        for file in std::fs::read_dir(folder.join(design)).unwrap() {
            let path = file.unwrap().path();
            assert_eq!(path.extension().unwrap(), "luau");
            there.insert(format!("{design}/{}", path.file_stem().unwrap().to_str().unwrap()));
        }
    }
    assert_eq!(within, there);
}

/// The program runs these unless it is told otherwise.
#[test]
fn the_scripts_in_the_program_draw_the_app() {
    let scripts = Scripts::within();
    let (settings, my) = (MfdSettings::default(), futuristic::State::default());
    for (page, own) in [
        (sc::PG_NAV_OPS, Own::Classic(&settings)),
        (sc::PG_NAV_OPS, Own::Modern(Light::Night)),
        (pages::FLY, Own::Futuristic(&my)),
    ] {
        let design = own.design();
        assert_eq!(scripts.wrongs(design), [""; 0]);
        assert!(scripts.load(design, CurrentPage::Registered(page)) > 0);
        let stand = Stand::new(page, SeatMode::Flight);
        let seen = Seen { design, scripts: &scripts, ..stand.seen() };
        assert!(scripts.slots(&seen, &own).is_some(), "{}", design.name());
    }
}

/// One file is enough, and all other pages are those of the app.
#[test]
fn a_design_can_change_one_page() {
    let folder = Folder::new();
    folder.own("mine", "design", ON_FUTURISTIC).own("mine", "trade", &page("fly"));
    let mut app = app(&folder, "mine");
    assert_eq!(wrongs(&app), [""; 0]);
    let _ = app.frame(16);
    let home = app.program.mfds[0].picture.clone();
    app.tap(0, 0);
    assert_eq!(app.page(0), CurrentPage::Registered(pages::TRADE));
    app.tap(0, 1);
    let place = app.program.scripts.on().unwrap();
    let kept = |which: Which| app.program.mfds[0].memory.get(which).iter().next().map(|(_, kept)| kept.clone());
    assert_eq!(kept(Which::Own(place)), Some(Kept::Number(1.0)));
    assert_eq!(kept(Futuristic.into()), None, "that is another design");
    app.tap(0, 0);
    assert_eq!(app.page(0), CurrentPage::Registered(pages::FLY));

    // It looks like Futuristic, but for its name.
    let mut plain = App::with(Scripts::default(), Futuristic.into(), Designs::default());
    let _ = plain.frame(16);
    let built_in = plain.program.mfds[0].picture.clone();
    assert!(home != built_in);
    let is_name = |text: &str| ["Mine", "Futuristic"].contains(&text);
    let words = |picture: &crate::canvas::Picture| {
        let words = format!("{picture:?}");
        words.split('"').skip(1).step_by(2).filter(|word| !is_name(word)).map(str::to_string).collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(words(&home), words(&built_in));
}

/// The example of the guide: a page of the app with one button more.
#[test]
fn a_page_can_be_made_of_the_one_below_it() {
    let folder = Folder::new();
    folder.own("mine", "design", ON_FUTURISTIC).own("mine", "trade", r#"
        local page = require("futuristic/trade")
        return {
          buttons = function(seen)
            local at = page.buttons(seen)
            at.L5 = { kind = "once", name = "Star\nmap", action = "v_starmap" }
            return at
          end,
          draw = page.draw,
          center = page.center,
        }"#);
    let mut app = app(&folder, "mine");
    app.tap(0, 0);
    assert_eq!((app.page(0), wrongs(&app)), (CurrentPage::Registered(pages::TRADE), vec![]));
    let mfd = &app.program.mfds[0];
    let common = crate::seen::Common {
        ship: &app.program.ship,
        registry: &app.program.registry,
        in_use: 2,
        design_key: true,
        design: Futuristic,
        scripts: &app.program.scripts,
        now: Duration::from_millis(app.now),
    };
    let slots = app.program.scripts.slots(&Seen::new(mfd, common), &mfd.own(Futuristic)).unwrap();
    assert!(slots.outputs.contains_key(&4), "{:?}", slots.outputs);
    assert!(format!("{:?}", mfd.picture).contains("Star"));
}

/// The pages of the app use the file of a person too, if it has the name of the one they need.
#[test]
fn a_shared_file_counts_for_the_pages_below() {
    let folder = Folder::new();
    folder
        .write(Futuristic, "colors", "return { 1 }")
        .write(Futuristic, "fly", "local c = require('colors') return { draw = function(g) g.rect(c[1], 0, 1, 1, 0) end }")
        .own("mine", "design", ON_FUTURISTIC)
        .own("mine", "colors", "local below = require('futuristic/colors') return { below[1] + 1 }");
    let mut scripts = folder.scripts().with_own(&[folder.0.join("designs")]);
    let stand = Stand::new(pages::FLY, SeatMode::Flight);
    let x = |scripts: &Scripts| {
        let seen = Seen { scripts, ..stand.seen() };
        let state = crate::futuristic::State::default();
        let drawing = scripts.draw(&seen, &super::super::Own::Futuristic(&state)).expect("it is drawn");
        format!("{:?}", drawing.page)
    };
    assert!(x(&scripts).contains("x: 1.0"), "{}", x(&scripts));
    let mine = own(&scripts, "mine");
    scripts.put_on(mine.own);
    assert_eq!(scripts.wrongs(Futuristic), [""; 0]);
    assert!(x(&scripts).contains("x: 2.0"), "{}", x(&scripts));
}

#[test]
fn a_file_that_needs_itself_is_told_where_the_other_one_is() {
    let folder = Folder::new();
    folder.own("mine", "design", ON_FUTURISTIC).own("mine", "trade", "return require('trade')");
    let mut app = app(&folder, "mine");
    let wrong = wrongs(&app).join("\n");
    assert!(wrong.contains("in a circle") && wrong.contains("futuristic/trade"), "{wrong}");
    // The one of the app is there instead.
    app.tap(0, 0);
    assert_eq!(app.page(0), CurrentPage::Registered(pages::TRADE));
    folder.own("mine", "trade", "return require('futuristic/trade')");
    wait();
    let _ = app.frame(16);
    assert_eq!(wrongs(&app), [""; 0]);
}

#[test]
fn a_design_says_what_it_is() {
    for (design, wanted) in [
        ("return { api = 1, based_on = 'modern' }", ""),
        ("return { api = 1, looks = 'modern', home = 'nav' }", "there is no page nav"),
        ("return { based_on = 'modern' }", "it needs api = 1"),
        ("return { api = 2, based_on = 'modern' }", "a newer version"),
        ("return { api = 0, based_on = 'modern' }", "it needs api = 1"),
        ("return { api = 1 }", "it needs based_on, or looks"),
        ("return { api = 1, looks = 'modern' }", "it needs a home"),
        ("return { api = 1, looks = 'modern', based_on = 'modern' }", "the same as there"),
        ("return { api = 1, based_on = 'mine' }", "classic, modern or futuristic"),
        ("return { api = 1, basedon = 'modern' }", "there is no field basedon"),
        ("return { api = 1, based_on = 'modern', pages = { notes = { abov = 'nav' } } }", "notes: there is no field abov"),
        ("return { api = 1, based_on = 'modern', pages = { notes = { above = 'nothing' } } }", "no page nothing"),
        ("return { api = 1, based_on = 'modern', pages = { nav = {} } }", "the app knows the page nav"),
        ("return { api = 1, based_on = 'modern', pages = { ['../x'] = {} } }", "no name of a page"),
        ("return 5", "gives back a table"),
        ("while true do end", "too long"),
        ("return {", "design.luau"),
        ("return require('trade')", "design.luau"),
    ] {
        let why = why(design);
        assert_eq!(why.is_empty(), wanted.is_empty(), "{design}: {why}");
        assert!(why.contains(wanted), "{design}: {why}");
    }
}

#[test]
fn names_fit_and_are_never_the_same() {
    let folder = Folder::new();
    let named = |name: &str| format!("return {{ api = 1, based_on = 'modern', name = {name:?} }}");
    folder
        .own("a", "design", &named("Same"))
        .own("b", "design", &named("Same"))
        .own("c", "design", &named("Classic"))
        .own("d", "design", &named("  A name that\n is far too long for it "))
        .own("modern", "design", &named("Left out"))
        .own(".git", "design", &named("Left out"));
    let scripts = folder.own_scripts();
    let (names, on) = scripts.names(Modern);
    assert_eq!(names, ["Classic", "Modern", "Futuristic", "a", "b", "c", "A name that is far t"]);
    assert_eq!(names[on], "Modern");
}

/// There is a button for each on the page of the app.
#[test]
fn only_as_many_as_there_are_buttons_for() {
    let folder = Folder::new();
    for name in 'a'..='k' {
        folder.own(&name.to_string(), "design", ON_FUTURISTIC);
    }
    assert_eq!(folder.own_scripts().names(Classic).0.len(), 10);
}

/// It never shows anything that is built in, but for the page of the app itself.
#[test]
fn a_design_can_be_entirely_its_own() {
    let folder = Folder::new();
    folder.own("alone", "design", ALONE).own("alone", "first", &page("second")).own("alone", "second", &page("nav"));
    let mut app = app(&folder, "alone");
    let first = called(&app, "first");
    assert_eq!(app.page(0), first);
    // It has no page `nav`. So the script of the page that names it is out at once.
    app.tap(0, 0);
    assert_eq!(app.page(0), APP);
    assert!(wrongs(&app).join("\n").contains("nav"), "{:?}", wrongs(&app));
    assert_eq!(app.page(1), first, "the other MFD goes on");
    // The page that is lost is no way back.
    app.tap(0, BACK);
    assert_eq!(app.page(0), first);

    app.tap(0, 0);
    assert_eq!(app.page(0), APP, "it is still out");
    folder.own("alone", "second", &page("first"));
    wait();
    let _ = app.frame(16);
    assert_eq!(app.page(0), called(&app, "second"), "it is back by itself");
    app.tap(0, 0);
    assert_eq!(app.page(0), first);
}

#[test]
fn if_the_page_of_the_knob_is_broken_there_is_still_the_one_of_the_app() {
    let folder = Folder::new();
    folder.own("alone", "design", ALONE).own("alone", "first", "return {").own("alone", "second", &page("first"));
    let mut app = app(&folder, "alone");
    let _ = app.frame(16);
    assert_eq!((app.page(0), app.page(1)), (APP, APP));
    app.knob(0, 100);
    assert_eq!(app.page(0), APP);
    // From there to a design of the app: L1 is the first. Not at once, as the page could have
    // come under the finger.
    app.tap(0, 0);
    assert_eq!(app.page(0), APP);
    let _ = app.frame(500);
    app.tap(0, 0);
    assert_eq!((app.program.design, app.program.scripts.on()), (Classic, None));
    assert_eq!(app.page(0), CurrentPage::Registered(PageId::ROOT));
    assert_eq!(app.page(1), CurrentPage::Registered(PageId::ROOT));
}

#[test]
fn a_design_without_a_file_that_says_what_it_is_can_still_be_left() {
    let folder = Folder::new();
    folder.own("mine", "trade", &page("fly"));
    let mut app = app(&folder, "mine");
    let _ = app.frame(16);
    assert_eq!(app.page(0), APP);
    assert!(wrongs(&app)[0].contains("there is no file design.luau"));
    folder.own("mine", "design", ON_FUTURISTIC);
    wait();
    let _ = app.frame(16);
    assert_eq!((app.program.design, app.page(0)), (Futuristic, CurrentPage::Registered(pages::ALL_PAGES)));
}

#[test]
fn a_held_knob_opens_the_page_of_the_app() {
    let mut app = App::with(Scripts::default(), Futuristic.into(), Designs::default());
    app.tap(0, 0);
    let trade = app.page(0);
    app.knob(0, 1900);
    assert_eq!(app.page(0), CurrentPage::Registered(pages::ALL_PAGES), "a short press leads home");
    app.tap(0, 0);
    app.knob(0, 2100);
    assert_eq!((app.page(0), app.page(1)), (APP, CurrentPage::Registered(pages::ALL_PAGES)));
    app.tap(0, BACK);
    assert_eq!(app.page(0), trade);
    app.knob(0, 2100);
    app.knob(0, 2100);
    app.tap(0, BACK);
    assert_eq!(app.page(0), trade, "twice is as good as once");
    app.knob(0, 2100);
    app.knob(0, 100);
    assert_eq!(app.page(0), CurrentPage::Registered(pages::ALL_PAGES));
}

#[test]
fn the_page_of_the_app_closes_it_after_a_hold() {
    for long in [false, true] {
        let mut app = App::with(Scripts::default(), Modern.into(), Designs::default());
        app.knob(0, 2100);
        app.press(0, EXIT);
        let mut closed = false;
        for _ in 0..if long { 200 } else { 10 } {
            closed |= app.frame(16) == Go::Close;
        }
        app.release(0, EXIT);
        for _ in 0..200 {
            closed |= app.frame(16) == Go::Close;
        }
        assert_eq!((closed, app.page(0)), (long, APP));
    }
}

#[test]
fn what_is_kept_can_be_forgotten() {
    let folder = Folder::new();
    folder.own("mine", "design", ON_FUTURISTIC).own("mine", "all_pages", &page("fly"));
    let mut app = app(&folder, "mine");
    let place = app.program.scripts.on().unwrap();
    let kept = |app: &App, mfd: usize| app.program.mfds[mfd].memory.get(Which::Own(place)).iter().count();
    app.tap(0, 1);
    app.tap(1, 1);
    app.knob(0, 2100);
    let label = |app: &App| {
        let mut words = format!("{:?}", app.program.mfds[0].picture);
        words.retain(|c| c != ' ');
        words.contains("FORGET")
    };
    assert!(label(&app));
    app.tap(0, FORGET);
    assert_eq!((kept(&app, 0), kept(&app, 1)), (0, 1), "only on this MFD");
    assert!(!label(&app));
}

/// The DESIGN key goes through all of them, and the choice is there at the next start.
#[test]
fn the_design_key_goes_through_those_of_persons_too() {
    let folder = Folder::new();
    folder.own("mine", "design", ON_FUTURISTIC).own("alone", "design", ALONE).own("alone", "first", &page("first"));
    let file = folder.0.join("design.txt");
    let designs = Designs::default().with_own([folder.0.join("designs")]).kept_in([&file]);
    let mut app = App::with(folder.own_scripts(), Classic.into(), designs.clone());
    let name = |app: &App| {
        let (names, on) = app.program.scripts.names(app.program.design);
        names[on].to_string()
    };
    app.program.mfds[0].page = CurrentPage::Registered(PageId::SYS);
    app.program.mfds[1].page = CurrentPage::Registered(sc::PG_COMMODITY);
    for (wanted, word, second) in [
        ("Modern", "modern", sc::PG_COMMODITY),
        ("Futuristic", "futuristic", pages::TRADE),
        ("alone", "alone", PageId("own first")),
    ] {
        app.tap(0, Design::SLOT);
        assert_eq!(name(&app), wanted);
        assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), word);
        assert_eq!(app.page(1), CurrentPage::Registered(second));
        assert_eq!(designs.load(&app.program.scripts).name, wanted);
    }
    // That one has no DESIGN key. The page of the app leads on.
    app.knob(0, 2100);
    app.tap(0, 4);
    assert_eq!((name(&app).as_str(), app.program.design), ("Mine", Futuristic));
    app.knob(1, 2100);
    app.tap(1, 4);
    assert_eq!(app.page(1), CurrentPage::Registered(pages::ALL_PAGES), "the one that is on leads back");
    app.program.mfds[0].page = CurrentPage::Registered(pages::ALL_PAGES);
    app.tap(0, Design::SLOT);
    assert_eq!((name(&app).as_str(), app.program.design), ("Classic", Classic));
}

/// Another design shows the page that is above it.
#[test]
fn a_page_of_its_own_gives_way_to_the_one_above_it() {
    let folder = Folder::new();
    let design = r#"return { api = 1, based_on = "futuristic", pages = {
        notes = { above = "more" }, more = { above = "trade" }, round = { above = "ring" }, ring = { above = "round" },
    } }"#;
    folder.own("mine", "design", design);
    for name in ["notes", "more", "round", "ring"] {
        folder.own("mine", name, &page("notes"));
    }
    for (name, wanted) in [("notes", sc::PG_COMMODITY), ("round", PageId::ROOT)] {
        let mut app = app(&folder, "mine");
        app.program.mfds[1].page = called(&app, name);
        let _ = app.frame(16);
        assert_eq!(wrongs(&app), [""; 0]);
        app.tap(0, Design::SLOT);
        assert_eq!(app.program.design, Classic);
        assert_eq!(app.page(1), CurrentPage::Registered(wanted), "{name}");
    }
}

#[test]
fn a_swap_takes_a_page_of_its_own_along() {
    let folder = Folder::new();
    let design = r#"return { api = 1, based_on = "futuristic", pages = { notes = {} } }"#;
    folder.own("mine", "design", design).own("mine", "notes", "return {
      draw = print, buttons = function(seen) return { L1 = { app = 'swap' } } end }");
    let mut app = app(&folder, "mine");
    app.program.mfds[0].page = called(&app, "notes");
    app.tap(0, 0);
    let home = CurrentPage::Registered(pages::ALL_PAGES);
    assert_eq!((app.page(0), app.page(1)), (home, called(&app, "notes")));
}

/// A design can be put there, changed and taken away while the app runs.
#[test]
fn designs_come_and_go() {
    let folder = Folder::new();
    folder.own("first", "design", ON_FUTURISTIC);
    let mut app = app(&folder, "first");
    app.tap(0, 0);
    folder.own("second", "design", ON_FUTURISTIC);
    wait();
    let _ = app.frame(16);
    assert_eq!(app.program.scripts.own().len(), 2);
    assert_eq!(app.page(0), CurrentPage::Registered(pages::TRADE), "nothing else has changed");

    // Other looks have other pages.
    folder.own("first", "design", "return { api = 1, based_on = 'modern' }");
    wait();
    let _ = app.frame(16);
    assert_eq!(app.program.design, Modern);
    assert_eq!(app.page(0), CurrentPage::Registered(PageId::ROOT));

    std::fs::remove_dir_all(folder.0.join("designs/first")).unwrap();
    wait();
    let _ = app.frame(16);
    assert_eq!((app.program.design, app.program.scripts.on()), (Modern, None));
    let names: Vec<_> = app.program.scripts.own().iter().map(|own| own.folder.as_str()).collect();
    assert_eq!(names, ["second"]);
    let place = app.program.scripts.own()[0].place;
    folder.own("first", "design", ON_FUTURISTIC);
    wait();
    let _ = app.frame(16);
    assert_eq!(app.program.scripts.own().len(), 2);
    assert_eq!(app.program.scripts.own()[1].place, place, "each keeps its place");
}

/// The page is the same in every design, and is worked the same.
#[test]
fn no_design_has_a_say_in_the_page_of_the_app() {
    let mut pictures = Vec::new();
    for design in [Classic, Modern, Futuristic] {
        let mut app = App::with(Scripts::default(), design.into(), Designs::default());
        app.knob(0, 2100);
        let mfd = &app.program.mfds[0];
        assert_eq!(mfd.page, APP);
        let page = app.program.registry.get(PageId::APP).unwrap();
        assert!(matches!(page.get(EXIT), Some(crate::buttons::ButtonKind::App(AppKey::Close))));
        pictures.push(mfd.picture.clone());
    }
    assert!(pictures[0] != pictures[1], "it says which one is on");
}

/// Each error names the file and the line. One in a file of the app names the one that called it
/// too.
#[test]
fn an_error_says_where_it_is() {
    for (work, wanted) in [
        ("g.rect(1, 2)", "fly.luau:3: this is nil, and not a number"),
        ("g.text(1, 1, {}, 5)", "fly.luau:3: this is table, and not a text"),
        ("g.rect(1, 1, 1, 1, -5)", "fly.luau:3: this number is out of range"),
        ("error('no')", "fly.luau:3: no"),
        ("local x = nil; x.y = 1", "fly.luau:3: attempt to index nil with 'y'"),
        ("require('nothing')", "fly.luau:3: the app has no file futuristic/nothing"),
        ("(function() g.rect(1) end)()", "fly.luau:3: this is nil, and not a number"),
        ("F.price({})", "(from fly.luau:3)"),
    ] {
        let folder = Folder::new();
        let text = format!("local F = require('futuristic')\nlocal function f(g, seen)\n {work}\nend\nreturn {{ draw = f }}");
        folder.own("mine", "design", ON_FUTURISTIC).own("mine", "fly", &text);
        let mut app = app(&folder, "mine");
        app.program.mfds[0].page = CurrentPage::Registered(pages::FLY);
        let _ = app.frame(16);
        let wrong = wrongs(&app).join("\n");
        assert!(wrong.contains(wanted), "{work}: {wrong}");
        assert_eq!(wrong.starts_with("futuristic/futuristic.luau:"), work.starts_with("F."), "{wrong}");
    }
}

/// A copy works as it is, and also with any of its files gone.
#[test]
fn a_copy_of_a_design_is_the_same_design() {
    for (from, home) in [("classic", PageId::ROOT), ("Modern", PageId::ROOT), ("futuristic", pages::ALL_PAGES)] {
        let folder = Folder::new();
        let designs = folder.0.join("designs");
        copy_to(&designs, from, "My copy").unwrap();
        let mut app = app(&folder, "My copy");
        let _ = app.frame(16);
        assert_eq!((wrongs(&app), app.page(0)), (vec![], CurrentPage::Registered(home)));
        assert_eq!(app.program.scripts.own()[0].name, "My copy");
        let files = std::fs::read_dir(designs.join("My copy")).unwrap().count();
        let its = WITHIN.iter().filter(|(name, _)| name.starts_with(&from.to_lowercase())).count();
        assert_eq!(files, its + 2);
        // There is no page without its script.
        for (name, page) in app.program.scripts.about(|about| about.pages()).unwrap() {
            assert!(files::Files { app: None, own: Some(designs.join("My copy")), below: None }.has(name), "{name}");
            app.program.mfds[1].page = CurrentPage::Registered(page);
            let _ = app.frame(16);
            assert_eq!((wrongs(&app), app.page(1)), (vec![], CurrentPage::Registered(page)), "{name}");
        }
        for (name, _) in WITHIN {
            let Some(name) = name.strip_prefix(&format!("{}/", from.to_lowercase())) else { continue };
            std::fs::remove_file(designs.join(format!("My copy/{name}.luau"))).unwrap();
        }
        wait();
        let _ = app.frame(16);
        assert_eq!((wrongs(&app), app.page(0)), (vec![], CurrentPage::Registered(home)));
    }
}

#[test]
fn a_copy_never_takes_the_place_of_anything() {
    let folder = Folder::new();
    let designs = folder.0.join("designs");
    folder.own("mine", "trade", "-- mine");
    for (from, to) in [
        ("futuristic", "mine"), ("futuristic", "Futuristic"), ("other", "new"), ("modern", ""), ("modern", ".."),
        ("modern", "a/b"), ("modern", "a\\b"), ("modern", " a"), ("modern", ".a"), ("modern", "--help"), ("modern", "a\"b"),
    ] {
        assert!(copy_to(&designs, from, to).is_err(), "{from} {to}");
    }
    assert_eq!(std::fs::read_to_string(designs.join("mine/trade.luau")).unwrap(), "-- mine");
    assert_eq!(std::fs::read_dir(&designs).unwrap().count(), 1);
}

/// Every page of every example, with the ship and the prices that there are without a game.
#[test]
fn the_examples_work() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/examples");
    for design in ["first_design", "other_colors", "sorted_trade", "star_map"] {
        let scripts = Scripts::default().with_own(&[&folder].map(PathBuf::from));
        assert_eq!(scripts.own().len(), 4);
        let choice = own(&scripts, design);
        let mut app = App::with(scripts, choice, Designs::default());
        for (name, page) in app.program.scripts.about(|about| about.pages()).unwrap() {
            app.program.mfds[0].page = CurrentPage::Registered(page);
            let _ = app.frame(16);
            assert_eq!((wrongs(&app), app.page(0)), (vec![], CurrentPage::Registered(page)), "{design}: {name}");
        }
    }
}

/// The key that the app knows nothing about, on L4.
#[test]
fn the_app_keeps_the_order_that_a_script_makes_up() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/examples");
    let scripts = Scripts::default().with_own(&[folder]);
    let choice = own(&scripts, "sorted_trade");
    let mut app = App::with(scripts, choice, Designs::default());
    app.tap(0, 0);
    for sort in ["amount", "name", "price"] {
        app.tap(0, 3);
        let kept = app.program.mfds[0].memory.get(app.program.scripts.which(Futuristic));
        assert_eq!(kept.iter().next(), Some(("sort", &Kept::Text(sort.into()))));
        assert_eq!((wrongs(&app), app.page(0)), (vec![], CurrentPage::Registered(pages::TRADE)));
    }
}

/// The guide shows the first example whole.
#[test]
fn the_guide_has_the_example_as_it_is() {
    let read = |file: &str| {
        let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap();
        text.replace("\r\n", "\n")
    };
    let guide = read("docs/make-it-your-own.md");
    for file in ["star_map/design", "star_map/trade", "first_design/design"] {
        let text = read(&format!("scripts/examples/{file}.luau"));
        let (_, code) = text.split_once("\n\n").expect("it begins with a comment");
        assert!(guide.contains(&format!("```lua\n{code}```")), "{file}");
    }
}
