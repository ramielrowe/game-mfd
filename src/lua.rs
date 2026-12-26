//! A trial, not meant to stay: Classic's NAV page and Futuristic's Fly from scripts in Luau.
//!
//! `GAME_MFD_LUA` names a folder with `classic/nav.luau` and `futuristic/fly.luau` in it.
//! Each file gives back a table with three functions:
//!
//! - `buttons(seen)`: what is on each slot. What a button sends is a name from
//!   [`crate::actions`], or a control such as `gear`, for which the app picks the action
//!   that fits the ship.
//! - `draw(g, seen)`: the page.
//! - `middle(g, seen)`: the part that gives way while a button is held.
//!
//! If anything goes wrong, the page is the one that is built in, until the file changes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use mlua::{Function, Lua, Table, Value, VmState};
use tracing::{info, warn};

use crate::actions::{self, ACTIONS, SWITCHES, Switch, VBUTTONS};
use crate::buttons::{ButtonKind, GameAction, Slots};
use crate::canvas::{self, Align, Cap, Font, Join, Rgb, Run, Seg, Shape, width};
use crate::classic::settings::{ColorClass, MfdSettings};
use crate::design::Design;
use crate::f16::formats::{FORMAT_COUNT, FormatKey};
use crate::f16::star_citizen::PG_NAV_OPS;
use crate::f16::{self, CurrentPage, Page, PageId};
use crate::futuristic::{self, Look, keys::{Deed, Key, Keys, Kind}, pages};
use crate::limits::{self, Level};
use crate::seen::Seen;
use crate::ship::{Controls, Deploy, MasterMode, QuantumPhase, Reading, SeatMode};

/// How long one call may take, and how much memory the script may use.
const TIME: Duration = Duration::from_millis(50);
const MEMORY: usize = 16 << 20;
/// How often the files are looked at for a change.
const LOOK: Duration = Duration::from_millis(500);

type Shapes = Arc<Mutex<Vec<Shape>>>;

struct Script {
    lua: Lua,
    page: Table,
    pen: Table,
    shapes: Shapes,
    /// When the call that is running has to be over.
    until: Arc<Mutex<Option<Instant>>>,
}

pub struct Host {
    folder: PathBuf,
    /// The file of the page, without its ending.
    file: &'static str,
    /// `None` while the files are no use.
    script: Option<Script>,
    changed: Vec<SystemTime>,
    looked: Instant,
}

/// The script's page, if one is asked for and this is the page it is for.
fn with<T>(seen: &Seen, work: impl FnOnce(&Script) -> mlua::Result<T>) -> Option<T> {
    static HOSTS: OnceLock<Option<[Mutex<Host>; 2]>> = OnceLock::new();
    let which = match seen.page {
        CurrentPage::Registered(PG_NAV_OPS) => 0,
        CurrentPage::Registered(pages::FLY) => 1,
        _ => return None,
    };
    let hosts = HOSTS.get_or_init(|| {
        let folder = PathBuf::from(std::env::var_os("GAME_MFD_LUA")?);
        let host = |design: &str, file| Mutex::new(Host::new(folder.join(design), file));
        Some([host("classic", "nav"), host("futuristic", "fly")])
    });
    hosts.as_ref()?[which].lock().unwrap_or_else(PoisonError::into_inner).with(work)
}

impl Host {
    pub fn new(folder: PathBuf, file: &'static str) -> Self {
        let mut host = Self { folder, file, script: None, changed: Vec::new(), looked: Instant::now() };
        host.load();
        host
    }

    fn times(&self) -> Vec<SystemTime> {
        let files = std::fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut times: Vec<_> = files.filter_map(|f| f.metadata().ok()?.modified().ok()).collect();
        times.sort();
        times
    }

    fn load(&mut self) {
        self.changed = self.times();
        self.script = match Script::new(&self.folder, self.file) {
            Ok(script) => {
                info!("{} is the script in {}", self.file, self.folder.display());
                Some(script)
            }
            Err(e) => {
                warn!("{} is the one that is built in: {e}", self.file);
                None
            }
        };
    }

    fn with<T>(&mut self, work: impl FnOnce(&Script) -> mlua::Result<T>) -> Option<T> {
        if self.looked.elapsed() > LOOK {
            self.looked = Instant::now();
            if self.times() != self.changed {
                self.load();
            }
        }
        let script = self.script.as_ref()?;
        *script.until.lock().unwrap() = Some(Instant::now() + TIME);
        let done = work(script);
        *script.until.lock().unwrap() = None;
        match done {
            Ok(done) => Some(done),
            Err(e) => {
                warn!("{} is the one that is built in: {e}", self.file);
                self.script = None;
                None
            }
        }
    }
}

fn wrong(what: impl Into<String>) -> mlua::Error {
    mlua::Error::runtime(what.into())
}

impl Script {
    fn new(folder: &Path, file: &str) -> mlua::Result<Self> {
        let lua = Lua::new();
        lua.set_memory_limit(MEMORY)?;
        let until: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(Some(Instant::now() + TIME)));
        let clock = until.clone();
        lua.set_interrupt(move |_| match *clock.lock().unwrap() {
            Some(until) if Instant::now() > until => Err(wrong("the script takes too long")),
            _ => Ok(VmState::Continue),
        });
        // Only files beside the page.
        let from = folder.to_path_buf();
        let require = lua.create_function(move |lua, name: String| {
            if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err(wrong(format!("{name} is no name of a file here")));
            }
            read(lua, &from, &name)
        })?;
        lua.globals().set("require", require)?;
        let (pen, shapes) = pen(&lua)?;
        lua.sandbox(true)?;
        let page = read(&lua, folder, file)?;
        Ok(Self { lua, page, pen, shapes, until })
    }

    fn buttons(&self, seen: &Table) -> mlua::Result<BTreeMap<u8, Button>> {
        let buttons: Table = self.page.get::<Function>("buttons")?.call(seen)?;
        buttons.pairs::<u8, Table>().map(|pair| {
            let (slot, button) = pair?;
            Ok((slot, Button::read(&button)?))
        }).collect()
    }

    fn drawn(&self, what: &str, seen: &Table) -> mlua::Result<Vec<Shape>> {
        self.shapes.lock().unwrap().clear();
        self.page.get::<Function>(what)?.call::<()>((&self.pen, seen))?;
        Ok(std::mem::take(&mut *self.shapes.lock().unwrap()))
    }
}

fn read(lua: &Lua, folder: &Path, name: &str) -> mlua::Result<Table> {
    let file = folder.join(format!("{name}.luau"));
    let text = std::fs::read_to_string(&file).map_err(|e| wrong(format!("{}: {e}", file.display())))?;
    lua.load(text).set_name(format!("@{name}.luau")).eval()
}

/// What the script says about one button.
struct Button {
    send: Option<Send>,
    vjoy: Option<u32>,
    goes_to: Option<String>,
    row: Option<Value>,
    rests: bool,
}

enum Send {
    Control(String),
    Action(String),
}

impl Button {
    fn read(b: &Table) -> mlua::Result<Self> {
        let control: Option<String> = b.get("control")?;
        let action: Option<String> = b.get("action")?;
        Ok(Self {
            send: control.map(Send::Control).or(action.map(Send::Action)),
            vjoy: b.get("vjoy")?,
            goes_to: b.get("goes_to")?,
            row: b.get("row")?,
            rests: b.get::<Option<bool>>("rests")?.unwrap_or(false),
        })
    }

    /// The same as a key of Futuristic. `tabs` are the built-in ones, which know where
    /// each leads.
    fn key(&self, controls: &Controls, tabs: &Keys) -> mlua::Result<Option<Key>> {
        if let Some(Value::Integer(i)) = self.row {
            return Ok(tabs.get(4 + i as u8).cloned());
        }
        let key = Key::new(Kind::Once, "");
        let page = |name: &str| match name {
            "flight_settings" => Some(pages::FLIGHT_SETTINGS),
            "seat_mode" => Some(pages::FLY_SEAT),
            _ => None,
        };
        let key = match self.kind(controls, &page)? {
            None => return Ok(None),
            Some(ButtonKind::GameAction { action, .. }) => key.sends(action),
            Some(ButtonKind::VJoy { vbutton, .. }) => key.vjoy(vbutton),
            Some(ButtonKind::PageSelect { destination, .. }) => key.does(Deed::Open(destination)),
            Some(other) => return Err(wrong(format!("Futuristic has no {other:?}"))),
        };
        Ok(Some(if self.rests { key.rests() } else { key }))
    }

    /// The same as a button of a page. The label is only for the script itself.
    fn kind(&self, controls: &Controls, pages: &dyn Fn(&str) -> Option<PageId>) -> mlua::Result<Option<ButtonKind>> {
        let label = String::new();
        if let Some(send) = &self.send {
            let action = match send {
                Send::Control(name) => control(name, controls)?,
                Send::Action(name) => Some(action(name)?),
            };
            return Ok(action.map(|action| ButtonKind::GameAction { label, action }));
        }
        if let Some(vbutton) = self.vjoy {
            if !VBUTTONS.contains(&vbutton) {
                return Err(wrong(format!("there is no vJoy button {vbutton}")));
            }
            return Ok(Some(ButtonKind::VJoy { label, vbutton }));
        }
        if let Some(name) = &self.goes_to {
            let destination = pages(name).ok_or_else(|| wrong(format!("there is no page {name}")))?;
            return Ok(Some(ButtonKind::PageSelect { label, destination }));
        }
        Ok(match &self.row {
            Some(Value::String(s)) if s == "swap" => Some(ButtonKind::Format(FormatKey::Swap)),
            Some(Value::Integer(i)) if (1..=FORMAT_COUNT as i64).contains(&(*i).into()) => {
                Some(ButtonKind::Format(FormatKey::Slot(*i as usize - 1)))
            }
            Some(Value::Number(i)) if (1.0..=FORMAT_COUNT as f64).contains(i) => {
                Some(ButtonKind::Format(FormatKey::Slot(*i as usize - 1)))
            }
            None => None,
            Some(other) => return Err(wrong(format!("the row has no {other:?}"))),
        })
    }
}

/// The action with this name, held in the way it has to be.
fn action(name: &str) -> mlua::Result<GameAction> {
    if let Some(action) = ACTIONS.iter().find(|a| a.name == name) {
        return Ok(*action);
    }
    let known = SWITCHES.iter().flat_map(|s| [s.on, s.off, s.toggle]).find(|n| *n == name);
    known.map(GameAction::tap).ok_or_else(|| wrong(format!("there is no action {name}")))
}

/// What a press of this control sends now. `None` if the ship hasn't got it.
fn control(name: &str, c: &Controls) -> mlua::Result<Option<GameAction>> {
    let part = |s: Switch, state| s.press(actions::deployed(state));
    Ok(match name {
        "gear" => part(actions::GEAR, c.gear),
        "wings" => part(actions::WINGS, c.wings),
        "vtol" => part(actions::VTOL, c.vtol),
        "lights" => actions::LIGHTS.press(c.lights),
        "master_mode" => actions::master_mode(c),
        "quantum" => actions::quantum_step(c),
        _ => return Err(wrong(format!("there is no control {name}"))),
    })
}

/// One step of a shape.
fn step(s: &Table) -> mlua::Result<Seg> {
    let n = |i: i32| s.raw_get::<f32>(i);
    Ok(match s.raw_get::<String>(1)?.as_str() {
        "move" => Seg::Move(n(2)?, n(3)?),
        "line" => Seg::Line(n(2)?, n(3)?),
        "arc" => Seg::Arc { x: n(2)?, y: n(3)?, r: n(4)?, large: false, sweep: s.raw_get(5)? },
        "close" => Seg::Close,
        other => return Err(wrong(format!("a shape has no {other}"))),
    })
}

fn font(name: Option<&str>) -> mlua::Result<Font> {
    Ok(match name {
        None => Font::CascadiaMono,
        Some("geist light") => Font::GeistLight,
        Some("geist regular") => Font::GeistRegular,
        Some("geist medium") => Font::GeistMedium,
        Some("geist semibold") => Font::GeistSemiBold,
        Some(other) => return Err(wrong(format!("there is no font {other}"))),
    })
}

fn pen(lua: &Lua) -> mlua::Result<(Table, Shapes)> {
    let shapes = Shapes::default();
    let pen = lua.create_table()?;
    let to = shapes.clone();
    pen.set("rect", lua.create_function(move |_, (x, y, w, h, fill, line, color, radii): (f32, f32, f32, f32, Option<u32>, Option<f32>, Option<u32>, Option<Value>)| {
        let line = line.zip(color.map(Rgb::hex));
        let radii = match radii {
            None => [0.0; 4],
            Some(Value::Table(t)) => [t.raw_get(1)?, t.raw_get(2)?, t.raw_get(3)?, t.raw_get(4)?],
            Some(Value::Integer(r)) => [r as f32; 4],
            Some(Value::Number(r)) => [r as f32; 4],
            Some(other) => return Err(wrong(format!("{other:?} is no radius"))),
        };
        to.lock().unwrap().push(Shape::Rect { x, y, w, h, radii, fill: fill.map(Rgb::hex), line });
        Ok(())
    })?)?;
    let to = shapes.clone();
    pen.set("text", lua.create_function(move |_, (x, base, text, size, color): (f32, f32, String, f32, u32)| {
        let run = Run { text, font: Font::CascadiaMono, size, color: Rgb::hex(color), spacing: 0.0, equal_digits: false };
        to.lock().unwrap().push(Shape::Text { x, base, align: Align::Left, runs: vec![run] });
        Ok(())
    })?)?;
    let to = shapes.clone();
    pen.set("shape", lua.create_function(move |_, (steps, color): (Vec<Table>, u32)| {
        let d = steps.iter().map(step).collect::<mlua::Result<_>>()?;
        to.lock().unwrap().push(Shape::Symbol { d, fill: Rgb::hex(color) });
        Ok(())
    })?)?;
    // `line` is the width of a round line on the edge, or nil. Nothing is painted outside
    // `clip`.
    let to = shapes.clone();
    pen.set("path", lua.create_function(move |_, (steps, fill, line, color, clip): (Vec<Table>, Option<u32>, Option<f32>, Option<u32>, Option<[f32; 4]>)| {
        let d = steps.iter().map(step).collect::<mlua::Result<_>>()?;
        let line = line.zip(color.map(Rgb::hex)).map(|(width, color)| {
            canvas::Line { width, color, cap: Cap::Round, join: Join::Round }
        });
        to.lock().unwrap().push(Shape::Path { d, fill: fill.map(Rgb::hex), line, clip });
        Ok(())
    })?)?;
    // One line of pieces, each with its own type and colour.
    let to = shapes.clone();
    pen.set("runs", lua.create_function(move |_, (x, base, align, runs): (f32, f32, String, Vec<Table>)| {
        let align = match align.as_str() {
            "left" => Align::Left,
            "center" => Align::Center,
            "right" => Align::Right,
            other => return Err(wrong(format!("a text can't be {other}"))),
        };
        let run = |run: &Table| Ok(Run {
            text: run.get("text")?,
            font: font(run.get::<Option<String>>("font")?.as_deref())?,
            size: run.get("size")?,
            color: Rgb::hex(run.get("color")?),
            spacing: run.get::<Option<f32>>("spacing")?.unwrap_or(0.0),
            equal_digits: run.get::<Option<bool>>("steady")?.unwrap_or(false),
        });
        let runs = runs.iter().map(run).collect::<mlua::Result<_>>()?;
        to.lock().unwrap().push(Shape::Text { x, base, align, runs });
        Ok(())
    })?)?;
    pen.set("baseline", lua.create_function(|_, (name, size, top, height): (String, f32, f32, f32)| {
        Ok(canvas::baseline(font(Some(&name))?, size, top, height))
    })?)?;
    pen.set("width", lua.create_function(|_, (text, size, name): (String, f32, Option<String>)| {
        Ok(width(&text, font(name.as_deref())?, size))
    })?)?;
    pen.set("upper", lua.create_function(|_, text: String| Ok(text.to_uppercase()))?)?;
    Ok((pen, shapes))
}

fn rgb(Rgb(r, g, b): Rgb) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

/// What Classic's page gets to see.
fn seen_by(lua: &Lua, seen: &Seen, settings: &MfdSettings) -> mlua::Result<Table> {
    let t = seen_by_all(lua, seen)?;
    let colors = lua.create_table()?;
    for (name, class) in [
        ("primary", ColorClass::Primary),
        ("secondary", ColorClass::Secondary),
        ("caution", ColorClass::Highlight),
        ("warning", ColorClass::Negative),
    ] {
        colors.set(name, rgb(settings.color(class)))?;
    }
    t.set("colors", colors)?;
    let row = lua.create_table()?;
    for i in 0..FORMAT_COUNT {
        let Some((name, on)) = seen.formats.face(FormatKey::Slot(i), false) else { continue };
        let entry = lua.create_table()?;
        entry.set("name", name)?;
        entry.set("on", on)?;
        row.push(entry)?;
    }
    t.set("row", row)?;
    Ok(t)
}

/// What Futuristic's page gets to see. `keys` are the built-in ones, for the row at the
/// bottom.
fn seen_by_futuristic(lua: &Lua, seen: &Seen, my: &futuristic::State, keys: &Keys) -> mlua::Result<Table> {
    let t = seen_by_all(lua, seen)?;
    t.set("look", match my.look {
        Look::Night => "night",
        Look::Day => "day",
    })?;
    t.set("trip_done", seen.ship.trip_done())?;
    let row = lua.create_table()?;
    for (_, key) in keys.iter() {
        let Kind::Tab { open } = key.kind else { continue };
        let entry = lua.create_table()?;
        entry.set("name", key.name.as_ref())?;
        entry.set("on", open)?;
        row.push(entry)?;
    }
    t.set("row", row)?;
    Ok(t)
}

/// What every design gets to see. This is what it takes for one page of each.
fn seen_by_all(lua: &Lua, seen: &Seen) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let c = &seen.ship.controls;
    // The clock, for what moves.
    t.set("seconds", seen.now.as_secs_f64())?;

    // "unknown", "none" if it isn't fitted, or its state.
    fn word<T>(r: Reading<T>, of: impl Fn(T) -> &'static str) -> &'static str {
        match r {
            Reading::Unknown => "unknown",
            Reading::NotFitted => "none",
            Reading::Is(now) => of(now),
        }
    }
    let part = |r| word(r, |d| match d {
        Deploy::Retracted => "retracted",
        Deploy::Moving => "moving",
        Deploy::Deployed => "deployed",
    });
    t.set("gear", part(c.gear))?;
    t.set("wings", part(c.wings))?;
    t.set("vtol", part(c.vtol))?;
    t.set("lights", word(c.lights, |on| if on { "on" } else { "off" }))?;
    t.set("master_mode", word(c.master_mode, |m| match m {
        MasterMode::Nav => "nav",
        MasterMode::Scm => "scm",
        MasterMode::Stealth => "stealth",
        MasterMode::Smp => "smp",
    }))?;
    t.set("quantum", word(c.quantum, |p| match p {
        QuantumPhase::Off => "off",
        QuantumPhase::Standby => "standby",
        QuantumPhase::Spooling => "spooling",
        QuantumPhase::Spooled => "spooled",
        QuantumPhase::Calibrating => "calibrating",
        QuantumPhase::Ready => "ready",
        QuantumPhase::Aligning => "aligning",
        QuantumPhase::Traveling => "traveling",
        QuantumPhase::Cooldown => "cooldown",
    }))?;
    t.set("seat_mode", c.seat_mode.map(|m| match m {
        SeatMode::Inactive => "inactive",
        SeatMode::Flight => "flight",
        SeatMode::Guns => "guns",
        SeatMode::Turret => "turret",
        SeatMode::Missile => "missile",
        SeatMode::Scan => "scan",
        SeatMode::Mining => "mining",
        SeatMode::Quantum => "quantum",
        SeatMode::Refuel => "refuel",
        SeatMode::Salvage => "salvage",
    }))?;

    if let Some(f) = &seen.ship.readouts.flight {
        let flight = lua.create_table()?;
        flight.set("speed", f.speed)?;
        flight.set("heading", f.heading)?;
        flight.set("altitude", f.altitude)?;
        flight.set("radar_altitude", f.radar_altitude)?;
        flight.set("climb", f.climb)?;
        flight.set("hydrogen", f.hydrogen_fuel)?;
        flight.set("quantum_fuel", f.quantum_fuel)?;
        flight.set("boost", f.boost.map(|b| b.reserve))?;
        flight.set("boost_low", f.boost.is_some_and(|b| b.low))?;
        t.set("flight", flight)?;
    }
    if let Some(q) = &seen.ship.readouts.quantum {
        let trip = lua.create_table()?;
        trip.set("destination", q.destination.as_deref())?;
        trip.set("seconds", q.eta_seconds)?;
        trip.set("metres", q.metres)?;
        trip.set("spool", q.spool)?;
        trip.set("calibration", q.calibration)?;
        t.set("trip", trip)?;
    }

    let fuel = lua.create_table()?;
    for (limit, level) in limits::FUEL {
        fuel.push(lua.create_sequence_from([Value::Integer(limit.into()), Value::String(lua.create_string(match level {
            Level::Critical => "critical",
            _ => "low",
        })?)])?)?;
    }
    t.set("fuel_limits", fuel)?;

    t.set("can_swap", seen.can_swap())?;

    let held = lua.create_table()?;
    for slot in 0..20 {
        if seen.held.is_held(slot, seen.page) {
            held.set(slot, true)?;
        }
    }
    t.set("held", held)?;
    Ok(t)
}

/// The pages that a script can open: those of the buttons that are built in.
fn page_called(name: &str) -> Option<PageId> {
    use f16::star_citizen as sc;
    [
        ("flight_controls", sc::PG_FLIGHT_CONTROLS),
        ("seat_mode", sc::PG_SEAT_MODE),
        ("nav", sc::PG_NAV_OPS),
        ("weapons", sc::PG_WEAPON_OPS),
        ("ship", sc::PG_SHIP_OPS),
    ]
    .into_iter()
    .find_map(|(known, id)| (known == name).then_some(id))
}

/// The buttons as a page of the app would have them.
fn buttons(seen: &Seen) -> Option<Page> {
    with(seen, |script| {
        let table = seen_by(&script.lua, seen, &MfdSettings::default())?;
        let mut page = Page::new();
        for (slot, button) in script.buttons(&table)? {
            if let Some(kind) = button.kind(&seen.ship.controls, &page_called)? {
                page.insert(slot, kind);
            }
        }
        Ok(page)
    })
}

/// What the slots send.
pub fn slots(design: Design, seen: &Seen) -> Option<Slots> {
    let page = (design == Design::Classic).then(|| buttons(seen))??;
    Some(f16::slots(&page, &seen.ship.controls))
}

/// The button on this slot. The outer `None` is for a page without a script.
pub fn button(design: Design, seen: &Seen, slot: u8) -> Option<Option<ButtonKind>> {
    let mut page = (design == Design::Classic).then(|| buttons(seen))??;
    Some(page.buttons.remove(&slot))
}

/// The page and its middle.
pub fn draw(seen: &Seen, settings: &MfdSettings) -> Option<[Vec<Shape>; 2]> {
    with(seen, |script| {
        let table = seen_by(&script.lua, seen, settings)?;
        Ok([script.drawn("draw", &table)?, script.drawn("middle", &table)?])
    })
}

/// The keys of Futuristic's page. Only what they do is in them: how they look is up to
/// the script.
pub fn keys(seen: &Seen, my: &futuristic::State, built_in: &Keys) -> Option<Keys> {
    with(seen, |script| {
        let table = seen_by_futuristic(&script.lua, seen, my, built_in)?;
        let mut keys = Keys::default();
        for (slot, button) in script.buttons(&table)? {
            keys.maybe(slot, button.key(&seen.ship.controls, built_in)?);
        }
        Ok(keys)
    })
}

/// The keys of Futuristic's page, and its middle.
pub fn draw_futuristic(seen: &Seen, my: &futuristic::State, built_in: &Keys) -> Option<[Vec<Shape>; 2]> {
    with(seen, |script| {
        let table = seen_by_futuristic(&script.lua, seen, my, built_in)?;
        Ok([script.drawn("draw", &table)?, script.drawn("middle", &table)?])
    })
}
