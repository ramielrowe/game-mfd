//! What the app asks the scripts.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use mlua::Table;

use crate::buttons::{GameOutput, Press, Slots};
use crate::design::Design;
use crate::f16::CurrentPage;
use crate::futuristic::holds;
use crate::modern;
use crate::seen::Seen;

use super::buttons::{NAMES, all, of_gain, of_slot};
use super::host::{Host, Script, ScriptPage};
use super::{Button, Drawing, Own, Scripts, Wish, index};

impl Scripts {
    /// Those in the folder that `GAME_MFD_LUA` names, or none.
    pub fn from_env() -> Self {
        std::env::var_os("GAME_MFD_LUA").map(|folder| Self::in_folder(folder.as_ref())).unwrap_or_default()
    }

    /// Those in the folders `classic`, `modern` and `futuristic` of this one.
    pub fn in_folder(folder: &Path) -> Self {
        let designs = [Design::Classic, Design::Modern, Design::Futuristic];
        let hosts = designs.map(|design| {
            let its = folder.join(design.name().to_lowercase());
            its.is_dir().then(|| Mutex::new(Host::new(folder.to_path_buf(), design)))
        });
        Self { hosts }
    }

    /// A number that is another one after the scripts of `design` have changed, or the one of
    /// this page has failed.
    pub fn load(&self, design: Design, page: CurrentPage) -> u64 {
        let host = self.hosts[index(design)].as_ref();
        host.map_or(0, |host| host.lock().unwrap_or_else(PoisonError::into_inner).load(page))
    }

    /// Why this page is the one that is built in.
    #[cfg(test)]
    pub fn trouble(&self, design: Design, page: crate::f16::PageId) -> Option<String> {
        self.hosts[index(design)].as_ref()?.lock().unwrap().trouble(page)
    }

    /// The picture of this page took so long to paint. Too slow a page is dropped, as if the
    /// script itself was slow.
    pub fn painted(&self, design: Design, page: CurrentPage, took: Duration) {
        let CurrentPage::Registered(page) = page else { return };
        if let Some(host) = &self.hosts[index(design)] {
            host.lock().unwrap_or_else(PoisonError::into_inner).painted(page, took);
        }
    }

    /// Reads those files again that have changed. Only for when no button is down.
    pub fn refresh(&self) {
        for host in self.hosts.iter().flatten() {
            host.lock().unwrap_or_else(PoisonError::into_inner).refresh();
        }
    }

    /// `None` for a page without a script, or if it fails.
    fn with<T>(
        &self,
        seen: &Seen,
        own: &Own,
        work: impl FnOnce(&Script, &ScriptPage, &Table) -> mlua::Result<T>,
    ) -> Option<T> {
        let CurrentPage::Registered(page) = seen.page else { return None };
        let host = self.hosts[index(own.design())].as_ref()?;
        let mut host = host.lock().unwrap_or_else(PoisonError::into_inner);
        host.with(page, |script, page| work(script, page, &script.seen(seen, own)?))
    }

    /// What the slots send.
    pub fn slots(&self, seen: &Seen, own: &Own) -> Option<Slots> {
        self.with(seen, own, |_, page, table| {
            let mut slots = Slots { rest_after: page.rest_after, ..Slots::default() };
            for (slot, b) in page.buttons(table)?.map_or(Ok(Vec::new()), |b| all(&b))? {
                let button = of_slot(slot, &b, own.design(), seen)?;
                slots.outputs.extend(button.sends.map(|output| (slot, output)));
                slots.rests.extend(button.rests.then_some(slot));
            }
            Ok(slots)
        })
    }

    /// The button at this slot. The outer `None` is for a page without a script.
    pub fn button(&self, seen: &Seen, own: &Own, slot: u8) -> Option<Option<Button>> {
        self.with(seen, own, |_, page, table| {
            let Some(buttons) = page.buttons(table)? else { return Ok(None) };
            let b: Option<Table> = buttons.raw_get(NAMES[usize::from(slot)])?;
            b.map(|b| of_slot(slot, &b, own.design(), seen)).transpose()
        })
    }

    /// What GAIN does. The outer `None` is for a page without a script.
    pub fn gain(&self, seen: &Seen, own: &Own, up: bool) -> Option<Option<Wish>> {
        self.with(seen, own, |_, page, table| {
            page.buttons(table)?.map_or(Ok(None), |b| of_gain(up, &b, own.design(), seen))
        })
    }

    pub fn draw(&self, seen: &Seen, own: &Own) -> Option<Drawing> {
        self.with(seen, own, |script, page, table| {
            let buttons = script.lua.create_table()?;
            for (slot, b) in page.buttons(table)?.map_or(Ok(Vec::new()), |b| all(&b))? {
                // Its own table stays as it is. It could be the same one each time.
                let shown = script.lua.create_table()?;
                b.for_each::<mlua::Value, mlua::Value>(|name, value| shown.raw_set(name, value))?;
                let button = of_slot(slot, &b, own.design(), seen)?;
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
