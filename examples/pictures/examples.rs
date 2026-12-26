//! The designs in `scripts/examples`, for the guide on how to make one, and the page of the app
//! itself. They need the feature `lua`: without it there are none.

use game_mfd::classic::{self, settings::MfdSettings};
use game_mfd::design::Design;
use game_mfd::f16::PageId;
use game_mfd::futuristic::{self, State, pages::*};
use game_mfd::scripts::{Kept, Scripts, Which};
use game_mfd::seen::Seen;
use game_mfd::ship::SeatMode;

use crate::stand::Stand;
use crate::{Shot, painted};

struct Scene {
    name: &'static str,
    /// The folder of the design.
    design: &'static str,
    stand: Stand,
    keeps: &'static [(&'static str, &'static str)],
}

fn scenes() -> Vec<Scene> {
    let scene = |name, design, page| {
        let stand = Stand::new(page, SeatMode::Flight);
        Scene { name, design, stand, keeps: &[] }
    };
    vec![
        scene("star-map", "star_map", TRADE),
        scene("other-colors", "other_colors", FLY),
        Scene { keeps: &[("sort", "name")], ..scene("sorted-trade", "sorted_trade", TRADE) },
        scene("first-design", "first_design", PageId("own flying")),
        scene("first-design-fuel", "first_design", PageId("own fuel")),
        scene("app-page", "first_design", PageId::APP),
    ]
}

pub fn names() -> Vec<&'static str> {
    scenes().iter().map(|scene| scene.name).collect()
}

pub fn shots(wanted: impl Fn(&str) -> bool) -> Vec<Shot> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/examples");
    let mut scripts = Scripts::from_env(&[folder.into()], None);
    let mut shots = Vec::new();
    for Scene { name, design, mut stand, keeps } in scenes().into_iter().filter(|scene| wanted(scene.name)) {
        let Some(own) = scripts.own().iter().find(|own| own.folder == design) else {
            eprintln!("{name}: there is no design {design}. Is the feature `lua` on?");
            continue;
        };
        let place = own.place;
        assert_eq!(own.looks, Design::Futuristic, "{design}");
        let keeps = keeps.iter().map(|(name, value)| (name.to_string(), Kept::Text(value.to_string())));
        stand.memory.of(Which::Own(place)).keep(keeps.collect());
        scripts.put_on(Some(place));
        let seen = Seen { scripts: &scripts, design: Design::Futuristic, ..stand.seen() };
        let picture = match Design::Futuristic.on(stand.page) {
            Design::Classic => classic::draw(&seen, &MfdSettings::default()),
            _ => futuristic::draw(&seen, &State::default()),
        };
        assert_eq!(scripts.wrongs(Design::Futuristic), [""; 0], "{name}");
        shots.push(painted(name, &picture));
    }
    shots
}
