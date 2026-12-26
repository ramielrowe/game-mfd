//! What a design is called, what it stands on, and which pages it has. For a design that isn't
//! the app's, its file `design.luau` says so:
//!
//! ```lua
//! return { api = 1, name = "Mine", based_on = "futuristic" }
//! ```
//!
//! | Field | What it is |
//! |---|---|
//! | `api` | The version of what the app offers to scripts: 1 |
//! | `name` | What it is called on the screen. If it isn't there, the name of the folder |
//! | `based_on` | The design of the app below it: `classic`, `modern` or `futuristic` |
//! | `looks` | Without `based_on`: whose alerts and hold screens it has |
//! | `home` | The page where the knob leads. Without `based_on` it has to be there |
//! | `pages` | Pages that the app doesn't know: `{ notes = { above = "trade" } }` |
//!
//! A file that has the name of a page of the app is that page. Any other one has to be in
//! `pages`, or it is a file that the pages share. `above` is the page that it belongs to.
//! Another design shows that one instead.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use mlua::{ChunkMode, Lua, Table, Value};

use crate::design::Design;
use crate::f16::{CurrentPage, PageId};

use super::files::{self, Files};
use super::host::{self, wrong};
use super::pages;

/// The version of what the app offers to scripts.
pub const API: i64 = 1;
/// How long `design.luau` may take. It is read for all designs, also those that are off.
const READING: Duration = Duration::from_millis(100);
/// How many letters a name can have.
pub const LETTERS: usize = 20;
/// How many pages of its own a design can have.
const PAGES: usize = 50;
/// What the name of such a page begins with, to tell it from those of the app.
const MARK: &str = "own ";

#[derive(Debug, Clone, PartialEq)]
pub struct About {
    pub name: String,
    /// The design of the app that this is, or that it stands on.
    pub below: Option<Design>,
    /// Whose alerts and hold screens it has, and whose buttons for DAY and NIGHT. The pages of
    /// the app are called as they are there.
    pub looks: Design,
    pub home: PageId,
    /// Which pages of the app it has, if it stands on nothing.
    has: Vec<PageId>,
    /// The pages that the app doesn't know, with the page above each, if there is one.
    more: BTreeMap<&'static str, (PageId, Option<PageId>)>,
}

impl About {
    /// One of the app.
    pub fn of_app(design: Design) -> Self {
        Self {
            name: design.name().into(),
            below: Some(design),
            looks: design,
            home: design.home(),
            has: Vec::new(),
            more: BTreeMap::new(),
        }
    }

    /// A design whose `design.luau` is no good. It is there to be chosen, so that the app can
    /// say what is wrong.
    pub fn unknown(name: &str) -> Self {
        let looks = Design::default();
        Self { name: short(name), below: None, ..Self::of_app(looks) }
    }

    /// Reads `design.luau`. The design is called `name` if the file doesn't say anything else.
    pub fn read(files: &Files, name: &str) -> mlua::Result<Self> {
        if !files.has("design") {
            return Err(wrong("there is no file design.luau"));
        }
        let text = files.text("design")?;
        let lua = Lua::new();
        host::limit(&lua, READING)?;
        host::only_what_is_safe(&lua, name)?;
        lua.sandbox(true)?;
        let chunk = lua.load(text).set_name("@design.luau").set_mode(ChunkMode::Text);
        let Value::Table(table) = chunk.eval()? else {
            return Err(wrong("design.luau gives back a table"));
        };
        Self::of(&table, files, name).map_err(|e| wrong(format!("design.luau: {}", host::said(&e))))
    }

    fn of(table: &Table, files: &Files, folder_name: &str) -> mlua::Result<Self> {
        only(table, &["api", "name", "based_on", "looks", "home", "pages"])?;
        match table.get::<Option<i64>>("api")? {
            Some(API) => {}
            Some(newer @ API..) => {
                return Err(wrong(format!("api = {newer} needs a newer version of the app, which has {API}")));
            }
            _ => return Err(wrong(format!("it needs api = {API}"))),
        }
        let name = table.get::<Option<String>>("name")?.unwrap_or_else(|| folder_name.into());
        let of_app = |field: &str| {
            let Some(name) = table.get::<Option<String>>(field)? else { return Ok(None) };
            let known = files::design(&name);
            known.map(Some).ok_or_else(|| {
                wrong(format!("{field} is classic, modern or futuristic, and not {name}"))
            })
        };
        let (below, looks) = match (of_app("based_on")?, of_app("looks")?) {
            (Some(below), None) => (Some(below), below),
            (None, Some(looks)) => (None, looks),
            (Some(_), Some(_)) => return Err(wrong("with based_on, the looks are the same as there")),
            (None, None) => return Err(wrong("it needs based_on, or looks for a design of its own")),
        };
        let its = pages::all(looks).iter().filter(|(name, _)| files.has(name)).map(|(_, page)| *page);
        let mut about =
            Self { name: short(&name), below, looks, home: looks.home(), has: its.collect(), more: BTreeMap::new() };
        let mut above = Vec::new();
        for pair in table.get::<Option<Table>>("pages")?.iter().flat_map(Table::pairs::<String, Table>) {
            let (name, page) = pair?;
            if !files::is_plain(&name) {
                return Err(wrong(format!("{name:?} is no name of a page: only a-z, 0-9 and _")));
            }
            if pages::called(looks, &name).is_some() {
                return Err(wrong(format!("the app knows the page {name}, so it isn't one of `pages`")));
            }
            only(&page, &["above"]).map_err(|e| wrong(format!("{name}: {}", host::said(&e))))?;
            above.push((name.clone(), page.get::<Option<String>>("above")?));
            let page = page_of_its_own(&name);
            about.more.insert(name_of_its_own(page).unwrap_or_default(), (page, None));
            if about.more.len() > PAGES {
                return Err(wrong(format!("there can be {PAGES} of `pages`")));
            }
        }
        for (name, above) in above {
            let Some(above) = above else { continue };
            // It can also be one that is missing here, as another design has it.
            let page = about.called(&above).or_else(|| pages::called(looks, &above));
            let page = page.ok_or_else(|| wrong(format!("{name}: there is no page {above} above it")))?;
            if let Some((_, its)) = about.more.get_mut(name.as_str()) {
                *its = Some(page);
            }
        }
        match table.get::<Option<String>>("home")? {
            Some(home) => {
                let page = about.called(&home);
                about.home = page.ok_or_else(|| wrong(format!("home: there is no page {home}")))?;
            }
            None if below.is_none() => return Err(wrong("it needs a home: the page where the knob leads")),
            None => {}
        }
        Ok(about)
    }

    /// Whether it has this page, with a script or built in.
    fn has(&self, page: PageId) -> bool {
        self.below.is_some() || self.has.contains(&page)
    }

    /// Whether the app doesn't know this page.
    pub fn is_of_its_own(&self, page: PageId) -> bool {
        name_of_its_own(page).is_some()
    }

    /// All its pages by their names.
    pub fn pages(&self) -> Vec<(&'static str, PageId)> {
        let known = pages::all(self.looks).iter().copied().filter(|(_, page)| self.has(*page));
        known.chain(self.more.iter().map(|(name, (page, _))| (*name, *page))).collect()
    }

    pub fn called(&self, name: &str) -> Option<PageId> {
        let known = pages::called(self.looks, name).filter(|page| self.has(*page));
        known.or_else(|| self.more.get(name).map(|(page, _)| *page))
    }

    pub fn page_name(&self, page: PageId) -> Option<&'static str> {
        pages::name(self.looks, page).or_else(|| name_of_its_own(page))
    }

    /// The start screen is called `start`.
    pub fn name_now(&self, page: CurrentPage) -> Option<&'static str> {
        match page {
            CurrentPage::Init => Some("start"),
            CurrentPage::Registered(page) => self.page_name(page),
        }
    }

    /// The page of the app that takes the place of `page` in another design. `None` if that
    /// can be any.
    pub fn stands_for(&self, page: PageId) -> Option<PageId> {
        let mut page = page;
        // They could be above each other in a circle.
        for _ in 0..=PAGES {
            let Some(name) = name_of_its_own(page) else { return Some(page) };
            page = self.more.get(name)?.1?;
        }
        None
    }

    /// Where to go in this design from `page` of the app, as it is called with its looks.
    pub fn instead_of(&self, page: PageId) -> PageId {
        if self.has(page) { page } else { self.home }
    }

    /// Whether the app itself can show this page if the script can't.
    pub fn is_built_in(&self, page: PageId) -> bool {
        self.below.is_some() && pages::name(self.looks, page).is_some()
    }
}

/// Nothing else can be in it. It would do nothing, and nobody would know why.
fn only(table: &Table, known: &[&str]) -> mlua::Result<()> {
    for pair in table.pairs::<Value, Value>() {
        let name = pair?.0.to_string()?;
        if !known.contains(&name.as_str()) {
            return Err(wrong(format!("there is no field {name}: only {}", known.join(", "))));
        }
    }
    Ok(())
}

/// The name as the screen has room for it, and in one line.
pub fn short(name: &str) -> String {
    let words: Vec<_> = name.split_whitespace().collect();
    let plain = words.join(" ").chars().filter(|c| !c.is_control()).take(LETTERS).collect::<String>();
    if plain.trim().is_empty() { "No name".into() } else { plain.trim_end().into() }
}

/// The page with this name that the app doesn't know. Each name is kept once, for as long as
/// the program runs.
fn page_of_its_own(name: &str) -> PageId {
    static KNOWN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut known = KNOWN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let full = format!("{MARK}{name}");
    if let Some(known) = known.iter().find(|known| **known == full) {
        return PageId(known);
    }
    let name: &'static str = Box::leak(full.into_boxed_str());
    known.push(name);
    PageId(name)
}

fn name_of_its_own(page: PageId) -> Option<&'static str> {
    page.0.strip_prefix(MARK)
}
