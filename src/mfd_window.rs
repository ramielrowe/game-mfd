//! Detects WinWing MFD displays (768x1024 monitors) and spawns one Bevy window
//! per MFD, fullscreen on that monitor.

use bevy::prelude::*;
use tracing::{info, warn};
use bevy::window::{Monitor, WindowPosition, WindowResolution};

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
    monitors: Query<&Monitor>,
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

    let is_mfd = |monitor: &Monitor| {
        monitor.physical_width == MFD_WIDTH && monitor.physical_height == MFD_HEIGHT
    };
    let count = monitors.iter().filter(|monitor| is_mfd(monitor)).count() as u32;
    let mut index = 0u32;
    for monitor in monitors.iter().filter(|monitor| is_mfd(monitor)) {
        index += 1;

        // Undecorated windowed mode positioned exactly on the MFD monitor.
        // BorderlessFullscreen produced sizing/positioning conflicts that left
        // the UI off-screen; a precisely-sized windowed window gives us the
        // same visual result with deterministic behaviour.
        let window = Window {
            title: format!("MFD{index}"),
            resolution: WindowResolution::new(MFD_WIDTH as f32, MFD_HEIGHT as f32),
            position: WindowPosition::At(IVec2::new(
                monitor.physical_position.x,
                monitor.physical_position.y,
            )),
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
