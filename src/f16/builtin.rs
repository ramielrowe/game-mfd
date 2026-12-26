//! Built-in pages mirroring `mfd_pages/__init__.py`.

use crate::buttons::{AppKey, ButtonKind};
use crate::design::Design;
use crate::f16::{Page, PageId, PageRegistry};
use crate::f16::formats::FormatKey;
use crate::f16::star_citizen;

pub fn register_all(reg: &mut PageRegistry) {
    reg.register(PageId::ROOT, root_page());
    reg.register(PageId::SYS, sys_page());
    reg.register(PageId::TEST, test_page());
    reg.register(PageId::EMPTY, Page::new());
    reg.register(PageId::GAMES, games_page());
    reg.register(PageId::APP, app_page());
    star_citizen::register(reg);
}

fn page_select(label: &str, dest: PageId) -> ButtonKind {
    ButtonKind::PageSelect { label: label.into(), destination: dest }
}

fn exit_button(label: &str) -> ButtonKind {
    ButtonKind::Exit { label: label.into() }
}

fn toggle(label: &str) -> ButtonKind {
    ButtonKind::Toggle { label: label.into(), selected: false }
}

fn momentary(label: &str) -> ButtonKind {
    ButtonKind::Momentary { label: label.into() }
}

fn root_page() -> Page {
    Page::new()
        .with(5, page_select("GAMES", PageId::GAMES))
        .with(9, page_select("SYS", PageId::SYS))
        .with(10, exit_button("EXIT"))
}

fn sys_page() -> Page {
    Page::new()
        .with(5, page_select("BLK", PageId::EMPTY))
        .with(7, page_select("ROOT", PageId::ROOT))
        .with(9, page_select("TEST", PageId::TEST))
        .with(Design::SLOT, ButtonKind::Design)
}

fn test_page() -> Page {
    let mut p = Page::new();
    for slot in 0..=9 {
        p.insert(slot, toggle(&format!("TGL{slot}")));
    }
    for slot in 10..=19 {
        p.insert(slot, momentary(&format!("MMT{slot}")));
    }
    p
}

/// The page of the app itself. It is there in every design, always the same, and no script has
/// a say in it. So it is a way out of any of them.
fn app_page() -> Page {
    let mut page = Page::new()
        .with(5, ButtonKind::App(AppKey::Back))
        .with(7, ButtonKind::App(AppKey::Forget))
        .with(9, ButtonKind::App(AppKey::Close));
    // Down the left side, and then down the right one.
    for (place, slot) in (0..=4).chain((10..=14).rev()).enumerate() {
        page.insert(slot, ButtonKind::App(AppKey::Design(place)));
    }
    page
}

fn games_page() -> Page {
    Page::new()
        .with(0, ButtonKind::Format(FormatKey::Resume))
        .with(7, page_select("ROOT", PageId::ROOT))
}
