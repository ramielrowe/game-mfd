//! What the app asks the scripts.

use std::collections::BTreeSet;
use std::ffi::OsStr;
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

use super::about::{About, LETTERS, short};
use super::buttons::{NAMES, all, of_gain, of_slot};
use super::files;
use super::host::{Host, Script, ScriptPage, next_load};
use super::kept::{Answer, Clock, Given, Hands, View};
use super::{Button, Drawing, Own, OwnDesign, Scripts, Wish, index};

/// How many designs of a person there can be. The page of the app has a button for each.
pub(super) const MOST: usize = 7;

fn lock(host: &Mutex<Host>) -> MutexGuard<'_, Host> {
    host.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether two folders have the same name for a person.
fn is_same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

impl Scripts {
    /// The designs of the app are the files in the program. `GAME_MFD_LUA` can name another
    /// folder with them, for whoever works on them, or be `off` for the pages in Rust. If it
    /// is anything else, that is said, and it doesn't count.
    /// Those of a person are in the first of these folders that is there. The one in the
    /// folder `wanted` is always one of them.
    pub fn from_env(own: &[PathBuf], wanted: Option<String>) -> Self {
        let scripts = match std::env::var_os("GAME_MFD_LUA").filter(|named| !named.is_empty()) {
            Some(named) => Self::named(&named),
            // The tests of the pages in Rust are about those. `tests` has the scripts.
            None if cfg!(test) => Self::default(),
            None => Self::within(),
        };
        Self { wanted, ..scripts }.with_own(own)
    }

    /// Those that this value of `GAME_MFD_LUA` means.
    pub(super) fn named(value: &OsStr) -> Self {
        if value.eq_ignore_ascii_case("off") {
            return Self::default();
        }
        let scripts = Self::in_folder(value.as_ref());
        if scripts.hosts.iter().all(Option::is_none) {
            warn!("GAME_MFD_LUA is {value:?}, which is neither off nor a folder with designs of the app. So it doesn't count");
            return Self::within();
        }
        scripts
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
        let mut scripts = Self { folders: folders.into(), ..self };
        scripts.look_for_more();
        scripts.list();
        scripts
    }

    /// Notes the designs that are new in the folder.
    fn look_for_more(&mut self) {
        // Once it is found it stays that one.
        if self.folder.is_none() {
            self.folder = self.folders.iter().find(|folder| folder.is_dir()).cloned();
        }
        let Some(folder) = self.folder.clone() else { return };
        let entries = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        let names = entries.filter(|entry| entry.path().is_dir());
        // Such as `.git`.
        let names = names.filter_map(|entry| entry.file_name().into_string().ok()).filter(|name| !name.starts_with('.'));
        let mut names: Vec<_> = names.collect();
        let is_wanted = |name: &str| self.wanted.as_ref().is_some_and(|wanted| is_same(name, wanted));
        names.sort_by_key(|name| (!is_wanted(name), name.to_lowercase(), name.clone()));
        let mut room = MOST.saturating_sub(self.own.iter().filter(|host| lock(host).is_there()).count());
        let mut more = Vec::new();
        for name in &names {
            // Those of this folder, and of any that differs only in capital letters.
            let mut known = Vec::new();
            for host in &self.own {
                let host = lock(host);
                known.extend(host.folder().filter(|known| is_same(known, name)).map(|known| (known.to_string(), host.is_there())));
            }
            if known.iter().any(|(known, _)| known == name) {
                continue;
            }
            let is_twin = |other: &str| other != name && is_same(other, name) && names.iter().any(|name| name == other);
            let why = match known.iter().find(|(_, is_there)| *is_there) {
                Some((known, _)) if is_twin(known) => "another folder has the same name",
                // It is that folder, with another name now.
                Some(_) => continue,
                _ if more.iter().any(|other: &String| is_twin(other)) => "another folder has the same name",
                _ if files::design(&name.trim().to_lowercase()).is_some() => "a design of the app has the same name",
                _ if room == 0 => "there are too many",
                _ => {
                    room -= 1;
                    more.push(name.clone());
                    continue;
                }
            };
            // Once is enough.
            if self.left_out.insert(name.clone()) {
                warn!("The design in the folder {name} is left out: {why}");
            }
        }
        more.sort_by_key(|name| name.to_lowercase());
        for name in more {
            self.left_out.remove(&name);
            self.own.push(Mutex::new(Host::of_person(self.app.clone(), folder.join(&name), &name)));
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
        // Some can have come back. The last ones go, but not the one that is on.
        while all.len() > MOST {
            let Some(last) = all.iter().rposition(|own| Some(own.place) != self.on) else { break };
            let folder = all.remove(last).folder;
            if self.left_out.insert(folder.clone()) {
                warn!("The design in the folder {folder} is left out: there are too many");
            }
        }
        // Two with the same name could not be told apart, and some pages have only capital letters.
        let shown = |name: &str| name.to_uppercase();
        let mut taken: BTreeSet<_> = Design::READY.iter().map(|design| shown(design.name())).collect();
        let is_alone = |name: &str| all.iter().filter(|other| shown(&other.name) == shown(name)).count() == 1;
        let keeps: Vec<_> = all.iter().map(|own| is_alone(&own.name) && taken.insert(shown(&own.name))).collect();
        for (own, _) in all.iter_mut().zip(keeps).filter(|(_, keeps)| !keeps) {
            let folder = short(&own.folder);
            let mut names = std::iter::once(folder.clone()).chain((2..).map(|n| {
                let end = format!(" {n}");
                let begin: String = folder.chars().take(LETTERS - end.len()).collect();
                begin.trim_end().to_string() + &end
            }));
            own.name = names.find(|name| taken.insert(shown(name))).unwrap_or(folder);
        }
        let changed = all != self.listed;
        if changed {
            // The buttons of the page of the app are others now.
            self.list_load = next_load();
        }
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
        let load = self.host(design).map_or(0, |host| host.load(page));
        // The page of the app has a button for each design.
        if page == CurrentPage::Registered(PageId::APP) { self.list_load << 32 | load } else { load }
    }

    /// Whose looks the design of a person has, if one is on.
    pub fn looks(&self) -> Option<Design> {
        self.about(|about| about.looks)
    }

    /// Why the script of this page is out.
    #[cfg(test)]
    pub fn trouble(&self, design: Design, page: PageId) -> Option<String> {
        self.host(design)?.trouble(page)
    }

    /// Keeps what pages give as in the app itself, without asking them each time.
    #[cfg(test)]
    pub fn not_strict(&self) {
        for host in self.hosts.iter().flatten().chain(&self.own) {
            lock(host).kept.strict = false;
        }
    }

    /// Forgets what all pages have given.
    #[cfg(test)]
    pub fn forget(&self) {
        for host in self.hosts.iter().flatten().chain(&self.own) {
            lock(host).kept.forget();
        }
    }

    /// How often the pages of this design were asked.
    #[cfg(test)]
    pub fn runs(&self, design: Design) -> u32 {
        self.host(design).map_or(0, |host| host.kept.runs)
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

    /// What `pick` takes of all that the page gives. `None` for a page without a script, or if
    /// it fails.
    fn answer<T>(&self, seen: &Seen, own: &Own, drawing: bool, pick: impl FnOnce(&Answer) -> T) -> Option<T> {
        let CurrentPage::Registered(page) = seen.page else { return None };
        let (designs, on) = self.names(own.design());
        let view = View { seen, own, designs: &designs, on };
        self.host(own.design())?.answer(page, &view, drawing).map(pick)
    }

    /// What the slots send.
    pub fn slots(&self, seen: &Seen, own: &Own) -> Option<Slots> {
        self.answer(seen, own, false, |answer| answer.slots.clone())
    }

    /// The button at this slot. The outer `None` is for a page without a script.
    pub fn button(&self, seen: &Seen, own: &Own, slot: u8) -> Option<Option<Button>> {
        self.answer(seen, own, false, |answer| answer.buttons[usize::from(slot)].clone())
    }

    /// What GAIN does. The outer `None` is for a page without a script.
    pub fn gain(&self, seen: &Seen, own: &Own, up: bool) -> Option<Option<Wish>> {
        self.answer(seen, own, false, |answer| answer.gain[usize::from(!up)].clone())
    }

    pub fn draw(&self, seen: &Seen, own: &Own) -> Option<Drawing> {
        self.answer(seen, own, true, |answer| answer.drawing.clone())
    }
}

/// How far the hold of the button at this slot is.
pub(super) fn run(seen: &Seen, own: &Own, slot: u8, button: &Button) -> Option<f64> {
    match own {
        Own::Modern(_) => modern::run(seen, slot),
        _ => holds::run(seen, slot, button.sends, button.closes_app),
    }
}

impl Script {
    /// Asks the page for all that it gives. So what the buttons say and what they do is always
    /// from the same call.
    pub fn ask(&self, page: &ScriptPage, view: &View, about: &About) -> mlua::Result<Given> {
        let View { seen, own, .. } = *view;
        *self.clock.lock().unwrap() = Clock::new(own.design(), seen.now);
        let table = &self.seen(view, about)?;
        let given = page.buttons(table)?;
        let mut slots = Slots { rest_after: page.rest_after, ..Slots::default() };
        let mut buttons = vec![None; NAMES.len()];
        let all = given.as_ref().map_or(Ok(Vec::new()), all)?;
        for (slot, b) in &all {
            let button = of_slot(*slot, b, about, seen)?;
            slots.outputs.extend(button.sends.map(|output| (*slot, output)));
            slots.rests.extend(button.rests.then_some(*slot));
            buttons[usize::from(*slot)] = Some(button);
        }
        let gain = |up| given.as_ref().map_or(Ok(None), |b| of_gain(up, b, about, seen));
        let gain = [gain(true)?, gain(false)?];

        let hands = Hands::new(seen, own, &buttons);
        let shown = &self.lua.create_table()?;
        for (slot, b) in all {
            let place = usize::from(slot);
            // Its own table stays as it is. It could be the same one each time.
            let one = self.lua.create_table()?;
            b.for_each::<mlua::Value, mlua::Value>(|name, value| one.raw_set(name, value))?;
            one.raw_set("down", hands.down[place])?;
            one.raw_set("hold", buttons[place].as_ref().is_some_and(is_hold))?;
            one.raw_set("run", hands.runs[place])?;
            shown.raw_set(NAMES[place], one)?;
        }
        let drawing = Drawing {
            page: self.drawn(|g| page.draw.call((g, table, shown)))?,
            center: match &page.center {
                Some(center) => self.drawn(|g| center.call((g, table, shown)))?,
                None => Vec::new(),
            },
            keys: page.keys(table, &self.lua)?,
            ground: page.ground,
        };
        let clock = std::mem::take(&mut *self.clock.lock().unwrap());
        Ok(Given { answer: Answer { slots, buttons, gain, drawing }, clock, hands })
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
