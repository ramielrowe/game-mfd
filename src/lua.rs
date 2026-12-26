//! A trial, not meant to stay: Classic's NAV page from a script in Luau.
//!
//! `GAME_MFD_LUA` names a folder with `nav.luau` in it. The file gives back a table with
//! three functions:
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
use crate::canvas::{Align, Font, Rgb, Run, Seg, Shape, width};
use crate::classic::settings::{ColorClass, MfdSettings};
use crate::design::Design;
use crate::f16::formats::{FORMAT_COUNT, FormatKey};
use crate::f16::star_citizen::PG_NAV_OPS;
use crate::f16::{self, CurrentPage, Page, PageId};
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
    /// `None` while the files are no use.
    script: Option<Script>,
    changed: Vec<SystemTime>,
    looked: Instant,
}

/// The script's page, if one is asked for and this is the page it is for.
fn with<T>(seen: &Seen, work: impl FnOnce(&Script) -> mlua::Result<T>) -> Option<T> {
    static HOST: OnceLock<Option<Mutex<Host>>> = OnceLock::new();
    if seen.page != CurrentPage::Registered(PG_NAV_OPS) {
        return None;
    }
    let host = HOST.get_or_init(|| Some(Mutex::new(Host::new(std::env::var_os("GAME_MFD_LUA")?.into()))));
    host.as_ref()?.lock().unwrap_or_else(PoisonError::into_inner).with(work)
}

impl Host {
    pub fn new(folder: PathBuf) -> Self {
        let mut host = Self { folder, script: None, changed: Vec::new(), looked: Instant::now() };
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
        self.script = match Script::new(&self.folder) {
            Ok(script) => {
                info!("NAV is the script in {}", self.folder.display());
                Some(script)
            }
            Err(e) => {
                warn!("NAV is the one that is built in: {e}");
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
                warn!("NAV is the one that is built in: {e}");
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
    fn new(folder: &Path) -> mlua::Result<Self> {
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
        let page = read(&lua, folder, "nav")?;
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
        })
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

fn pen(lua: &Lua) -> mlua::Result<(Table, Shapes)> {
    let shapes = Shapes::default();
    let pen = lua.create_table()?;
    let to = shapes.clone();
    pen.set("rect", lua.create_function(move |_, (x, y, w, h, fill, line, color): (f32, f32, f32, f32, Option<u32>, Option<f32>, Option<u32>)| {
        let line = line.zip(color.map(Rgb::hex));
        to.lock().unwrap().push(Shape::Rect { x, y, w, h, radii: [0.0; 4], fill: fill.map(Rgb::hex), line });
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
        let step = |s: &Table| -> mlua::Result<Seg> {
            let n = |i: i32| s.raw_get::<f32>(i);
            Ok(match s.raw_get::<String>(1)?.as_str() {
                "move" => Seg::Move(n(2)?, n(3)?),
                "line" => Seg::Line(n(2)?, n(3)?),
                "arc" => Seg::Arc { x: n(2)?, y: n(3)?, r: n(4)?, large: false, sweep: s.raw_get(5)? },
                "close" => Seg::Close,
                other => return Err(wrong(format!("a shape has no {other}"))),
            })
        };
        let d = steps.iter().map(step).collect::<mlua::Result<_>>()?;
        to.lock().unwrap().push(Shape::Symbol { d, fill: Rgb::hex(color) });
        Ok(())
    })?)?;
    pen.set("width", lua.create_function(|_, (text, size): (String, f32)| Ok(width(&text, Font::CascadiaMono, size)))?)?;
    pen.set("upper", lua.create_function(|_, text: String| Ok(text.to_uppercase()))?)?;
    Ok((pen, shapes))
}

fn rgb(Rgb(r, g, b): Rgb) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

/// All that the script gets to see. This is what it takes for NAV alone.
fn seen_by(lua: &Lua, seen: &Seen, settings: &MfdSettings) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let c = &seen.ship.controls;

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

    let row = lua.create_table()?;
    for i in 0..FORMAT_COUNT {
        let Some((name, on)) = seen.formats.face(FormatKey::Slot(i), false) else { continue };
        let entry = lua.create_table()?;
        entry.set("name", name)?;
        entry.set("on", on)?;
        row.push(entry)?;
    }
    t.set("row", row)?;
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
