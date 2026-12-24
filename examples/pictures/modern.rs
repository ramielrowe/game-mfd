//! The pages of Modern. A scene has the name of the picture that it is compared with.

use std::time::Duration;

use game_mfd::actions;
use game_mfd::f16::PageId;
use game_mfd::f16::star_citizen as sc;
use game_mfd::modern::{self, Light};
use game_mfd::ship::SeatMode::{self, Flight, Guns};

use crate::stand::Stand;
use crate::{Shot, painted};

struct Scene {
    name: &'static str,
    stand: Stand,
    light: Light,
}

/// Every picture.
#[rustfmt::skip]
fn scenes() -> Vec<Scene> {
    let on = |name, page, mode: SeatMode| Scene { name, stand: Stand::new(page, mode), light: Light::default() };
    vec![
        on("a-Start", PageId::INIT, Flight),
        on("a-Sys", PageId::SYS, Flight),
        on("a-NavStd", sc::PG_NAV_OPS, Flight),
        Scene { light: Light::Night, ..on("a-NavNight", sc::PG_NAV_OPS, Flight) },
        on("a-Wpn", sc::PG_WEAPON_OPS, Guns),
        Scene {
            stand: Stand::new(sc::PG_SHIP_OPS, Flight).hold(4, actions::SELF_DESTRUCT, Duration::from_millis(480)),
            ..on("a-Ship", sc::PG_SHIP_OPS, Flight)
        },
    ]
}

pub fn names() -> Vec<&'static str> {
    scenes().iter().map(|scene| scene.name).collect()
}

/// Draws the scenes that `wanted` picks by name.
pub fn shots(wanted: impl Fn(&str) -> bool) -> Vec<Shot> {
    let draw = |scene: Scene| painted(scene.name, &modern::draw(&scene.stand.seen(), scene.light));
    scenes().into_iter().filter(|scene| wanted(scene.name)).map(draw).collect()
}
