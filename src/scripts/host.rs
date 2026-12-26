//! The files of one design, what they may use, and what happens when they are no good.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mlua::{ChunkMode, FromLua, Function, Lua, MultiValue, Table, Value, VmState};
use tracing::{info, warn};

use crate::canvas::Rgb;
use crate::design::Design;
use crate::f16::{CurrentPage, PageId};

use super::about::About;
use super::files::{Files, Stamp, folder};
use super::kept::{Answer, Clock, Need, Pages, View};
use super::pen::{self, Paper};
use super::seen::{Lists, Names};

/// How long one call may take, and loading all files. Far more than any page needs, as the
/// system can stop the whole app for a moment too.
const CALL: Duration = Duration::from_millis(200);
const LOADING: Duration = Duration::from_millis(500);
/// How long the runs of one page may take on average, over [`WINDOW`]. Slower ones would
/// hold up the hold that closes the app.
const AVERAGE: Duration = Duration::from_millis(if cfg!(debug_assertions) { 50 } else { 10 });
const WINDOW: Duration = Duration::from_secs(1);
/// The same for painting its pictures, of which there can be one in each frame.
const PAINTING: Duration = Duration::from_millis(if cfg!(debug_assertions) { 100 } else { 20 });
/// Fewer calls than these say nothing about the average, so that the window is longer then,
/// unless they have already taken all of it.
const ENOUGH: u32 = 50;
/// A page that was too slow gets another chance after a pause, as the computer may have been
/// busy. After so many times it stays out, unless the last one is long ago.
const PAUSE: Duration = Duration::from_secs(2);
const CHANCES: u32 = 3;
const LONG_AGO: Duration = Duration::from_secs(600);
/// What some functions of Luau may get at most, as nothing can stop them in between: letters
/// to search and to look for, and places to move.
const SEARCHED: usize = 100_000;
const PATTERN: usize = 200;
const MOVED: f64 = 100_000.0;
/// How much memory the scripts of a design may use.
const MEMORY: usize = 16 << 20;
/// How often the files are looked at for a change.
pub const LOOK: Duration = Duration::from_millis(500);
/// So many letters of an error are kept. The page of the app has no room for more.
const SAID: usize = 300;
/// So many lines that a script prints go to the log.
const PRINTED: u64 = 50;

pub fn wrong(what: impl Into<String>) -> mlua::Error {
    mlua::Error::runtime(what.into())
}

/// The scripts of one design.
pub struct Host {
    files: Files,
    /// What the folder is called, if it isn't a design of the app.
    folder: Option<String>,
    about: About,
    /// Whether it is on. The one of a person has no scripts otherwise, only what it says
    /// about itself.
    on: bool,
    /// `None` if they can't be used at all.
    script: Option<Script>,
    /// Why not.
    wrong: Option<String>,
    /// How often loading them took too long, one time after the other.
    slow: u32,
    /// The files as they were when they were loaded.
    stamps: Vec<Stamp>,
    /// When that was.
    read_at: Instant,
    looked: Instant,
    /// Another number for each time the files were loaded. A press belongs to the one it was
    /// made with.
    load: u64,
    /// The pages that have failed since then.
    troubles: HashMap<PageId, Trouble>,
    /// What they have given.
    pub kept: Pages,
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

pub struct Script {
    pub lua: Lua,
    pub pages: HashMap<PageId, ScriptPage>,
    pub pen: Table,
    pub paper: Arc<Mutex<Paper>>,
    pub lists: Lists,
    pub names: Names,
    pub clock: Arc<Mutex<Clock>>,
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
    painting: Cell<Spent>,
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

impl Spent {
    fn new(since: Instant) -> Self {
        Self { since, calls: 0, time: Duration::ZERO }
    }

    /// Notes that something has taken `took`. Whether it takes longer than `average`.
    fn is_too_much(mut self, now: Instant, took: Duration, average: Duration) -> (Self, bool) {
        self.calls += 1;
        self.time += took;
        let known = self.calls >= ENOUGH || self.time >= WINDOW;
        if !known || now.saturating_duration_since(self.since) < WINDOW {
            return (self, false);
        }
        (Self::new(now), self.time / self.calls > average)
    }
}

/// Notes in `spent` what [`Spent::is_too_much`] says.
fn spend(spent: &Cell<Spent>, now: Instant, took: Duration, average: Duration) -> bool {
    let (next, slow) = spent.get().is_too_much(now, took, average);
    spent.set(next);
    slow
}

type Until = Arc<Mutex<Option<Instant>>>;

pub fn next_load() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

impl Host {
    /// A design of the app. Its files are in this folder, or in the program.
    pub fn of_app(app: Option<PathBuf>, design: Design) -> Self {
        Self::new(Files::of_app(app, design), About::of_app(design), None, true)
    }

    /// The design in the folder `own`, which is called `name`. It isn't on yet.
    pub fn of_person(app: Option<PathBuf>, own: PathBuf, name: &str) -> Self {
        let files = Files { app, own: Some(own), below: None };
        Self::new(files, About::unknown(name), Some(name.into()), false)
    }

    fn new(files: Files, about: About, folder: Option<String>, on: bool) -> Self {
        let mut host = Self {
            files,
            folder,
            about,
            on,
            script: None,
            wrong: None,
            slow: 0,
            stamps: Vec::new(),
            read_at: Instant::now(),
            looked: Instant::now(),
            load: 0,
            troubles: HashMap::new(),
            kept: Pages::new(),
        };
        host.read();
        host
    }

    pub fn about(&self) -> &About {
        &self.about
    }

    /// What the folder of a person is called.
    pub fn folder(&self) -> Option<&str> {
        self.folder.as_deref()
    }

    /// Whether the folder is still there.
    pub fn is_there(&self) -> bool {
        self.files.own.as_ref().is_none_or(|own| own.is_dir())
    }

    /// Turns the design on or off.
    pub fn turn(&mut self, on: bool) {
        if self.on != on {
            self.on = on;
            self.slow = 0;
            self.read();
        }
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

    /// Whether neither the script nor the app can show this page.
    pub fn is_lost(&self, page: PageId) -> bool {
        let has = self.script.as_ref().is_some_and(|script| script.pages.contains_key(&page));
        (self.is_out(page) || !has) && !self.about.is_built_in(page)
    }

    /// All that is wrong now, each thing once.
    pub fn wrongs(&self) -> Vec<String> {
        let out = self.troubles.values().filter(|trouble| trouble.out);
        let mut wrongs: Vec<_> = self.wrong.iter().chain(out.map(|trouble| &trouble.why)).cloned().collect();
        wrongs.sort();
        wrongs.dedup();
        wrongs
    }

    fn read(&mut self) {
        (self.stamps, self.read_at) = (self.files.stamps(), Instant::now());
        self.load = next_load();
        self.troubles.clear();
        self.kept.clear();
        (self.script, self.wrong) = (None, None);
        if let Err(e) = self.try_to_read() {
            let why = said(&e);
            // Only when it is on, or each start would say it for all of them.
            if self.on {
                warn!("The scripts of {} can't be used: {why}", self.about.name);
            }
            self.slow = if why.contains(TOO_LONG) { self.slow + 1 } else { 0 };
            self.wrong = Some(why);
        }
    }

    fn try_to_read(&mut self) -> mlua::Result<()> {
        if let Some(folder) = &self.folder {
            // While the file is no good, the design stays what it was.
            self.about = About::read(&self.files, folder)?;
            self.files.below = self.about.below;
        }
        if !self.on {
            return Ok(());
        }
        let (script, wrong) = Script::new(&self.files, &self.about)?;
        info!("{} has {} page(s) from scripts", self.about.name, script.pages.len());
        self.script = Some(script);
        for (page, why) in wrong {
            let name = self.about.page_name(page).unwrap_or(page.0);
            warn!("{}: the script of the page {name} can't be used: {why}", self.about.name);
            let trouble = Trouble { why, since: Instant::now(), out: true, slow: 0, load: self.load };
            self.troubles.insert(page, trouble);
        }
        Ok(())
    }

    /// Reads the files again if they have changed. Whether it has. Only while no button is
    /// down, or a finger would let go of another button than it has pressed.
    pub fn refresh(&mut self) -> bool {
        for (page, trouble) in &mut self.troubles {
            let again = trouble.out && (1..CHANCES).contains(&trouble.slow);
            if again && trouble.since.elapsed() > PAUSE {
                info!("{}: another try for the page {}", self.about.name, page.0);
                (trouble.out, trouble.load) = (false, next_load());
            }
        }
        if self.looked.elapsed() < LOOK {
            return false;
        }
        self.looked = Instant::now();
        let changed = self.files.stamps() != self.stamps;
        if changed {
            self.slow = 0;
        }
        // Like a page, they get another chance.
        let again = self.on && self.wrong.is_some() && (1..CHANCES).contains(&self.slow) && self.read_at.elapsed() > PAUSE;
        if changed || again {
            self.read();
        }
        changed || again
    }

    /// What the page gives for this view, `None` if there is no script for it or it fails.
    /// The script is only asked if something is new. See [`Pages::need`] for `drawing`.
    pub fn answer(&mut self, page: PageId, view: &View, drawing: bool) -> Option<&Answer> {
        if self.is_out(page) {
            return None;
        }
        let before = match self.kept.need(page, view, drawing) {
            // Not returned from here, as it borrows `kept` for as long as that.
            Need::No => return self.kept.last(view),
            Need::Yes(before) => before,
        };
        let again = before.is_some();
        let given = self.with(page, |script, page, about| {
            script.lua.set_app_data(Again(again));
            script.ask(page, view, about)
        })?;
        Some(self.kept.keep((page, &self.about.name), view, given, before))
    }

    fn is_out(&self, page: PageId) -> bool {
        self.troubles.get(&page).is_some_and(|trouble| trouble.out)
    }

    /// Does `work` with the script of `page`, if there is one that hasn't failed. If it fails
    /// now, the page is no longer up to the script, until the files change or it gets another
    /// chance.
    pub fn with<T>(
        &mut self,
        page: PageId,
        work: impl FnOnce(&Script, &ScriptPage, &About) -> mlua::Result<T>,
    ) -> Option<T> {
        if self.is_out(page) {
            return None;
        }
        let script = self.script.as_ref()?;
        let its = script.pages.get(&page)?;
        let start = Instant::now();
        *script.until.lock().unwrap() = Some(start + CALL);
        let done = work(script, its, &self.about);
        *script.until.lock().unwrap() = None;
        let took = start.elapsed();
        // A script can catch the error that stops it.
        let slow = took > CALL || spend(&its.spent, start, took, AVERAGE);
        let why = match done {
            _ if slow => TOO_LONG.to_string(),
            Ok(done) => return Some(done),
            Err(e) => said(&e),
        };
        self.drop_page(page, why, slow);
        None
    }

    /// The picture that the script of `page` has made took so long to paint.
    pub fn painted(&mut self, page: PageId, took: Duration) {
        if self.is_out(page) {
            return;
        }
        let Some(its) = self.script.as_ref().and_then(|script| script.pages.get(&page)) else { return };
        if took > CALL || spend(&its.painting, Instant::now(), took, PAINTING) {
            self.drop_page(page, "the picture takes too long to paint".into(), true);
        }
    }

    /// From now on, this page is no longer up to the script.
    fn drop_page(&mut self, page: PageId, why: String, slow: bool) {
        self.kept.forget();
        let name = self.about.page_name(page).unwrap_or(page.0);
        // Most errors say in which file they are.
        let why = if why.contains(".luau") { why } else { format!("{name}: {why}") };
        warn!("{}: the script of the page {name} is out: {why}", self.about.name);
        let before = self.troubles.get(&page).filter(|trouble| trouble.since.elapsed() < LONG_AGO);
        let slow = if slow { 1 + before.map_or(0, |trouble| trouble.slow) } else { 0 };
        let trouble = Trouble { why, since: Instant::now(), out: true, slow, load: next_load() };
        self.troubles.insert(page, trouble);
    }
}

const TOO_LONG: &str = "the script takes too long";

fn too_long() -> mlua::Error {
    wrong(TOO_LONG)
}

/// What an error says, after the file and the line. If those are of the app, the one of the
/// person who called it is at the end.
pub fn said(e: &mlua::Error) -> String {
    let whole = e.to_string();
    let (said, trace) = whole.split_once("\nstack traceback:").unwrap_or((&whole, ""));
    let mut said = said.trim().to_string();
    if let Some(plain) = of_another_kind(e) {
        said = plain;
    }
    while let Some(rest) = ["runtime error: ", "syntax error: "].iter().find_map(|kind| said.strip_prefix(kind)) {
        said = rest.to_string();
    }
    // A script can say anything in its errors, and at any length.
    if let Some((end, _)) = said.char_indices().nth(SAID) {
        said.truncate(end);
        said += "...";
    }
    // Each line is such as `trade.luau:12: in function 'draw'`.
    let places = || trace.lines().filter_map(|line| line.trim().split_once(": in ")).map(|(place, _)| place);
    let mut places = places().filter(|place| place.contains(".luau:"));
    let is_place = |word: &str| word.contains(".luau:") && word.ends_with(':');
    if !said.split_whitespace().next().is_some_and(is_place)
        && let Some(place) = places.clone().next()
    {
        said = format!("{place}: {said}");
    }
    let of_app = said.split_whitespace().next().is_some_and(|word| is_place(word) && word.contains('/'));
    match places.find(|place| !place.contains('/')) {
        Some(own) if of_app => format!("{said} (from {own})"),
        _ => said,
    }
}

/// A value of the wrong kind, in the words of a script.
fn of_another_kind(e: &mlua::Error) -> Option<String> {
    match e {
        mlua::Error::CallbackError { cause, .. } | mlua::Error::WithContext { cause, .. } => of_another_kind(cause),
        mlua::Error::BadArgument { cause, .. } => of_another_kind(cause),
        mlua::Error::FromLuaConversionError { message: Some(message), .. } if message == "out of range" => {
            Some("this number is out of range".into())
        }
        // Its letters are no UTF-8, and the error says so.
        mlua::Error::FromLuaConversionError { from: "string", to, .. } if to == "String" => None,
        mlua::Error::FromLuaConversionError { from, to, .. } => {
            let wanted = match to.as_str() {
                "f32" | "f64" | "i32" | "i64" | "u32" | "u64" | "u8" | "usize" => "a number",
                "String" => "a text",
                "bool" => "true or false",
                "table" => "a table",
                "function" => "a function",
                other => other,
            };
            Some(format!("this is {from}, and not {wanted}"))
        }
        _ => None,
    }
}

impl ScriptPage {
    fn read(table: &Table, lua: &Lua) -> mlua::Result<Self> {
        let keys = match table.get("keys")? {
            Value::Function(ask) => Deep::Ask(ask),
            value => deep(value, lua)?.map_or(Deep::Usual, Deep::Fixed),
        };
        let spent = Spent::new(Instant::now());
        Ok(Self {
            buttons: table.get("buttons")?,
            draw: table.get::<Option<Function>>("draw")?.ok_or_else(|| wrong("a page needs `draw`"))?,
            center: table.get("center")?,
            keys,
            ground: table.get::<Option<u32>>("ground")?.map(pen::color).transpose()?,
            rest_after: table.get::<Option<bool>>("rest_after")?.unwrap_or(false),
            spent: Cell::new(spent),
            painting: Cell::new(spent),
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
}

/// Keeps what runs in `lua` from using all memory, and from going on for ever. It has to be
/// over at the time that this gives back, which is `within` this one.
pub fn limit(lua: &Lua, within: Duration) -> mlua::Result<Until> {
    lua.set_memory_limit(MEMORY)?;
    let until: Until = Arc::new(Mutex::new(Some(Instant::now() + within)));
    let clock = until.clone();
    lua.set_interrupt(move |_| match *clock.lock().unwrap() {
        Some(until) if Instant::now() > until => Err(too_long()),
        _ => Ok(VmState::Continue),
    });
    Ok(until)
}

impl Script {
    /// The scripts of these files, and the pages that can't be used with the reason.
    fn new(files: &Files, about: &About) -> mlua::Result<(Self, Vec<(PageId, String)>)> {
        let lua = Lua::new();
        let until = limit(&lua, LOADING)?;
        only_what_is_safe(&lua, &about.name)?;
        // The folder of the app that the first file is from. `None` is the one of the person.
        let first = if files.own.is_some() { None } else { files.below.map(folder) };
        // What each file has given back. `false` while it runs.
        let read = lua.create_table()?;
        let (from, its, clock) = (first.clone(), files.clone(), until.clone());
        // Those that are being read, each needed by the one before it.
        let reading: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
        let require = lua.create_function(move |lua, name: String| {
            let from = reading.lock().unwrap().last().unwrap_or(&from).clone();
            let full = its.full(&name, from.as_deref())?;
            require(lua, &its, &read, &reading, &clock, &full)
        })?;
        lua.globals().set("require", &require)?;
        let (pen, paper) = pen::pen(&lua)?;
        let clock = Arc::default();
        let names = Names::new(&lua, &clock)?;
        lua.sandbox(true)?;

        let (mut pages, mut wrongs) = (HashMap::new(), Vec::new());
        for (name, page) in about.pages() {
            // Not every page of the app has to be a script.
            if about.is_built_in(page) && !files.has(&files.full(name, first.as_deref())?) {
                continue;
            }
            let table = require.call::<Value>(name).and_then(|value| match value {
                Value::Table(table) => ScriptPage::read(&table, &lua),
                _ => Err(wrong(format!("{name}.luau: a page gives back a table"))),
            });
            match table {
                Ok(table) => drop(pages.insert(page, table)),
                Err(e) => wrongs.push((page, said(&e))),
            }
        }
        if until.lock().unwrap().take().is_some_and(|until| Instant::now() > until) {
            return Err(too_long());
        }
        Ok((Self { lua, pages, pen, paper, lists: Lists::default(), names, clock, until }, wrongs))
    }

    /// What `draw` puts on the paper.
    pub fn drawn(&self, draw: impl FnOnce(&Table) -> mlua::Result<()>) -> mlua::Result<Vec<crate::canvas::Shape>> {
        self.paper.lock().unwrap().clear();
        draw(&self.pen)?;
        Ok(self.paper.lock().unwrap().take())
    }
}

/// Whether a page is only asked again to see if it gives the same. What it prints then was
/// printed before.
struct Again(bool);

/// Takes away what reaches out of the script or gives something else each time, and what
/// nothing could stop once it runs.
pub fn only_what_is_safe(lua: &Lua, name: &str) -> mlua::Result<()> {
    let globals = lua.globals();
    for name in ["os", "loadstring", "collectgarbage", "gcinfo", "getfenv", "setfenv", "newproxy", "require"] {
        globals.set(name, Value::Nil)?;
    }
    let math: Table = globals.get("math")?;
    math.set("random", Value::Nil)?;
    math.set("randomseed", Value::Nil)?;
    // To go through a text, or to look for a part that is nearly there everywhere.
    let string: Table = globals.get("string")?;
    for name in ["find", "match", "gmatch", "gsub", "split"] {
        let its: Function = string.get(name)?;
        string.set(name, lua.create_function(move |_, all: MultiValue| {
            let long = |i: usize, most: usize| {
                let text = all.get(i).and_then(Value::as_string);
                text.is_some_and(|text| text.as_bytes().len() > most)
            };
            if long(0, SEARCHED) {
                return Err(wrong(format!("a text to search can have {SEARCHED} letters")));
            }
            // `split` looks for a plain text, which is quick.
            let most = if name == "split" { SEARCHED } else { PATTERN };
            if long(1, most) {
                return Err(wrong(format!("what to look for can have {most} letters")));
            }
            its.call::<MultiValue>(all)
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
    // For whoever writes a script. It could print the same again many times a second.
    let printed = AtomicU64::new(0);
    let whose = name.to_string();
    let print = lua.create_function(move |lua, values: MultiValue| {
        let again = lua.app_data_ref::<Again>().is_some_and(|again| again.0);
        if !again && printed.fetch_add(1, Ordering::Relaxed) < PRINTED {
            let words: Vec<_> = values.iter().map(Value::to_string).collect::<mlua::Result<_>>()?;
            info!("{whose} prints: {}", words.join(" ").chars().take(1000).collect::<String>());
        }
        Ok(())
    })?;
    globals.set("print", print)
}

/// Runs the file with this full name once, and hands out what it gave back from then on.
fn require(
    lua: &Lua,
    files: &Files,
    read: &Table,
    reading: &Mutex<Vec<Option<String>>>,
    until: &Mutex<Option<Instant>>,
    full: &str,
) -> mlua::Result<Value> {
    match read.raw_get(full)? {
        Value::Nil => {}
        Value::Boolean(false) => return Err(wrong(in_a_circle(files, full))),
        value => return Ok(value),
    }
    let start = Instant::now();
    let text = files.text(full)?;
    // The script can't help it if the disk is slow.
    if let Some(until) = until.lock().unwrap().as_mut() {
        *until += start.elapsed();
    }
    read.raw_set(full, false)?;
    reading.lock().unwrap().push(full.split_once('/').map(|(folder, _)| folder.to_string()));
    let chunk = lua.load(text).set_name(format!("@{full}.luau")).set_mode(ChunkMode::Text);
    let done = chunk.eval::<Value>();
    reading.lock().unwrap().pop();
    match done {
        Ok(Value::Nil | Value::Boolean(false)) => {
            read.raw_set(full, Value::Nil)?;
            Err(wrong(format!("{full}.luau gives nothing back")))
        }
        Ok(value) => {
            read.raw_set(full, &value)?;
            Ok(value)
        }
        Err(e) => {
            read.raw_set(full, Value::Nil)?;
            Err(e)
        }
    }
}

fn in_a_circle(files: &Files, full: &str) -> String {
    let below = files.below.map(folder).filter(|_| !full.contains('/'));
    let hint = below.map(|below| format!(". The one of the app is {below}/{full}"));
    format!("{full}.luau needs itself, in a circle{}", hint.unwrap_or_default())
}
