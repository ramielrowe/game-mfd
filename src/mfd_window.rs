//! Detects WinWing MFD displays (768x1024 monitors) and spawns one Bevy window
//! per MFD, fullscreen on that monitor.

use bevy::prelude::*;
use tracing::{info, warn};
use bevy::window::{WindowPosition, WindowResolution};

use crate::buttons::ButtonKind;
use crate::canvas::Canvas;
use crate::classic::settings::MfdSettings;
use crate::f16::{CurrentPage, InitPage, Page};
use crate::f16::formats::Formats;
use crate::input::Held;
use crate::trade::Trade;
use crate::{futuristic, modern};

const MFD_WIDTH: u32 = 768;
const MFD_HEIGHT: u32 = 1024;

/// A monitor, whichever way it was found.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub name: Option<String>,
    /// Its top left corner on the desktop, in pixels.
    pub place: [i32; 2],
    /// Width and height in pixels.
    pub size: [u32; 2],
    pub scale: f64,
}

/// The monitors that are MFDs, in the order of their numbers.
///
/// With the feature `rehearsal`, `GAME_MFD_SCREENS=<n>` takes the first monitor for `n`
/// MFDs beside each other.
pub fn mfd_screens(all: &[Monitor]) -> Vec<Monitor> {
    #[cfg(feature = "rehearsal")]
    if let Ok(count) = std::env::var("GAME_MFD_SCREENS") {
        let count = count.parse().expect("GAME_MFD_SCREENS is a number");
        return all.first().map_or(Vec::new(), |first| split(first, count));
    }
    let is_mfd = |monitor: &&Monitor| monitor.size == [MFD_WIDTH, MFD_HEIGHT];
    all.iter().filter(is_mfd).cloned().collect()
}

/// `count` MFDs beside each other on this monitor.
#[cfg(any(test, feature = "rehearsal"))]
fn split(monitor: &Monitor, count: u32) -> Vec<Monitor> {
    let [x, y] = monitor.place;
    let part = |i| Monitor {
        place: [x + (i * MFD_WIDTH) as i32, y],
        size: [MFD_WIDTH, MFD_HEIGHT],
        ..monitor.clone()
    };
    (0..count).map(part).collect()
}

/// Marker placed on the MFD window entity itself. It brings along what each MFD
/// keeps for itself, for whichever design is on.
#[derive(Component, Debug, Clone, Copy)]
#[require(Held, Trade, Formats, MfdSettings, Canvas, modern::Light, futuristic::State)]
pub struct MfdWindow {
    pub index: u32,
}

/// Set once we've spawned windows for the detected MFDs, so the discovery
/// system only runs once.
#[derive(Resource, Default)]
pub struct MfdsSpawned(pub bool);

/// Polls for monitors each frame until MFD-sized monitors are detected, then
/// spawns one Bevy window per MFD and flags itself complete.
pub fn discover_and_spawn_mfds(
    mut commands: Commands,
    monitors: Query<&bevy::window::Monitor>,
    mut spawned: ResMut<MfdsSpawned>,
) {
    if spawned.0 {
        return;
    }
    if monitors.is_empty() {
        return;
    }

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
    let count = screens.len() as u32;
    let mut index = 0u32;
    for monitor in screens {
        index += 1;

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

        let init_page = init_page_for(index);

        commands.spawn((
            window,
            MfdWindow { index },
            CurrentPage::Init,
            InitPage(init_page),
            Formats::at_start(index, count),
        ));

        info!("Spawned MFD{index} on monitor {:?}", monitor.name);
    }

    if index == 0 {
        warn!("No 768x1024 monitors detected — no MFD windows spawned.");
    }
    spawned.0 = true;
}

/// The slot that claims a panel for MFD number `index`.
/// Mirrors `mfd.MFD.__init__` which placed the config button at `SIDE_BUTTONS[-screen_id]`
/// (i.e. the right side, working upward as screen_id increases).
pub fn claim_slot(index: u32) -> u8 {
    // -1 -> slot 19, -2 -> slot 18, etc. We use slot 19 for MFD1, 18 for MFD2…
    (20 - index as i32).clamp(0, 19) as u8
}

/// Build the per-window init page: an MFD-config button labelled "MFDn" and an EXIT.
pub fn init_page_for(index: u32) -> Page {
    Page::new()
        .with(claim_slot(index), ButtonKind::MfdConfig { label: format!("MFD{index}") })
        .with(9, ButtonKind::Exit { label: "EXIT".into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(name: &str, place: [i32; 2], size: [u32; 2]) -> Monitor {
        Monitor { name: Some(name.into()), place, size, scale: 1.25 }
    }

    #[test]
    fn only_monitors_of_the_right_size_are_mfds_and_they_keep_their_order() {
        let size = [768, 1024];
        let right = monitor("right", [2560, 0], size);
        let left = monitor("left", [-768, 40], size);
        let game = monitor("game", [0, 0], [2560, 1440]);
        let turned = monitor("turned", [0, 1440], [1024, 768]);
        let all = [right.clone(), game.clone(), left.clone(), turned];
        assert_eq!(mfd_screens(&all), [right, left]);
        assert_eq!(mfd_screens(&[game]), []);
        assert_eq!(mfd_screens(&[]), []);
    }

    #[test]
    fn one_monitor_can_stand_in_for_several_mfds() {
        let parts = split(&monitor("all", [100, 20], [2560, 1440]), 3);
        let places = [[100, 20], [868, 20], [1636, 20]];
        assert_eq!(parts, places.map(|place| monitor("all", place, [768, 1024])));
    }
}
