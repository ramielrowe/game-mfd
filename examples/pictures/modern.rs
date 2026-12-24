//! The pages of Modern. A scene has the name of the picture that it is compared with.

use game_mfd::modern;

use crate::{Shot, painted};

mod scenes;

use scenes::{Scene, scenes};

pub fn names() -> Vec<&'static str> {
    scenes().iter().map(|scene| scene.name).collect()
}

/// Draws the scenes that `wanted` picks by name.
pub fn shots(wanted: impl Fn(&str) -> bool) -> Vec<Shot> {
    let draw = |scene: Scene| painted(scene.name, &modern::draw(&scene.stand.seen(), scene.light));
    scenes().into_iter().filter(|scene| wanted(scene.name)).map(draw).collect()
}
