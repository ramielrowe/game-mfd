use bevy::prelude::*;
use bevy::window::{ExitCondition, WindowPlugin};

use game_mfd::bevy_shell::GameMfdPlugin;

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    // The first MFD window is spawned by `open_windows`
                    // once monitors are enumerated — we don't want an extra primary
                    // window appearing on whatever monitor Bevy defaults to.
                    primary_window: None,
                    exit_condition: ExitCondition::OnAllClosed,
                    ..default()
                }),
        )
        .add_plugins(GameMfdPlugin)
        .run();
}
