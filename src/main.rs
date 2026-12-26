use std::process::ExitCode;

use bevy::prelude::*;
use bevy::window::{ExitCondition, WindowPlugin};

use game_mfd::bevy_shell::GameMfdPlugin;
use game_mfd::guard;

fn main() -> ExitCode {
    if let Some(end) = game_mfd::scripts::command(std::env::args().skip(1)) {
        return end;
    }
    let Some(_guard) = guard::only_one() else { return ExitCode::FAILURE };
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
    ExitCode::SUCCESS
}
