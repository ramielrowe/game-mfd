//! `--copy-design futuristic mine` writes the files of a design of the app to a folder in
//! `designs`, as a design of its own to change.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::design::FOLDERS;

use super::files::{self, WITHIN};
use super::run::MOST;

/// What scripts get to see, for whoever writes one.
const TYPES: &str = include_str!("../../scripts/types.luau");
const USAGE: &str = "To copy a design of the app: --copy-design classic|modern|futuristic <new name>";

/// Does it with what comes after the option. Gives back what there is to say.
pub fn copy(names: &[String]) -> Result<String, String> {
    let [from, to] = names else { return Err(USAGE.into()) };
    let folders = FOLDERS.map(PathBuf::from);
    let folder = folders.iter().find(|folder| folder.is_dir()).unwrap_or(&folders[0]);
    copy_to(folder, from, to)
}

pub(super) fn copy_to(designs: &Path, from: &str, to: &str) -> Result<String, String> {
    let design = files::design(&from.to_lowercase()).ok_or_else(|| format!("There is no design {from}. {USAGE}"))?;
    let plain = |c: char| c.is_alphanumeric() || " _-".contains(c);
    if to.trim() != to || to.is_empty() || !to.chars().all(plain) || to.starts_with('-') || to.chars().count() > 40 {
        return Err(format!("{to:?} can't be the name of a folder here: take letters, digits, - and _"));
    }
    if files::design(&to.to_lowercase()).is_some() {
        return Err(format!("The app has a design {to} already. Take another name"));
    }
    let folder = designs.join(to);
    let others = std::fs::read_dir(designs).into_iter().flatten().flatten().filter(|entry| entry.path().is_dir());
    let others: Vec<_> = others.filter_map(|entry| entry.file_name().into_string().ok()).collect();
    if let Some(other) = others.iter().find(|other| other.eq_ignore_ascii_case(to)) {
        return Err(format!("{} is there already. Nothing has changed", designs.join(other).display()));
    }
    let wrong = |e: io::Error| match e.kind() {
        ErrorKind::AlreadyExists => format!("{} is there already. Nothing has changed", folder.display()),
        _ => format!("{} can't be written: {e}", folder.display()),
    };
    std::fs::create_dir_all(designs).map_err(wrong)?;
    // Fails if it is there.
    std::fs::create_dir(&folder).map_err(wrong)?;
    let below = files::folder(design);
    let its = WITHIN.iter().filter_map(|(name, text)| Some((name.strip_prefix(&below)?.strip_prefix('/')?, *text)));
    for (name, text) in its.chain([("types", TYPES)]) {
        std::fs::write(folder.join(name).with_extension("luau"), text).map_err(wrong)?;
    }
    // The last one, as the app looks for it while it runs.
    let about = format!("return {{ api = 1, name = {to:?}, based_on = {below:?} }}\n");
    std::fs::write(folder.join("design.luau"), about).map_err(wrong)?;
    let choice = if others.iter().filter(|other| !other.starts_with('.')).count() < MOST {
        "The new design is a choice of the DESIGN button."
    } else {
        "But the app has room for seven designs, and there are more now."
    };
    Ok(format!(
        "{} has all files of {} now. {choice}\n\
         Delete the files that you don't change. The app then takes its own, and those can get\n\
         better with a new version. `types.luau` only tells you what a script gets to see.",
        folder.display(),
        design.name(),
    ))
}
