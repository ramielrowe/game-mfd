//! Runs the [`Program`] in Bevy, which has the windows, the clock and the graphics card.
//! Nothing here knows what an MFD does.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::prelude::*;
use bevy::window::{WindowPosition, WindowResolution};
use tracing::{info, warn};

use crate::console;
use crate::design::{self, Designs};
use crate::mfd_window::{MFD_HEIGHT, MFD_WIDTH, Monitor, mfd_screens};
use crate::program::{Go, Program};

mod screen;

use screen::{Canvas, show_pictures};

#[derive(Resource)]
struct Running(Program);

/// Is set when the console window is closed. Bevy only sees to Ctrl+C.
#[derive(Resource, Default)]
struct Stop(Arc<AtomicBool>);

/// The window of the MFD with this number.
#[derive(Component, Debug, Clone, Copy)]
#[require(Canvas)]
pub struct MfdWindow {
    pub index: u32,
}

pub struct GameMfdPlugin;

impl Plugin for GameMfdPlugin {
    fn build(&self, app: &mut App) {
        let designs = Designs::default().kept_in(design::FILES).with_own(design::FOLDERS);
        app.insert_resource(Running(Program::new(designs))).add_systems(Startup, connect);
        add_frame(app);
        // Bevy's handler for Ctrl+C is there by now.
        console::stop_when_closed(app.world().resource::<Stop>().0.clone());
    }
}

/// All that happens in a frame. In this order, so that a picture is on its screen as soon
/// as it is drawn.
fn add_frame(app: &mut App) {
    app.add_systems(Update, (open_windows, run_frame, show_pictures).chain());
    app.init_resource::<Stop>().add_systems(PostUpdate, end_if_asked).add_systems(Last, close);
}

fn end_if_asked(stop: Res<Stop>, mut exit: EventWriter<AppExit>) {
    if stop.0.load(Ordering::Relaxed) {
        exit.write(AppExit::Success);
    }
}

/// Closes the program with the app, whatever ended it: EXIT, Ctrl+C or the last window.
/// Bevy doesn't promise to drop what it holds.
fn close(mut running: ResMut<Running>, mut exits: EventReader<AppExit>) {
    if exits.read().next().is_some() {
        running.0.close();
    }
}

fn connect(mut running: ResMut<Running>) {
    running.0.connect();
}

/// Looks for monitors in each frame until there are any, then opens a window on each one
/// that is an MFD.
fn open_windows(
    mut commands: Commands,
    monitors: Query<&bevy::window::Monitor>,
    mut running: ResMut<Running>,
    mut done: Local<bool>,
) {
    if *done || monitors.is_empty() {
        return;
    }
    *done = true;

    info!("Enumerating {} monitor(s):", monitors.iter().count());
    for monitor in monitors.iter() {
        info!(
            "  monitor name={:?} physical={}x{} position={:?} refresh={:?} scale={}",
            monitor.name,
            monitor.physical_width,
            monitor.physical_height,
            monitor.physical_position,
            monitor.refresh_rate_millihertz,
            monitor.scale_factor,
        );
    }

    let all: Vec<_> = monitors
        .iter()
        .map(|monitor| Monitor {
            name: monitor.name.clone(),
            place: monitor.physical_position.to_array(),
            size: [monitor.physical_width, monitor.physical_height],
            scale: monitor.scale_factor,
        })
        .collect();
    let screens = mfd_screens(&all);
    if screens.is_empty() {
        warn!("No 768x1024 monitors detected, so there are no MFD windows.");
    }
    running.0.add_mfds(screens.len() as u32);
    for (index, monitor) in (1..).zip(screens) {
        // Undecorated windowed mode positioned exactly on the MFD monitor.
        // BorderlessFullscreen produced sizing/positioning conflicts that left
        // the UI off-screen; a precisely-sized windowed window gives us the
        // same visual result with deterministic behaviour.
        let window = Window {
            title: format!("MFD{index}"),
            resolution: WindowResolution::new(MFD_WIDTH as f32, MFD_HEIGHT as f32),
            position: WindowPosition::At(monitor.place.into()),
            decorations: false,
            resizable: false,
            ..default()
        };
        commands.spawn((window, MfdWindow { index }));
        info!("Spawned MFD{index} on monitor {:?}", monitor.name);
    }
}

/// One frame of the program, for the MFDs whose windows are still there.
fn run_frame(
    mut running: ResMut<Running>,
    time: Res<Time<Real>>,
    mut windows: Query<(&MfdWindow, &mut Canvas)>,
    mut exit: EventWriter<AppExit>,
) {
    let program = &mut running.0;
    let open: Vec<u32> = windows.iter().map(|(window, _)| window.index).collect();
    let all: Vec<u32> = program.mfds.iter().map(|mfd| mfd.index).collect();
    for index in all.into_iter().filter(|index| !open.contains(index)) {
        program.remove_mfd(index);
    }
    if program.frame(time.elapsed(), |_| None) == Go::Close {
        exit.write(AppExit::Success);
    }
    for (window, mut canvas) in &mut windows {
        if let Some(mfd) = program.mfds.iter().find(|mfd| mfd.index == window.index)
            && canvas.0 != mfd.picture
        {
            canvas.0 = mfd.picture.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::bench::{button, device, hold_to_close};
    use crate::canvas::paint;
    use crate::design::tests::ALL_READY;
    use crate::f16::{CurrentPage, PageId};
    use crate::f16::formats::Formats;
    use crate::links::{Ends, Links};

    fn monitor(width: u32, height: u32, x: i32) -> bevy::window::Monitor {
        bevy::window::Monitor {
            name: None,
            physical_width: width,
            physical_height: height,
            physical_position: IVec2::new(x, 0),
            refresh_rate_millihertz: None,
            scale_factor: 1.0,
            video_modes: Vec::new(),
        }
    }

    /// The app with two MFDs beside the monitor of the game. Only the threads and the
    /// graphics card are missing.
    fn app() -> (App, Ends) {
        let (links, ends) = Links::loose();
        let mut program = Program::new(Designs::of(ALL_READY));
        program.links = Some(links);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .insert_resource(Running(program));
        add_frame(&mut app);
        // Nothing opens before the monitors are known.
        app.update();
        assert!(windows(&mut app).is_empty());
        for monitor in [monitor(2560, 1440, 0), monitor(768, 1024, 2560), monitor(768, 1024, -768)] {
            app.world_mut().spawn(monitor);
        }
        app.update();
        (app, ends)
    }

    fn windows(app: &mut App) -> Vec<(Entity, String, WindowPosition, Vec2)> {
        let mut windows = app.world_mut().query::<(Entity, &Window)>();
        let of = |(entity, window): (Entity, &Window)| {
            (entity, window.title.clone(), window.position, window.size())
        };
        windows.iter(app.world()).map(of).collect()
    }

    fn program(app: &mut App) -> &mut Program {
        &mut app.world_mut().resource_mut::<Running>().into_inner().0
    }

    /// The pixels that are on the screens.
    fn on_screen(app: &mut App) -> Vec<Vec<u8>> {
        let mut nodes = app.world_mut().query::<&ImageNode>();
        let images = app.world().resource::<Assets<Image>>();
        let pixels = |node: &ImageNode| images.get(&node.image).unwrap().data.clone().unwrap();
        nodes.iter(app.world()).map(pixels).collect()
    }

    /// The pixels of what the program has drawn.
    fn painted(app: &mut App) -> Vec<Vec<u8>> {
        program(app).mfds.iter().map(|mfd| paint(&mfd.picture, 1.0).data().to_vec()).collect()
    }

    #[test]
    fn each_mfd_has_a_window_on_its_monitor() {
        let (mut app, _ends) = app();
        for _ in 0..2 {
            let windows = windows(&mut app);
            let size = Vec2::new(768.0, 1024.0);
            let at = |x| WindowPosition::At(IVec2::new(x, 0));
            let all: Vec<_> = windows.into_iter().map(|(_, title, at, size)| (title, at, size)).collect();
            assert_eq!(all, [("MFD1".into(), at(2560), size), ("MFD2".into(), at(-768), size)]);
            // There are two, not one for each monitor. The row at the bottom depends on it.
            let rows: Vec<_> = program(&mut app).mfds.iter().map(|mfd| mfd.formats).collect();
            assert_eq!(rows, [1, 2].map(|index| Formats::at_start(index, 2)));
            app.update();
        }
        let mut windows = app.world_mut().query::<&Window>();
        assert!(windows.iter(app.world()).all(|window| !window.decorations && !window.resizable));
    }

    #[test]
    fn what_the_program_draws_is_on_the_screens_in_the_same_frame() {
        let (mut app, _ends) = app();
        let mut last = on_screen(&mut app);
        assert_eq!(last, painted(&mut app), "the start screens");
        for (design, page) in ALL_READY.iter().flat_map(|design| {
            [PageId::SYS, design.home()].map(|page| (*design, page))
        }) {
            program(&mut app).design = design;
            program(&mut app).mfds[1].page = CurrentPage::Registered(page);
            app.update();
            let now = on_screen(&mut app);
            assert_eq!(now.len(), 2);
            assert!(now == painted(&mut app), "{design:?} {page:?}");
            assert!(now[1] != last[1], "{design:?} {page:?}");
            last = now;
        }
    }

    /// Painting takes much longer than all the rest of a frame.
    #[test]
    fn a_picture_that_stays_the_same_is_not_painted_again() {
        #[derive(Resource, Default)]
        struct New(usize);
        let count = |canvases: Query<(), Changed<Canvas>>, mut new: ResMut<New>| {
            new.0 += canvases.iter().count();
        };
        let (mut app, _ends) = app();
        app.init_resource::<New>().add_systems(Last, count);
        app.update();
        app.world_mut().resource_mut::<New>().0 = 0;
        app.update();
        app.update();
        assert_eq!(app.world().resource::<New>().0, 0);
        program(&mut app).mfds[0].page = CurrentPage::Registered(PageId::SYS);
        app.update();
        app.update();
        assert_eq!(app.world().resource::<New>().0, 1);
    }

    #[test]
    fn a_closed_window_takes_its_mfd_along() {
        let (mut app, _ends) = app();
        let (first, ..) = windows(&mut app)[0];
        app.world_mut().despawn(first);
        app.update();
        let left: Vec<_> = program(&mut app).mfds.iter().map(|mfd| mfd.index).collect();
        assert_eq!(left, [2]);
        assert!(app.should_exit().is_none());
    }

    /// Whatever ends the app, the threads end with it. Bevy says so after the last window too.
    #[test]
    fn the_program_closes_with_the_app() {
        let (mut app, _ends) = app();
        app.update();
        assert!(program(&mut app).links.is_some());
        app.world_mut().send_event(AppExit::from_code(130));
        app.update();
        assert!(program(&mut app).links.is_none());
        // Another frame does no harm.
        app.update();
    }

    #[test]
    fn closing_the_console_ends_the_app() {
        let (mut app, _ends) = app();
        app.update();
        assert!(app.should_exit().is_none());
        app.world().resource::<Stop>().0.store(true, Ordering::Relaxed);
        app.update();
        assert_eq!(app.should_exit(), Some(AppExit::Success));
        assert!(program(&mut app).links.is_none());
    }

    /// A hold needs the time to go on.
    #[test]
    fn the_program_gets_the_time() {
        let (mut app, ends) = app();
        hold_to_close(program(&mut app), &ends);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(25)));
        let closes = (0..200).find(|_| {
            app.update();
            app.should_exit().is_some()
        });
        assert!((50..80).contains(&closes.unwrap()), "{closes:?}");
    }

    #[test]
    fn the_exit_button_ends_the_app() {
        let (mut app, ends) = app();
        let device = device("p");
        program(&mut app).panels.add(device.clone());
        for pressed in [true, false] {
            assert!(app.should_exit().is_none());
            ends.presses.send(button(device.clone(), 9, pressed)).unwrap();
            app.update();
        }
        assert_eq!(app.should_exit(), Some(AppExit::Success));
        assert!(program(&mut app).links.is_none(), "in the same frame");
    }
}
