//! Where the scripts are: those of the app in the program, and those of a person in a folder
//! on top of them.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::design::Design;

use super::host::wrong;

macro_rules! files {
    ($($name:literal,)*) => {
        &[$(($name, include_str!(concat!("../../scripts/", $name, ".luau")))),*]
    };
}

/// All files of the three designs, and what they share.
pub const WITHIN: &[(&str, &str)] = files![
    "classic/binds",
    "classic/classic",
    "classic/empty",
    "classic/filters",
    "classic/flight_controls",
    "classic/games",
    "classic/menu",
    "classic/modes",
    "classic/nav",
    "classic/ore",
    "classic/planets",
    "classic/player",
    "classic/prices",
    "classic/root",
    "classic/seat_mode",
    "classic/sheet",
    "classic/ship",
    "classic/sys",
    "classic/test",
    "classic/trade",
    "classic/util",
    "classic/util_seat_mode",
    "classic/weapons",
    "classic/weapons_seat_mode",
    "common/keys",
    "common/lists",
    "common/vjoy",
    "futuristic/all_pages",
    "futuristic/blank",
    "futuristic/fight",
    "futuristic/fight_seat",
    "futuristic/filters",
    "futuristic/flight_settings",
    "futuristic/fly",
    "futuristic/fly_seat",
    "futuristic/futuristic",
    "futuristic/hull",
    "futuristic/on_foot",
    "futuristic/ore",
    "futuristic/ores",
    "futuristic/planets",
    "futuristic/prices",
    "futuristic/remaining",
    "futuristic/seat",
    "futuristic/set_up",
    "futuristic/ship",
    "futuristic/switch_game",
    "futuristic/test",
    "futuristic/trade",
    "futuristic/work",
    "futuristic/work_seat",
    "modern/binds",
    "modern/empty",
    "modern/figures",
    "modern/filters",
    "modern/flight_controls",
    "modern/games",
    "modern/instruments",
    "modern/menu",
    "modern/modern",
    "modern/modes",
    "modern/nav",
    "modern/ore",
    "modern/planets",
    "modern/player",
    "modern/prices",
    "modern/root",
    "modern/seat_mode",
    "modern/sheet",
    "modern/ship",
    "modern/sys",
    "modern/test",
    "modern/trade",
    "modern/util",
    "modern/util_seat_mode",
    "modern/weapons",
    "modern/weapons_seat_mode",
];

/// The folder with what the designs share.
const COMMON: &str = "common";
/// How long one file may be.
const LONGEST: u64 = 256 << 10;

/// The files that one design is made of. Each has a full name: `futuristic/trade` is one of
/// the app, and `trade` one of the person who made the design.
#[derive(Debug, Clone)]
pub struct Files {
    /// A folder with the files of the app, instead of those in the program. It is for
    /// working on them.
    pub app: Option<PathBuf>,
    /// The folder of a design that isn't the app's.
    pub own: Option<PathBuf>,
    /// The design of the app that all this is, or that it stands on.
    pub below: Option<Design>,
}

/// A file as it was when it was read.
#[derive(Debug, PartialEq, PartialOrd, Eq, Ord)]
pub struct Stamp(PathBuf, u64, Option<SystemTime>);

/// The folder of a design of the app.
pub fn folder(design: Design) -> String {
    design.name().to_lowercase()
}

/// The design of the app with this name.
pub fn design(name: &str) -> Option<Design> {
    Design::READY.iter().copied().find(|design| folder(*design) == name)
}

/// Whether a file can be called this.
pub fn is_plain(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    !name.is_empty() && name.chars().all(plain)
}

impl Files {
    /// Those of a design of the app.
    pub fn of_app(app: Option<PathBuf>, design: Design) -> Self {
        Self { app, own: None, below: Some(design) }
    }

    fn path(&self, full: &str) -> Option<PathBuf> {
        let folder = if full.contains('/') { &self.app } else { &self.own };
        Some(folder.as_ref()?.join(full).with_extension("luau"))
    }

    pub fn has(&self, full: &str) -> bool {
        match self.path(full) {
            Some(path) => path.is_file(),
            None => WITHIN.iter().any(|(name, _)| *name == full),
        }
    }

    /// The full name of the file that a script means by `name`, if that script is `from` this
    /// folder of the app. `None` is for a script that isn't the app's.
    ///
    /// `futuristic/trade` is always the one of the app. `trade` is the one of the person, if
    /// there is one, and that goes for the scripts below it too. So a copy of the file with the
    /// colours is all it takes to have others on every page.
    pub fn full(&self, name: &str, from: Option<&str>) -> mlua::Result<String> {
        if let Some((folder, file)) = name.split_once('/') {
            if !is_plain(folder) || !is_plain(file) {
                return Err(bad_name(name));
            }
            if design(folder).is_none() && folder != COMMON {
                return Err(wrong(format!(
                    "there is no folder {folder}: only classic, modern, futuristic and common"
                )));
            }
            return Ok(name.to_string());
        }
        if !is_plain(name) {
            return Err(bad_name(name));
        }
        let below = self.below.map(folder);
        let is_below = |from: &str| below.as_deref() == Some(from);
        if self.own.is_some() && from.is_none_or(is_below) && self.has(name) {
            return Ok(name.to_string());
        }
        match from.map(str::to_string).or(below) {
            Some(folder) => Ok(format!("{folder}/{name}")),
            None => Err(wrong(format!("there is no file {name}.luau"))),
        }
    }

    pub fn text(&self, full: &str) -> mlua::Result<String> {
        let Some(path) = self.path(full) else {
            let within = WITHIN.iter().find(|(name, _)| *name == full);
            let (_, text) = within.ok_or_else(|| wrong(format!("the app has no file {full}")))?;
            return Ok(text.to_string());
        };
        let trouble = |e: std::io::Error| wrong(format!("{full}.luau can't be read: {e}"));
        let mut text = String::new();
        let mut file = std::fs::File::open(&path).map_err(trouble)?.take(LONGEST + 1);
        let read = file.read_to_string(&mut text);
        // Before anything else: the end can be in the middle of a letter.
        if file.limit() == 0 {
            return Err(wrong(format!("{full}.luau is longer than {} KB", LONGEST >> 10)));
        }
        read.map_err(trouble)?;
        // Some editors put a mark at the beginning, which no Luau can read.
        Ok(text.strip_prefix('\u{feff}').map_or_else(|| text.clone(), str::to_string))
    }

    /// All files that there are now, but for those in the program. They are of all designs of
    /// the app, as one can use the files of another.
    pub fn stamps(&self) -> Vec<Stamp> {
        let files = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten();
        let app = self.app.iter().flat_map(|app| files(app)).flat_map(|folder| files(&folder.path()));
        let own = self.own.iter().flat_map(|own| files(own));
        let stamp = |file: std::fs::DirEntry| {
            // An editor can have files of its own there.
            if file.path().extension()? != "luau" {
                return None;
            }
            // A link says nothing about the file behind it.
            let is_link = file.file_type().is_ok_and(|kind| kind.is_symlink());
            let about = if is_link { std::fs::metadata(file.path()) } else { file.metadata() }.ok()?;
            Some(Stamp(file.path(), about.len(), about.modified().ok()))
        };
        let mut stamps: Vec<_> = app.chain(own).filter_map(stamp).collect();
        stamps.sort();
        stamps
    }
}

fn bad_name(name: &str) -> mlua::Error {
    wrong(format!("{name:?} is no name of a file: only a-z, 0-9 and _"))
}
