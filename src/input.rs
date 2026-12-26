//! Panel → MFD button event dispatch.
//!
//! Each MFD claims one of the panels on its init page. After that, only events from the
//! bound panel drive it.

use std::time::Duration;

use crate::buttons::{AppKey, ButtonKind, GameAction, Press};
use crate::actions::{self, CONFIRM_HOLD};
use crate::classic::trade_text::LINES;
use crate::design::{Choice, Design};
use crate::f16::{self, CurrentPage, Page, PageId};
use crate::futuristic;
use crate::modern;
use crate::program::{Away, Go, Knob, Mfd, Program};
use crate::scripts::Scripts;
use crate::seen::{Ask, Common, Mine, Seen};
use crate::ship::SeatMode;
use crate::telemetry::{CONFIRM_SETTLE, ConfirmResult, Outcome, PressId};
use crate::trade::Panel;
use crate::winwing::{PanelId, SentAction};

/// Translated MFD button event — emitted after we've mapped raw HID button ids
/// to a bezel slot (or to one of the special control buttons).
#[derive(Debug, Clone, Copy)]
pub enum MfdInput {
    /// A bezel-slot button was just released. `panel` lets the handler
    /// identify which physical MFD it came from.
    SlotReleased { panel: PanelId, slot: u8 },
    /// A bezel-slot button was just pressed. (Press-vs-release distinction
    /// matters for momentary buttons and vJoy passthrough.) `sent` is the game
    /// action it has already started, if any. `page` is the one the button
    /// worked from, if the sender knows it, and `load` the one of its scripts
    /// ([`Scripts::load`]). `alone` is whether no other button of this MFD is down.
    SlotPressed {
        panel: PanelId,
        slot: u8,
        alone: bool,
        page: Option<PageId>,
        load: u64,
        sent: Option<SentAction>,
    },
    /// A bezel-slot button was just pressed while it rests, so neither this nor its
    /// release starts anything.
    SlotRested { panel: PanelId, slot: u8 },
    /// One of the other buttons went down, those for the contrast included. What
    /// they do comes with the release.
    ControlPressed { panel: PanelId },
    /// The knob went down.
    KnobPressed { panel: PanelId },
    /// Special control buttons, let go.
    DayPressed { panel: PanelId },
    NightPressed { panel: PanelId },
    RootPressed { panel: PanelId },
    /// GAIN up/down controls, on release like DAY/NIGHT/ROOT. They turn the
    /// pages of the list on screen, or go to the next commodity.
    GainUpPressed { panel: PanelId },
    GainDownPressed { panel: PanelId },
    /// The device is gone. Picking it up again takes a restart.
    Unplugged { panel: PanelId },
}

#[derive(Debug, Clone, Copy)]
struct HeldSlot {
    slot: u8,
    /// The panel it is on. `None` is only for tests.
    panel: Option<PanelId>,
    /// The page it was pressed on, or `None` if that press no longer belongs to
    /// any button.
    page: Option<CurrentPage>,
    /// The [`Scripts::load`] it was pressed in. After another one, the button may be
    /// something else.
    load: u64,
    /// Whether the press has sent a game action.
    sent: bool,
}

/// The buttons physically held on one MFD, and the prompt of a
/// [`Press::Confirm`] hold. Each MFD has its own.
///
/// The commands to the game are sent from the HID threads ([`crate::winwing`]). For
/// those, this only drives what the screen shows. [`Holding::CloseApp`] is timed by
/// `Program::move_prompts`, with nothing behind it.
#[derive(Debug, Default)]
pub struct Held {
    slots: Vec<HeldSlot>,
    pub prompt: Option<HoldPrompt>,
    /// A hold that ended early, for [`CANCELLED_SHOWN`]. Its stage is `Ended` at
    /// the time it was let go. One with a [`HoldPrompt::tap`] may have sent that
    /// instead. Whether it did can't be told from here: it depends on the hold's
    /// `tap_within`, which the read thread judges by a clock of its own.
    pub cancelled: Option<HoldPrompt>,
    /// The scan that the game is holding, on whichever MFD it was started.
    pub scan: Option<Scan>,
}

/// A press of [`actions::SCAN`]: when it began, and when the game lets go. It is over
/// sooner if the seat goes to another mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scan {
    pub since: Duration,
    pub until: Duration,
}

/// The screen shown while a [`Press::Confirm`] button is held, and shortly after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldPrompt {
    pub slot: u8,
    pub what: Holding,
    /// What letting go early sends instead, if anything.
    pub tap: Option<&'static str>,
    /// How soon that has to be for the tap, if not just before the hold is over.
    pub tap_within: Option<Duration>,
    /// How long until letting go no longer cancels.
    pub hold: Duration,
    /// When the hold began, on the real-time clock.
    pub since: Duration,
    pub stage: HoldStage,
}

impl HoldPrompt {
    /// A hold that begins at `since`, if `action` has to be held.
    pub fn game(slot: u8, press: PressId, action: &GameAction, since: Duration) -> Option<Self> {
        let Press::Confirm { hold, tap, tap_within, .. } = action.press else { return None };
        let what = Holding::Game { press, action: action.name };
        let hold = hold + CONFIRM_SETTLE;
        Some(Self { slot, what, tap, tap_within, hold, since, stage: HoldStage::Holding })
    }

    /// The one that closes the app.
    pub fn close_app(slot: u8, since: Duration) -> Self {
        let hold = CONFIRM_HOLD + CONFIRM_SETTLE;
        let what = Holding::CloseApp;
        Self { slot, what, tap: None, tap_within: None, hold, since, stage: HoldStage::Holding }
    }

    /// Whether letting go at `now` can still send the tap. Close to the limit it is not certain,
    /// as the read thread has a clock of its own: see [`Held::cancelled`].
    pub fn can_tap(&self, now: Duration) -> bool {
        let held = now.saturating_sub(self.since);
        self.tap.is_some() && self.tap_within.is_none_or(|limit| held <= limit)
    }
}

/// What happens at the end of a hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holding {
    /// This action is sent. The telemetry thread times it.
    Game { press: PressId, action: &'static str },
    /// The app closes. It is timed here, as the game has nothing to do with it.
    CloseApp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldStage {
    /// The button is down.
    Holding,
    /// The hold is over or the button was let go. Which came first is known when
    /// the telemetry thread, which times the hold, reports the outcome.
    Due { at: Duration },
    /// The outcome, shown for [`RESULT_SHOWN`].
    Ended { at: Duration, outcome: Outcome },
}

/// How long the outcome of a confirmed hold stays on screen.
pub const RESULT_SHOWN: Duration = Duration::from_secs(2);

/// How long a hold that ended early is kept in [`Held::cancelled`].
pub const CANCELLED_SHOWN: Duration = Duration::from_secs(1);

/// The most that one frame adds to the hold that closes the app. Half of
/// [`CONFIRM_SETTLE`], as two frames can move the hold on before a release counts: the one
/// that it was too late for, and its own, where the holds come first. So after a stall
/// they can't end the hold. Below 40 frames a second it takes longer to close, and the
/// picture of the hold goes on as slowly.
const HOLD_STEP: Duration = Duration::from_millis(25);

/// How long the knob is held for the page of the app.
const KNOB_HOLD: Duration = Duration::from_secs(2);

/// The most that one frame adds to that, so that a stall is no hold.
const KNOB_STEP: Duration = Duration::from_millis(250);

const APP_PAGE: CurrentPage = CurrentPage::Registered(PageId::APP);

/// How long a press on a design or on FORGET does nothing on a page of the app that has come
/// by itself.
const JUST_LOST: Duration = Duration::from_millis(500);

/// Give up waiting for the outcome after this. Longer than the SDK's own call
/// timeout, so this only matters if the telemetry thread is gone.
const RESULT_TIMEOUT: Duration = Duration::from_secs(15);

/// An outcome can arrive before the press it belongs to has been handled here,
/// after a stall. It is kept this long for the prompt to turn up.
const RESULT_KEPT: Duration = Duration::from_secs(1);

impl Held {
    /// Whether `slot` has been held since it was pressed on `page`. A button
    /// that takes the slot when the page changes was not itself pressed.
    pub fn is_held(&self, slot: u8, page: CurrentPage) -> bool {
        self.slots.iter().any(|held| held.slot == slot && held.page == Some(page))
    }

    /// Whether `slot` has been held since it was pressed in this [`Scripts::load`].
    fn is_of(&self, slot: u8, load: u64) -> bool {
        self.slots.iter().any(|held| held.slot == slot && held.load == load)
    }

    /// Whether pressing `slot`, which is still held, has sent a game action.
    fn has_sent(&self, slot: u8) -> bool {
        self.slots.iter().any(|held| held.slot == slot && held.sent)
    }

    /// Notes that `slot` is down, on `page`. `sent` is whether that has sent a game
    /// action.
    pub fn press(&mut self, slot: u8, page: CurrentPage, sent: bool) {
        self.press_in(None, 0, slot, page, sent);
    }

    /// The same, on this panel and in this [`Scripts::load`].
    fn press_in(&mut self, panel: Option<PanelId>, load: u64, slot: u8, page: CurrentPage, sent: bool) {
        self.slots.retain(|held| held.slot != slot);
        self.slots.push(HeldSlot { slot, panel, page: Some(page), load, sent });
    }

    /// Whether any button is down.
    pub fn any_down(&self) -> bool {
        !self.slots.is_empty()
    }

    /// Notes that `slot` is down, but does nothing when it is let go.
    fn press_nothing(&mut self, panel: PanelId, slot: u8) {
        self.slots.retain(|held| held.slot != slot);
        self.slots.push(HeldSlot { slot, panel: Some(panel), page: None, load: 0, sent: false });
    }

    /// Nothing more comes from `panel`, not even what is let go there.
    fn forget(&mut self, panel: PanelId) {
        self.slots.retain(|held| held.panel != Some(panel));
    }

    /// Starts the hold that closes the app.
    fn start_closing(&mut self, slot: u8, now: Duration) {
        self.cancelled = None;
        self.prompt = Some(HoldPrompt::close_app(slot, now));
    }

    fn is_closing(&self) -> bool {
        self.prompt.is_some_and(|prompt| {
            prompt.what == Holding::CloseApp && prompt.stage == HoldStage::Holding
        })
    }

    /// Another button was used, or this one was let go: the app stays open.
    fn stop_closing(&mut self, now: Duration) {
        if self.is_closing() {
            self.cancel(now);
        }
    }

    /// Ends the hold, which came to nothing at `now`.
    fn cancel(&mut self, now: Duration) {
        self.cancelled = self.prompt.take().map(|prompt| {
            let at = match prompt.stage {
                HoldStage::Due { at } => at,
                _ => now,
            };
            let stage = HoldStage::Ended { at, outcome: Outcome::Cancelled };
            HoldPrompt { stage, ..prompt }
        });
    }

    /// Clears `slot`. Returns whether the release belongs to the button now
    /// shown there. A release whose press was never seen is let through: the
    /// first HID report is only a baseline, so it can swallow a press.
    fn release(&mut self, slot: u8, page: CurrentPage, load: u64, now: Duration) -> bool {
        self.stop_closing(now);
        if let Some(prompt) = self.prompt
            && prompt.slot == slot
            && prompt.stage == HoldStage::Holding
        {
            self.prompt = Some(HoldPrompt { stage: HoldStage::Due { at: now }, ..prompt });
        }
        match self.slots.iter().position(|held| held.slot == slot) {
            Some(i) => {
                let held = self.slots.swap_remove(i);
                (held.page, held.load) == (Some(page), load)
            }
            None => true,
        }
    }

    /// Makes the buttons that are down do nothing on release: the screen now
    /// shows another MFD's, which can differ even if the page is the same.
    fn disown(&mut self) {
        for held in &mut self.slots {
            held.page = None;
        }
    }
}

/// What the prompts need to know from one frame to the next.
#[derive(Debug, Default)]
pub struct PromptClock {
    /// Answers that may have come before their press, and when they came.
    recent: Vec<(Duration, ConfirmResult)>,
    /// When the last frame was.
    last: Duration,
}

impl Program {
    /// Moves hold prompts on: the game's answer arrives, or their time is up. At the end
    /// of [`Holding::CloseApp`] it closes the app.
    pub(crate) fn move_prompts(&mut self, now: Duration, answers: &[ConfirmResult]) -> Go {
        let mut go = Go::On;
        let PromptClock { recent, last } = &mut self.prompts;
        let since_last = now.saturating_sub(std::mem::replace(last, now));
        let stall = since_last.saturating_sub(HOLD_STEP);
        recent.retain(|(at, _)| now.saturating_sub(*at) < RESULT_KEPT);
        recent.extend(answers.iter().map(|result| (now, *result)));
        let other_mode = self.ship.controls.seat_mode.is_some_and(|mode| mode != SeatMode::Scan);
        for mfd in &mut self.mfds {
            if let Some(away) = &mut mfd.away
                && std::mem::take(&mut away.fresh)
            {
                away.lost = Some(now);
            }
            // Without scripts there is no need for this page.
            if let Knob::Down(since) = mfd.knob
                && cfg!(feature = "lua")
            {
                // It can be up again already, and that waits after a stall.
                let since = (since + since_last.saturating_sub(KNOB_STEP)).min(now);
                mfd.knob = Knob::Down(since);
                if now.saturating_sub(since) >= KNOB_HOLD {
                    mfd.knob = Knob::Held;
                    mfd.go_away(None);
                }
            }
            let Mfd { held, page, .. } = mfd;
            if held.scan.is_some_and(|scan| now >= scan.until || other_mode) {
                held.scan = None;
            }
            if let Some(HoldPrompt { stage: HoldStage::Ended { at, .. }, .. }) = held.cancelled
                && now.saturating_sub(at) > CANCELLED_SHOWN
            {
                held.cancelled = None;
            }
            let Some(mut prompt) = held.prompt else { continue };
            if held.is_closing() {
                // Another page has come under the finger, or another script.
                if !held.is_held(prompt.slot, *page) || !held.is_of(prompt.slot, self.scripts.load(self.design, *page)) {
                    held.cancel(now);
                    continue;
                }
                if stall > Duration::ZERO {
                    prompt.since = (prompt.since + stall).min(now);
                    held.prompt = Some(prompt);
                }
                if now.saturating_sub(prompt.since) >= prompt.hold {
                    go = Go::Close;
                }
            }
            let mut next = Some(prompt);
            if prompt.stage == HoldStage::Holding && now.saturating_sub(prompt.since) >= prompt.hold {
                next = Some(HoldPrompt { stage: HoldStage::Due { at: now }, ..prompt });
            }
            if let HoldStage::Holding | HoldStage::Due { .. } = prompt.stage
                && let Holding::Game { press, .. } = prompt.what
                && let Some(result) = recent.iter().map(|(_, r)| r).find(|r| r.press == press)
            {
                if result.outcome == Outcome::Cancelled {
                    held.cancel(now);
                    continue;
                }
                let stage = HoldStage::Ended { at: now, outcome: result.outcome };
                next = Some(HoldPrompt { stage, ..prompt });
            }
            let expired = match prompt.stage {
                HoldStage::Holding => false,
                HoldStage::Due { at } => now.saturating_sub(at) > RESULT_TIMEOUT,
                HoldStage::Ended { at, .. } => now.saturating_sub(at) > RESULT_SHOWN,
            };
            if expired {
                next = None;
            }
            if next != Some(prompt) {
                held.prompt = next;
            }
        }
        go
    }
}

impl Mfd {
    /// What a release can change, and the start screen's buttons beside it.
    pub(crate) fn mine(&mut self) -> (Mine<'_>, &mut Page) {
        let mine = Mine {
            page: &mut self.page,
            trade: &mut self.trade,
            formats: &mut self.formats,
            futuristic: &mut self.futuristic,
            memory: &mut self.memory,
        };
        (mine, &mut self.init)
    }

    fn day(&mut self, design: Design) {
        match design {
            Design::Classic => self.settings.next_palette(),
            Design::Modern => self.light.day(),
            Design::Futuristic => self.futuristic.day(),
        }
    }

    fn night(&mut self, design: Design) {
        match design {
            Design::Classic => self.settings.previous_palette(),
            Design::Modern => self.light.night(),
            Design::Futuristic => self.futuristic.night(),
        }
    }
}

impl Program {
    /// Does what the buttons ask for: the page of the right MFD, its colours, the choice
    /// of a panel on a start screen, and closing the app.
    ///
    /// After a stall, several `inputs` come at once. A page or a design that one of them
    /// changes counts for the next one. Only which MFD a panel drives changes after them
    /// all, or a panel that has just been chosen would press buttons on the page that its
    /// player hasn't seen yet.
    pub(crate) fn handle(&mut self, now: Duration, inputs: &[MfdInput]) -> Go {
        let Program { mfds, registry, design, designs, scripts, ship, panels, .. } = self;
        let mut go = Go::On;
        // The place of an MFD, and the panel that drives it from now on.
        let mut bindings = Vec::new();
        for input in inputs {
            match *input {
                MfdInput::SlotPressed { panel, slot, alone, page, load, sent } => {
                    let device_claimed = panels.is_claimed(panel);
                    let in_use = mfds.iter().filter(|mfd| mfd.bound.is_some()).count();
                    let common = Common {
                        ship,
                        registry,
                        in_use,
                        design_key: designs.choice(scripts),
                        design: *design,
                        scripts,
                        now,
                    };
                    for mfd in mfds.iter_mut() {
                        if !accepts_from(mfd.bound, panel, mfd.page.is_init(), device_claimed) {
                            continue;
                        }
                        // Before the MFD is in use, the panel knows nothing of either.
                        let (page, load) = match page {
                            Some(page) => (CurrentPage::Registered(page), load),
                            None => (mfd.page, scripts.load(*design, mfd.page)),
                        };
                        mfd.held.stop_closing(now);
                        // The page of the app has just come by itself, and this press was for the
                        // one before it.
                        let choice = registry.get(PageId::APP).and_then(|page| page.get(slot));
                        let is_choice =
                            matches!(choice, Some(ButtonKind::App(AppKey::Design(_) | AppKey::Forget)));
                        if is_choice && page == APP_PAGE && mfd.has_just_lost(now) {
                            mfd.held.press_nothing(panel, slot);
                            continue;
                        }
                        mfd.held.press_in(Some(panel), load, slot, page, sent.is_some());
                        if alone
                            && (page, load) == (mfd.page, scripts.load(*design, mfd.page))
                            && closes(&Seen::new(mfd, common), mfd, *design, slot)
                            // The script can have failed just now. Then it was no button of
                            // the app's own.
                            && load == scripts.load(*design, mfd.page)
                        {
                            mfd.held.start_closing(slot, now);
                        }
                        // The press can be older than this frame.
                        if let Some(SentAction { press, action, at }) = sent
                            && let since = now.saturating_sub(at.elapsed())
                            && let Some(prompt) = HoldPrompt::game(slot, press, &action, since)
                        {
                            mfd.held.cancelled = None;
                            mfd.held.prompt = Some(prompt);
                        }
                    }
                    // Without a connection nothing was sent, so nothing is running.
                    if let Some(SentAction { action: actions::SCAN, at, .. }) = sent
                        && ship.linked
                    {
                        let since = now.saturating_sub(at.elapsed());
                        let scan = Scan { since, until: since + actions::SCAN_HOLD };
                        for mfd in mfds.iter_mut() {
                            mfd.held.scan = Some(scan);
                        }
                    }
                }
                MfdInput::SlotRested { panel, slot } => {
                    if let Some(mfd) = bound_to(mfds, panel) {
                        mfd.held.stop_closing(now);
                        mfd.held.press_nothing(panel, slot);
                    }
                }
                MfdInput::ControlPressed { panel } => {
                    stay_open(mfds, panel, panels.is_claimed(panel), now);
                }
                MfdInput::SlotReleased { panel, slot } => {
                    let device_claimed = panels.is_claimed(panel);
                    let (mut swap, mut switch) = (None, None);
                    let in_use = mfds.iter().filter(|mfd| mfd.bound.is_some()).count();
                    for (i, mfd) in mfds.iter_mut().enumerate() {
                        if !accepts_from(mfd.bound, panel, mfd.page.is_init(), device_claimed) {
                            continue;
                        }
                        let page = mfd.page;
                        let sent = mfd.held.has_sent(slot);
                        let load = scripts.load(*design, page);
                        if !mfd.held.release(slot, page, load, now) {
                            continue;
                        }
                        let common = Common {
                            ship,
                            registry,
                            in_use,
                            design_key: designs.choice(scripts),
                            design: *design,
                            scripts,
                            now,
                        };
                        let button =
                            scripts.button(&Seen::new(mfd, common), &mfd.own(*design), slot);
                        // The script has just failed, so it was no button of the app's own.
                        if scripts.load(*design, page) != load {
                            continue;
                        }
                        let ask = match design.on(page) {
                            _ if button.is_some() => {
                                let wish = button.flatten().and_then(|b| b.wish_after(sent));
                                let Some(wish) = wish else { continue };
                                wish.grant(*design, scripts, &mut mfd.mine().0)
                            }
                            Design::Classic | Design::Modern => {
                                let (mut mine, init) = mfd.mine();
                                let button = match page {
                                    CurrentPage::Init => init.get_mut(slot),
                                    CurrentPage::Registered(id) => {
                                        registry.get_mut(id).and_then(|p| p.get_mut(slot))
                                    }
                                };
                                let Some(button) = button else { continue };
                                f16::release(button, sent, &ship.controls, &mut mine)
                            }
                            Design::Futuristic => {
                                let seen = Seen::new(mfd, common);
                                let deed = futuristic::deed(&seen, &mfd.futuristic, slot, sent);
                                let Some(deed) = deed else { continue };
                                futuristic::act(deed, &mut mfd.mine().0)
                            }
                        };
                        match ask {
                            Ask::Nothing => {}
                            Ask::Claim => {
                                if page.is_init() && panels.claim(panel) {
                                    bindings.push((i, Some(panel)));
                                    mfd.page = CurrentPage::Registered(scripts.home(*design));
                                }
                            }
                            Ask::Swap => swap = Some(i),
                            Ask::Exit => go = Go::Close,
                            Ask::NextDesign => {
                                switch = designs.next(*design, scripts).map(|choice| (i, choice));
                            }
                            Ask::App(AppKey::Close) => {}
                            Ask::App(AppKey::Back) => mfd.back(scripts, *design),
                            Ask::App(AppKey::Forget) => mfd.memory.forget(scripts.which(*design)),
                            Ask::App(AppKey::Design(place)) => {
                                let (all, (_, on)) = (designs.all(scripts), scripts.names(*design));
                                match all.into_iter().nth(place) {
                                    // It is on already.
                                    Some(_) if place == on => mfd.back(scripts, *design),
                                    choice => switch = choice.map(|choice| (i, choice)),
                                }
                            }
                        }
                    }
                    if let Some(mfd) = swap {
                        swap_with_next(mfds, mfd, *design);
                    }
                    if let Some((mfd, choice)) = switch {
                        change_design(mfds, Some(mfd), design, scripts, &choice);
                        designs.save(&choice);
                    }
                }
                MfdInput::DayPressed { panel } => {
                    if let Some(mfd) = bound_to(mfds, panel) {
                        mfd.held.stop_closing(now);
                        mfd.day(design.on(mfd.page));
                    }
                }
                MfdInput::NightPressed { panel } => {
                    if let Some(mfd) = bound_to(mfds, panel) {
                        mfd.held.stop_closing(now);
                        mfd.night(design.on(mfd.page));
                    }
                }
                MfdInput::KnobPressed { panel } => {
                    stay_open(mfds, panel, panels.is_claimed(panel), now);
                    if let Some(mfd) = bound_to(mfds, panel) {
                        mfd.knob = Knob::Down(now);
                    }
                }
                MfdInput::RootPressed { panel } => {
                    if let Some(mfd) = bound_to(mfds, panel) {
                        mfd.held.stop_closing(now);
                        if std::mem::take(&mut mfd.knob) != Knob::Held {
                            mfd.page = CurrentPage::Registered(scripts.home(*design));
                            mfd.away = None;
                        }
                    }
                }
                MfdInput::GainUpPressed { panel } => {
                    let in_use = mfds.iter().filter(|mfd| mfd.bound.is_some()).count();
                    let design_key = designs.choice(scripts);
                    let common = Common { ship, registry, in_use, design_key, design: *design, scripts, now };
                    turn_page(panel, mfds, common, *design, -1);
                }
                MfdInput::GainDownPressed { panel } => {
                    let in_use = mfds.iter().filter(|mfd| mfd.bound.is_some()).count();
                    let design_key = designs.choice(scripts);
                    let common = Common { ship, registry, in_use, design_key, design: *design, scripts, now };
                    turn_page(panel, mfds, common, *design, 1);
                }
                MfdInput::Unplugged { panel } => {
                    stay_open(mfds, panel, panels.is_claimed(panel), now);
                    // The start screens have heard it too.
                    mfds.iter_mut().for_each(|mfd| mfd.held.forget(panel));
                    // It can have claimed its MFD in this same frame.
                    let claimed = bindings.iter().find(|(_, to)| *to == Some(panel));
                    let mfd = mfds.iter().position(|mfd| mfd.bound == Some(panel));
                    if let Some(i) = mfd.or(claimed.map(|(i, _)| *i)) {
                        // No longer an MFD to swap with. A hold's prompt ends by
                        // itself, as the read thread has cancelled the hold.
                        mfds[i].held.slots.clear();
                        mfds[i].knob = Knob::Up;
                        bindings.push((i, None));
                    }
                }
            }
        }
        for (mfd, panel) in bindings {
            mfds[mfd].bound = panel;
            let Some(panel) = panel else {
                mfds[mfd].held.slots.clear();
                continue;
            };
            // From now on it hears only this panel, and the others hear nothing of it. So what
            // is down there would stay down. What is still down on this one was pressed on the
            // start screen, and must not become a press on the page that has just appeared.
            for (i, other) in mfds.iter_mut().enumerate() {
                match i == mfd {
                    true => other.held.slots.retain(|held| held.panel == Some(panel)),
                    false => other.held.forget(panel),
                }
            }
        }
        go
    }
}

/// Whether holding `slot` closes the app.
fn closes(seen: &Seen, mfd: &Mfd, design: Design, slot: u8) -> bool {
    let built_in = || {
        let button = seen.buttons.and_then(|page| page.get(slot));
        matches!(button, Some(ButtonKind::App(AppKey::Close)))
    };
    if seen.page == APP_PAGE {
        return built_in();
    }
    match seen.scripts.button(seen, &mfd.own(design), slot) {
        Some(button) => button.is_some_and(|button| button.closes_app),
        None if design == Design::Futuristic => futuristic::closes(seen, &mfd.futuristic, slot),
        None => built_in(),
    }
}

/// Ends the hold that closes the app on every MFD that listens to `panel`: the one
/// it drives, or the start screens if it has none yet.
fn stay_open(mfds: &mut [Mfd], panel: PanelId, claimed: bool, now: Duration) {
    for mfd in mfds {
        if mfd.held.is_closing() && accepts_from(mfd.bound, panel, mfd.page.is_init(), claimed) {
            mfd.held.stop_closing(now);
        }
    }
}

/// The MFD that `panel` drives. A panel is claimed by at most one.
fn bound_to(mfds: &mut [Mfd], panel: PanelId) -> Option<&mut Mfd> {
    mfds.iter_mut().find(|mfd| mfd.bound == Some(panel))
}

/// Trades what `mfd` shows with the next one in use: the page, the row or the fifth
/// button, and the prices. What each MFD's buttons are holding stays with its own
/// buttons.
fn swap_with_next(mfds: &mut [Mfd], mfd: usize, design: Design) {
    let mut in_use: Vec<(u32, usize)> = mfds
        .iter()
        .enumerate()
        .filter(|(_, mfd)| mfd.bound.is_some())
        .map(|(i, mfd)| (mfd.index, i))
        .collect();
    in_use.sort();
    let Some(position) = in_use.iter().position(|(_, i)| *i == mfd) else { return };
    let (_, next) = in_use[(position + 1) % in_use.len()];
    // Fails only when both are the same MFD: nothing to swap with.
    if let Ok([a, b]) = mfds.get_disjoint_mut([mfd, next]) {
        std::mem::swap(&mut a.page, &mut b.page);
        std::mem::swap(&mut a.away, &mut b.away);
        match design {
            Design::Classic | Design::Modern => std::mem::swap(&mut a.formats, &mut b.formats),
            Design::Futuristic => a.futuristic.swap(&mut b.futuristic),
        }
        std::mem::swap(&mut a.trade, &mut b.trade);
        std::mem::swap(&mut a.memory, &mut b.memory);
        a.held.disown();
        b.held.disown();
    }
}

/// Turns another design on, and shows its pages on every MFD that is in use. `pressed` is the
/// one whose key was pressed. As with a swap, the buttons that are down do nothing
/// when they are let go, but what they sent to the game still ends. The start screens
/// stay, but their buttons aren't the same ones any more.
fn change_design(
    mfds: &mut [Mfd],
    pressed: Option<usize>,
    design: &mut Design,
    scripts: &mut Scripts,
    to: &Choice,
) {
    let there = |design| design == Design::Futuristic;
    let from = *design;
    // Pages of the app, which can go from one design to the other.
    let pages: Vec<_> = mfds.iter_mut().map(|mfd| {
        mfd.held.disown();
        let CurrentPage::Registered(page) = mfd.page else { return None };
        let page = if page == PageId::APP { mfd.away.take()?.page } else { page };
        Some((page, scripts.stands_for(page).unwrap_or(from.home())))
    }).collect();
    scripts.put_on(to.own);
    // Its file can say something else since the last look.
    let looks = scripts.looks().unwrap_or(to.looks);
    *design = looks;
    for (i, (mfd, pages)) in mfds.iter_mut().zip(pages).enumerate() {
        if mfd.page.is_init() {
            continue;
        }
        let (was, page) = pages.unwrap_or((from.home(), from.home()));
        // Those outside the game have no row.
        let in_row = |mfd: &mut Mfd, page| match page {
            PageId::SYS | PageId::ROOT => page,
            page => mfd.formats.come_back(page),
        };
        let page = match (there(from), there(looks)) {
            (false, true) => futuristic::enter(&mut mfd.futuristic, page),
            (true, false) => in_row(mfd, futuristic::leave(page, Some(i) == pressed)),
            (false, false) if was != page => in_row(mfd, page),
            _ => page,
        };
        mfd.page = CurrentPage::Registered(scripts.instead_of(page));
    }
}

impl Mfd {
    /// Shows the page of the app. With `lost`, nothing can show the one before since then.
    fn go_away(&mut self, lost: Option<Duration>) {
        if let CurrentPage::Registered(page) = self.page
            && page != PageId::APP
        {
            self.away = Some(Away { page, lost, fresh: lost.is_some() });
            self.page = CurrentPage::Registered(PageId::APP);
        }
    }

    /// Whether the page of the app is here because nothing could show another one a moment ago.
    fn has_just_lost(&self, now: Duration) -> bool {
        self.away.and_then(|away| away.lost).is_some_and(|since| now.saturating_sub(since) < JUST_LOST)
    }

    /// Shows the page that was there before the one of the app.
    fn back(&mut self, scripts: &Scripts, design: Design) {
        let page = self.away.take().filter(|away| away.lost.is_none()).map(|away| away.page);
        self.page = CurrentPage::Registered(page.unwrap_or_else(|| scripts.home(design)));
    }
}

impl Program {
    /// The scripts have changed, and there can be other designs now.
    pub(crate) fn follow_the_scripts(&mut self) {
        let Some(on) = self.scripts.on() else { return };
        let all = self.designs.all(&self.scripts);
        let now = all.into_iter().find(|choice| choice.own == Some(on));
        // Without its folder, it is the one below it.
        let now = now.unwrap_or(self.design.into());
        if now.own.is_some() && now.looks == self.design {
            return;
        }
        let changed = now.own.is_some();
        change_design(&mut self.mfds, None, &mut self.design, &mut self.scripts, &now);
        // The pages had other names, so none is what it was.
        for mfd in self.mfds.iter_mut().filter(|mfd| changed && !mfd.page.is_init()) {
            mfd.page = CurrentPage::Registered(self.scripts.home(self.design));
        }
    }

    /// Shows the page of the app in place of those that nothing can show. Whether there were
    /// any.
    pub(crate) fn leave_what_is_lost(&mut self, now: Duration) -> bool {
        let lost = self.mfds.iter_mut().filter(|mfd| self.scripts.is_lost(mfd.page));
        lost.map(|mfd| mfd.go_away(Some(now))).count() > 0
    }

    /// Shows the pages again that were lost, if something can show them now.
    pub(crate) fn bring_back(&mut self) {
        for mfd in &mut self.mfds {
            if let Some(Away { page, lost: Some(_), .. }) = mfd.away
                && mfd.page == CurrentPage::Registered(PageId::APP)
                && !self.scripts.is_lost(CurrentPage::Registered(page))
            {
                mfd.away = None;
                mfd.page = CurrentPage::Registered(page);
            }
        }
    }
}

/// Turns the page of the list on the MFD that `panel` belongs to. A list that
/// isn't on screen stays where it is.
fn turn_page(
    panel: PanelId,
    mfds: &mut [Mfd],
    common: Common,
    design: Design,
    pages: i32,
) {
    let Common { ship, registry, scripts, now, .. } = common;
    let Some(mfd) = bound_to(mfds, panel) else { return };
    if mfd.held.is_closing() {
        mfd.held.stop_closing(now);
    }
    let CurrentPage::Registered(id) = mfd.page else { return };
    let load = scripts.load(design, mfd.page);
    let wish = scripts.gain(&Seen::new(mfd, common), &mfd.own(design), pages < 0);
    if scripts.load(design, mfd.page) != load {
        return;
    }
    if let Some(wish) = wish {
        if let Some(wish) = wish {
            wish.grant(design, scripts, &mut mfd.mine().0);
        }
        return;
    }
    let f16 = |lines: fn(Panel) -> usize| {
        let panel = registry.get(id)?.shown_panel(&ship.controls)?;
        Some((panel, lines(panel)))
    };
    let list = match design {
        Design::Classic => f16(|_| LINES),
        Design::Modern => f16(modern::lines),
        Design::Futuristic => futuristic::list(id, ship, &mfd.trade),
    };
    if let Some((panel, lines)) = list {
        mfd.trade.turn(panel, pages, lines);
    }
}

fn accepts_from(
    bound: Option<PanelId>,
    panel: PanelId,
    is_init: bool,
    device_claimed: bool,
) -> bool {
    if is_init {
        // A start screen takes only panels that haven't been chosen yet. That happens when
        // the button is let go. Or a press on an MFD in use would do something on the start
        // screens of the others too, such as EXIT.
        return !device_claimed;
    }
    bound == Some(panel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::f16::PageRegistry;
    use crate::bench::{self, MfdId, Part, device};
    use crate::buttons::{ButtonKind, GameAction};
    use crate::f16::Page;
    use crate::design::Designs;
    use crate::design::tests::{ALL_READY, Folder};
    use crate::f16::formats::{FormatKey, Formats};
    use crate::f16::star_citizen::{
        PG_COMMODITY, PG_FLIGHT_CONTROLS, PG_NAV_OPS, PG_PLAYER_OPS, PG_SHIP_OPS, PG_WEAPON_OPS,
    };
    use crate::futuristic::pages;
    use crate::telemetry::TelemetryHandle;
    use crate::trade::Age;

    use std::collections::HashSet;
    use std::time::Instant;

    const PAGE: PageId = PageId("test_page");
    const OTHER: PageId = PageId("test_other");
    const HOLD: Duration = Duration::from_secs(1);

    /// One MFD bound to one panel, showing `PAGE`: slot 0 is a hold-to-confirm
    /// action, slot 1 opens `OTHER`, whose slot 1 goes back.
    struct Bench {
        app: bench::Bench,
        mfd: MfdId,
        panel: PanelId,
        telemetry: TelemetryHandle,
        sent: Option<SentAction>,
        /// The slots that are down.
        down: HashSet<u8>,
    }

    fn add_mfd(app: &mut bench::Bench, index: u32, page: PageId) -> (MfdId, PanelId) {
        let panel = app.add_panel(device(&format!("mfd{index}")));
        let page = CurrentPage::Registered(page);
        let mfd = app.add_mfd(index, page, Page::new(), Formats::default(), Some(panel));
        (mfd, panel)
    }

    impl Bench {
        fn new() -> Self {
            let select = |destination| ButtonKind::PageSelect {
                label: "GO".into(),
                destination,
            };
            let mut registry = PageRegistry::default();
            let swap = ButtonKind::Format(FormatKey::Swap);
            registry.register(PAGE, Page::new().with(1, select(OTHER)).with(5, swap));
            registry.register(OTHER, Page::new().with(1, select(PAGE)));

            let mut app = bench::Bench::new(registry, &[Part::Prompts, Part::Input]);
            let (mfd, panel) = add_mfd(&mut app, 1, PAGE);
            let telemetry = TelemetryHandle::recording().0;
            Self { app, mfd, panel, telemetry, sent: None, down: HashSet::new() }
        }

        fn at(&mut self, millis: u64) -> &mut Self {
            self.app.at(millis);
            self
        }

        fn press(&mut self, slot: u8) -> &mut Self {
            let panel = self.panel;
            let sent = (slot == 0).then(|| {
                let press = Press::Confirm { hold: HOLD, tap: None, tap_within: None, alone: false };
                let action = GameAction { name: "v_test", press };
                SentAction { press: self.telemetry.press(action), action, at: Instant::now() }
            });
            self.sent = sent.or(self.sent);
            let alone = self.down.iter().all(|down| *down == slot);
            self.down.insert(slot);
            self.app.send(MfdInput::SlotPressed {
                panel,
                slot,
                alone,
                page: None,
                load: 0,
                sent,
            });
            self
        }

        fn release(&mut self, slot: u8) -> &mut Self {
            let panel = self.panel;
            self.down.remove(&slot);
            self.app.send(MfdInput::SlotReleased { panel, slot });
            self
        }

        /// Reports the outcome of the last press of slot 0.
        fn end(&mut self, outcome: Outcome) -> &mut Self {
            let press = self.sent.expect("slot 0 was pressed").press;
            self.app.answer(ConfirmResult { press, outcome });
            self
        }

        fn stage(&self) -> Option<HoldStage> {
            self.app.held(self.mfd).prompt.map(|p| p.stage)
        }

        fn page(&self) -> CurrentPage {
            self.app.page(self.mfd)
        }
    }

    #[test]
    fn letting_go_early_ends_the_prompt() {
        let mut bench = Bench::new();
        assert_eq!(bench.press(0).at(100).stage(), Some(HoldStage::Holding));
        let due = HoldStage::Due { at: Duration::from_millis(600) };
        assert_eq!(bench.release(0).at(600).stage(), Some(due));
        assert_eq!(bench.end(Outcome::Cancelled).at(620).stage(), None);
    }

    #[test]
    fn a_full_hold_shows_the_answer_then_clears() {
        let mut bench = Bench::new();
        bench.press(0).at(100);
        // The answer can come while the button is still down.
        let answered = HoldStage::Ended { at: Duration::from_millis(1200), outcome: Outcome::Accepted };
        assert_eq!(bench.end(Outcome::Accepted).at(1200).stage(), Some(answered));
        assert_eq!(bench.release(0).at(1300).stage(), Some(answered));
        assert_eq!(bench.at(3300).stage(), None);
    }

    #[test]
    fn a_release_at_the_end_of_the_hold_waits_for_the_answer() {
        let mut bench = Bench::new();
        bench.press(0).at(100);
        let released = HoldStage::Due { at: Duration::from_millis(1150) };
        assert_eq!(bench.release(0).at(1150).stage(), Some(released));
        assert!(matches!(
            bench.end(Outcome::NoAnswer).at(1200).stage(),
            Some(HoldStage::Ended { outcome: Outcome::NoAnswer, .. })
        ));
    }

    /// Past this point letting go no longer cancels, so the screen may not say so.
    #[test]
    fn a_finished_hold_stops_offering_to_cancel() {
        let mut bench = Bench::new();
        bench.press(0).at(100);
        assert_eq!(bench.at(1100).stage(), Some(HoldStage::Holding));
        let due = HoldStage::Due { at: Duration::from_millis(1150) };
        assert_eq!(bench.at(1150).stage(), Some(due));
        assert_eq!(bench.release(0).at(1500).stage(), Some(due));
    }

    #[test]
    fn a_release_just_short_of_the_end_clears_when_reported() {
        let mut bench = Bench::new();
        bench.press(0).at(100);
        bench.release(0).at(1080);
        assert_eq!(bench.end(Outcome::Cancelled).at(1100).stage(), None);
    }

    /// After a stall the press, the release and the outcome come in together.
    #[test]
    fn an_outcome_that_overtakes_its_press_still_shows() {
        let mut bench = Bench::new();
        bench.press(0).end(Outcome::Accepted).release(0).at(3000);
        assert!(matches!(
            bench.at(3016).stage(),
            Some(HoldStage::Ended { outcome: Outcome::Accepted, .. })
        ));
    }

    #[test]
    fn a_press_on_the_page_before_acts_there_and_not_here() {
        let mut bench = Bench::new();
        let (panel, slot) = (bench.panel, 1);
        let press = MfdInput::SlotPressed { panel, slot, alone: true, page: Some(OTHER), load: 0, sent: None };
        bench.app.send(press);
        assert_eq!(bench.release(1).at(100).page(), CurrentPage::Registered(PAGE));
    }

    #[test]
    fn a_live_button_opens_its_page() {
        use crate::buttons::Face;
        let mut bench = Bench::new();
        let live = ButtonKind::Live(|_| {
            let goes_to = Some(OTHER);
            Some(Face { label: "GO".into(), highlighted: false, action: None, goes_to, caption: None })
        });
        bench.app.registry().get_mut(PAGE).unwrap().insert(2, live);
        assert_eq!(bench.press(2).at(100).page(), CurrentPage::Registered(PAGE));
        assert_eq!(bench.release(2).at(200).page(), CurrentPage::Registered(OTHER));
    }

    /// The same action held on another MFD, or an earlier hold's late outcome.
    #[test]
    fn a_prompt_ignores_the_outcome_of_another_press() {
        let mut bench = Bench::new();
        bench.press(0).at(100);
        let earlier = bench.sent;
        bench.release(0).press(0).at(300);
        assert_ne!(bench.sent, earlier);
        let press = earlier.unwrap().press;
        let late = ConfirmResult { press, outcome: Outcome::Accepted };
        bench.app.answer(late);
        assert_eq!(bench.at(400).stage(), Some(HoldStage::Holding));
    }

    #[test]
    fn a_release_acts_only_on_the_page_it_was_pressed_on() {
        let mut bench = Bench::new();
        bench.press(1).at(100);
        // The page changes under the finger; the new page's button wasn't pressed.
        bench.app.set_page(bench.mfd, CurrentPage::Registered(OTHER));
        assert_eq!(bench.release(1).at(200).page(), CurrentPage::Registered(OTHER));
        assert_eq!(bench.press(1).release(1).at(300).page(), CurrentPage::Registered(PAGE));
    }

    #[test]
    fn swap_trades_the_page_and_formats_with_the_next_mfd() {
        let mut bench = Bench::new();
        let get = |bench: &Bench, mfd| (bench.app.page(mfd), *bench.app.formats(mfd));
        let first = bench.mfd;
        let before = get(&bench, first);
        // Alone, there is nothing to swap with.
        bench.press(5).release(5).at(100);
        assert_eq!(get(&bench, first), before);

        let (second, _) = add_mfd(&mut bench.app, 2, OTHER);
        // Neither the one after that nor one not in use yet takes part.
        let (third, _) = add_mfd(&mut bench.app, 4, PageId::SYS);
        let (idle, _) = add_mfd(&mut bench.app, 0, PageId::SYS);
        bench.app.unbind(idle);
        let mut formats = Formats::default();
        formats.press(FormatKey::Slot(2), CurrentPage::Registered(OTHER));
        *bench.app.formats_mut(second) = formats;
        bench.press(5).release(5).at(200);
        assert_eq!(get(&bench, first), (CurrentPage::Registered(OTHER), formats));
        assert_eq!(get(&bench, second), before);
        for other in [third, idle] {
            assert_eq!(get(&bench, other).0, CurrentPage::Registered(PageId::SYS));
        }
    }

    #[test]
    fn swap_skips_an_unplugged_mfd() {
        let mut bench = Bench::new();
        let (second, panel) = add_mfd(&mut bench.app, 2, OTHER);
        let (third, _) = add_mfd(&mut bench.app, 3, PageId::SYS);
        bench.app.send(MfdInput::Unplugged { panel });
        bench.press(5).at(100).release(5).at(200);
        assert_eq!(bench.page(), CurrentPage::Registered(PageId::SYS));
        let page = |mfd| bench.app.page(mfd);
        assert_eq!(page(second), CurrentPage::Registered(OTHER));
        assert_eq!(page(third), CurrentPage::Registered(PAGE));
    }

    /// Both show the same page, but a format button there can be for a different page.
    #[test]
    fn a_button_held_while_the_mfds_swap_does_nothing() {
        let mut bench = Bench::new();
        let (_, other) = add_mfd(&mut bench.app, 2, PAGE);
        bench.press(1).at(100);
        let swap = MfdInput::SlotReleased { panel: other, slot: 5 };
        bench.app.send(swap);
        assert_eq!(bench.at(200).release(1).at(300).page(), CurrentPage::Registered(PAGE));
        assert_eq!(bench.press(1).release(1).at(400).page(), CurrentPage::Registered(OTHER));
    }

    #[test]
    fn gain_pages_only_the_list_on_this_screen() {
        use crate::ship::Reading;
        use crate::trade::tests::offers;
        use crate::trade::Panel;
        let mut bench = Bench::new();
        let (other, _) = add_mfd(&mut bench.app, 2, PAGE);
        let page = Page::new()
            .with_panel(Panel::Goods)
            .with_panel_when(|c| c.lights == Reading::Is(true));
        bench.app.registry().register(PAGE, page);
        for mfd in [bench.mfd, other] {
            let trade = bench.app.trade_mut(mfd);
            trade.list_mut(Panel::Goods).unwrap().refill(offers(0..99), false);
        }
        let (panel, first) = (bench.panel, bench.mfd);
        let mut after_gain = |on| {
            bench.app.ship().controls.lights = Reading::Is(on);
            bench.app.send(MfdInput::GainDownPressed { panel });
            bench.app.update();
            [first, other].map(|mfd| {
                let trade = bench.app.trade(mfd);
                trade.list(Panel::Goods).unwrap().page(LINES)
            })
        };
        assert_eq!([after_gain(false), after_gain(true)], [[0, 0], [1, 0]]);
    }

    #[test]
    fn each_mfd_has_its_own_filters_and_swap_hands_them_over() {
        use crate::trade::TradeKey;
        let mut bench = Bench::new();
        let (other, _) = add_mfd(&mut bench.app, 2, PAGE);
        let raw = ButtonKind::Trade(TradeKey::Raw);
        bench.app.registry().get_mut(PAGE).unwrap().insert(2, raw);
        let set = |bench: &Bench| {
            [bench.mfd, other].map(|mfd| {
                let trade = bench.app.trade(mfd);
                crate::classic::trade_text::face(trade, TradeKey::Raw).unwrap().label
            })
        };
        bench.press(2).release(2).at(100);
        assert_eq!(set(&bench), ["RAW\nONLY", "RAW\nANY"]);
        bench.press(5).release(5).at(200);
        assert_eq!(set(&bench), ["RAW\nANY", "RAW\nONLY"]);
    }

    /// Two MFDs with the real pages and all three designs to choose from: the first
    /// on SYS, where the key is, the second on `page`. Returns the second one's
    /// MFD and panel too.
    fn designs(page: PageId) -> (Bench, MfdId, PanelId) {
        let mut bench = Bench::new();
        let mut registry = PageRegistry::default();
        f16::builtin::register_all(&mut registry);
        *bench.app.registry() = registry;
        bench.app.set_designs(Designs::of(ALL_READY));
        bench.app.set_page(bench.mfd, CurrentPage::Registered(PageId::SYS));
        let (other, panel) = add_mfd(&mut bench.app, 2, page);
        (bench, other, panel)
    }

    impl Bench {
        fn design(&self) -> Design {
            self.app.design()
        }

        fn next_design(&mut self) -> &mut Self {
            self.press(Design::SLOT).release(Design::SLOT).at(10_000)
        }

        fn send(&mut self, event: MfdInput) -> &mut Self {
            self.app.send(event);
            self.app.update();
            self
        }
    }

    #[test]
    fn the_design_key_goes_round_and_keeps_every_mfd_on_its_page() {
        let (mut bench, other, _) = designs(PG_FLIGHT_CONTROLS);
        let mut seen = Vec::new();
        for _ in 0..2 {
            for _ in ALL_READY {
                bench.next_design();
                seen.push((bench.design(), bench.page(), bench.app.page(other)));
            }
        }
        let on = CurrentPage::Registered;
        let round = [
            (Design::Modern, on(PageId::SYS), on(PG_FLIGHT_CONTROLS)),
            (Design::Futuristic, on(futuristic::ALL_PAGES), on(pages::FLIGHT_SETTINGS)),
            (Design::Classic, on(PageId::SYS), on(PG_FLIGHT_CONTROLS)),
        ];
        assert_eq!(seen, [round, round].concat());
    }

    #[test]
    fn without_a_choice_the_place_of_the_design_key_does_nothing() {
        let (mut bench, _, _) = designs(PG_NAV_OPS);
        bench.app.set_designs(Designs::of(&[Design::Classic]));
        bench.next_design();
        assert_eq!((bench.design(), bench.page()), (Design::Classic, CurrentPage::Registered(PageId::SYS)));
    }

    #[test]
    fn a_page_that_is_not_in_the_row_gives_way_to_one_that_is() {
        let (mut bench, other, _) = designs(PG_NAV_OPS);
        bench.next_design().next_design();
        assert_eq!(bench.app.page(other), CurrentPage::Registered(pages::FLY));
        for (page, back) in [
            (pages::FIGHT, PG_WEAPON_OPS),
            // The row has no TRDE, and was on WPN last.
            (pages::TRADE, PG_WEAPON_OPS),
            (pages::BLANK, PageId::ROOT),
        ] {
            bench.app.set_page(other, CurrentPage::Registered(page));
            bench.next_design();
            assert_eq!(bench.app.page(other), CurrentPage::Registered(back), "{page:?}");
            bench.next_design().next_design();
        }
    }

    #[test]
    fn what_is_down_when_the_design_changes_does_nothing_but_its_hold_goes_on() {
        let (mut bench, other, panel) = designs(PG_WEAPON_OPS);
        // On the other MFD, slot 7 opens another page, and 9 is being held.
        let down = |bench: &mut Bench, slot, sent| {
            bench.send(MfdInput::SlotPressed { panel, slot, alone: true, page: None, load: 0, sent });
        };
        let press = Press::Confirm { hold: HOLD, tap: None, tap_within: None, alone: false };
        let action = GameAction { name: "v_test", press };
        let sent = SentAction { press: bench.telemetry.press(action), action, at: Instant::now() };
        down(&mut bench, 6, None);
        down(&mut bench, 9, Some(sent));
        bench.press(Design::SLOT).release(Design::SLOT).at(100);
        assert_eq!(bench.design(), Design::Modern);
        bench.send(MfdInput::SlotReleased { panel, slot: 6 });
        assert_eq!(bench.app.page(other), CurrentPage::Registered(PG_WEAPON_OPS));
        let stage = |bench: &Bench| bench.app.held(other).prompt.map(|p| p.stage);
        assert_eq!(stage(&bench), Some(HoldStage::Holding));
        // Into the third, with the hold still going, and let go of there.
        bench.press(Design::SLOT).release(Design::SLOT).at(200);
        assert_eq!(bench.design(), Design::Futuristic);
        assert_eq!(stage(&bench), Some(HoldStage::Holding));
        bench.send(MfdInput::SlotReleased { panel, slot: 9 });
        assert!(matches!(stage(&bench), Some(HoldStage::Due { .. })));
        assert_eq!(bench.app.page(other), CurrentPage::Registered(pages::FIGHT));
    }

    /// The pictures and the buttons look at an MFD in the same way.
    #[test]
    fn a_design_sees_the_buttons_of_its_page_when_it_draws_and_when_it_acts() {
        let (bench, _, _) = designs(PG_NAV_OPS);
        let Program { mfds, registry, ship, .. } = bench.app.program();
        let common = Common { ship, registry, in_use: 1, design_key: true, design: Design::Classic, scripts: crate::scripts::shared(), now: Duration::ZERO };
        assert_eq!(mfds.iter().filter(|mfd| Seen::new(mfd, common).buttons.is_some()).count(), 2);
    }

    #[test]
    fn day_night_and_the_knob_belong_to_the_design() {
        let (mut bench, _, _) = designs(PG_NAV_OPS);
        let (mfd, panel) = (bench.mfd, bench.panel);
        let looks = |bench: &Bench| {
            let colour = bench.app.settings(mfd).palette_idx;
            (colour, bench.app.light(mfd), bench.app.futuristic(mfd).look)
        };
        use futuristic::Look;
        use modern::Light;
        let mut seen = Vec::new();
        for _ in ALL_READY {
            bench.send(MfdInput::DayPressed { panel });
            seen.push(looks(&bench));
            bench.next_design();
        }
        assert_eq!(seen, [
            (1, Light::Standard, Look::Night),
            (1, Light::Day, Look::Night),
            (1, Light::Day, Look::Day),
        ]);
        bench.next_design().send(MfdInput::NightPressed { panel });
        assert_eq!(looks(&bench), (1, Light::Standard, Look::Day));

        bench.send(MfdInput::RootPressed { panel });
        assert_eq!(bench.page(), CurrentPage::Registered(PageId::ROOT));
        bench.app.set_page(mfd, CurrentPage::Registered(PageId::SYS));
        bench.next_design().press(5).release(5).at(20_000);
        assert_eq!(bench.page(), CurrentPage::Registered(pages::FLY));
        bench.send(MfdInput::RootPressed { panel });
        assert_eq!(bench.page(), CurrentPage::Registered(futuristic::ALL_PAGES));
    }

    #[test]
    fn gain_turns_as_many_lines_as_the_design_shows() {
        use crate::trade::tests::offers;
        let (mut bench, other, panel) = designs(PG_COMMODITY);
        let trade = bench.app.trade_mut(other);
        trade.list_mut(Panel::Goods).unwrap().refill(offers(0..99), false);
        let mut lines = Vec::new();
        for _ in ALL_READY {
            let line = |bench: &Bench| {
                bench.app.trade(other).list(Panel::Goods).unwrap().line()
            };
            let before = line(&bench);
            bench.send(MfdInput::GainDownPressed { panel });
            lines.push(line(&bench) - before);
            bench.send(MfdInput::GainUpPressed { panel });
            bench.next_design();
        }
        assert_eq!(lines, [LINES, 10, 11]);
        assert_eq!(modern::lines(Panel::Ore), 10);
    }

    #[test]
    fn a_swap_in_the_third_design_takes_the_fifth_button_along_and_not_the_row() {
        let (mut bench, other, _) = designs(PG_PLAYER_OPS);
        let first = bench.mfd;
        bench.app.formats_mut(other).come_back(PG_SHIP_OPS);
        bench.next_design().next_design();
        let rows = |bench: &Bench| [first, other].map(|w| *bench.app.formats(w));
        let before = rows(&bench);
        bench.press(10).release(10).at(20_000);
        assert_eq!(bench.page(), CurrentPage::Registered(pages::ON_FOOT));
        let fifths = [first, other].map(|w| bench.app.futuristic(w).fifth);
        assert_eq!(fifths, [Some(pages::ON_FOOT), None]);
        assert_eq!(rows(&bench), before);
    }

    #[test]
    fn a_panel_is_claimed_in_every_design() {
        for (design, home) in [
            (Design::Classic, PageId::ROOT),
            (Design::Modern, PageId::ROOT),
            (Design::Futuristic, futuristic::ALL_PAGES),
        ] {
            let mut bench = Bench::new();
            let claim = ButtonKind::MfdConfig { label: "MFD1".into() };
            bench.app.unbind(bench.mfd);
            bench.app.set_page(bench.mfd, CurrentPage::Init);
            bench.app.set_init(bench.mfd, Page::new().with(19, claim));
            bench.app.set_design(design);
            bench.press(3).release(3).at(100);
            assert_eq!(bench.page(), CurrentPage::Init);
            bench.press(19).release(19).at(200);
            assert_eq!(bench.page(), CurrentPage::Registered(home));
            assert_eq!(bench.app.bound(bench.mfd), Some(bench.panel));
        }
    }

    #[test]
    fn the_design_is_kept_for_the_next_start() {
        let folder = Folder::new("pressed");
        let (mut bench, _, _) = designs(PG_NAV_OPS);
        bench.app.set_designs(Designs::of(ALL_READY).kept_in(folder.files()));
        bench.next_design();
        assert_eq!(crate::design::tests::load(bench.app.designs()), Design::Modern);
    }

    #[test]
    fn a_hold_let_go_early_is_kept_apart_for_a_second() {
        let mut bench = Bench::new();
        let mfd = bench.mfd;
        let cancelled = |bench: &Bench| bench.app.held(mfd).cancelled;
        bench.press(0).at(100).release(0).at(600).end(Outcome::Cancelled).at(620);
        let ended = cancelled(&bench).expect("it is there to be drawn");
        assert_eq!((ended.slot, ended.since), (0, cancelled(&bench).unwrap().since));
        let at = Duration::from_millis(600);
        assert_eq!(ended.stage, HoldStage::Ended { at, outcome: Outcome::Cancelled });
        assert_eq!(bench.stage(), None, "Classic goes by this one");
        bench.at(1600);
        assert!(cancelled(&bench).is_some());
        bench.at(1610);
        assert_eq!(cancelled(&bench), None);
        // The next hold takes its place at once.
        bench.press(0).at(2000).release(0).at(2100).end(Outcome::Cancelled).at(2120);
        assert!(cancelled(&bench).is_some());
        bench.press(0).at(2200);
        assert_eq!(cancelled(&bench), None);
        // One that went out was not cancelled.
        bench.end(Outcome::Accepted).at(3500);
        assert_eq!(cancelled(&bench), None);
    }

    /// The third design on All pages, where slot 4 closes the app. The clock has
    /// run for a while.
    fn closing() -> Bench {
        let (mut bench, _, _) = designs(PG_NAV_OPS);
        bench.next_design().next_design().at(20_000);
        bench
    }

    impl Bench {
        /// Lets time go by as it does, a frame every 16 ms, up to and with `to`.
        fn frames(&mut self, from: u64, to: u64) -> &mut Self {
            for millis in (from..to).step_by(16) {
                self.at(millis);
            }
            self.at(to)
        }

        fn closed(&self) -> bool {
            self.app.closed()
        }
    }

    #[test]
    fn the_app_closes_at_the_end_of_a_hold_and_not_before() {
        let mut bench = closing();
        let hold = (CONFIRM_HOLD + CONFIRM_SETTLE).as_millis() as u64;
        bench.press(4).frames(20_016, 20_016 + hold - 5);
        assert_eq!(bench.stage(), Some(HoldStage::Holding));
        assert_eq!(bench.app.held(bench.mfd).prompt.unwrap().what, Holding::CloseApp);
        assert!(!bench.closed());
        bench.at(20_016 + hold);
        assert!(bench.closed());
    }

    #[test]
    fn letting_go_or_any_other_button_keeps_the_app_open() {
        let (mfd, panel) = {
            let bench = closing();
            (bench.mfd, bench.panel)
        };
        type Disturb = fn(&mut Bench, PanelId, MfdId);
        let disturb: [(&str, Disturb); 11] = [
            ("let go", |b, _, _| { b.release(4); }),
            ("another slot let go", |b, _, _| { b.release(12); }),
            ("another slot", |b, _, _| { b.press(12); }),
            ("a resting slot", |b, panel, _| { b.send(MfdInput::SlotRested { panel, slot: 10 }); }),
            ("a control going down", |b, panel, _| { b.send(MfdInput::ControlPressed { panel }); }),
            ("the knob", |b, panel, _| { b.send(MfdInput::RootPressed { panel }); }),
            ("day", |b, panel, _| { b.send(MfdInput::DayPressed { panel }); }),
            ("night", |b, panel, _| { b.send(MfdInput::NightPressed { panel }); }),
            ("gain", |b, panel, _| { b.send(MfdInput::GainUpPressed { panel }); }),
            ("unplugged", |b, panel, _| { b.send(MfdInput::Unplugged { panel }); }),
            ("another page", |b, _, mfd| {
                b.app.set_page(mfd, CurrentPage::Registered(pages::FLY));
            }),
        ];
        for (what, disturb) in disturb {
            let mut bench = closing();
            assert_eq!((bench.mfd, bench.panel), (mfd, panel));
            bench.press(4).frames(20_016, 21_500);
            assert_eq!(bench.stage(), Some(HoldStage::Holding));
            disturb(&mut bench, panel, mfd);
            bench.frames(21_510, 24_000);
            assert!(!bench.closed(), "{what}");
            assert_eq!(bench.stage(), None, "{what}");
        }
    }

    #[test]
    fn closing_the_app_does_not_start_while_another_button_is_down() {
        let mut bench = closing();
        bench.press(12).at(20_010).press(4).frames(20_016, 24_000);
        assert!(!bench.closed());
        // Nor when that one is let go: it has to be pressed again.
        bench.release(12).frames(24_010, 28_000);
        assert!(!bench.closed());
        bench.release(4).at(28_010).press(4).frames(28_020, 30_000);
        assert!(bench.closed());
    }

    /// The panel can be faster than the screen: the button did something else when it went down.
    #[test]
    fn a_press_on_the_page_before_does_not_close_the_app() {
        for (page, closes) in [(pages::FLY, false), (futuristic::ALL_PAGES, true)] {
            let mut bench = closing();
            let (panel, page) = (bench.panel, Some(page));
            bench.send(MfdInput::SlotPressed { panel, slot: 4, alone: true, page, load: 0, sent: None });
            assert_eq!(bench.stage().is_some(), closes, "nor is there a bar for it");
            bench.frames(20_016, 24_000);
            assert_eq!(bench.closed(), closes);
        }
    }

    #[test]
    fn a_stall_does_not_close_the_app() {
        let mut bench = closing();
        bench.press(4).at(20_016);
        // The release waits in the queue while nothing is drawn for ten seconds. It
        // can still take a frame more than the clock to get here.
        bench.at(30_016).at(30_032);
        assert!(!bench.closed());
        bench.release(4).frames(30_048, 33_000);
        assert!(!bench.closed());
    }

    /// However slow the frames are, each one counts for little.
    #[test]
    fn slow_frames_close_the_app_later_and_not_sooner() {
        for (frame, closes) in [(16, 1_550), (25, 1_550), (50, 3_100), (100, 6_200)] {
            let mut bench = closing();
            bench.press(4).at(20_000);
            let mut now = 20_000;
            while !bench.closed() {
                now += frame;
                bench.at(now);
                assert!(now < 30_000, "it closes");
            }
            assert!((closes..closes + 2 * frame).contains(&(now - 20_000)), "{frame}: {now}");
        }
    }

    /// Two start screens and two panels that nobody has claimed yet.
    fn start_screens() -> (Bench, MfdId, PanelId) {
        let mut bench = Bench::new();
        let (other, second) = add_mfd(&mut bench.app, 2, OTHER);
        for (mfd, index) in [(bench.mfd, 1), (other, 2)] {
            bench.app.unbind(mfd);
            bench.app.set_page(mfd, CurrentPage::Init);
            bench.app.set_init(mfd, crate::mfd_window::init_page_for(index));
        }
        bench.app.set_design(Design::Futuristic);
        bench.app.set_designs(Designs::of(ALL_READY));
        bench.at(20_000);
        (bench, other, second)
    }

    #[test]
    fn on_the_start_screen_too_anything_keeps_the_app_open() {
        type Event = fn(PanelId) -> MfdInput;
        let events: [Event; 3] = [
            |panel| MfdInput::ControlPressed { panel },
            |panel| MfdInput::Unplugged { panel },
            |panel| MfdInput::SlotReleased { panel, slot: 9 },
        ];
        for event in events {
            let (mut bench, other, _) = start_screens();
            let panel = bench.panel;
            bench.press(9).frames(20_016, 21_000);
            for mfd in [bench.mfd, other] {
                assert_eq!(bench.app.held(mfd).prompt.unwrap().what, Holding::CloseApp);
            }
            bench.send(event(panel)).frames(21_010, 24_000);
            assert!(!bench.closed());
        }
        let (mut bench, ..) = start_screens();
        bench.press(9).frames(20_016, 22_000);
        assert!(bench.closed(), "nothing came in between");
    }

    #[test]
    fn a_control_of_another_mfd_does_not_keep_the_app_open() {
        let mut bench = closing();
        let mfds = bench.app.mfds();
        let mut others = mfds.into_iter().filter_map(|mfd| bench.app.bound(mfd));
        let other = others.find(|panel| *panel != bench.panel).unwrap();
        bench.press(4).frames(20_016, 20_500);
        bench.send(MfdInput::ControlPressed { panel: other }).frames(20_516, 22_000);
        assert!(bench.closed());
    }

    /// Each start screen hears both panels until they are claimed, and never of what is
    /// let go after that. Nothing of it may stay behind.
    #[test]
    fn panels_claimed_at_the_same_time_can_both_close_the_app() {
        for first in [true, false] {
            let (mut bench, other, second) = start_screens();
            bench.press(19);
            bench.send(MfdInput::SlotPressed { panel: second, slot: 18, alone: true, page: None, load: 0, sent: None });
            bench.release(19).at(20_100);
            bench.send(MfdInput::SlotReleased { panel: second, slot: 18 }).at(20_200);
            let home = CurrentPage::Registered(futuristic::ALL_PAGES);
            for (mfd, panel) in [(bench.mfd, bench.panel), (other, second)] {
                assert_eq!(bench.app.page(mfd), home);
                assert_eq!(bench.app.bound(mfd), Some(panel));
            }
            let panel = if first { bench.panel } else { second };
            bench.send(MfdInput::SlotPressed { panel, slot: 4, alone: true, page: None, load: 0, sent: None });
            bench.frames(20_216, 22_000);
            assert!(bench.closed(), "first: {first}");
        }
    }

    /// The page that has just appeared has a button in the same place.
    #[test]
    fn what_was_pressed_before_the_claim_does_nothing_after_it() {
        for design in ALL_READY {
            for slot in (0..20).filter(|slot| ![18, 19].contains(slot)) {
                let (mut bench, ..) = start_screens();
                bench.app.set_design(*design);
                bench.press(slot).press(19).release(19).at(20_100);
                let home = bench.page();
                assert_ne!(home, CurrentPage::Init);
                bench.release(slot).at(20_200);
                assert_eq!((bench.page(), bench.design(), bench.closed()), (home, *design, false), "{slot}");
                assert!(bench.app.mfds().into_iter().all(|mfd| !bench.app.held(mfd).any_down()), "{slot}");
            }
        }
    }

    #[test]
    fn an_mfd_forgets_the_other_panels_when_it_is_claimed() {
        let (mut bench, other, second) = start_screens();
        bench.send(MfdInput::SlotPressed { panel: second, slot: 7, alone: true, page: None, load: 0, sent: None });
        bench.press(19).release(19).at(20_100);
        let down = |bench: &Bench| [bench.mfd, other].map(|mfd| bench.app.held(mfd).any_down());
        assert_eq!(down(&bench), [false, true]);
        bench.send(MfdInput::SlotReleased { panel: second, slot: 7 }).at(20_200);
        assert_eq!(down(&bench), [false, false]);
    }

    #[test]
    fn a_panel_that_is_gone_leaves_no_button_down_on_a_start_screen() {
        let (mut bench, ..) = start_screens();
        let panel = bench.panel;
        bench.press(7).at(20_100);
        assert!(bench.app.mfds().into_iter().all(|mfd| bench.app.held(mfd).any_down()));
        bench.send(MfdInput::Unplugged { panel }).at(20_200);
        assert!(bench.app.mfds().into_iter().all(|mfd| !bench.app.held(mfd).any_down()));
    }

    #[test]
    fn a_new_design_does_not_find_a_finger_on_the_start_screen() {
        // The second MFD changes the design while Close app is held on the first.
        let (mut bench, other, second) = start_screens();
        bench.app.bind(other, second);
        bench.app.set_page(other, CurrentPage::Registered(futuristic::ALL_PAGES));
        bench.app.claim(second);
        bench.press(9).frames(20_016, 20_500);
        assert!(bench.stage().is_some());
        let slot = Design::SLOT;
        bench.send(MfdInput::SlotPressed { panel: second, slot, alone: true, page: None, load: 0, sent: None });
        bench.send(MfdInput::SlotReleased { panel: second, slot }).frames(20_516, 20_800);
        assert_eq!((bench.design(), bench.stage()), (Design::Classic, None));
        // There, letting go of this button would close the app at once.
        bench.release(9).frames(20_810, 24_000);
        assert!(!bench.closed());
        bench.press(9).release(9).at(24_100);
        assert!(bench.closed());
    }

    #[test]
    fn only_a_start_screen_closes_the_app_with_a_short_press() {
        let mut bench = Bench::new();
        bench.app.registry().get_mut(PAGE).unwrap().insert(4, ButtonKind::App(AppKey::Close));
        bench.press(4).frames(100, 1000).release(4).frames(1010, 3000);
        assert!(!bench.closed());
        bench.press(4).frames(3010, 5000);
        assert!(bench.closed());

        // The third design has a hold there as well.
        for (design, holds) in [(Design::Classic, false), (Design::Modern, false), (Design::Futuristic, true)] {
            let mut bench = Bench::new();
            let mfd = bench.mfd;
            bench.app.unbind(mfd);
            bench.app.set_page(mfd, CurrentPage::Init);
            bench.app.set_design(design);
            bench.press(9).frames(100, 1000);
            assert_eq!(bench.stage().is_some(), holds, "{design:?}");
        }
    }

    #[test]
    fn a_scan_is_known_on_every_mfd_until_the_game_lets_go() {
        let mut bench = Bench::new();
        let (other, _) = add_mfd(&mut bench.app, 2, OTHER);
        let panel = bench.panel;
        let press = bench.telemetry.press(actions::SCAN);
        let scan = |bench: &mut Bench| {
            let sent = Some(SentAction { press, action: actions::SCAN, at: Instant::now() });
            bench.send(MfdInput::SlotPressed { panel, slot: 2, alone: true, page: None, load: 0, sent });
        };
        let running = |bench: &Bench| {
            [bench.mfd, other].map(|mfd| bench.app.held(mfd).scan.is_some())
        };
        bench.at(1000);
        scan(&mut bench);
        assert_eq!(running(&bench), [false; 2], "nothing goes out without a connection");
        bench.app.ship().linked = true;
        scan(&mut bench);
        assert_eq!(running(&bench), [true; 2]);
        bench.release(2).at(5900);
        assert_eq!(running(&bench), [true; 2], "letting go doesn't end it");
        bench.at(6000);
        assert_eq!(running(&bench), [false; 2]);

        // Another seat mode ends it. No news of the mode doesn't.
        let mode = |bench: &mut Bench, mode| {
            bench.app.ship().controls.seat_mode = mode;
        };
        mode(&mut bench, Some(SeatMode::Scan));
        scan(&mut bench);
        bench.at(6100);
        assert_eq!(running(&bench), [true; 2]);
        mode(&mut bench, None);
        bench.at(6200);
        assert_eq!(running(&bench), [true; 2]);
        mode(&mut bench, Some(SeatMode::Mining));
        bench.at(6300);
        assert_eq!(running(&bench), [false; 2]);
        mode(&mut bench, Some(SeatMode::Scan));
        bench.at(6400);
        assert_eq!(running(&bench), [false; 2]);
    }

    #[test]
    fn a_press_of_a_resting_button_does_nothing_when_let_go() {
        let mut bench = Bench::new();
        let panel = bench.panel;
        bench.send(MfdInput::SlotRested { panel, slot: 1 }).release(1).at(100);
        assert_eq!(bench.page(), CurrentPage::Registered(PAGE));
        bench.press(1).release(1).at(200);
        assert_eq!(bench.page(), CurrentPage::Registered(OTHER));
    }

    /// A press that has started a hold, so long ago.
    fn hold(ago: Duration) -> SentAction {
        let press = Press::Confirm { hold: HOLD, tap: None, tap_within: None, alone: false };
        let action = GameAction { name: "v_test", press };
        let press = TelemetryHandle::recording().0.press(action);
        SentAction { press, action, at: Instant::now().checked_sub(ago).unwrap() }
    }

    /// The first MFD on SHIP, and the second on its start screen.
    fn one_claimed(design: Design, parts: &[Part]) -> (bench::Bench, [MfdId; 2], PanelId) {
        let mut registry = PageRegistry::default();
        f16::builtin::register_all(&mut registry);
        let mut app = bench::Bench::new(registry, parts);
        app.set_design(design);
        app.set_designs(Designs::of(ALL_READY));
        let (first, panel) = add_mfd(&mut app, 1, PG_SHIP_OPS);
        app.claim(panel);
        let init = crate::mfd_window::init_page_for(2);
        let second = app.add_mfd(2, CurrentPage::Init, init, Formats::default(), None);
        (app, [first, second], panel)
    }

    #[test]
    fn the_answer_of_the_game_gets_to_the_prompt() {
        let parts = [Part::Ship, Part::Prompts, Part::Input];
        let (mut app, [mfd, _], panel) = one_claimed(Design::Classic, &parts);
        let sent = hold(Duration::ZERO);
        app.send(MfdInput::SlotPressed { panel, slot: 9, alone: true, page: None, load: 0, sent: Some(sent) });
        app.at(100);
        app.answers.send(ConfirmResult { press: sent.press, outcome: Outcome::Refused }).unwrap();
        let stage = app.at(200).held(mfd).prompt.unwrap().stage;
        let at = Duration::from_millis(200);
        assert_eq!(stage, HoldStage::Ended { at, outcome: Outcome::Refused });
    }

    #[test]
    fn a_start_screen_shows_nothing_of_a_panel_that_has_another_mfd() {
        for design in ALL_READY {
            let parts = [Part::Prompts, Part::Input, Part::Draw];
            let (mut app, [first, start], panel) = one_claimed(*design, &parts);
            let before = app.at(100).picture(start).clone();
            let sent = Some(hold(Duration::ZERO));
            // Its EXIT is on this slot.
            app.send(MfdInput::SlotPressed { panel, slot: 9, alone: true, page: None, load: 0, sent });
            app.at(200).at(700);
            assert!(app.held(first).prompt.is_some());
            assert_eq!(app.held(start).prompt, None, "{design:?}");
            assert!(*app.picture(start) == before, "{design:?}");
        }
    }

    /// Picking it up again takes a restart, and until then its number stays taken.
    #[test]
    fn an_unplugged_panel_claims_no_other_screen() {
        let (mut app, [first, start], panel) =
            one_claimed(Design::Classic, &[Part::Prompts, Part::Input]);
        app.send(MfdInput::Unplugged { panel }).at(100);
        assert_eq!(app.bound(first), None);
        let slot = crate::mfd_window::claim_slot(2);
        app.send(MfdInput::SlotPressed { panel, slot, alone: true, page: None, load: 0, sent: None });
        app.send(MfdInput::SlotReleased { panel, slot }).at(200);
        assert_eq!((app.page(start), app.bound(start)), (CurrentPage::Init, None));
    }

    /// Or the MFD would count as one in use, and another could swap its page away to where
    /// no button works any more.
    #[test]
    fn a_panel_unplugged_in_the_frame_of_its_claim_drives_no_mfd() {
        for design in ALL_READY {
            let parts = [Part::Prompts, Part::Input];
            let (mut app, [first, start], _) = one_claimed(*design, &parts);
            let panel = app.add_panel(crate::bench::device("late"));
            let slot = crate::mfd_window::claim_slot(2);
            app.send(MfdInput::SlotPressed { panel, slot, alone: true, page: None, load: 0, sent: None });
            app.send(MfdInput::SlotReleased { panel, slot });
            app.send(MfdInput::Unplugged { panel }).at(100);
            assert_ne!(app.page(start), CurrentPage::Init, "it was claimed");
            assert_eq!(app.bound(start), None);
            assert!(app.bound(first).is_some());
        }
    }

    /// The one that is unplugged loses its own MFD, and not the one of a panel that came first.
    #[test]
    fn of_two_panels_that_claim_in_one_frame_only_the_unplugged_one_drives_no_mfd() {
        let parts = [Part::Prompts, Part::Input];
        for gone in [0, 1] {
            let (mut app, [_, second], _) = one_claimed(Design::Classic, &parts);
            let start = crate::mfd_window::init_page_for(3);
            let third = app.add_mfd(3, CurrentPage::Init, start, Formats::default(), None);
            let panels = ["x", "y"].map(|name| app.add_panel(device(name)));
            for (panel, index) in panels.into_iter().zip([2, 3]) {
                let slot = crate::mfd_window::claim_slot(index);
                app.send(MfdInput::SlotPressed { panel, slot, alone: true, page: None, load: 0, sent: None });
                app.send(MfdInput::SlotReleased { panel, slot });
            }
            app.send(MfdInput::Unplugged { panel: panels[gone] }).at(100);
            let mut left = panels.map(Some);
            left[gone] = None;
            assert_eq!([second, third].map(|mfd| app.bound(mfd)), left);
        }
    }

    /// After a stall, a press can be older than the frame that hears of it.
    #[test]
    fn a_hold_counts_from_the_press_and_not_from_the_frame() {
        let (mut app, [mfd, _], panel) =
            one_claimed(Design::Classic, &[Part::Prompts, Part::Input]);
        let sent = Some(hold(Duration::from_millis(400)));
        app.send(MfdInput::SlotPressed { panel, slot: 9, alone: true, page: None, load: 0, sent }).at(1000);
        assert!(app.held(mfd).prompt.unwrap().since <= Duration::from_millis(600));
    }

    /// The last frame is a whole one, for the MFDs after the one that closes the app too.
    #[test]
    fn the_other_mfds_go_on_in_the_frame_that_closes_the_app() {
        let mut bench = closing();
        let other = *bench.app.mfds().last().unwrap();
        let panel = bench.app.bound(other).unwrap();
        let sent = hold(Duration::ZERO);
        let closes = 20_016 + (CONFIRM_HOLD + CONFIRM_SETTLE).as_millis() as u64;
        bench.press(4).at(20_016);
        bench.send(MfdInput::SlotPressed { panel, slot: 9, alone: true, page: None, load: 0, sent: Some(sent) });
        bench.frames(20_032, closes - 5);
        assert!(!bench.closed());
        bench.app.answer(ConfirmResult { press: sent.press, outcome: Outcome::Accepted });
        bench.at(closes);
        assert!(bench.closed());
        let stage = bench.app.held(other).prompt.unwrap().stage;
        let at = Duration::from_millis(closes);
        assert_eq!(stage, HoldStage::Ended { at, outcome: Outcome::Accepted });
    }

    /// Which MFDs are in use changes between two frames, not within one. So what comes in
    /// one batch after a stall meets the MFDs that were on the screens.
    #[test]
    fn a_claim_and_an_unplugging_count_from_the_next_frame_on() {
        for (design, page, swap, open) in [
            (Design::Classic, PG_SHIP_OPS, 5, 9),
            (Design::Futuristic, futuristic::ALL_PAGES, 10, 5),
        ] {
            let (mut app, [first, second], panel) =
                one_claimed(design, &[Part::Prompts, Part::Input]);
            let other = app.add_panel(device("other"));
            let push = |app: &mut bench::Bench, panel, slot| {
                // Only this page has SWAP.
                app.set_page(first, CurrentPage::Registered(page));
                app.send(MfdInput::SlotPressed { panel, slot, alone: true, page: None, load: 0, sent: None });
                app.send(MfdInput::SlotReleased { panel, slot });
            };
            // The prices go along with a swap, in each design.
            app.trade_mut(first).age = Some(Age::Unknown);
            let marked = |app: &bench::Bench| [first, second].map(|mfd| app.trade(mfd).age.is_some());

            // The claim, a button of the page that comes with it, and SWAP on the first.
            push(&mut app, other, crate::mfd_window::claim_slot(2));
            push(&mut app, other, open);
            push(&mut app, panel, swap);
            app.at(100);
            let home = CurrentPage::Registered(design.home());
            assert_eq!((app.page(second), app.bound(second)), (home, Some(other)));
            assert_eq!(marked(&app), [true, false], "{design:?}");
            push(&mut app, panel, swap);
            assert_eq!(marked(app.at(200)), [false, true], "{design:?}");
            app.set_page(second, home);
            push(&mut app, other, open);
            assert_ne!(app.at(300).page(second), home, "{design:?}");

            // The picture still has SWAP, so it still works.
            app.send(MfdInput::Unplugged { panel: other });
            push(&mut app, panel, swap);
            assert_eq!(marked(app.at(400)), [true, false], "{design:?}");
            push(&mut app, panel, swap);
            assert_eq!(marked(app.at(500)), [true, false], "{design:?}");
        }
    }
}
