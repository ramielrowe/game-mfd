//! Broken scripts, and what the app makes of the buttons.

use std::time::{Duration, Instant};

use crate::actions;
use crate::buttons::{GameAction, GameOutput};
use crate::canvas::{Rgb, paint};
use tiny_skia::Pixmap;
use crate::classic::{self, settings::{ColorClass, MfdSettings}};
use crate::design::Design::{Classic, Futuristic, Modern};
use crate::f16::{CurrentPage, formats::FormatKey, star_citizen as sc};
use crate::futuristic::{self, pages};
use crate::seen::{Ask, Seen};
use crate::modern::{self, Light};
use crate::ship::{Reading, SeatMode, ShipState, Warning};
use crate::samples;
use crate::stand::Stand;
use crate::trade::{Listed, TradeKey};

use super::super::host::Host;
use super::super::reference;
use super::super::{Button, Drawing, Kept, Own, Scripts, Wish};
use super::Folder;

const FLY: CurrentPage = CurrentPage::Registered(pages::FLY);

fn stand() -> Stand {
    Stand::new(pages::FLY, SeatMode::Flight)
}

/// The scripts with this one for Fly.
fn fly(text: &str) -> Scripts {
    Folder::new().write(Futuristic, "fly", text).scripts()
}

fn drawn(scripts: &Scripts) -> Option<Drawing> {
    let stand = stand();
    let seen = Seen { scripts, ..stand.seen() };
    scripts.draw(&seen, &Own::Futuristic(&futuristic::State::default()))
}

/// The button L1 of a page where it is `{ <text> }`. `None` if the page fails.
fn l1_in(stand: &Stand, text: &str) -> Option<Button> {
    let page = format!("return {{ buttons = function() return {{ L1 = {{ {text} }} }} end, draw = print }}");
    let scripts = fly(&page);
    let seen = Seen { scripts: &scripts, ..stand.seen() };
    let button = scripts.button(&seen, &Own::Futuristic(&futuristic::State::default()), 0)?;
    Some(button.expect("it is there"))
}

fn l1(text: &str) -> Option<Button> {
    l1_in(&stand(), text)
}

/// A page that does this when it is drawn.
fn drawing(work: &str) -> Option<Drawing> {
    drawn(&fly(&format!("return {{ draw = function(g, seen, buttons)\n{work}\nend }}")))
}

#[test]
fn a_script_that_goes_wrong_gives_way() {
    // What the log says, and the scripts that get to hear it.
    let bad: [(&str, &[&str]); 23] = [
        ("takes too long", &[
            "while true do end",
            "while true do pcall(function() while true do end end) end",
            r#"string.find(string.rep("a", 40), string.rep("a-", 25) .. "b")"#,
            "local t = {} for i = 1, 3e5 do t[i] = i end while true do table.sort(t, function(a, b) return a > b end) end",
        ]),
        ("stack overflow", &["local function f() return 1 + f() end f()"]),
        ("memory", &[
            r#"local s = string.rep("x", 1e9)"#,
            "local t = {} while true do table.insert(t, {}) end",
        ]),
        ("a text to search can have", &[
            r#"string.find(string.rep("a", 1e6), string.rep("a", 5e5) .. "b", 1, true)"#,
            r#"string.rep("a", 1e6):split(string.rep("a", 5e5) .. "b")"#,
            r#"string.match(string.rep("b", 1e6), "[" .. string.rep("a", 1e6) .. "b]*")"#,
        ]),
        // Each letter is compared with all of the set, and nothing can stop that.
        ("what to look for can have", &[
            r#"string.match(string.rep("b", 1e5), "[" .. string.rep("a", 1e6) .. "b]*")"#,
            r#"string.find(string.rep("b", 1e5), "[" .. string.rep("a", 1e5) .. "b]*")"#,
            r#"string.gsub(string.rep("b", 1e5), "[" .. string.rep("a", 1e6) .. "b]*", "")"#,
            r#"for all in string.rep("b", 1e5):gmatch("[" .. string.rep("a", 1e6) .. "b]*") do end"#,
        ]),
        ("can be moved at once", &[
            "table.move({}, 1, 2^30, 2^30)",
            "table.move({}, -2^30, 2^30, 5, {})",
            r#"table.move({}, "1", "1000000000", 5, {})"#,
            "table.move({}, 0/0, 5, 5, {})",
        ]),
        ("too many shapes", &["for i = 1, 100000 do g.path({}, 0) end"]),
        ("too many letters", &[
            r#"for i = 1, 100 do g.text(1, 1, "left", { { text = string.rep("W", 1000), size = 2, color = 0 } }) end"#,
        ]),
        ("too many large or complicated shapes", &[
            // Lines that cross each other.
            r#"local d = {} for i = 1, 19990 do d[i] = { "line", i * 7919 % 768, i % 2 * 768 } end g.path(d, nil, 5, 0)"#,
            r#"local d = {} for i = 1, 19990 do d[i] = { "line", i * 7919 % 768, i % 2 * 768 } end g.path(d, 0)"#,
            r#"for i = 1, 29 do g.symbol({ { "move", 0, 0 }, { "line", 768, 0 }, { "line", 768, 768 }, { "line", 0, 768 } }, 0) end"#,
            r#"for i = 1, 19 do g.text(1, 400, "left", { { text = string.rep("@", 1000), size = 199, color = 0 } }) end"#,
            r#"for i = 1, 1990 do g.path({ { "line", 9, 9 } }, 0, nil, nil, { i % 100, i % 90, 1, 1 }) end"#,
            // Large ones that look simple. Each of these would take from half a second to 13.
            r#"for i = 1, 300 do g.path({ { "move", 0, 400 }, { "line", 768, 400 } }, nil, 760, 0, { 0, 0, 768, 768 }) end"#,
            r#"for i = 1, 300 do g.path({ { "move", 0, 0 }, { "line", 768, 50 }, { "line", 700, 768 }, { "line", 50, 700 } }, 0, nil, nil, { 0, 0, 768, 768 }) end"#,
            r#"local d = {} for i = 1, 19990 do d[i] = { "line", 384 + 9 * math.sin(i), 384 + 9 * math.cos(i) } end g.path(d, nil, 700, 0)"#,
            r#"local d = {} for i = 1, 19990 do d[i] = { "arc", i % 2 * 768, 384, 0.001, true, true } end g.symbol(d, 0)"#,
            r#"for i = 1, 126 do g.text(10, 500, "left", { { text = "▒▒▒▒▒▒▒▒▒▒", size = 500, color = 0, font = "geist light" } }) end"#,
            r#"for i = 1, 500 do g.rect(2, 2, 764, 764, 0, 3, 0, 380) end"#,
        ]),
        ("a text can have 1000 letters", &[
            r#"g.text(10, 100, "left", { { text = string.rep("W", 1001), size = 20, color = 0 } })"#,
        ]),
        ("a text can have 200 pieces", &[
            r#"g.text(1, 1, "left", table.create(5e5, { text = "", size = 20, color = 0 }))"#,
        ]),
        ("too many steps in the path", &[r#"g.path(table.create(30000, { "close" }), 0)"#]),
        ("is no place on the screen", &[
            "g.rect(0/0, 10, 100, 100, 0xff0000)",
            r#"g.path({ { "move", -1e30, 0 }, { "line", 1e30, 1e30 }, { "close" } }, 0)"#,
        ]),
        ("is no size", &[
            "g.rect(1, 1, -5, 5, 0xff0000)",
            "g.rect(1/0, 10, 1/0, 100, 0xff0000, nil, nil, 1/0)",
            r#"g.text(10, 100, "left", { { text = "x", size = 1e9, color = 0 } })"#,
            r#"g.text(10, 100, "left", { { text = "x", size = -5, color = 0 } })"#,
            r#"g.text(10, 100, "left", { { text = "x", size = 0/0, color = 0 } })"#,
        ]),
        ("is no color", &["g.rect(1, 1, 5, 5, 0x1000000)"]),
        ("a line can't end square", &["g.path({}, 0, 1, 0, nil, 'square')"]),
        ("attempt to modify a readonly table", &[
            "seen.flight.speed = 5", "seen.page = nil", "g.rect = nil", "string.rep = nil",
        ]),
        ("`seen` has no hydrogen", &["local x = seen.hydrogen"]),
        ("`flight` has no sped", &["local x = seen.flight.sped"]),
        ("attempt to", &[
            "local x = os.clock()", "local x = math.random()", r#"loadstring("return 1")()"#,
            // Nor can one change what the others see.
            "getmetatable(seen).__index = function() return 5 end",
            "getmetatable(seen.flight).__index = nil",
        ]),
        ("no", &["if seen.seconds > 0 then error('no') end"]),
        ("table", &["error({})"]),
        ("UTF-8", &[r#"g.text(10, 100, "left", { { text = "\xff\xfe", size = 20, color = 0 } })"#]),
    ];
    let mut others = Vec::new();
    for (reason, scripts) in bad {
        for work in scripts {
            let start = Instant::now();
            let scripts = fly(&format!("return {{ draw = function(g, seen, buttons)\n{work}\nend }}"));
            assert!(drawn(&scripts).is_none(), "{work}");
            assert!(start.elapsed() < Duration::from_secs(3), "{work} took {:?}", start.elapsed());
            let why = scripts.trouble(Futuristic, pages::FLY).unwrap();
            if !why.to_lowercase().contains(&reason.to_lowercase()) {
                others.push(format!("{work}: {why}"));
            }
        }
    }
    assert!(others.is_empty(), "{}", others.join("\n"));
}

/// Reading a table can run a script, and that can draw.
#[test]
fn a_shape_can_be_drawn_while_another_one_is_read() {
    let drawing = drawing(r#"
      local function draws(value) g.rect(1, 1, 1, 1, 0) return value end
      g.text(1, 100, draws("left"), setmetatable({ { text = "x", size = 9, color = 0 } }, { __index = draws }))
      g.path(setmetatable({ { "close" } }, { __index = draws, __len = function() return draws(1) end }), 0)
      g.text(1, 1, "left", { setmetatable({ text = "x", size = 9 }, { __index = function() return draws(0) end, }) })"#);
    // The last one has no colour of its own, and is refused.
    assert!(drawing.is_none());
    let drawing = self::drawing(r#"g.text(1, 1, (function() g.rect(1, 1, 1, 1, 0) return "left" end)(), {})"#);
    assert_eq!(drawing.unwrap().page.len(), 2);
}

/// The computer can have been busy with something else.
#[test]
fn a_hiccup_is_no_reason_to_drop_a_page_for_good() {
    let folder = Folder::new();
    folder.write(Futuristic, "fly", "return { draw = print }");
    let mut host = Host::of_app(Some(folder.0.clone()), Futuristic);
    let wait = |host: &mut Host, ms| {
        std::thread::sleep(Duration::from_millis(ms));
        host.with(pages::FLY, |_, _, _| Ok(())).is_some()
    };
    for time in 1..=3 {
        assert!(wait(&mut host, 0), "{time}");
        let load = host.load(FLY);
        let slow = host.with(pages::FLY, |_, _, _| Ok(std::thread::sleep(Duration::from_millis(250))));
        assert_eq!(slow, None);
        assert_ne!(host.load(FLY), load);
        host.refresh();
        assert!(!wait(&mut host, 0), "not at once");
        assert!(!wait(&mut host, 2100), "only when no button is down");
        let load = host.load(FLY);
        host.refresh();
        assert_eq!(host.load(FLY) != load, time < 3, "the third time it stays out");
    }
    assert!(!wait(&mut host, 0));
}

/// Slow calls end soon, also if there are only a few of them.
#[test]
fn a_page_that_is_always_slow_is_dropped() {
    let folder = Folder::new();
    folder.write(Futuristic, "fly", "return { draw = print }");
    let mut host = Host::of_app(Some(folder.0.clone()), Futuristic);
    let start = Instant::now();
    while host.with(pages::FLY, |_, _, _| Ok(std::thread::sleep(Duration::from_millis(150)))).is_some() {
        assert!(start.elapsed() < Duration::from_secs(2));
    }
    assert!(host.trouble(pages::FLY).unwrap().contains("too long"));
}

#[test]
fn a_page_that_is_slow_to_paint_is_dropped() {
    let folder = Folder::new();
    folder.write(Futuristic, "fly", "return { draw = print }");
    let after = |each: u64, count: u32| {
        let scripts = folder.scripts();
        for _ in 0..count {
            std::thread::sleep(Duration::from_millis(12));
            scripts.painted(Futuristic, FLY, Duration::from_millis(each));
        }
        scripts.trouble(Futuristic, pages::FLY)
    };
    assert!(after(250, 1).unwrap().contains("paint"), "one alone that is far too slow");
    assert!(after(150, 100).unwrap().contains("paint"), "many that are slow");
    assert_eq!(after(150, 5), None, "a few");
    assert_eq!(after(4, 100), None, "as fast as usual");
}

#[test]
fn what_is_odd_but_harmless_is_drawn() {
    let odd = [
        "",
        r#"g.path({ { "line", 5, 5 }, { "close" } }, 0x101010, 2, 0xff)"#,
        r#"g.path({}, 0x101010, 2, 0xff)"#,
        "g.rect(-5000, -5000, 9999, 9999, 0x101010, 9999, 0xffffff, 9999)",
        r#"g.path({ { "move", 5, 5 }, { "arc", 5, 5, 0 }, { "arc", 700, 9, 1, true, true } }, 1, 9, 2, { 9, 9, 0, 0 })"#,
        r#"g.text(10, 100, "left", {})"#,
        r#"g.text(10, 100, "right", { { text = "Übergröße \0 \u{1F600}\n", size = 500, color = 1 } })"#,
        "print(seen, nil, 5)",
    ];
    for work in odd {
        let drawing = drawing(work).unwrap_or_else(|| panic!("{work} fails"));
        let mut picture = crate::canvas::Picture::new(crate::canvas::Rgb(0, 0, 0));
        picture.shapes = drawing.page;
        paint(&picture, 1.0);
    }
}

#[test]
fn a_file_that_is_no_page_is_left_out() {
    for text in [
        "", "return 5", "return {}", "return { draw = 5 }", "return {", "error('no')", "while true do end",
        "return require('fly')", "return require('futuristic/fly')", "return require('../fly')",
        "return require('/fly')", "return require('common/../fly')", "return require('a/b/c')", "return require('nothing')",
        "return { draw = print, keys = { 1 } }", "return { draw = print, keys = { 0/0, 5 } }",
    ] {
        assert!(drawn(&fly(text)).is_none(), "{text}");
    }
    let long = format!("-- {}\nreturn {{ draw = print }}", "x".repeat(300_000));
    assert!(drawn(&fly(&long)).is_none(), "too long");
    // Luau doesn't check bytecode. This is the program `return { draw = print }`, more or less.
    let scripts = Folder::new().write(Futuristic, "fly", [6, 3, 0, 0, 0, 0]).scripts();
    assert!(drawn(&scripts).is_none(), "bytecode");
    assert!(drawn(&fly("return { draw = print }")).is_some());
}

/// Each file runs once, and a broken one doesn't take the others along.
#[test]
fn files_share_what_they_need() {
    let folder = Folder::new();
    folder
        .share("shared", "return { count = 0 }")
        .write(Futuristic, "fly", "local s = require('common/shared') s.count += 1 return { draw = function(g) g.rect(s.count, 0, 1, 1, 0) end }")
        .write(Futuristic, "ship", "local s = require('common/shared') s.count += 1 return { draw = print }")
        .write(Futuristic, "work", "return {");
    let shapes = drawn(&folder.scripts()).unwrap().page;
    assert!(format!("{shapes:?}").contains("x: 2.0"), "{shapes:?}");
}

#[test]
fn a_button_sends_and_does_what_it_says() {
    let action = |name| Some(GameOutput::Action(GameAction::tap(name)));
    let sends = |text| l1(text).unwrap().sends;
    assert_eq!(sends(r#"action = "v_starmap""#), action("v_starmap"));
    assert_eq!(sends("vjoy = 96"), Some(GameOutput::VJoy(96)));
    let both = l1(r#"action = "v_set_flight_mode", page = "ship", label = "Flight""#).unwrap();
    assert_eq!(both.wish.page, Some(pages::SHIP));
    assert_eq!(both.clone().wish_after(false), None, "the press was for another button");
    assert_eq!(both.clone().wish_after(true), Some(both.wish));
    let all = l1(r#"choose = { list = "goods", id = "Gold" }, prices = "price", remember = { b = 1, a = "x", c = true }, app = "swap""#);
    let wish = Wish {
        choose: Some((Listed::Goods, Some("Gold".into()))),
        prices: Some(TradeKey::Price),
        remember: vec![
            ("a".into(), Kept::Text("x".into())),
            ("b".into(), Kept::Number(1.0)),
            ("c".into(), Kept::Yes(true)),
        ],
        app: Some(Ask::Swap),
        ..Wish::default()
    };
    assert_eq!(all.unwrap(), Button { wish, ..Button::default() });
    assert!(l1(r#"app = "close""#).unwrap().closes_app);
    for wrong in [
        r#"action = "v_nothing""#, "vjoy = 1", r#"control = "nothing""#, r#"page = "nothing""#,
        r#"prices = "nothing""#, r#"app = "nothing""#,  "row = 1", r#"choose = "Gold""#,
        r#"choose = { list = "nothing" }"#, r#"choose = { id = "Gold" }"#, r#"planet = "Mars""#,
        r#"planet = "Bloom""#, r#"prices = "price", planet = "Crusader""#,
        r#"action = "v_starmap", vjoy = 96"#, r#"action = "v_starmap", control = "gear""#,
        r#"app = "close", page = "ship""#, r#"app = "close", action = "v_starmap""#,
        "remember = { a = {} }", "remember = { 5 }", "remember = { a = 0/0 }",
        "remember = { a = string.rep('x', 1001) }", "action = 5",
    ] {
        assert_eq!(l1(wrong), None, "{wrong}");
    }
}

/// How long a hold takes, and what ends it, is never up to a script.
#[test]
fn what_is_dangerous_has_to_be_held_by_itself() {
    let sends = |text: &str| l1(text).unwrap().sends;
    for action in [actions::EJECT, actions::SELF_DESTRUCT, actions::LEAVE_SEAT, actions::JETTISON_VOLATILE] {
        let button = format!("action = {:?}", action.name);
        assert_eq!(sends(&button), Some(GameOutput::Action(action.alone())));
    }
    for group in [actions::ENGINE_POWER, actions::SHIELD_POWER, actions::WEAPON_POWER, actions::ALL_POWER] {
        assert_eq!(l1(&format!("action = {:?}", group.name)), None, "it needs to know what is on");
    }
    // The same action starts a trip and ends it.
    let go = l1(&format!("action = {:?}, rests = false", actions::QUANTUM_GO.name));
    assert!(go.unwrap().rests);
}

#[test]
fn power_goes_off_only_when_it_is_held() {
    for (name, group) in [
        ("engines", actions::ENGINE_POWER),
        ("shields", actions::SHIELD_POWER),
        ("weapons", actions::WEAPON_POWER),
        ("all_power", actions::ALL_POWER),
    ] {
        for (state, hold) in [
            (Reading::Is(true), Some(true)),
            (Reading::Unknown, Some(true)),
            (Reading::Is(false), Some(false)),
            (Reading::NotFitted, None),
        ] {
            let stand = stand().ship(|ship| {
                let c = &mut ship.controls;
                (c.engines, c.shields, c.weapons, c.all_power) = (state, state, state, state);
            });
            let button = l1_in(&stand, &format!("control = {name:?}")).unwrap();
            let on = || match group.press {
                crate::buttons::Press::Confirm { tap, .. } => GameAction::tap(tap.unwrap()),
                _ => unreachable!(),
            };
            let wanted = hold.map(|hold| match hold {
                true => group.tap_within(actions::POWER_TAP),
                false => on(),
            });
            assert_eq!(button.sends, wanted.map(GameOutput::Action), "{name} {state:?}");
        }
    }
}

#[test]
fn a_page_has_only_the_buttons_that_there_are() {
    let buttons = |text: &str| {
        let scripts = fly(&format!("return {{ buttons = function() return {{ {text} }} end, draw = print }}"));
        let (stand, my) = (stand(), futuristic::State::default());
        let seen = Seen { scripts: &scripts, ..stand.seen() };
        scripts.slots(&seen, &Own::Futuristic(&my)).map(|slots| {
            let mut slots: Vec<_> = slots.outputs.into_keys().collect();
            slots.sort();
            slots
        })
    };
    let sends = r#"{ action = "v_starmap" }"#;
    let all = [("L1", 0), ("L5", 4), ("B1", 5), ("B5", 9), ("R5", 10), ("R1", 14), ("T5", 15), ("T1", 19)];
    for (name, slot) in all {
        assert_eq!(buttons(&format!("{name} = {sends}")), Some(vec![slot]), "{name}");
    }
    for wrong in ["L6", "L0", "A1", "l1", "[1]", "[0]"] {
        assert_eq!(buttons(&format!("{wrong} = {sends}")), None, "{wrong}");
    }
    assert_eq!(buttons("L1 = 5"), None);
    assert_eq!(buttons("gain_up = { page = 'ship' }"), Some(vec![]));
}

/// One that is only there when it is asked for would do something without a label.
#[test]
fn a_button_that_is_not_in_the_table_is_none() {
    let scripts = fly(r#"local all = setmetatable({}, { __index = function(_, name) return { page = "ship" } end })
      return { buttons = function() return all end, draw = print }"#);
    let (stand, my) = (stand(), futuristic::State::default());
    let seen = Seen { scripts: &scripts, ..stand.seen() };
    assert_eq!(scripts.button(&seen, &Own::Futuristic(&my), 0), Some(None));
    assert_eq!(scripts.gain(&seen, &Own::Futuristic(&my), true), Some(None));
}

/// Whatever a script paints: what the app has to say stands on a ground of its own.
#[test]
fn a_script_hides_neither_the_alerts_nor_a_hold() {
    let all = |ship: &mut ShipState, warning| {
        for name in ["PROX", "MISL", "HIT", "SHLD"] {
            samples::light(ship, name, warning);
        }
        ship.readouts.flight.as_mut().unwrap().hydrogen_fuel = Some(if warning.is_lit() { 25 } else { 90 });
    };
    let settings = MfdSettings::default();
    let my = futuristic::State::default();
    let folder = Folder::new();
    let picture = |stand: &Stand, design, color: Rgb| {
        let Rgb(r, g, b) = color;
        let color = u32::from_be_bytes([0, r, g, b]);
        let page = format!("return {{ draw = function(g) g.rect(0, 0, 768, 768, {color}) end }}");
        folder.write(Classic, "nav", &page).write(Modern, "nav", &page).write(Futuristic, "fly", &page);
        let scripts = folder.scripts();
        let seen = Seen { scripts: &scripts, ..stand.seen() };
        let picture = match design {
            Classic => classic::draw(&seen, &settings),
            Modern => modern::draw(&seen, Light::Standard),
            Futuristic => futuristic::draw(&seen, &my),
        };
        paint(&picture, 1.0)
    };
    let differ = |a: &Pixmap, b: &Pixmap| a.pixels().iter().zip(b.pixels()).filter(|(a, b)| a != b).count();
    for (design, page) in [(Classic, sc::PG_NAV_OPS), (Modern, sc::PG_NAV_OPS), (Futuristic, pages::FLY)] {
        // The colour of everything that could be written there, and the one of the ground.
        let colors: Vec<_> = match design {
            Classic => [ColorClass::Highlight, ColorClass::Negative, ColorClass::Primary].map(|c| settings.color(c)).to_vec(),
            Modern => vec![Rgb::hex(0xffc42e), Rgb::hex(0xff4a3d), Rgb::hex(0xf4f6f2)],
            Futuristic => vec![Rgb::hex(0xffb020), Rgb::hex(0xe0302a), Rgb::hex(0xffffff)],
        };
        for color in colors.into_iter().chain([Rgb(0, 0, 0)]) {
            let mut stand = Stand::new(page, SeatMode::Flight);
            let mut quiet = Stand::new(page, SeatMode::Flight);
            all(&mut quiet.ship, Warning::Nominal);
            let quiet = picture(&quiet, design, color);
            for warning in [Warning::Minor, Warning::Major] {
                all(&mut stand.ship, warning);
                let count = differ(&quiet, &picture(&stand, design, color));
                assert!(count > 1000, "{design:?} {color:?} {warning:?}: only {count} pixels");
            }
            // On either ground a hold says the same in the same colours, but for the places
            // around it.
            let hold = |color, action| {
                let mut stand = Stand::new(page, SeatMode::Flight);
                all(&mut stand.ship, Warning::Nominal);
                let stand = stand.hold(10, action, Duration::from_millis(700));
                picture(&stand, design, color)
            };
            for (action, low) in [(actions::EJECT, 450), (actions::JETTISON_VOLATILE, 494)] {
                let (here, plain) = (hold(color, action), hold(Rgb(1, 2, 3), action));
                for (x, y) in (250..low).flat_map(|y| (250..518).map(move |x| (x, y))) {
                    let same = here.pixel(x, y) == plain.pixel(x, y);
                    assert!(same || low > 450 && design == Futuristic, "{design:?} {color:?} at {x}, {y}");
                }
                // The title of this one is wider than the rest.
                if design == Modern && low > 450 {
                    for x in 196..572 {
                        assert_eq!(here.pixel(x, 318), plain.pixel(x, 318), "{color:?} at {x}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_rocker_sends_nothing() {
    let gain = |text: &str| {
        let scripts = fly(&format!("return {{ buttons = function() return {{ gain_up = {{ {text} }} }} end, draw = print }}"));
        let (stand, my) = (stand(), futuristic::State::default());
        let seen = Seen { scripts: &scripts, ..stand.seen() };
        let own = Own::Futuristic(&my);
        (scripts.gain(&seen, &own, false), scripts.gain(&seen, &own, true)).1
    };
    assert!(gain(r#"page = "ship""#).unwrap().is_some());
    for wrong in [r#"action = "v_starmap""#, "vjoy = 96", r#"control = "gear""#, r#"control = "aim_marks""#, r#"app = "close""#, r#"app = "swap""#, r#"app = "next_design""#] {
        assert_eq!(gain(wrong), None, "{wrong}");
    }
}

/// The app never does what the built-in button there would, in the frame a script fails.
#[test]
fn a_failure_is_another_load() {
    let scripts = fly("return { draw = function() error('no') end }");
    let load = scripts.load(Futuristic, FLY);
    assert_eq!(scripts.load(Futuristic, FLY), load);
    assert!(drawn(&scripts).is_none());
    let failed = scripts.load(Futuristic, FLY);
    assert_ne!(failed, load);
    assert!(drawn(&scripts).is_none());
    assert_eq!(scripts.load(Futuristic, FLY), failed, "it is not asked again");
    // The other pages work as before, and so does an MFD that shows one of them.
    let other = CurrentPage::Registered(pages::SHIP);
    assert_eq!(scripts.load(Futuristic, other), load);
}

#[test]
fn a_changed_file_is_read_again() {
    let folder = Folder::new();
    folder.write(Futuristic, "fly", "return {");
    let mut host = Host::of_app(Some(folder.0.clone()), Futuristic);
    let load = host.load(FLY);
    let works = |host: &mut Host| host.with(pages::FLY, |_, _, _| Ok(())).is_some();
    assert!(!works(&mut host));
    std::thread::sleep(Duration::from_millis(600));
    host.refresh();
    assert_eq!(host.load(FLY), load, "nothing has changed");
    std::fs::write(folder.0.join("futuristic/.fly.luau.swp"), "an editor").unwrap();
    std::thread::sleep(Duration::from_millis(600));
    host.refresh();
    assert_eq!(host.load(FLY), load, "that is no script");
    folder.write(Futuristic, "fly", "return { draw = print }");
    host.refresh();
    assert_eq!(host.load(FLY), load, "not looked at so soon");
    std::thread::sleep(Duration::from_millis(600));
    host.refresh();
    assert_ne!(host.load(FLY), load);
    assert!(works(&mut host));
}

/// `WRITE_TYPES=1 cargo test` writes the file anew.
#[test]
fn what_is_written_down_is_up_to_date() {
    for (file, text) in [
        (concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/types.luau"), reference::types()),
        (concat!(env!("CARGO_MANIFEST_DIR"), "/docs/script-reference.md"), reference::reference()),
    ] {
        if std::env::var_os("WRITE_TYPES").is_some() {
            std::fs::write(file, &text).unwrap();
        }
        // Git on Windows may end the lines in another way.
        let written = std::fs::read_to_string(file).unwrap().replace("\r\n", "\n");
        assert_eq!(written, text);
    }
}

#[test]
fn every_action_that_is_written_down_works() {
    let text = reference::reference();
    let (_, actions) = text.split_once("## Actions").unwrap();
    let (actions, numbers) = actions.split_once("## vJoy buttons").unwrap();
    let lists = actions.lines().filter(|line| line.starts_with("**"));
    let names: Vec<_> = lists.flat_map(|line| line.split('`').skip(1).step_by(2)).collect();
    assert!(names.len() > 80, "{}", names.len());
    for name in names {
        assert!(l1(&format!("action = {name:?}")).is_some_and(|button| button.sends.is_some()), "{name}");
    }
    assert_eq!(numbers.lines().filter(|line| line.contains("| ")).count(), 1 + actions::VBUTTONS.len());
}

#[test]
fn the_buttons_of_vjoy_and_the_shared_files_are_written_down() {
    let numbers: Vec<_> = reference::VJOY.iter().map(|(number, ..)| *number).collect();
    assert_eq!(numbers, actions::VBUTTONS);
    let text = |file: &str| super::super::files::WITHIN.iter().find(|(name, _)| *name == file).unwrap().1;
    let lua = mlua::Lua::new();
    let file: mlua::Table = lua.load(text("common/vjoy")).eval().unwrap();
    assert_eq!(file.clone().pairs::<String, u32>().count(), numbers.len());
    for (number, name, _) in reference::VJOY {
        assert_eq!(file.get::<u32>(*name).unwrap(), *number, "{name}");
    }
    let shared = super::super::files::WITHIN.iter().map(|(name, _)| *name).filter(|name| name.starts_with("common/"));
    assert!(shared.eq(reference::SHARED.iter().map(|(name, _)| *name)));
}

/// The pen can do what is written down, and nothing else.
#[test]
fn all_that_the_pen_can_do_is_written_down() {
    let lua = mlua::Lua::new();
    let (pen, _) = super::super::pen::pen(&lua).unwrap();
    let mut can: Vec<_> = pen.pairs::<String, mlua::Value>().map(|pair| pair.unwrap().0).collect();
    can.sort();
    let mut written: Vec<_> = reference::PEN.iter().map(|(name, ..)| name.to_string()).collect();
    written.sort();
    assert_eq!(can, written);
}

/// The button L1 of NAV in Classic, where it is `{ <text> }`.
fn classic_l1(text: &str) -> Option<Button> {
    let page = format!("return {{ buttons = function() return {{ L1 = {{ {text} }} }} end, draw = print }}");
    let scripts = Folder::new().write(Classic, "nav", &page).scripts();
    let stand = Stand::new(sc::PG_NAV_OPS, SeatMode::Flight);
    let seen = Seen { scripts: &scripts, ..stand.seen() };
    Some(scripts.button(&seen, &Own::Classic(&MfdSettings::default()), 0)?.expect("it is there"))
}

#[test]
fn only_pages_of_the_game_go_in_the_row() {
    let row = |text| classic_l1(text).map(|button| button.wish.row);
    assert_eq!(row("row = 3"), Some(Some(FormatKey::Slot(2))));
    assert_eq!(row(r#"pick = "trade""#), Some(Some(FormatKey::Pick(sc::PG_COMMODITY))));
    for wrong in [
        "row = 0", "row = 4", r#"pick = "filters""#, r#"pick = "root""#, r#"pick = "nothing""#,
        r#"row = 1, pick = "nav""#, r#"row = 1, page = "nav""#, r#"pick = "nav", page = "ship""#,
        r#"row = 1, app = "close""#,
    ] {
        assert_eq!(classic_l1(wrong), None, "{wrong}");
    }
    // Futuristic has no row.
    assert_eq!([l1("row = 1"), l1(r#"pick = "nav""#)], [None, None]);
}

/// A script can make a copy of what it sees, and change that. The one of the app stays as it is.
#[test]
fn a_copy_can_be_changed_and_nothing_else() {
    let copy = "local c = table.clone(seen) c.page = 'x' c.more = 5 assert(c.page == 'x' and seen.page == 'fly')
        assert(not pcall(function() return c.pagee end)) g.rect(1, 1, 1, 1, 0)";
    assert_eq!(drawing(copy).expect("it can be copied").page.len(), 1);
    for work in [
        "seen.page = 'x'", "seen.more = 5", "rawset(seen, 'page', 'x')", "setmetatable(seen, nil)", "table.clear(seen)",
        "getmetatable(seen).__index = print", "rawset(getmetatable(seen), '__index', print)",
        "setmetatable(getmetatable(seen), {})", "table.insert(seen.designs, 'x')", "seen.alerts.x = 1",
    ] {
        assert!(drawing(work).is_none(), "{work}");
    }
}
