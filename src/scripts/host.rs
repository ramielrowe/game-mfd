//! The files of one design, what they may use, and what happens when they are no good.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use mlua::{ChunkMode, FromLua, Function, Lua, MultiValue, Table, Value, VmState};
use tracing::{info, warn};

use crate::canvas::Rgb;
use crate::design::Design;
use crate::f16::{CurrentPage, PageId};

use super::pages;
use super::pen::{self, Paper};
use super::seen::{Lists, Names};

/// How long one call may take, and loading all files. Far more than any page needs, as the
/// system can stop the whole app for a moment too.
const CALL: Duration = Duration::from_millis(200);
const LOADING: Duration = Duration::from_millis(500);
/// How long the calls of one page may take on average, over [`WINDOW`]. Slower ones would
/// hold up the hold that closes the app.
const AVERAGE: Duration = Duration::from_millis(if cfg!(debug_assertions) { 25 } else { 5 });
const WINDOW: Duration = Duration::from_secs(1);
/// Fewer calls than these say nothing about the average, so that the window is longer then.
const ENOUGH: u32 = 50;
/// A page that was too slow gets another chance after a pause, as the computer may have been
/// busy. After so many times it stays out, unless the last one is long ago.
const PAUSE: Duration = Duration::from_secs(2);
const CHANCES: u32 = 3;
const LONG_AGO: Duration = Duration::from_secs(60);
/// What some functions of Luau may get at most, as nothing can stop them in between: letters
/// to search, and places to move.
const SEARCHED: usize = 100_000;
const MOVED: f64 = 100_000.0;
/// How much memory the scripts of a design may use, and how long one file may be.
const MEMORY: usize = 16 << 20;
const FILE: u64 = 256 << 10;
/// How often the files are looked at for a change.
const LOOK: Duration = Duration::from_millis(500);
/// So many lines that a script prints go to the log.
const PRINTED: u64 = 50;

pub fn wrong(what: impl Into<String>) -> mlua::Error {
    mlua::Error::runtime(what.into())
}

/// The scripts of one design.
pub struct Host {
    pub design: Design,
    /// Has a folder for each design, and `common` for what they share.
    folder: PathBuf,
    /// `None` while the folder has no page, or can't be used at all.
    script: Option<Script>,
    /// The files as they were when they were loaded.
    files: Vec<Stamp>,
    looked: Instant,
    /// Another number for each time the files were loaded. A press belongs to the one it was
    /// made with.
    load: u64,
    /// The pages that have failed since then.
    troubles: HashMap<PageId, Trouble>,
}

/// What is wrong with a page.
struct Trouble {
    why: String,
    since: Instant,
    /// Whether the page is out now, and not only was.
    out: bool,
    /// How often it was too slow, one time soon after the other. 0 is for a mistake in the
    /// script, which gets no other chance.
    slow: u32,
    /// Takes the place of [`Host::load`], also once the page is back.
    load: u64,
}

#[derive(PartialEq, PartialOrd, Eq, Ord)]
struct Stamp(PathBuf, u64, Option<SystemTime>);

pub struct Script {
    pub lua: Lua,
    pub pages: HashMap<PageId, ScriptPage>,
    pub pen: Table,
    pub paper: Arc<Mutex<Paper>>,
    pub lists: Lists,
    pub names: Names,
    /// When the call that is running has to be over.
    until: Until,
}

/// What a file of a page gives back.
pub struct ScriptPage {
    pub buttons: Option<Function>,
    pub draw: Function,
    pub center: Option<Function>,
    keys: Deep,
    pub ground: Option<Rgb>,
    pub rest_after: bool,
    spent: Cell<Spent>,
}

/// How far the labels come in from the left and the right.
enum Deep {
    Usual,
    Fixed([f64; 2]),
    /// Ask this, with `seen`.
    Ask(Function),
}

fn deep(value: Value, lua: &Lua) -> mlua::Result<Option<[f64; 2]>> {
    Ok(match Option::<Vec<f64>>::from_lua(value, lua)?.as_deref() {
        None => None,
        Some(&[left, right]) if [left, right].iter().all(|deep| (0.0..=768.0).contains(deep)) => {
            Some([left, right])
        }
        Some(_) => return Err(wrong("`keys` are two numbers, for the left and the right")),
    })
}

/// The time that a page has taken since `since`.
#[derive(Clone, Copy)]
struct Spent {
    since: Instant,
    calls: u32,
    time: Duration,
}

type Until = Arc<Mutex<Option<Instant>>>;

fn next_load() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

impl Host {
    pub fn new(folder: PathBuf, design: Design) -> Self {
        let looked = Instant::now();
        let mut host = Self {
            design,
            folder,
            script: None,
            files: Vec::new(),
            looked,
            load: 0,
            troubles: HashMap::new(),
        };
        host.read();
        host
    }

    pub fn load(&self, page: CurrentPage) -> u64 {
        let trouble = match page {
            CurrentPage::Registered(page) => self.troubles.get(&page),
            CurrentPage::Init => None,
        };
        trouble.map_or(self.load, |trouble| trouble.load)
    }

    #[cfg(test)]
    pub fn trouble(&self, page: PageId) -> Option<String> {
        self.troubles.get(&page).filter(|trouble| trouble.out).map(|trouble| trouble.why.clone())
    }

    /// Of all designs, as one can use the files of another.
    fn stamps(&self) -> Vec<Stamp> {
        let files = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten();
        let files = files(&self.folder).flat_map(|folder| files(&folder.path()));
        let stamp = |file: std::fs::DirEntry| {
            // An editor can have files of its own there.
            if file.path().extension()? != "luau" {
                return None;
            }
            let about = file.metadata().ok()?;
            Some(Stamp(file.path(), about.len(), about.modified().ok()))
        };
        let mut stamps: Vec<_> = files.filter_map(stamp).collect();
        stamps.sort();
        stamps
    }

    fn read(&mut self) {
        self.files = self.stamps();
        self.load = next_load();
        self.troubles.clear();
        self.script = match Script::new(&self.folder, self.design) {
            Ok(script) => {
                info!("{:?} has {} page(s) from {}", self.design, script.pages.len(), self.folder.display());
                Some(script)
            }
            Err(e) => {
                warn!("{:?} is the one that is built in: {e}", self.design);
                None
            }
        };
    }

    /// Reads the files again if they have changed. Only while no button is down, or a finger
    /// would let go of another button than it has pressed.
    pub fn refresh(&mut self) {
        for (page, trouble) in &mut self.troubles {
            let again = trouble.out && (1..CHANCES).contains(&trouble.slow);
            if again && trouble.since.elapsed() > PAUSE {
                info!("{:?}: another try for the page {}", self.design, page.0);
                (trouble.out, trouble.load) = (false, next_load());
            }
        }
        if self.looked.elapsed() < LOOK {
            return;
        }
        self.looked = Instant::now();
        if self.stamps() != self.files {
            self.read();
        }
    }

    /// Does `work` with the script of `page`, if there is one that hasn't failed. If it fails
    /// now, the page is the one that is built in, until the files change or it gets another
    /// chance.
    pub fn with<T>(
        &mut self,
        page: PageId,
        work: impl FnOnce(&Script, &ScriptPage) -> mlua::Result<T>,
    ) -> Option<T> {
        if self.troubles.get(&page).is_some_and(|trouble| trouble.out) {
            return None;
        }
        let script = self.script.as_ref()?;
        let its = script.pages.get(&page)?;
        let start = Instant::now();
        *script.until.lock().unwrap() = Some(start + CALL);
        let done = work(script, its);
        *script.until.lock().unwrap() = None;
        let took = start.elapsed();
        // A script can catch the error that stops it.
        let slow = took > CALL || its.spend(start, took);
        let why = match done {
            _ if slow => too_long().to_string(),
            Ok(done) => return Some(done),
            Err(e) => e.to_string(),
        };
        let name = pages::name(self.design, page).unwrap_or(page.0);
        warn!("{:?}: the page {name} is the one that is built in: {why}", self.design);
        let before = self.troubles.get(&page).filter(|trouble| trouble.since.elapsed() < LONG_AGO);
        let slow = if slow { 1 + before.map_or(0, |trouble| trouble.slow) } else { 0 };
        self.troubles.insert(page, Trouble { why, since: start, out: true, slow, load: next_load() });
        None
    }
}

fn too_long() -> mlua::Error {
    wrong("the script takes too long")
}

impl ScriptPage {
    fn read(table: &Table, lua: &Lua) -> mlua::Result<Self> {
        let keys = match table.get("keys")? {
            Value::Function(ask) => Deep::Ask(ask),
            value => deep(value, lua)?.map_or(Deep::Usual, Deep::Fixed),
        };
        let spent = Spent { since: Instant::now(), calls: 0, time: Duration::ZERO };
        Ok(Self {
            buttons: table.get("buttons")?,
            draw: table.get::<Option<Function>>("draw")?.ok_or_else(|| wrong("a page needs `draw`"))?,
            center: table.get("center")?,
            keys,
            ground: table.get::<Option<u32>>("ground")?.map(pen::color).transpose()?,
            rest_after: table.get::<Option<bool>>("rest_after")?.unwrap_or(false),
            spent: Cell::new(spent),
        })
    }

    /// How far the labels come in from the left and the right, if not as usual.
    pub fn keys(&self, seen: &Table, lua: &Lua) -> mlua::Result<Option<[f64; 2]>> {
        match &self.keys {
            Deep::Usual => Ok(None),
            Deep::Fixed(keys) => Ok(Some(*keys)),
            Deep::Ask(ask) => deep(ask.call(seen)?, lua),
        }
    }

    /// Notes that a call has taken `took`. Whether they take too long on average.
    fn spend(&self, now: Instant, took: Duration) -> bool {
        let mut spent = self.spent.get();
        spent.calls += 1;
        spent.time += took;
        let over = now.saturating_duration_since(spent.since) >= WINDOW && spent.calls >= ENOUGH;
        let slow = over && spent.time / spent.calls > AVERAGE;
        if over {
            spent = Spent { since: now, calls: 0, time: Duration::ZERO };
        }
        self.spent.set(spent);
        slow
    }
}

impl Script {
    fn new(folder: &Path, design: Design) -> mlua::Result<Self> {
        let lua = Lua::new();
        lua.set_memory_limit(MEMORY)?;
        let start = Instant::now();
        let until: Until = Arc::new(Mutex::new(Some(start + LOADING)));
        let clock = until.clone();
        lua.set_interrupt(move |_| match *clock.lock().unwrap() {
            Some(until) if Instant::now() > until => Err(too_long()),
            _ => Ok(VmState::Continue),
        });
        only_what_is_safe(&lua, design)?;
        let from = folder.to_path_buf();
        // What each file has given back. `false` while it runs.
        let read = lua.create_table()?;
        let require = lua.create_function(move |lua, name: String| {
            require(lua, &from, &read, &full(design, &name)?)
        })?;
        lua.globals().set("require", &require)?;
        let (pen, paper) = pen::pen(&lua)?;
        let names = Names::new(&lua)?;
        lua.sandbox(true)?;

        let mut its = HashMap::new();
        for (name, page) in pages::all(design) {
            if !file(folder, &full(design, name)?).exists() {
                continue;
            }
            let table = require.call::<Value>(*name).and_then(|value| match value {
                Value::Table(table) => ScriptPage::read(&table, &lua),
                _ => Err(wrong("a page gives back a table")),
            });
            match table {
                Ok(table) => drop(its.insert(*page, table)),
                Err(e) => warn!("{design:?}: the page {name} is the one that is built in: {e}"),
            }
        }
        if start.elapsed() > LOADING {
            return Err(too_long());
        }
        *until.lock().unwrap() = None;
        Ok(Self { lua, pages: its, pen, paper, lists: Lists::default(), names, until })
    }

    /// What `draw` puts on the paper.
    pub fn drawn(&self, draw: impl FnOnce(&Table) -> mlua::Result<()>) -> mlua::Result<Vec<crate::canvas::Shape>> {
        self.paper.lock().unwrap().clear();
        draw(&self.pen)?;
        Ok(self.paper.lock().unwrap().take())
    }
}

/// Takes away what reaches out of the script or gives something else each time, and what
/// nothing could stop once it runs.
fn only_what_is_safe(lua: &Lua, design: Design) -> mlua::Result<()> {
    let globals = lua.globals();
    for name in ["os", "loadstring", "collectgarbage", "gcinfo", "getfenv", "setfenv", "newproxy"] {
        globals.set(name, Value::Nil)?;
    }
    let math: Table = globals.get("math")?;
    math.set("random", Value::Nil)?;
    math.set("randomseed", Value::Nil)?;
    // To go through a text, or to look for a part that is nearly there everywhere.
    let string: Table = globals.get("string")?;
    for name in ["find", "split"] {
        let its: Function = string.get(name)?;
        string.set(name, lua.create_function(move |_, all: MultiValue| {
            let long = |value: &Value| value.as_string().is_some_and(|text| text.as_bytes().len() > SEARCHED);
            match all.iter().any(long) {
                true => Err(wrong(format!("a text to search can have {SEARCHED} letters"))),
                false => its.call::<MultiValue>(all),
            }
        })?)?;
    }
    let table: Table = globals.get("table")?;
    let its: Function = table.get("move")?;
    table.set("move", lua.create_function(move |_, all: MultiValue| {
        // Luau takes texts and impossible numbers for a place too.
        let place = |i: usize| match all.get(i) {
            Some(Value::Integer(place)) => Some(*place as f64),
            Some(Value::Number(place)) => Some(*place),
            _ => None,
        };
        let fits = |place: &f64| place.abs() < 1e9;
        let (from, to) = (place(1).filter(fits), place(2).filter(fits));
        match from.zip(to).is_some_and(|(from, to)| to - from <= MOVED) {
            false => Err(wrong(format!("only {MOVED} can be moved at once"))),
            true => its.call::<MultiValue>(all),
        }
    })?)?;
    // For whoever writes a script. Each frame would print the same again.
    let printed = AtomicU64::new(0);
    let print = lua.create_function(move |_, values: MultiValue| {
        if printed.fetch_add(1, Ordering::Relaxed) < PRINTED {
            let words: Vec<_> = values.iter().map(Value::to_string).collect::<mlua::Result<_>>()?;
            info!("{design:?} prints: {}", words.join(" ").chars().take(1000).collect::<String>());
        }
        Ok(())
    })?;
    globals.set("print", print)
}

fn file(folder: &Path, name: &str) -> PathBuf {
    folder.join(name).with_extension("luau")
}

/// The folder and the name of a file: `common/lists`. Without a folder it is one of this
/// design.
fn full(design: Design, name: &str) -> mlua::Result<String> {
    let is_plain = |name: &str| {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        !name.is_empty() && name.chars().all(plain)
    };
    match name.split_once('/') {
        Some((folder, file)) if is_plain(folder) && is_plain(file) => Ok(name.to_string()),
        None if is_plain(name) => Ok(format!("{}/{name}", design.name().to_lowercase())),
        _ => Err(wrong(format!("{name:?} is no name of a file: only a-z, 0-9 and _"))),
    }
}

/// Runs the file with this [`full`] name once, and hands out what it gave back from then on.
fn require(lua: &Lua, folder: &Path, read: &Table, name: &str) -> mlua::Result<Value> {
    match read.raw_get(name)? {
        Value::Nil => {}
        Value::Boolean(false) => return Err(wrong(format!("{name} needs itself, in a circle"))),
        value => return Ok(value),
    }
    let file = file(folder, name);
    let trouble = |e: std::io::Error| wrong(format!("{}: {e}", file.display()));
    if std::fs::metadata(&file).map_err(trouble)?.len() > FILE {
        return Err(wrong(format!("{} is longer than {} KB", file.display(), FILE >> 10)));
    }
    let text = std::fs::read_to_string(&file).map_err(trouble)?;
    read.raw_set(name, false)?;
    let chunk = lua.load(text).set_name(format!("@{name}.luau")).set_mode(ChunkMode::Text);
    match chunk.eval::<Value>() {
        Ok(Value::Nil | Value::Boolean(false)) => {
            read.raw_set(name, Value::Nil)?;
            Err(wrong(format!("{name} gives nothing back")))
        }
        Ok(value) => {
            read.raw_set(name, &value)?;
            Ok(value)
        }
        Err(e) => {
            read.raw_set(name, Value::Nil)?;
            Err(e)
        }
    }
}
