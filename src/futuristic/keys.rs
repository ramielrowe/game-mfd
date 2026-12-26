//! What the buttons are and do on each page. The screen draws this same table, so
//! the two can't differ.

use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::buttons::{GameAction, GameOutput, Press};
use crate::design::Design;
use crate::f16::{CurrentPage, PageId};
use crate::seen::{Ask, Seen};
use crate::ship::Reading;
use crate::trade::TradeKey;

use super::State;
use super::pages::*;
use super::{fight, fly, foot, ore, seat, settings, setup, ship, trade, work};

/// What letting go of a button does in the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Deed {
    /// Shows this page.
    Open(PageId),
    /// Works on the prices.
    Trade(TradeKey),
    /// Turns the switch of this slot on the test page.
    Test(u8),
    /// Something for the whole app.
    Ask(Ask),
    /// What a script wants, if it is none of these.
    #[cfg(feature = "lua")]
    Script(crate::lua::Wish),
}

/// What a key is. The screen shows it in the gutter between the edge and the words.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// A press does it.
    Once,
    Toggle(Bar),
    /// One of `n` settings. None is lit if it is unknown, or none of these.
    Choice { n: usize, lit: Option<usize> },
    Step { up: bool },
    /// The page that is open has the same key, lit, to go back.
    Page { open: bool },
    /// Only a hold does something. A deadly one is dark red before it is touched.
    Hold { deadly: bool },
    /// The one button to press, on the start screen.
    Here,
    /// The quantum drive is ready.
    Go,
    /// Ends the trip.
    Stop,
    /// One of the pages in the row at the bottom.
    Tab { open: bool },
}

/// Whether something is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bar {
    On,
    Off,
    /// Between the two.
    Moving,
    Unknown,
}

impl Bar {
    /// None if the ship has no such thing.
    pub fn of(state: Reading<bool>) -> Option<Self> {
        match state {
            Reading::NotFitted => None,
            Reading::Unknown => Some(Bar::Unknown),
            Reading::Is(true) => Some(Bar::On),
            Reading::Is(false) => Some(Bar::Off),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub kind: Kind,
    /// May hold a line break, as may the setting.
    pub name: Cow<'static, str>,
    /// The setting it is in, in a line of its own.
    pub value: Option<Cow<'static, str>>,
    /// A small line below, for a name that doesn't say enough.
    pub hint: Option<&'static str>,
    /// Whether the setting is a figure that keeps changing.
    pub counts: bool,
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
    pub fn new(kind: Kind, name: impl Into<Cow<'static, str>>) -> Self {
        Self {
            kind,
            name: name.into(),
            value: None,
            hint: None,
            counts: false,
            sends: None,
            closes_app: false,
            rests: false,
            deed: None,
        }
    }

    pub fn once(name: impl Into<Cow<'static, str>>) -> Self {
        Self::new(Kind::Once, name)
    }

    pub fn toggle(name: impl Into<Cow<'static, str>>, state: Bar) -> Self {
        Self::new(Kind::Toggle(state), name)
    }

    /// Which of `words` it is set to, if that is known.
    pub fn choice(name: impl Into<Cow<'static, str>>, words: &[&'static str], set: Option<usize>) -> Self {
        let key = Self::new(Kind::Choice { n: words.len(), lit: set }, name);
        match set {
            Some(set) => key.value(words[set]),
            None => key,
        }
    }

    pub fn step(name: impl Into<Cow<'static, str>>, up: bool) -> Self {
        Self::new(Kind::Step { up }, name)
    }

    /// Opens `page`.
    pub fn page(name: impl Into<Cow<'static, str>>, page: PageId) -> Self {
        Self::new(Kind::Page { open: false }, name).does(Deed::Open(page))
    }

    /// The key of the page that is open. It goes back to `above`.
    pub fn open_page(name: impl Into<Cow<'static, str>>, above: PageId) -> Self {
        Self::new(Kind::Page { open: true }, name).does(Deed::Open(above))
    }

    /// Sends `action`, but only when it is held by itself: any other button ends it.
    pub fn hold(name: impl Into<Cow<'static, str>>, deadly: bool, action: GameAction) -> Self {
        Self::new(Kind::Hold { deadly }, name).sends(action.alone())
    }

    pub fn closes_app(name: impl Into<Cow<'static, str>>) -> Self {
        Self { closes_app: true, ..Self::new(Kind::Hold { deadly: false }, name) }
    }

    pub fn value(self, value: impl Into<Cow<'static, str>>) -> Self {
        Self { value: Some(value.into()), ..self }
    }

    pub fn hint(self, hint: &'static str) -> Self {
        Self { hint: Some(hint), ..self }
    }

    pub fn sends(self, action: GameAction) -> Self {
        Self { sends: Some(GameOutput::Action(action)), ..self }
    }

    pub fn vjoy(self, button: u32) -> Self {
        Self { sends: Some(GameOutput::VJoy(button)), ..self }
    }

    pub fn does(self, deed: Deed) -> Self {
        Self { deed: Some(deed), ..self }
    }

    pub fn rests(self) -> Self {
        Self { rests: true, ..self }
    }

    /// Whether it is held. It is then drawn as a track with a stop at its end.
    pub fn is_held(&self) -> bool {
        self.closes_app
            || matches!(
                self.sends,
                Some(GameOutput::Action(GameAction { press: Press::Confirm { .. }, .. }))
            )
    }

    /// What letting go does, after a press that has started a game action or not. If
    /// this key would have done the other, it has only just come under the finger,
    /// and nothing happens.
    pub fn deed_after(self, sent: bool) -> Option<Deed> {
        let sends = matches!(self.sends, Some(GameOutput::Action(_)));
        self.deed.filter(|_| sends == sent)
    }
}

/// By slot, always in the same order: a picture that is drawn in another order is
/// another picture, and would be painted again in each frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Keys(BTreeMap<u8, Key>);

impl Keys {
    pub fn put(&mut self, slot: u8, key: Key) {
        self.0.insert(slot, key);
    }

    /// Leaves the slot blank and dead without a key.
    pub fn maybe(&mut self, slot: u8, key: Option<Key>) {
        self.0.extend(key.map(|key| (slot, key)));
    }

    pub fn get(&self, slot: u8) -> Option<&Key> {
        self.0.get(&slot)
    }

    pub fn take(mut self, slot: u8) -> Option<Key> {
        self.0.remove(&slot)
    }

    pub fn iter(&self) -> impl Iterator<Item = (u8, &Key)> {
        self.0.iter().map(|(slot, key)| (*slot, key))
    }
}

/// The page on the fifth button. Until the pilot picks one, two MFDs share out the
/// first two of them, but not under the finger while one is open.
pub fn fifth(seen: &Seen, my: &State) -> PageId {
    let open = match seen.page {
        CurrentPage::Registered(page) => Some(main_page(page)).filter(|page| FIFTHS.contains(page)),
        CurrentPage::Init => None,
    };
    let first = if (seen.mfd, seen.in_use) == (1, 2) { ON_FOOT } else { TRADE };
    my.fifth.or(open).unwrap_or(first)
}

pub fn keys(seen: &Seen, my: &State) -> Keys {
    let mut keys = Keys::default();
    let CurrentPage::Registered(page) = seen.page else {
        let name = format!("Screen {}", seen.mfd);
        keys.put(seen.claim_slot(), Key::new(Kind::Here, name).does(Deed::Ask(Ask::Claim)));
        keys.put(9, Key::closes_app("Close\napp"));
        return keys;
    };
    match page {
        ALL_PAGES => all_pages(&mut keys, seen),
        SWITCH_GAME => {
            keys.put(19, Key::open_page("Switch\ngame", ALL_PAGES));
            keys.put(0, Key::once("Star\nCitizen").does(Deed::Open(my.last())).rests());
        }
        BLANK => keys.put(17, Key::open_page("Blank\nscreen", ALL_PAGES)),
        TEST => test(&mut keys, my),
        FLY => fly::keys(&mut keys, seen),
        FLIGHT_SETTINGS => settings::keys(&mut keys, seen),
        FLY_SEAT | FIGHT_SEAT | WORK_SEAT => seat::keys(&mut keys, seen, main_page(page)),
        FIGHT => fight::keys(&mut keys, seen),
        SHIP => ship::keys(&mut keys, seen),
        WORK => work::keys(&mut keys, seen),
        ORE => ore::keys(&mut keys, seen),
        TRADE => trade::keys(&mut keys, seen),
        FILTERS => trade::filter_keys(&mut keys, seen),
        PLANETS => trade::planet_keys(&mut keys, seen),
        ON_FOOT => foot::keys(&mut keys),
        SET_UP => setup::keys(&mut keys),
        _ => {}
    }
    if !is_bare(page) {
        tabs(&mut keys, seen, page, fifth(seen, my));
    }
    keys
}

/// The pages, always on the same five buttons. A press on the one that is open goes up.
fn tabs(keys: &mut Keys, seen: &Seen, page: PageId, fifth: PageId) {
    for (slot, tab) in (5..).zip([FLY, FIGHT, SHIP, WORK, fifth]) {
        let open = main_page(page) == tab;
        let deed = if page != tab {
            Deed::Open(tab)
        } else if trade::is_expanded(seen) {
            // The details aren't a page of their own.
            Deed::Trade(TradeKey::Expand)
        } else {
            Deed::Open(ALL_PAGES)
        };
        keys.put(slot, Key::new(Kind::Tab { open }, name(tab)).does(deed));
    }
}

fn all_pages(keys: &mut Keys, seen: &Seen) {
    for (slot, page) in (0..).zip(FIFTHS) {
        keys.put(slot, Key::page(name(page), page).rests());
    }
    keys.put(4, Key::closes_app("Close\napp"));
    keys.put(19, Key::page("Switch\ngame", SWITCH_GAME));
    keys.put(17, Key::page("Blank\nscreen", BLANK));
    keys.put(16, Key::page("Test\nbuttons", TEST));
    if seen.can_swap() {
        keys.put(10, Key::once("Swap\nscreens").does(Deed::Ask(Ask::Swap)).rests());
    }
    if seen.design_key {
        let this = Design::READY.iter().position(|design| *design == Design::Futuristic);
        let kind = Kind::Choice { n: Design::READY.len(), lit: this };
        let key = Key::new(kind, "Design").value(Design::Futuristic.name());
        keys.put(Design::SLOT, key.does(Deed::Ask(Ask::NextDesign)));
    }
}

/// The left side and the bottom are switches. The others only show that they are held.
fn test(keys: &mut Keys, my: &State) {
    for slot in 0..20 {
        let along = slot % 5;
        let key = match slot {
            ..10 => {
                let side = if slot < 5 { "Left" } else { "Bottom" };
                let state = if my.is_on(slot) { Bar::On } else { Bar::Off };
                Key::toggle(format!("{side} {}", along + 1), state).does(Deed::Test(slot))
            }
            // These two are counted against the clock.
            10..15 => Key::once(format!("Right {}", 5 - along)),
            _ => Key::once(format!("Top {}", 5 - along)),
        };
        keys.put(slot, key);
    }
    keys.put(16, Key::open_page("Test\nbuttons", ALL_PAGES));
}

fn name(page: PageId) -> &'static str {
    match page {
        FLY => "Fly",
        FIGHT => "Fight",
        SHIP => "Ship",
        WORK => "Work",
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
        let opens = Key::once("Fly").does(deed.clone());
        let both = opens.clone().sends(PING);
        assert_eq!([false, true].map(|sent| opens.clone().deed_after(sent)), [Some(deed.clone()), None]);
        assert_eq!([false, true].map(|sent| both.clone().deed_after(sent)), [None, Some(deed)]);
    }
}
