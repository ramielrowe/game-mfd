//! What the app asks the scripts.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use mlua::Table;
use tracing::warn;

use crate::buttons::{GameOutput, Press, Slots};
use crate::design::Design;
use crate::f16::{CurrentPage, PageId};
use crate::futuristic::holds;
use crate::modern;
use crate::seen::Seen;

use super::about::About;
use super::buttons::{NAMES, all, of_gain, of_slot};
use super::files;
use super::host::{Host, Script, ScriptPage};
use super::{Button, Drawing, Own, OwnDesign, Scripts, Wish, index};

/// How many designs of a person there can be. The page of the app has a button for each.
const MOST: usize = 7;

fn lock(host: &Mutex<Host>) -> MutexGuard<'_, Host> {
    host.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Scripts {
    /// The designs of the app are the files in the program. `GAME_MFD_LUA` can name another
    /// folder with them, for whoever works on them, or be `off` for the pages in Rust.
    /// Those of a person are in the first of these folders that is there.
    pub fn from_env(own: &[PathBuf]) -> Self {
        let scripts = match std::env::var_os("GAME_MFD_LUA") {
            Some(off) if off == "off" => Self::default(),
            Some(folder) => Self::in_folder(folder.as_ref()),
            // The tests of the pages in Rust are about those. `tests` has the scripts.
            None if cfg!(test) => Self::default(),
            None => Self::within(),
        };
        scripts.with_own(own)
    }

    /// Those in the program.
    pub fn within() -> Self {
        let designs = [Design::Classic, Design::Modern, Design::Futuristic];
        Self { hosts: designs.map(|design| Some(Mutex::new(Host::of_app(None, design)))), ..Self::default() }
    }

    /// Those in the folders `classic`, `modern` and `futuristic` of this one.
    pub fn in_folder(folder: &Path) -> Self {
        let designs = [Design::Classic, Design::Modern, Design::Futuristic];
        let hosts = designs.map(|design| {
            let is_there = folder.join(files::folder(design)).is_dir();
            is_there.then(|| Mutex::new(Host::of_app(Some(folder.into()), design)))
        });
        Self { hosts, app: Some(folder.into()), ..Self::default() }
    }

    /// With the designs that are in the first of these folders.
    pub fn with_own(self, folders: &[PathBuf]) -> Self {
        let folder = folders.iter().find(|folder| folder.is_dir()).or(folders.first()).cloned();
        let mut scripts = Self { folder, ..self };
        scripts.look_for_more();
        scripts.list();
        scripts
    }

    /// Notes the designs that are new in the folder.
    fn look_for_more(&mut self) {
        let Some(folder) = &self.folder else { return };
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let names = entries.filter(|entry| entry.path().is_dir());
        let mut names: Vec<_> = names.filter_map(|entry| entry.file_name().into_string().ok()).collect();
        names.sort_by_key(|name| name.to_lowercase());
        for name in names {
            // Such as `.git`.
            if name.starts_with('.') || self.left_out.contains(&name) {
                continue;
            }
            let same = |other: &str| other.eq_ignore_ascii_case(&name);
            if self.own.iter().any(|host| lock(host).folder().is_some_and(same)) {
                continue;
            }
            let why = if files::design(&name.to_lowercase()).is_some() {
                "a design of the app has the same name"
            } else if self.own.len() >= MOST {
                "there are too many"
            } else {
                self.own.push(Mutex::new(Host::of_person(self.app.clone(), folder.join(&name), &name)));
                continue;
            };
            warn!("The design in the folder {name} is left out: {why}");
            self.left_out.push(name);
        }
    }

    /// Lists those that still have their folder. Whether that is another list now.
    fn list(&mut self) -> bool {
        let mut all: Vec<OwnDesign> = Vec::new();
        for (place, host) in self.own.iter().enumerate() {
            let host = lock(host);
            if !host.is_there() {
                continue;
            }
            let (name, folder) = (host.about().name.clone(), host.folder().unwrap_or_default());
            all.push(OwnDesign { place, name, folder: folder.into(), looks: host.about().looks });
        }
        // Two with the same name could not be told apart.
        let is_taken = |name: &str| {
            let of_app = Design::READY.iter().any(|design| design.name() == name);
            of_app || all.iter().filter(|other| other.name == name).count() > 1
        };
        let taken: Vec<_> = all.iter().map(|own| is_taken(&own.name)).collect();
        for (own, taken) in all.iter_mut().zip(taken) {
            if taken {
                own.name = own.folder.chars().take(20).collect();
            }
        }
        let changed = all != self.listed;
        self.listed = all;
        changed
    }

    /// Turns this design of a person on, and any other off. `None` is for one of the app.
    pub fn put_on(&mut self, own: Option<usize>) {
        self.on = own.filter(|place| *place < self.own.len());
        for (place, host) in self.own.iter().enumerate() {
            lock(host).turn(self.on == Some(place));
        }
    }

    /// The scripts that are on if the design of the app is `design`, or if one has its looks.
    fn host(&self, design: Design) -> Option<MutexGuard<'_, Host>> {
        let host = match self.on {
            Some(place) => self.own.get(place),
            None => self.hosts[index(design)].as_ref(),
        };
        host.map(lock)
    }

    /// Does `ask` with what the design of a person says about itself, if one is on.
    pub(super) fn about<T>(&self, ask: impl FnOnce(&About) -> T) -> Option<T> {
        self.on.and_then(|place| self.own.get(place)).map(|host| ask(lock(host).about()))
    }

    /// The page where the knob leads.
    pub fn home(&self, design: Design) -> PageId {
        self.about(|about| about.home).unwrap_or(design.home())
    }

    /// The page of the app that takes the place of this one in another design. `None` if that
    /// can be any.
    pub fn stands_for(&self, page: PageId) -> Option<PageId> {
        self.about(|about| about.stands_for(page)).unwrap_or(Some(page))
    }

    /// Where to go instead of this page of the app.
    pub fn instead_of(&self, page: PageId) -> PageId {
        self.about(|about| about.instead_of(page)).unwrap_or(page)
    }

    /// Whether the app knows this page, and the design has all the others that it knows.
    pub fn is_of_app(&self, page: PageId) -> bool {
        self.about(|about| about.is_built_in(page)).unwrap_or(true)
    }

    /// Whether neither a script nor the app can show this page.
    pub fn is_lost(&self, page: CurrentPage) -> bool {
        let CurrentPage::Registered(page) = page else { return false };
        let on = self.on.and_then(|place| self.own.get(place));
        page != PageId::APP && on.is_some_and(|host| lock(host).is_lost(page))
    }

    /// What is wrong with the scripts of the design that is on.
    pub fn wrongs(&self, design: Design) -> Vec<String> {
        self.host(design).map_or(Vec::new(), |host| host.wrongs())
    }

    /// A number that is another one after the scripts have changed, or the one of this page has
    /// failed.
    pub fn load(&self, design: Design, page: CurrentPage) -> u64 {
        self.host(design).map_or(0, |host| host.load(page))
    }

    /// Why the script of this page is out.
    #[cfg(test)]
    pub fn trouble(&self, design: Design, page: PageId) -> Option<String> {
        self.host(design)?.trouble(page)
    }

    /// The picture of this page took so long to paint. Too slow a page is dropped, as if the
    /// script itself was slow.
    pub fn painted(&self, design: Design, page: CurrentPage, took: Duration) {
        let CurrentPage::Registered(page) = page else { return };
        if let Some(mut host) = self.host(design) {
            host.painted(page, took);
        }
    }

    /// Reads those files again that have changed. Only for when no button is down. Whether
    /// something has changed.
    pub fn refresh(&mut self) -> bool {
        let mut changed = false;
        for host in self.hosts.iter().flatten().chain(&self.own) {
            changed |= lock(host).refresh();
        }
        if changed || self.looked.is_none_or(|looked| looked.elapsed() > super::host::LOOK) {
            self.looked = Some(std::time::Instant::now());
            self.look_for_more();
            changed |= self.list();
        }
        changed
    }

    /// `None` for a page without a script, or if it fails.
    fn with<T>(
        &self,
        seen: &Seen,
        own: &Own,
        work: impl FnOnce(&Script, &ScriptPage, &Table, &About) -> mlua::Result<T>,
    ) -> Option<T> {
        let CurrentPage::Registered(page) = seen.page else { return None };
        let (names, on) = self.names(own.design());
        let mut host = self.host(own.design())?;
        host.with(page, |script, page, about| {
            work(script, page, &script.seen(seen, own, about, (&names, on))?, about)
        })
    }

    /// What the slots send.
    pub fn slots(&self, seen: &Seen, own: &Own) -> Option<Slots> {
        self.with(seen, own, |_, page, table, about| {
            let mut slots = Slots { rest_after: page.rest_after, ..Slots::default() };
            for (slot, b) in page.buttons(table)?.map_or(Ok(Vec::new()), |b| all(&b))? {
                let button = of_slot(slot, &b, about, seen)?;
                slots.outputs.extend(button.sends.map(|output| (slot, output)));
                slots.rests.extend(button.rests.then_some(slot));
            }
            Ok(slots)
        })
    }

    /// The button at this slot. The outer `None` is for a page without a script.
    pub fn button(&self, seen: &Seen, own: &Own, slot: u8) -> Option<Option<Button>> {
        self.with(seen, own, |_, page, table, about| {
            let Some(buttons) = page.buttons(table)? else { return Ok(None) };
            let b: Option<Table> = buttons.raw_get(NAMES[usize::from(slot)])?;
            b.map(|b| of_slot(slot, &b, about, seen)).transpose()
        })
    }

    /// What GAIN does. The outer `None` is for a page without a script.
    pub fn gain(&self, seen: &Seen, own: &Own, up: bool) -> Option<Option<Wish>> {
        self.with(seen, own, |_, page, table, about| {
            page.buttons(table)?.map_or(Ok(None), |b| of_gain(up, &b, about, seen))
        })
    }

    pub fn draw(&self, seen: &Seen, own: &Own) -> Option<Drawing> {
        self.with(seen, own, |script, page, table, about| {
            let buttons = script.lua.create_table()?;
            for (slot, b) in page.buttons(table)?.map_or(Ok(Vec::new()), |b| all(&b))? {
                // Its own table stays as it is. It could be the same one each time.
                let shown = script.lua.create_table()?;
                b.for_each::<mlua::Value, mlua::Value>(|name, value| shown.raw_set(name, value))?;
                let button = of_slot(slot, &b, about, seen)?;
                shown.raw_set("down", seen.held.is_held(slot, seen.page))?;
                shown.raw_set("hold", is_hold(&button))?;
                let run = match own {
                    Own::Modern(_) => modern::run(seen, slot),
                    _ => holds::run(seen, slot, button.sends, button.closes_app),
                };
                shown.raw_set("run", run)?;
                buttons.raw_set(NAMES[usize::from(slot)], shown)?;
            }
            Ok(Drawing {
                page: script.drawn(|g| page.draw.call((g, table, &buttons)))?,
                center: match &page.center {
                    Some(center) => script.drawn(|g| center.call((g, table, &buttons)))?,
                    None => Vec::new(),
                },
                keys: page.keys(table, &script.lua)?,
                ground: page.ground,
            })
        })
    }
}

impl ScriptPage {
    fn buttons(&self, seen: &Table) -> mlua::Result<Option<Table>> {
        self.buttons.as_ref().map(|buttons| buttons.call(seen)).transpose()
    }
}

fn is_hold(button: &Button) -> bool {
    let confirms = |output| matches!(output, GameOutput::Action(a) if matches!(a.press, Press::Confirm { .. }));
    button.closes_app || button.sends.is_some_and(confirms)
}
