//! What the buttons are and do on each page. The screen draws this same table, so
//! the two can't differ.

use std::collections::BTreeMap;

use crate::buttons::GameOutput;
use crate::design::Design;
use crate::f16::{CurrentPage, PageId};
use crate::seen::{Ask, Seen};
use crate::trade::TradeKey;

use super::State;
use super::pages::*;

/// What letting go of a button does in the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    /// Shows this page.
    Open(PageId),
    /// Works on the prices.
    Trade(TradeKey),
    /// Something for the whole app.
    Ask(Ask),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub name: &'static str,
    /// Whether it is lit.
    pub on: bool,
    /// Sent to the game by the press.
    pub sends: Option<GameOutput>,
    /// Holding it closes the app. The shared code does that.
    pub closes_app: bool,
    /// Whether it rests after it is let go: see [`crate::buttons::Slots::rests`].
    pub rests: bool,
    /// Done in the app by the release.
    pub deed: Option<Deed>,
}

impl Key {
    pub fn does(name: &'static str, deed: Deed) -> Self {
        Self { deed: Some(deed), ..Self::named(name) }
    }

    pub fn closes_app(name: &'static str) -> Self {
        Self { closes_app: true, ..Self::named(name) }
    }

    fn named(name: &'static str) -> Self {
        Self { name, on: false, sends: None, closes_app: false, rests: false, deed: None }
    }

    /// What letting go does, after a press that has started a game action or not. If
    /// this key would have done the other, it has only just come under the finger,
    /// and nothing happens.
    pub fn deed_after(self, sent: bool) -> Option<Deed> {
        let sends = matches!(self.sends, Some(GameOutput::Action(_)));
        self.deed.filter(|_| sends == sent)
    }

    pub fn rests(self) -> Self {
        Self { rests: true, ..self }
    }

    pub fn lit(self, on: bool) -> Self {
        Self { on, ..self }
    }
}

/// By slot, always in the same order: a picture that is drawn in another order is
/// another picture, and would be painted again in each frame.
pub type Keys = BTreeMap<u8, Key>;

/// The page on the fifth button. Until the pilot picks one, two MFDs share out the
/// first two of them, but not under the finger while one is open.
pub fn fifth(seen: &Seen, my: &State) -> PageId {
    let open = FIFTHS.into_iter().find(|page| seen.page == CurrentPage::Registered(*page));
    let first = if (seen.mfd, seen.in_use) == (1, 2) { ON_FOOT } else { TRADE };
    my.fifth.or(open).unwrap_or(first)
}

pub fn keys(seen: &Seen, my: &State) -> Keys {
    let mut keys = Keys::new();
    let CurrentPage::Registered(page) = seen.page else {
        keys.insert(seen.claim_slot(), Key::does("Screen", Deed::Ask(Ask::Claim)));
        keys.insert(9, Key::closes_app("Close app"));
        return keys;
    };
    if page == BLANK {
        return keys;
    }
    let row = [("Fly", FLY), ("Fight", FIGHT), ("Ship", SHIP), ("Work", WORK), {
        let fifth = fifth(seen, my);
        (name(fifth), fifth)
    }];
    for (slot, (name, tab)) in (5..).zip(row) {
        // A second press on the page that is open goes up.
        let to = if page == tab { ALL_PAGES } else { tab };
        keys.insert(slot, Key::does(name, Deed::Open(to)).lit(page == tab));
    }
    if page == ALL_PAGES {
        for (slot, page) in (0..).zip(FIFTHS) {
            keys.insert(slot, Key::does(name(page), Deed::Open(page)));
        }
        keys.insert(4, Key::closes_app("Close app"));
        if seen.can_swap() {
            keys.insert(10, Key::does("Swap screens", Deed::Ask(Ask::Swap)).rests());
        }
        if seen.design_key {
            keys.insert(Design::SLOT, Key::does("Design", Deed::Ask(Ask::NextDesign)));
        }
    }
    keys
}

fn name(fifth: PageId) -> &'static str {
    match fifth {
        ON_FOOT => "On foot",
        SET_UP => "Set up",
        _ => "Trade",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::PING;

    #[test]
    fn a_key_that_came_under_the_finger_does_nothing() {
        let deed = Deed::Open(FLY);
        let opens = Key::does("Fly", deed);
        let both = Key { sends: Some(GameOutput::Action(PING)), ..opens.clone() };
        assert_eq!([false, true].map(|sent| opens.clone().deed_after(sent)), [Some(deed), None]);
        assert_eq!([false, true].map(|sent| both.clone().deed_after(sent)), [None, Some(deed)]);
    }
}
