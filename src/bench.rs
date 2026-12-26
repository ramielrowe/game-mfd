//! The app for the tests: MFDs with their panels, all that they share, and as much of a
//! frame as a test wants to have run. The tests of the app speak only to this, and know
//! nothing of how it is wired.

use std::time::Duration;

use crossbeam_channel::Sender;
use tokio::sync::watch;

use crate::buttons::SIDE_BUTTONS;
use crate::canvas::Picture;
use crate::classic::settings::MfdSettings;
use crate::design::{Design, Designs};
use crate::f16::formats::Formats;
use crate::f16::{CurrentPage, Page, PageRegistry};
use crate::input::{Held, MfdInput};
use crate::links::{Ends, Links};
use crate::program::{Go, Mfd, Program};
use crate::seen::Mine;
use crate::ship::ShipState;
use crate::telemetry::ConfirmResult;
use crate::trade::Trade;
use crate::uex::{self, UexData};
use crate::winwing::{FastPathSnapshots, PanelId, WinwingButtonEvent, WinwingDeviceId, WinwingEvent};
use crate::{futuristic, modern};

/// An MFD, by its place among those that were added.
pub(crate) type MfdId = usize;

/// A panel with this name.
pub(crate) fn device(name: &str) -> WinwingDeviceId {
    WinwingDeviceId { vendor_id: 1, product_id: 2, path: name.into() }
}

/// What a panel sends when the button on this slot goes down or up, and does nothing in
/// the game.
pub(crate) fn button(device: WinwingDeviceId, slot: u8, pressed: bool) -> WinwingEvent {
    WinwingEvent::Button(WinwingButtonEvent {
        device,
        raw_button_id: SIDE_BUTTONS[usize::from(slot)],
        pressed,
        alone: true,
        page: None,
        load: 0,
        sent: None,
        resting: false,
    })
}

/// Shows Futuristic on the first MFD, and holds the button there that closes the app.
pub(crate) fn hold_to_close(program: &mut Program, ends: &Ends) {
    program.design = Design::Futuristic;
    let panel = program.panels.add(device("p"));
    program.panels.claim(panel);
    program.mfds[0].bound = Some(panel);
    program.mfds[0].page = CurrentPage::Registered(futuristic::ALL_PAGES);
    ends.presses.send(button(device("p"), 4, true)).unwrap();
}

/// The parts of a frame. They run in this order, whichever of them a test wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// Takes in what the panels have sent.
    Panels,
    /// Takes in new prices.
    Prices,
    /// Takes in the ship and the answers of the game.
    Ship,
    /// Moves the prompts of the holds on.
    Prompts,
    /// Does what was pressed.
    Input,
    /// Fills the price lists.
    Lists,
    /// Tells the panels what their buttons send.
    Snapshots,
    Draw,
}

impl Part {
    pub(crate) const ALL: [Part; 8] = [
        Part::Panels, Part::Prices, Part::Ship, Part::Prompts, Part::Input, Part::Lists,
        Part::Snapshots, Part::Draw,
    ];
}

pub(crate) struct Bench {
    program: Program,
    parts: Vec<Part>,
    now: Duration,
    /// What the panels send, for [`Part::Panels`].
    pub(crate) presses: Sender<WinwingEvent>,
    /// What the feed sends, for [`Part::Prices`]. Without it, the feed is gone.
    pub(crate) prices: Option<Sender<uex::tests::NewPrices>>,
    /// The ship as the game has it, for [`Part::Ship`].
    pub(crate) game: watch::Sender<ShipState>,
    /// What the game answers, for [`Part::Ship`]. See also [`Bench::answer`].
    pub(crate) answers: Sender<ConfirmResult>,
    /// What waits for [`Part::Input`] and [`Part::Prompts`].
    inputs: Vec<MfdInput>,
    answered: Vec<ConfirmResult>,
    /// Whether the app was told to close: at any time, and in the last frame.
    closed: [bool; 2],
    /// The last picture of each MFD, and how many were different from the one before.
    pictures: Vec<Option<Picture>>,
    new_pictures: usize,
}

impl Bench {
    /// Runs only `parts`. The ship is not connected, there are no prices, and Classic is on.
    pub(crate) fn new(registry: PageRegistry, parts: &[Part]) -> Self {
        let (links, Ends { presses, prices, game, answers }) = Links::loose();
        let mut program = Program::new(Designs::default());
        program.registry = registry;
        program.links = Some(links);
        Self {
            program,
            parts: parts.to_vec(),
            now: Duration::ZERO,
            presses,
            prices: Some(prices),
            game,
            answers,
            inputs: Vec::new(),
            answered: Vec::new(),
            closed: [false; 2],
            pictures: Vec::new(),
            new_pictures: 0,
        }
    }

    #[cfg(feature = "lua")]
    pub(crate) fn program_mut(&mut self) -> &mut Program {
        &mut self.program
    }

    pub(crate) fn add_panel(&mut self, device: WinwingDeviceId) -> PanelId {
        self.program.panels.add(device)
    }

    /// `index` is the number of the MFD, and `init` its start screen. A panel that is
    /// `bound` to it isn't claimed by that.
    pub(crate) fn add_mfd(
        &mut self,
        index: u32,
        page: CurrentPage,
        init: Page,
        formats: Formats,
        bound: Option<PanelId>,
    ) -> MfdId {
        self.program.mfds.push(Mfd { page, init, formats, bound, ..Mfd::new(index, index) });
        self.pictures.push(None);
        self.program.mfds.len() - 1
    }

    /// Takes an MFD away, as when its window is closed. Those after it move up a place.
    pub(crate) fn remove_mfd(&mut self, mfd: MfdId) {
        self.program.remove_mfd(self.program.mfds[mfd].index);
        self.pictures.remove(mfd);
    }

    /// Sets the clock, which stands still otherwise.
    pub(crate) fn set_clock(&mut self, millis: u64) -> &mut Self {
        self.now = Duration::from_millis(millis);
        self
    }

    /// What the feed sends for the next frame.
    pub(crate) fn feed(&mut self, news: uex::tests::NewPrices) -> &mut Self {
        self.prices.as_ref().unwrap().send(news).unwrap();
        self
    }

    /// Runs one frame. With all parts, it is the one of the app.
    pub(crate) fn update(&mut self) -> &mut Self {
        let close = if self.parts == Part::ALL {
            assert!(self.inputs.is_empty() && self.answered.is_empty(), "use the channels");
            self.program.frame(self.now, |_| None) == Go::Close
        } else {
            self.some_parts()
        };
        self.closed = [self.closed[0] || close, close];
        for (last, mfd) in self.pictures.iter_mut().zip(&self.program.mfds) {
            if last.as_ref() != Some(&mfd.picture) {
                *last = Some(mfd.picture.clone());
                self.new_pictures += 1;
            }
        }
        self
    }

    /// The parts of [`Program::frame`] that the test wants. Whether one says to close.
    fn some_parts(&mut self) -> bool {
        let (program, now) = (&mut self.program, self.now);
        let mut close = false;
        for part in Part::ALL.iter().filter(|part| self.parts.contains(part)) {
            match part {
                Part::Panels => self.inputs.extend(program.take_presses()),
                Part::Prices => program.take_prices(),
                Part::Ship => {
                    program.take_ship(now);
                    self.answered.extend(program.take_answers());
                }
                Part::Prompts => {
                    let answers = std::mem::take(&mut self.answered);
                    close |= program.move_prompts(now, &answers) == Go::Close;
                }
                Part::Input => {
                    let inputs = std::mem::take(&mut self.inputs);
                    close |= program.handle(now, &inputs) == Go::Close;
                }
                Part::Snapshots => program.show(program.next_buttons(now), |_| None),
                Part::Lists => program.fill_lists(),
                Part::Draw => program.draw(now),
            }
        }
        close
    }

    /// One frame at this time.
    pub(crate) fn at(&mut self, millis: u64) -> &mut Self {
        self.set_clock(millis).update()
    }

    /// An input for the next frame.
    pub(crate) fn send(&mut self, input: MfdInput) -> &mut Self {
        self.inputs.push(input);
        self
    }

    /// An answer of the game for the next frame, straight to [`Part::Prompts`].
    pub(crate) fn answer(&mut self, result: ConfirmResult) -> &mut Self {
        self.answered.push(result);
        self
    }

    /// The inputs that the panels have made of what was pressed.
    pub(crate) fn inputs(&mut self) -> Vec<MfdInput> {
        std::mem::take(&mut self.inputs)
    }

    /// Whether the app was told to close at any time.
    pub(crate) fn closed(&self) -> bool {
        self.closed[0]
    }

    /// Whether the app was told to close in the last frame.
    pub(crate) fn closed_now(&self) -> bool {
        self.closed[1]
    }

    /// How many pictures were different from the one before, the first of each MFD included.
    pub(crate) fn new_pictures(&self) -> usize {
        self.new_pictures
    }

    /// All MFDs, in the order in which they were added.
    pub(crate) fn mfds(&mut self) -> Vec<MfdId> {
        (0..self.program.mfds.len()).collect()
    }

    pub(crate) fn page(&self, mfd: MfdId) -> CurrentPage {
        self.program.mfds[mfd].page
    }

    pub(crate) fn set_page(&mut self, mfd: MfdId, page: CurrentPage) {
        self.program.mfds[mfd].page = page;
    }

    pub(crate) fn set_init(&mut self, mfd: MfdId, init: Page) {
        self.program.mfds[mfd].init = init;
    }

    pub(crate) fn bound(&self, mfd: MfdId) -> Option<PanelId> {
        self.program.mfds[mfd].bound
    }

    pub(crate) fn bind(&mut self, mfd: MfdId, panel: PanelId) {
        self.program.mfds[mfd].bound = Some(panel);
    }

    pub(crate) fn unbind(&mut self, mfd: MfdId) {
        self.program.mfds[mfd].bound = None;
    }

    /// Notes that a panel is in use, as when a start screen has claimed it.
    pub(crate) fn claim(&mut self, panel: PanelId) {
        self.program.panels.claim(panel);
    }

    pub(crate) fn held(&self, mfd: MfdId) -> &Held {
        &self.program.mfds[mfd].held
    }

    pub(crate) fn held_mut(&mut self, mfd: MfdId) -> &mut Held {
        &mut self.program.mfds[mfd].held
    }

    pub(crate) fn trade(&self, mfd: MfdId) -> &Trade {
        &self.program.mfds[mfd].trade
    }

    pub(crate) fn trade_mut(&mut self, mfd: MfdId) -> &mut Trade {
        &mut self.program.mfds[mfd].trade
    }

    pub(crate) fn formats(&self, mfd: MfdId) -> &Formats {
        &self.program.mfds[mfd].formats
    }

    pub(crate) fn formats_mut(&mut self, mfd: MfdId) -> &mut Formats {
        &mut self.program.mfds[mfd].formats
    }

    /// What Classic keeps for an MFD.
    pub(crate) fn settings(&self, mfd: MfdId) -> &MfdSettings {
        &self.program.mfds[mfd].settings
    }

    /// What Modern keeps for an MFD.
    pub(crate) fn light(&self, mfd: MfdId) -> modern::Light {
        self.program.mfds[mfd].light
    }

    /// What Futuristic keeps for an MFD.
    pub(crate) fn futuristic(&self, mfd: MfdId) -> &futuristic::State {
        &self.program.mfds[mfd].futuristic
    }

    /// The parts of an MFD that a release may change.
    pub(crate) fn mine(&mut self, mfd: MfdId) -> Mine<'_> {
        self.program.mfds[mfd].mine().0
    }

    /// What an MFD has to show.
    pub(crate) fn picture(&self, mfd: MfdId) -> &Picture {
        &self.program.mfds[mfd].picture
    }

    /// The app itself, for what isn't about its parts.
    pub(crate) fn program(&self) -> &Program {
        &self.program
    }

    /// The ship as the pages have it.
    pub(crate) fn ship(&mut self) -> &mut ShipState {
        &mut self.program.ship
    }

    /// The prices. They count as new after this.
    pub(crate) fn uex(&mut self) -> &mut UexData {
        self.program.uex_is_new = true;
        &mut self.program.uex
    }

    pub(crate) fn registry(&mut self) -> &mut PageRegistry {
        &mut self.program.registry
    }

    pub(crate) fn design(&self) -> Design {
        self.program.design
    }

    pub(crate) fn set_design(&mut self, design: Design) {
        self.program.design = design;
    }

    pub(crate) fn designs(&self) -> &Designs {
        &self.program.designs
    }

    pub(crate) fn set_designs(&mut self, designs: Designs) {
        self.program.designs = designs;
    }

    pub(crate) fn snapshots(&self) -> &FastPathSnapshots {
        &self.program.snapshots
    }

    pub(crate) fn set_snapshots(&mut self, snapshots: FastPathSnapshots) {
        self.program.snapshots = snapshots;
    }
}
