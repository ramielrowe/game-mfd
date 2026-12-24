//! The app for the tests: MFDs with their panels, all that they share, and as much of a
//! frame as a test wants to have run. The tests of the app speak only to this, and know
//! nothing of how it is wired, but for a few that are about Bevy itself.

use std::time::Duration;

use bevy::prelude::*;
use crossbeam_channel::Sender;
use tokio::sync::watch;

use crate::canvas::{self, Canvas, Picture};
use crate::classic::settings::MfdSettings;
use crate::design::{self, Design, Designs};
use crate::f16::formats::Formats;
use crate::f16::{CurrentPage, InitPage, Page, PageRegistry};
use crate::input::{self, BoundJoystick, ClaimedJoysticks, Held, MfdInput};
use crate::mfd_window::MfdWindow;
use crate::seen::Mine;
use crate::ship::ShipState;
use crate::telemetry::{self, ConfirmResult};
use crate::trade::{self, Trade};
use crate::uex::{self, UexData};
use crate::winwing::{self, FastPathSnapshots, PanelId, WinwingDeviceId, WinwingEvent};
use crate::{futuristic, modern};

/// An MFD, by its window.
pub(crate) type MfdId = Entity;

/// A panel with this name.
pub(crate) fn device(name: &str) -> WinwingDeviceId {
    WinwingDeviceId { vendor_id: 1, product_id: 2, path: name.into() }
}

/// The parts of a frame. They run in this order, whichever of them a test wants.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
    /// Tells the panels what their buttons send.
    Snapshots,
    /// Fills the price lists.
    Lists,
    Draw,
    /// Puts the pictures on the screens.
    Show,
}

pub(crate) struct Bench {
    app: App,
    /// What the panels send, for [`Part::Panels`].
    pub(crate) presses: Sender<WinwingEvent>,
    /// What the feed sends, for [`Part::Prices`]. Without it, the feed is gone.
    pub(crate) prices: Option<Sender<uex::tests::NewPrices>>,
    /// The ship as the game has it, for [`Part::Ship`].
    pub(crate) game: watch::Sender<ShipState>,
    /// What the game answers, for [`Part::Ship`]. See also [`Bench::answer`].
    pub(crate) answers: Sender<ConfirmResult>,
}

/// Whether the app was told to close: at any time, and in the last frame.
#[derive(Resource, Default)]
struct Closed {
    ever: bool,
    now: bool,
}

/// How many pictures were another one than before, the first of each MFD included.
#[derive(Resource, Default)]
struct NewPictures(usize);

impl Bench {
    /// Runs only `parts`. The ship is not connected, there are no prices, and Classic is on.
    pub(crate) fn new(registry: PageRegistry, parts: &[Part]) -> Self {
        let mut app = App::new();
        app.insert_resource(registry)
            .init_resource::<Design>()
            .init_resource::<Designs>()
            .init_resource::<telemetry::Ship>()
            .init_resource::<UexData>()
            .init_resource::<ClaimedJoysticks>()
            .init_resource::<FastPathSnapshots>()
            .init_resource::<Time<Real>>()
            .init_resource::<Closed>()
            .init_resource::<NewPictures>()
            .add_event::<MfdInput>()
            .add_event::<ConfirmResult>()
            .add_event::<AppExit>()
            .add_systems(Last, (note_exit, count_pictures));
        let presses = winwing::tests::connect(&mut app);
        let prices = Some(uex::tests::connect(&mut app));
        let (game, answers) = telemetry::tests::connect(&mut app);

        use Part::*;
        let order = (Panels, Prices, Ship, Prompts, Input, Snapshots, Lists, Draw, Show);
        app.configure_sets(Update, order.chain());
        for part in parts {
            match part {
                Panels => app.add_systems(Update, winwing::drain_winwing_events.in_set(Panels)),
                Prices => uex::tests::add_system(&mut app, Prices),
                Ship => app.add_systems(Update, telemetry::update_ship.in_set(Ship)),
                Prompts => app.add_systems(Update, input::update_prompts.in_set(Prompts)),
                Input => app.add_systems(Update, input::handle_mfd_input.in_set(Input)),
                Snapshots => {
                    app.add_systems(Update, winwing::update_fast_path_snapshots.in_set(Snapshots))
                }
                Lists => app.add_systems(Update, trade::fill_lists.in_set(Lists)),
                Draw => app.add_systems(Update, design::draw_pictures.in_set(Draw)),
                Show => app
                    .add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
                    .init_asset::<Image>()
                    .add_systems(Update, canvas::show_pictures.in_set(Show)),
            };
        }
        Self { app, presses, prices, game, answers }
    }

    pub(crate) fn add_panel(&mut self, device: WinwingDeviceId) -> PanelId {
        winwing::tests::add_panel(&mut self.app, device)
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
        let window = (MfdWindow { index }, page, InitPage(init), formats);
        let mfd = self.app.world_mut().spawn(window).id();
        if let Some(panel) = bound {
            self.bind(mfd, panel);
        }
        mfd
    }

    /// Sets the clock, which stands still otherwise.
    pub(crate) fn set_clock(&mut self, millis: u64) -> &mut Self {
        let mut time = Time::<Real>::default();
        time.advance_to(Duration::from_millis(millis));
        self.app.insert_resource(time);
        self
    }

    /// What the feed sends for the next frame.
    pub(crate) fn feed(&mut self, news: uex::tests::NewPrices) -> &mut Self {
        self.prices.as_ref().unwrap().send(news).unwrap();
        self
    }

    /// Runs one frame.
    pub(crate) fn update(&mut self) -> &mut Self {
        self.app.update();
        self
    }

    /// One frame at this time.
    pub(crate) fn at(&mut self, millis: u64) -> &mut Self {
        self.set_clock(millis).update()
    }

    /// An input for the next frame.
    pub(crate) fn send(&mut self, input: MfdInput) -> &mut Self {
        self.app.world_mut().send_event(input);
        self
    }

    /// An answer of the game for the next frame, straight to [`Part::Prompts`].
    pub(crate) fn answer(&mut self, result: ConfirmResult) -> &mut Self {
        self.app.world_mut().send_event(result);
        self
    }

    /// The inputs that the panels have made of what was pressed.
    pub(crate) fn inputs(&mut self) -> Vec<MfdInput> {
        self.app.world_mut().resource_mut::<Events<MfdInput>>().drain().collect()
    }

    /// Whether the app was told to close at any time.
    pub(crate) fn closed(&self) -> bool {
        self.app.world().resource::<Closed>().ever
    }

    /// Whether the app was told to close in the last frame.
    pub(crate) fn closed_now(&self) -> bool {
        self.app.world().resource::<Closed>().now
    }

    /// How many pictures were another one than before, the first of each MFD included.
    pub(crate) fn new_pictures(&self) -> usize {
        self.app.world().resource::<NewPictures>().0
    }

    /// All MFDs, in the order in which they were added.
    pub(crate) fn mfds(&mut self) -> Vec<MfdId> {
        let world = self.app.world_mut();
        let mut windows = world.query_filtered::<Entity, With<MfdWindow>>();
        let mut mfds: Vec<_> = windows.iter(world).collect();
        mfds.sort();
        mfds
    }

    fn get<T: Component>(&self, mfd: MfdId) -> &T {
        self.app.world().get(mfd).unwrap()
    }

    fn get_mut<T: Component<Mutability = bevy::ecs::component::Mutable>>(
        &mut self,
        mfd: MfdId,
    ) -> &mut T {
        self.app.world_mut().get_mut::<T>(mfd).unwrap().into_inner()
    }

    pub(crate) fn page(&self, mfd: MfdId) -> CurrentPage {
        *self.get(mfd)
    }

    pub(crate) fn set_page(&mut self, mfd: MfdId, page: CurrentPage) {
        *self.get_mut(mfd) = page;
    }

    pub(crate) fn set_init(&mut self, mfd: MfdId, init: Page) {
        self.get_mut::<InitPage>(mfd).0 = init;
    }

    pub(crate) fn bound(&self, mfd: MfdId) -> Option<PanelId> {
        self.app.world().get::<BoundJoystick>(mfd).map(|bound| bound.panel)
    }

    pub(crate) fn bind(&mut self, mfd: MfdId, panel: PanelId) {
        let name = self.name(panel);
        self.app.world_mut().entity_mut(mfd).insert(BoundJoystick { panel, name });
    }

    pub(crate) fn unbind(&mut self, mfd: MfdId) {
        self.app.world_mut().entity_mut(mfd).remove::<BoundJoystick>();
    }

    /// Notes that a panel is in use, as when a start screen has claimed it.
    pub(crate) fn claim(&mut self, panel: PanelId) {
        let name = self.name(panel);
        self.app.world_mut().resource_mut::<ClaimedJoysticks>().0.insert(name);
    }

    fn name(&self, panel: PanelId) -> String {
        self.app.world().get::<Name>(panel).unwrap().to_string()
    }

    pub(crate) fn held(&self, mfd: MfdId) -> &Held {
        self.get(mfd)
    }

    pub(crate) fn held_mut(&mut self, mfd: MfdId) -> &mut Held {
        self.get_mut(mfd)
    }

    pub(crate) fn trade(&self, mfd: MfdId) -> &Trade {
        self.get(mfd)
    }

    pub(crate) fn trade_mut(&mut self, mfd: MfdId) -> &mut Trade {
        self.get_mut(mfd)
    }

    pub(crate) fn formats(&self, mfd: MfdId) -> &Formats {
        self.get(mfd)
    }

    pub(crate) fn formats_mut(&mut self, mfd: MfdId) -> &mut Formats {
        self.get_mut(mfd)
    }

    /// What Classic keeps for an MFD.
    pub(crate) fn settings(&self, mfd: MfdId) -> &MfdSettings {
        self.get(mfd)
    }

    /// What Modern keeps for an MFD.
    pub(crate) fn light(&self, mfd: MfdId) -> modern::Light {
        *self.get(mfd)
    }

    /// What Futuristic keeps for an MFD.
    pub(crate) fn futuristic(&self, mfd: MfdId) -> &futuristic::State {
        self.get(mfd)
    }

    /// The parts of an MFD that a release may change.
    pub(crate) fn mine(&mut self, mfd: MfdId) -> Mine<'_> {
        let world = self.app.world_mut();
        let mut parts = world
            .query::<(&mut CurrentPage, &mut Trade, &mut Formats, &mut futuristic::State)>();
        let (page, trade, formats, futuristic) = parts.get_mut(world, mfd).unwrap();
        Mine { page, trade, formats, futuristic }
    }

    /// What an MFD has to show.
    pub(crate) fn picture(&self, mfd: MfdId) -> &Picture {
        &self.get::<Canvas>(mfd).0
    }

    /// The ship as the pages have it.
    pub(crate) fn ship(&mut self) -> &mut ShipState {
        &mut self.app.world_mut().resource_mut::<telemetry::Ship>().into_inner().0
    }

    /// The prices. They count as new after this.
    pub(crate) fn uex(&mut self) -> &mut UexData {
        self.app.world_mut().resource_mut::<UexData>().into_inner()
    }

    pub(crate) fn registry(&mut self) -> &mut PageRegistry {
        self.app.world_mut().resource_mut::<PageRegistry>().into_inner()
    }

    pub(crate) fn design(&self) -> Design {
        *self.app.world().resource()
    }

    pub(crate) fn set_design(&mut self, design: Design) {
        self.app.insert_resource(design);
    }

    pub(crate) fn designs(&self) -> &Designs {
        self.app.world().resource()
    }

    pub(crate) fn set_designs(&mut self, designs: Designs) {
        self.app.insert_resource(designs);
    }

    pub(crate) fn snapshots(&self) -> &FastPathSnapshots {
        self.app.world().resource()
    }

    pub(crate) fn set_snapshots(&mut self, snapshots: FastPathSnapshots) {
        self.app.insert_resource(snapshots);
    }

    /// For the few tests that are about Bevy itself.
    pub(crate) fn world(&mut self) -> &mut World {
        self.app.world_mut()
    }
}

fn note_exit(mut exits: EventReader<AppExit>, mut closed: ResMut<Closed>) {
    closed.now = exits.read().count() > 0;
    closed.ever |= closed.now;
}

fn count_pictures(canvases: Query<(), Changed<Canvas>>, mut new: ResMut<NewPictures>) {
    new.0 += canvases.iter().count();
}
