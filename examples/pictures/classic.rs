//! The pages of Classic. Those without an `x-` are in the guides.

use game_mfd::classic;

use crate::{Shot, painted};

mod scenes;

use scenes::{Scene, scenes};

pub fn names() -> Vec<&'static str> {
    scenes().iter().map(|scene| scene.name).collect()
}

/// Draws the scenes that `wanted` picks by name.
pub fn shots(wanted: impl Fn(&str) -> bool) -> Vec<Shot> {
    let draw =
        |scene: Scene| painted(scene.name, &classic::draw(&scene.stand.seen(), &scene.settings));
    scenes().into_iter().filter(|scene| wanted(scene.name)).map(draw).collect()
}
