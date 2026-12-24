//! The pages of the app as it draws them, by way of the graphics card (or a
//! software one). There is no window, no panel and no game: the scenes put the
//! ship, the prices and the buttons straight into the world, and drive the clock.
//!
//! This is how Classic was drawn until now. It is only here for comparing the new way:
//! for each scene, it checks that the one of the same name in `classic` has the same
//! state, and it can draw the states in `odd` too.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bevy::app::ScheduleRunnerPlugin;
use bevy::gilrs::GilrsPlugin;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::camera::RenderTarget;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureUsages,
};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::time::{TimeSystem, TimeUpdateStrategy};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use crossbeam_channel::{Sender, unbounded};

use game_mfd::buttons::{ButtonKind, GameAction, GameOutput, Press};
use game_mfd::classic::render::{self, MfdFont};
use game_mfd::classic::settings::MfdSettings;
use game_mfd::f16::{self, CurrentPage, InitPage, Page, PageId, PageRegistry};
use game_mfd::f16::formats::{FormatKey, Formats};
use game_mfd::f16::star_citizen as sc;
use game_mfd::design::{Design, Designs};
use game_mfd::input::{self, BoundJoystick, ClaimedJoysticks, Held, MfdInput};
use game_mfd::mfd_window::MfdWindow;
use game_mfd::ship::{
    Boost, Deploy, MasterMode, Quantum, QuantumPhase, Reading, SeatMode, ShipState,
    Warning,
};
use game_mfd::telemetry::{ConfirmResult, Outcome, PressId, Ship, Telemetry, TelemetryPlugin};
use game_mfd::trade::{self, Panel, Trade, TradeKey};
use game_mfd::uex::{Failure, UexData, UexStatus};
use game_mfd::winwing::SentAction;
use game_mfd::{classic as new, seen};

use crate::{SIZE, Shot, classic, odd};
use crate::samples::{self, guns, light};

/// The screen is taller than what can be seen of it.
const HEIGHT: usize = 1024;

/// How far apart the scenes are on the clock, so that nothing of one is left in
/// the next. A whole number of flashes of the warning lights.
const SCENE: Duration = Duration::from_secs(60);
const FRAME: Duration = Duration::from_millis(16);

/// What a scene does with a button that has to be held.
#[derive(Clone, Copy)]
struct Hold {
    slot: u8,
    /// How long it has been down in the picture.
    held: Duration,
    /// Whether it was let go of right after the press.
    let_go: bool,
    outcome: Option<Outcome>,
}

#[derive(Clone)]
struct Scene {
    name: &'static str,
    page: PageId,
    /// The bottom row, with one of its pages lit.
    formats: Formats,
    /// Keys pressed on the prices, after they were filled in.
    keys: Vec<TradeKey>,
    mode: SeatMode,
    ship: fn(&mut ShipState),
    prices: fn(&mut UexData),
    palette: usize,
    /// A button that is down, for its outline.
    down: Option<u8>,
    hold: Option<Hold>,
    /// The number of a state in `odd` that takes the place of all this.
    odd: Option<u32>,
}

impl Scene {
    fn new(name: &'static str, page: PageId, mode: SeatMode) -> Self {
        // As on two MFDs, with the page lit that this one is on or below.
        let (mfd, slot) = match page {
            sc::PG_SHIP_OPS => (1, 1),
            sc::PG_PLAYER_OPS => (1, 2),
            sc::PG_WEAPON_OPS | sc::PG_WEAPON_SEAT_MODE => (2, 0),
            sc::PG_UTIL_OPS | sc::PG_UTIL_SEAT_MODE => (2, 1),
            sc::PG_COMMODITY | sc::PG_COMMODITY_CONTROL | sc::PG_COMMODITY_PLANETS => (2, 2),
            _ => (1, 0),
        };
        let mut formats = Formats::at_start(mfd, 2);
        let from = CurrentPage::Registered(sc::PG_ROOT);
        formats.press(FormatKey::Slot(slot), from);
        if page == sc::PG_BINDS {
            formats.press(FormatKey::Pick(page), from);
        }
        Self {
            name,
            page,
            formats,
            keys: Vec::new(),
            mode,
            ship: |_| (),
            prices: |_| (),
            palette: 0,
            down: None,
            hold: None,
            odd: None,
        }
    }

    /// Changes the ship.
    fn ship(self, ship: fn(&mut ShipState)) -> Self {
        Self { ship, ..self }
    }

    fn prices(self, prices: fn(&mut UexData)) -> Self {
        Self { prices, ..self }
    }

    fn keys(self, keys: &[TradeKey]) -> Self {
        Self { keys: keys.to_vec(), ..self }
    }

    fn palette(self, palette: usize) -> Self {
        Self { palette, ..self }
    }

    fn down(self, slot: u8) -> Self {
        Self { down: Some(slot), ..self }
    }

    /// Holds the button at `slot` for so many milliseconds.
    fn hold(self, slot: u8, millis: u64) -> Self {
        let held = Duration::from_millis(millis);
        Self { hold: Some(Hold { slot, held, let_go: false, outcome: None }), ..self }
    }

    /// Lets go of it again early.
    fn let_go(self) -> Self {
        Self { hold: self.hold.map(|hold| Hold { let_go: true, ..hold }), ..self }
    }

    fn outcome(self, outcome: Outcome) -> Self {
        Self { hold: self.hold.map(|hold| Hold { outcome: Some(outcome), ..hold }), ..self }
    }
}

const DOWN: TradeKey = TradeKey::Down(Panel::Goods);

/// Every picture. Those without an `x-` are in the guides.
#[rustfmt::skip]
fn scenes() -> Vec<Scene> {
    use SeatMode::{Flight, Guns, Mining, Salvage, Scan, Turret};
    use TradeKey::*;
    let on = Scene::new;
    // What is left of Stanton's prices, and the third line of them.
    let legal = [System, Raw, Raw, Illegal, Illegal];
    let third = [&legal[..], &[DOWN, DOWN]].concat();
    let details = [&[Price][..], &legal, &[Mineral, DOWN, DOWN, DOWN, Expand]].concat();
    let destruct = |name, millis| on(name, sc::PG_SHIP_OPS, Flight).hold(4, millis);
    let nav = |name, ship| on(name, sc::PG_NAV_OPS, Flight).ship(ship);
    fn low_fuel(s: &mut ShipState) {
        s.readouts.flight.as_mut().unwrap().quantum_fuel = Some(24);
    }
    fn all_alerts(s: &mut ShipState) {
        s.readouts.flight.as_mut().unwrap().hydrogen_fuel = Some(9);
        for name in ["PROX", "HIT", "MISL", "SHLD"] {
            light(s, name, Warning::Major);
        }
    }
    /// How far the drive has spooled and calibrated, the seconds left and how far.
    fn trip(
        s: &mut ShipState,
        phase: QuantumPhase,
        [spool, calibration]: [u8; 2],
        to: Option<&str>,
        eta_seconds: Option<u32>,
        metres: Option<f64>,
    ) {
        s.controls.quantum = Reading::Is(phase);
        let destination = to.map(str::to_string);
        let trip = Quantum { spool, calibration, destination, eta_seconds, metres };
        s.readouts.quantum = Some(trip);
    }
    vec![
        on("start", PageId::INIT, Flight),
        on("nav", sc::PG_NAV_OPS, SeatMode::Quantum)
            .ship(|s| trip(s, QuantumPhase::Calibrating, [100, 64], None, None, None)),
        on("nav-aligning", sc::PG_NAV_OPS, SeatMode::Quantum).ship(|s| {
            trip(s, QuantumPhase::Aligning, [100, 100], Some("Hurston"), None, None);
            s.readouts.flight.as_mut().unwrap().speed = 0;
        }),
        on("flight-settings", sc::PG_FLIGHT_CONTROLS, Flight),
        on("modes", sc::PG_SEAT_MODE, Flight),
        on("menu", sc::PG_ROOT, Flight),
        on("ship", sc::PG_SHIP_OPS, Flight),
        on("warnings", sc::PG_NAV_OPS, Flight).ship(samples::all_warnings),
        on("faults", sc::PG_SHIP_OPS, Flight).ship(samples::faults),
        on("player", sc::PG_PLAYER_OPS, Flight),
        on("weapons", sc::PG_WEAPON_OPS, Guns).ship(|s| light(s, "MISL", Warning::Major)),
        on("mining", sc::PG_UTIL_OPS, Mining),
        on("salvage", sc::PG_UTIL_OPS, Salvage),
        on("scanning", sc::PG_UTIL_OPS, Scan),
        on("prices", sc::PG_COMMODITY, Flight).keys(&third),
        on("price-details", sc::PG_COMMODITY, Flight).keys(&details),
        on("price-filters", sc::PG_COMMODITY_CONTROL, Flight).keys(&[Reset, System, Mineral, Raw, Raw]),
        on("price-planets", sc::PG_COMMODITY_PLANETS, Flight)
            .keys(&[Reset, System, System, Place(2), Place(2), Place(5), Place(5)]),
        on("binds", sc::PG_BINDS, Flight),
        on("hold", sc::PG_SHIP_OPS, Flight).hold(4, 480),
        on("power-off", sc::PG_SHIP_OPS, Flight).hold(12, 480),

        // The app's own pages.
        on("x-root", PageId::ROOT, Flight),
        on("x-games", PageId::GAMES, Flight),
        on("x-sys", PageId::SYS, Flight),
        on("x-test", PageId::TEST, Flight).down(12),
        on("x-blank", PageId::EMPTY, Flight),
        on("x-modes-weapons", sc::PG_WEAPON_SEAT_MODE, Guns),
        on("x-modes-unknown", sc::PG_UTIL_SEAT_MODE, Flight).ship(|s| s.controls.seat_mode = None),

        // Ships in trouble, ships that lack something, and no data at all.
        on("x-guns10", sc::PG_WEAPON_OPS, Guns).ship(|s| { guns(s, 10); light(s, "RADR", Warning::Minor); }),
        on("x-guns12", sc::PG_WEAPON_OPS, Guns).ship(|s| {
            guns(s, 12);
            s.readouts.shield_level = Some(0);
            s.readouts.hull = Some(22);
            all_alerts(s);
            light(s, "RADR", Warning::MajorFlashing);
        }),
        on("x-noshield", sc::PG_WEAPON_OPS, Guns).ship(|s| {
            s.readouts.shield_level = None;
            s.readouts.shield_faces.clear();
            let stores = s.readouts.stores.as_mut().unwrap();
            stores.decoys = None;
            stores.group.clear();
        }),
        on("x-shiphurt", sc::PG_SHIP_OPS, Flight).ship(|s| {
            s.readouts.shield_faces = vec![18, 74, 0, 62];
            s.readouts.hull = Some(41);
            s.readouts.warnings.iter_mut().for_each(|light| light.1 = Warning::Off);
            light(s, "THR", Warning::Major);
            light(s, "HIT", Warning::Major);
            s.controls.weapons = Reading::Is(false);
            s.controls.all_power = Reading::Is(false);
        }),
        on("x-ship2", sc::PG_SHIP_OPS, Flight).ship(|s| {
            s.readouts.shield_faces = vec![100, 85];
            s.readouts.warnings.retain(|light| light.0 != "QDRV");
        }),
        on("x-ship1", sc::PG_SHIP_OPS, Flight).ship(|s| {
            s.readouts.shield_faces = vec![100];
            s.readouts.warnings.retain(|light| light.0 == "PWR" || light.0 == "THR");
        }),
        on("x-util", sc::PG_UTIL_OPS, Flight),
        on("x-util-turret", sc::PG_UTIL_OPS, Turret),
        on("x-nothing", sc::PG_WEAPON_OPS, Flight).ship(|s| *s = ShipState::default()),
        on("x-nothing-nav", sc::PG_NAV_OPS, Flight).ship(|s| *s = ShipState::default()),
        on("x-nothing-ship", sc::PG_SHIP_OPS, Flight).ship(|s| *s = ShipState::default()),
        on("x-nothing-player", sc::PG_PLAYER_OPS, Flight).ship(|s| *s = ShipState::default()),
        on("x-nothing-settings", sc::PG_FLIGHT_CONTROLS, Flight).ship(|s| *s = ShipState::default()),
        on("x-player-hurt", sc::PG_PLAYER_OPS, Flight).ship(|s| {
            let player = s.readouts.player.as_mut().unwrap();
            (player.health, player.oxygen) = (Some(24), Some(45));
            (player.food, player.water) = (Some(9), Some(25));
            (player.breathable, player.crime_stat) = (Some(false), Some(3));
            player.place = Some(game_mfd::ship::Place { law: Some(String::new()), armistice: false });
            let contract = s.readouts.contract.as_mut().unwrap();
            contract.title = "Combat Gauntlet: Scenario #3 with more words than fit on two lines".into();
            contract.seconds_left = Some(3_725);
        }),

        // Quantum travel and flying near the ground.
        nav("x-nav-landing", |s| {
            let flight = s.readouts.flight.as_mut().unwrap();
            (flight.altitude, flight.radar_altitude, flight.climb) = (Some(25_340), Some(900), Some(-12));
            (flight.heading, flight.boost) = (213, Some(Boost { reserve: 9, low: true }));
            (s.controls.gear, s.controls.vtol) = (Reading::Is(Deploy::Deployed), Reading::Is(Deploy::Moving));
        }),
        nav("x-nav-unknown", |s| {
            s.controls = Default::default();
            s.readouts.quantum = None;
        }),
        nav("x-nav-unfitted", |s| {
            (s.controls.gear, s.controls.vtol) = (Reading::NotFitted, Reading::NotFitted);
            (s.controls.master_mode, s.controls.quantum) = (Reading::NotFitted, Reading::NotFitted);
            s.readouts.quantum = None;
            s.readouts.flight.as_mut().unwrap().quantum_fuel = None;
        }),
        nav("x-nav-spooling", |s| {
            s.controls.master_mode = Reading::Is(MasterMode::Nav);
            trip(s, QuantumPhase::Spooling, [43, 0], None, None, None);
        }),
        on("x-nav-ready", sc::PG_NAV_OPS, SeatMode::Quantum),
        on("x-nav-travelling", sc::PG_NAV_OPS, SeatMode::Quantum).ship(|s| {
            trip(s, QuantumPhase::Traveling, [100, 100], Some("Seraphim Station"), Some(4), Some(310e6));
            s.readouts.flight.as_mut().unwrap().speed = 158_000_000;
        }),
        on("x-nav-close", sc::PG_NAV_OPS, SeatMode::Quantum).ship(|s| {
            trip(s, QuantumPhase::Cooldown, [0, 0], Some("Seraphim Station"), None, Some(730e3));
        }),

        // The alerts, next to every kind of page.
        on("x-f-prices", sc::PG_COMMODITY, Flight).keys(&third).ship(low_fuel),
        on("x-f-details", sc::PG_COMMODITY, Flight).keys(&details).ship(low_fuel),
        on("x-f-mining", sc::PG_UTIL_OPS, Mining).ship(all_alerts),
        on("x-f-salvage", sc::PG_UTIL_OPS, Salvage).ship(all_alerts),
        on("x-f-nav", sc::PG_NAV_OPS, SeatMode::Quantum).ship(low_fuel),
        on("x-f-ship", sc::PG_SHIP_OPS, Flight).ship(low_fuel),
        on("x-f-sys", PageId::SYS, Flight).ship(all_alerts),
        on("x-f-flashing", sc::PG_NAV_OPS, Flight).ship(|s| {
            light(s, "PROX", Warning::MinorFlashing);
            light(s, "MISL", Warning::MajorFlashing);
        }),

        // Prices: long lists and names, filters, and reasons for having none.
        on("x-prices-all", sc::PG_COMMODITY, Flight),
        on("x-prices-page2", sc::PG_COMMODITY, Flight).keys(&[DOWN; 18]),
        on("x-prices-buy", sc::PG_COMMODITY, Flight).keys(&[Price, Size, Harvest]),
        on("x-prices-alert", sc::PG_COMMODITY, Flight).keys(&[Mineral, Refined, Raw, Harvest, Illegal, Buyable, Reset, Mineral, Raw, Raw])
            .prices(|uex| uex.status = UexStatus::Failed(Failure::RateLimited)),
        on("x-prices-none", sc::PG_COMMODITY, Flight).keys(&[Mineral, Harvest]),
        on("x-prices-loading", sc::PG_COMMODITY, Flight).prices(|uex| *uex = UexData::default()),
        on("x-prices-nokey", sc::PG_COMMODITY, Flight)
            .prices(|uex| *uex = UexData { status: UexStatus::NoKey, ..Default::default() }),
        on("x-prices-offline", sc::PG_COMMODITY, Flight)
            .prices(|uex| *uex = UexData { status: UexStatus::Failed(Failure::NoConnection), ..Default::default() }),
        on("x-prices-old", sc::PG_COMMODITY, Flight).prices(|uex| {
            uex.fetched = uex.fetched.map(|at| at - Duration::from_secs(3 * 3600));
            uex.status = UexStatus::Failed(Failure::NoConnection);
        }),
        on("x-details-long", sc::PG_COMMODITY, Flight).keys(&[DOWN, Expand])
            .prices(|uex| uex.status = UexStatus::Failed(Failure::UexError)),
        on("x-details-nobody", sc::PG_COMMODITY, Flight).keys(&[DOWN, DOWN, Expand, System, System, System, Size, Size]),
        on("x-details-off-list", sc::PG_COMMODITY, Flight).keys(&[DOWN, Expand, Raw]),
        on("x-filters-many", sc::PG_COMMODITY_CONTROL, Flight).keys(&[Raw, Raw, Harvest, Harvest, Price]),
        on("x-filters-none", sc::PG_COMMODITY_CONTROL, Flight).keys(&[Mineral, Harvest]),
        on("x-filters-nokey", sc::PG_COMMODITY_CONTROL, Flight)
            .prices(|uex| *uex = UexData { status: UexStatus::NoKey, ..Default::default() }),
        on("x-planets-no-system", sc::PG_COMMODITY_PLANETS, Flight),
        on("x-planets-one", sc::PG_COMMODITY_PLANETS, Flight).keys(&[System, Place(2)])
            .prices(|uex| uex.status = UexStatus::Failed(Failure::KeyRejected)),
        on("x-ores-line", sc::PG_UTIL_OPS, Mining).keys(&[Down(Panel::Ore); 17]),
        on("x-ores-hidden", sc::PG_UTIL_OPS, Mining).keys(&[Ores]),
        on("x-ores-alert", sc::PG_UTIL_OPS, Flight).prices(|uex| uex.status = UexStatus::Failed(Failure::Blocked)),
        on("x-ores-nokey", sc::PG_UTIL_OPS, Mining)
            .prices(|uex| *uex = UexData { status: UexStatus::NoKey, ..Default::default() }),

        // Every button that has to be held, and every way for it to end.
        on("x-hold-eject", sc::PG_WEAPON_OPS, Guns).hold(9, 700),
        on("x-hold-seat", sc::PG_NAV_OPS, Flight).hold(10, 700),
        on("x-hold-cargo", sc::PG_UTIL_OPS, Mining).hold(9, 700).ship(all_alerts),
        on("x-hold-all", sc::PG_SHIP_OPS, Flight).hold(11, 700),
        on("x-hold-engines", sc::PG_SHIP_OPS, Flight).hold(13, 900),
        on("x-hold-weapons", sc::PG_SHIP_OPS, Flight).hold(14, 100),
        destruct("x-hold-due", 1_600),
        destruct("x-hold-let-go", 600).let_go(),
        destruct("x-hold-cancelled", 600).let_go().outcome(Outcome::Cancelled),
        destruct("x-hold-accepted", 1_600).outcome(Outcome::Accepted),
        destruct("x-hold-offline", 1_600).outcome(Outcome::NotConnected),
        destruct("x-hold-too-soon", 1_600).outcome(Outcome::TooSoon),
        destruct("x-hold-refused", 1_600).outcome(Outcome::Refused),
        destruct("x-hold-no-answer", 1_600).outcome(Outcome::NoAnswer),

        // The other colours.
        on("x-colours1", sc::PG_WEAPON_OPS, Guns).palette(1).ship(all_alerts),
        on("x-colours2", sc::PG_COMMODITY, Flight).palette(2),
        on("x-colours3", sc::PG_NAV_OPS, Flight).palette(3).ship(low_fuel).down(12),
        on("x-colours4", sc::PG_SHIP_OPS, Flight).palette(4).down(13),
        on("x-colours5", sc::PG_PLAYER_OPS, Flight).palette(5),
    ]
}

pub fn names() -> Vec<&'static str> {
    scenes().iter().map(|scene| scene.name).collect()
}

/// Draws the states in `odd`.
pub fn odd_shots() -> Vec<Shot> {
    let scene = |i| Scene {
        odd: Some(i),
        ..Scene::new(odd::name(i), PageId::EMPTY, SeatMode::Flight)
    };
    draw((0..odd::COUNT).map(scene).collect())
}

/// Draws the scenes that `wanted` picks by name.
pub fn shots(wanted: impl Fn(&str) -> bool) -> Vec<Shot> {
    draw(scenes().into_iter().filter(|scene| wanted(scene.name)).collect())
}

fn draw(scenes: Vec<Scene>) -> Vec<Shot> {
    // Each scene has its own time on the clock.
    let scenes: VecDeque<_> = (1u32..).zip(scenes).collect();
    let (sender, shots) = unbounded();
    let mut registry = PageRegistry::default();
    f16::builtin::register_all(&mut registry);
    let window = WindowPlugin {
        primary_window: None,
        exit_condition: ExitCondition::DontExit,
        ..default()
    };
    let assets = AssetPlugin {
        file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/assets").into(),
        ..default()
    };
    // Or the first pictures would lack what isn't ready yet.
    let render = RenderPlugin { synchronous_pipeline_compilation: true, ..default() };
    without_keys(|| {
        App::new()
            .add_plugins(
                DefaultPlugins
                    .set(window)
                    .set(assets)
                    .set(render)
                    .disable::<WinitPlugin>()
                    .disable::<GilrsPlugin>(),
            )
            .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::ZERO))
            // Only for the numbers of the presses. The systems that take in the
            // ship, the prices and the panels are left out.
            .add_plugins(TelemetryPlugin)
            .insert_resource(registry)
            .insert_resource(Stage { scenes, frame: 0, sender })
            .init_resource::<ClaimedJoysticks>()
            .init_resource::<UexData>()
            .init_resource::<Design>()
            // No key for the others on SYS, however many are finished: it would
            // only make these pictures differ from older ones.
            .insert_resource(Designs::of(&[Design::Classic]))
            .add_event::<MfdInput>()
            .add_systems(Startup, (render::load_mfd_font, open))
            .add_systems(First, turn_the_clock.before(TimeSystem))
            .add_systems(
                Update,
                (
                    render::setup_mfd_ui,
                    aim_camera,
                    direct,
                    input::update_prompts,
                    input::handle_mfd_input,
                    trade::fill_lists,
                    render::draw_pages(),
                )
                    .chain(),
            )
            .run();
    });
    shots.try_iter().collect()
}

/// Runs `app` in an empty folder, so that it finds no passphrase: whatever it does,
/// it can't reach a game that happens to be running.
fn without_keys(app: impl FnOnce()) {
    let before = std::env::current_dir().expect("there is a current folder");
    let empty = std::env::temp_dir().join(format!("game-mfd-pictures-{}", std::process::id()));
    // The app looks in the folder above as well.
    let inner = empty.join("inner");
    std::fs::create_dir_all(&inner).expect("a folder for temporary files");
    std::env::set_current_dir(&inner).expect("the folder was just made");
    app();
    std::env::set_current_dir(before).expect("the folder was there before");
    let _ = std::fs::remove_dir_all(empty);
}

/// The scenes still to be drawn, each with its number.
#[derive(Resource)]
struct Stage {
    scenes: VecDeque<(u32, Scene)>,
    /// Frames since the scene began.
    frame: usize,
    sender: Sender<Shot>,
}

/// What happens in a scene, in frames.
struct Plan {
    /// The button goes down.
    press: usize,
    /// It has been down for as long as it should. From here on the clock stands still.
    held: usize,
    shot: usize,
}

impl Scene {
    fn plan(&self) -> Plan {
        // Set up in the first frame, and one key in each of the next.
        let press = self.keys.len() + 1;
        Plan { press, held: press + 2, shot: press + 4 }
    }
}

/// The screen that the scenes are drawn on.
#[derive(Resource)]
struct Screen(Handle<Image>);

fn open(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let size =
        Extent3d { width: SIZE as u32, height: HEIGHT as u32, depth_or_array_layers: 1 };
    let format = TextureFormat::Bgra8UnormSrgb;
    let mut screen = Image::new_fill(size, TextureDimension::D2, &[0, 0, 0, 255], format, default());
    screen.texture_descriptor.usage = TextureUsages::RENDER_ATTACHMENT
        | TextureUsages::COPY_SRC
        | TextureUsages::COPY_DST
        | TextureUsages::TEXTURE_BINDING;
    commands.insert_resource(Screen(images.add(screen)));
    // Two MFDs, of which only one is drawn. The other is there to swap with.
    for index in [1, 2] {
        let gamepad = commands.spawn(Name::new(format!("mfd{index}"))).id();
        let mut mfd = commands.spawn((
            MfdSettings::default(),
            Held::default(),
            Trade::default(),
            Formats::default(),
            CurrentPage::Init,
            InitPage(
                Page::new()
                    .with(19, ButtonKind::MfdConfig { label: "MFD1".into() })
                    .with(9, ButtonKind::Exit { label: "EXIT".into() }),
            ),
            BoundJoystick { gamepad, name: format!("mfd{index}") },
        ));
        if index == 1 {
            mfd.insert(MfdWindow { index });
        }
    }
}

/// Points the camera of the MFD at the picture instead of a window.
fn aim_camera(screen: Res<Screen>, mut cameras: Query<&mut Camera, Added<Camera>>) {
    for mut camera in &mut cameras {
        camera.target = RenderTarget::Image(screen.0.clone().into());
    }
}

fn turn_the_clock(
    stage: Res<Stage>,
    time: Res<Time<Real>>,
    mut clock: ResMut<TimeUpdateStrategy>,
) {
    let Some((number, scene)) = stage.scenes.front() else { return };
    let plan = scene.plan();
    let mut now = SCENE * *number + FRAME * stage.frame.min(plan.held - 1) as u32;
    if stage.frame >= plan.held {
        let pressed = SCENE * *number + FRAME * plan.press as u32;
        now = pressed + scene.hold.map_or(FRAME * 2, |hold| hold.held);
    }
    now += scene.odd.map_or(Duration::ZERO, odd::beat);
    *clock = TimeUpdateStrategy::ManualInstant(time.startup() + now);
}

/// Plays the scenes one after another.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn direct(
    mut commands: Commands,
    mut stage: ResMut<Stage>,
    screen: Res<Screen>,
    fonts: (Res<MfdFont>, Res<Assets<Font>>),
    (registry, time): (Res<PageRegistry>, Res<Time<Real>>),
    telemetry: Res<Telemetry>,
    mut ship: ResMut<Ship>,
    mut uex: ResMut<UexData>,
    mut mfds: Query<
        (
            &BoundJoystick,
            &mut CurrentPage,
            &mut Formats,
            &mut Trade,
            &mut MfdSettings,
            &mut Held,
            &mut InitPage,
        ),
        With<MfdWindow>,
    >,
    mut input: EventWriter<MfdInput>,
    mut results: EventWriter<ConfirmResult>,
    mut pressed: Local<Option<PressId>>,
    mut exit: EventWriter<AppExit>,
) {
    if !fonts.1.contains(&fonts.0.text) {
        return;
    }
    let frame = stage.frame;
    stage.frame += 1;
    let Some((number, scene)) = stage.scenes.front() else {
        exit.write(AppExit::Success);
        return;
    };
    let plan = scene.plan();
    let (bound, mut page, mut formats, mut trade, mut settings, mut held, mut init) =
        mfds.single_mut().expect("one MFD is drawn");
    let gamepad = bound.gamepad;

    if let Some(i) = scene.odd {
        if frame == 0 {
            let plan = scene.plan();
            // The clock of the app begins with the first scene.
            let now = SCENE * (*number - 1) + FRAME * (plan.press as u32 + 2) + odd::beat(i);
            let (stand, colours) = odd::stand(i, now);
            (*page, *formats, *trade) = (stand.page, stand.formats, stand.trade);
            (*held, *settings, *init) = (stand.held, colours, stand.start);
            (ship.0, *uex) = (stand.ship, samples::prices());
        } else if frame == plan.shot {
            commands.spawn(Screenshot::image(screen.0.clone())).observe(captured);
        }
        return;
    }
    if frame == 0 {
        *page = match scene.page {
            PageId::INIT => CurrentPage::Init,
            page => CurrentPage::Registered(page),
        };
        *formats = scene.formats;
        *trade = Trade::default();
        *held = Held::default();
        settings.palette_idx = scene.palette;
        ship.0 = samples::ship(scene.mode);
        (scene.ship)(&mut ship.0);
        *uex = samples::prices();
        (scene.prices)(&mut uex);
        *pressed = None;
    } else if let Some(key) = scene.keys.get(frame - 1) {
        trade.press(*key);
    }

    let id = scene.page;
    if frame == plan.press {
        if let Some(slot) = scene.down {
            input.write(MfdInput::SlotPressed { gamepad, slot, alone: true, page: Some(id), sent: None });
        }
        if let Some(Hold { slot, .. }) = scene.hold {
            let button = registry.get(id).and_then(|page| page.get(slot));
            let Some(GameOutput::Action(action)) = button.and_then(|b| b.output(&ship.0.controls))
            else {
                panic!("{}: nothing to hold at {slot}", scene.name)
            };
            // Reported as a press that takes a day, so that it can't come to its end.
            let Press::Confirm { .. } = action.press else {
                panic!("{}: {} takes no hold", scene.name, action.name)
            };
            let hold = Duration::from_secs(24 * 3600);
            let press = Press::Confirm { hold, tap: None, tap_within: None, alone: false };
            let press = telemetry.handle().press(GameAction { press, ..action });
            *pressed = Some(press);
            // A press from the future counts as one from right now, to the letter.
            let at = Instant::now() + SCENE;
            let sent = Some(SentAction { press, action, at });
            input.write(MfdInput::SlotPressed { gamepad, slot, alone: true, page: Some(id), sent });
        }
    }
    if let Some(hold) = scene.hold {
        if hold.let_go && frame == plan.press + 1 {
            input.write(MfdInput::SlotReleased { gamepad, slot: hold.slot });
        }
        if let (Some(outcome), Some(press)) = (hold.outcome, *pressed)
            && frame == plan.held
        {
            results.write(ConfirmResult { press, outcome });
        }
    }
    if frame == plan.shot {
        let there = seen::Seen {
            ship: &ship.0,
            page: *page,
            buttons: seen::buttons(*page, Some(&init), &registry),
            mfd: 1,
            in_use: 2,
            held: &held,
            trade: &trade,
            formats: &formats,
            design_key: false,
            now: seen::in_steps(time.elapsed()),
        };
        classic::same_as(scene.name, &there, &settings, &new::draw(&there, &settings));
        commands.spawn(Screenshot::image(screen.0.clone())).observe(captured);
    }
}

/// Keeps the picture, without the part above what can be seen, and goes on.
fn captured(shot: Trigger<ScreenshotCaptured>, mut stage: ResMut<Stage>) {
    let Some((_, scene)) = stage.scenes.pop_front() else { return };
    let data = shot.0.data.as_ref().expect("the picture comes with its pixels");
    let visible = &data[(HEIGHT - SIZE) * SIZE * 4..];
    let pixels = visible.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
    let _ = stage.sender.send(Shot { name: scene.name, pixels });
    stage.frame = 0;
}
