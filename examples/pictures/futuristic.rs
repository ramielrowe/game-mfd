//! The pages of Futuristic. A scene has the name of the picture that it is compared
//! with.

use std::time::Duration;

use game_mfd::f16::PageId;
use game_mfd::futuristic::pages::*;
use game_mfd::futuristic::{self, Look, State};
use game_mfd::ship::SeatMode::{self, Flight, Guns};

use crate::stand::Stand;
use crate::{Shot, painted};

struct Scene {
    name: &'static str,
    stand: Stand,
    state: State,
}

/// Every picture.
#[rustfmt::skip]
fn scenes() -> Vec<Scene> {
    let on = |name, page, mode: SeatMode| Scene { name, stand: Stand::new(page, mode), state: State::default() };
    let day = || State { look: Look::Day, ..State::default() };
    vec![
        on("b-Start", PageId::INIT, Flight),
        on("b-AllPages", ALL_PAGES, Flight),
        on("b-Fly", FLY, Flight),
        Scene { state: day(), ..on("b-FlyDay", FLY, Flight) },
        on("b-Fight", FIGHT, Guns),
        Scene {
            stand: Stand::new(ALL_PAGES, Flight).hold_to_close(4, Duration::from_millis(700)),
            ..on("b-HoldClose", ALL_PAGES, Flight)
        },
    ]
}

pub fn names() -> Vec<&'static str> {
    scenes().iter().map(|scene| scene.name).collect()
}

/// Draws the scenes that `wanted` picks by name.
pub fn shots(wanted: impl Fn(&str) -> bool) -> Vec<Shot> {
    let draw = |scene: Scene| {
        painted(scene.name, &futuristic::draw(&scene.stand.seen(), &scene.state))
    };
    scenes().into_iter().filter(|scene| wanted(scene.name)).map(draw).collect()
}
