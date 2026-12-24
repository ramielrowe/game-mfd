//! On foot: am I all right? You are the disc, without a ship round you.

use crate::actions;
use crate::limits::{self, Level};
use crate::seen::Seen;

use super::format;
use super::keys::{Key, Keys};
use super::look::*;
use super::pen::{Pen, fit, words};
use super::solids::{self, InDisc, tank};

pub fn keys(keys: &mut Keys) {
    keys.put(19, Key::once("mobiGlas").sends(actions::MOBIGLAS));
    keys.put(18, Key::once("Inventory").sends(actions::INVENTORY));
    keys.put(17, Key::once("Star map").sends(actions::STAR_MAP));
    keys.put(15, Key::once("Respawn").vjoy(actions::VBUTTON_RESPAWN));

    keys.put(0, Key::once("Flashlight").sends(actions::FLASHLIGHT));
    keys.put(1, Key::once("Wipe\nvisor").sends(actions::WIPE_VISOR));
    keys.put(2, Key::once("Inner\nthoughts").vjoy(actions::VBUTTON_PIT_MENU));
    keys.put(3, Key::once("Helmet").sends(actions::HELMET));
    keys.put(4, Key::once("Get up").vjoy(actions::VBUTTON_PLAYER_EXIT_SEAT));

    keys.put(14, Key::once("Head\ntracking").sends(actions::HEAD_TRACKING));
    keys.put(13, Key::once("Center\nhead").sends(actions::HEAD_TRACKING_RESET));
    keys.put(12, Key::once("Fire\nmode").vjoy(actions::VBUTTON_GUN_MODE));
}

pub fn middle(pen: &mut Pen, seen: &Seen) {
    let l = pen.l;
    let readouts = &seen.ship.readouts;
    let player = readouts.player.as_ref();
    let known = player.is_some_and(|p| {
        let vitals = [p.health, p.oxygen, p.food, p.water];
        vitals.iter().any(Option::is_some)
            || p.breathable.is_some()
            || p.crime_stat.is_some()
            || p.place.is_some()
    });
    if !known && readouts.contract.is_none() {
        return solids::no_data(pen);
    }

    if let Some(p) = player {
        let at = (CENTRE, 206.0);
        if let Some(health) = p.health {
            let level = limits::level(health, &limits::VITAL);
            solids::health(pen, at, health);
            let on = if level == Level::Critical { l.on_bad } else { l.on_ink };
            let (name, kind, name_on) = match level {
                Level::Fine => ("Health", LABEL, on),
                Level::Low => ("Health low", LABEL.strong(), l.on_warn),
                Level::Critical => ("Health low", LABEL.strong(), on),
            };
            if level == Level::Low {
                pen.block([at.0 - 62.0, at.1 + 44.0, 124.0, 29.0], 7.0, l.warn);
            }
            let named = words(0.0, 0.0, name, kind, name_on);
            InDisc { figure: &health.to_string(), name, on }.named(pen, at, named);
        }
        let tanks = [
            ("Oxygen", p.oxygen, &limits::VITAL),
            ("Food", p.food, &limits::SUPPLY),
            ("Water", p.water, &limits::SUPPLY),
        ];
        for ((name, percent, limits), x) in tanks.into_iter().zip(COLUMNS) {
            let level = percent.map_or(Level::Fine, |percent| limits::level(percent, limits));
            tank(pen, x, 330.0, name, percent, level);
        }

        // Where you are: three facts. What the game doesn't say leaves its place empty.
        let air = p.breathable.map(|safe| if safe { "Safe" } else { "Not safe" }.to_string());
        let weapons = p.place.as_ref();
        let weapons = weapons.map(|at| if at.armistice { "Banned" } else { "Allowed" }.to_string());
        let crime = p.crime_stat.map(|crime| crime.to_string());
        let facts = [("Air", air), ("Weapons", weapons), ("Crime", crime)];
        for ((name, fact), x) in facts.into_iter().zip(COLUMNS) {
            let Some(fact) = fact else { continue };
            pen.put(words(x, 424.0, fact, SAY, l.ink).center());
            pen.put(words(x, 455.0, name, SMALL, l.quiet).center());
        }
    }

    // And what you are doing, each name over what it is.
    let mut line = |y, text: &str, name| {
        pen.put(words(CENTRE, y, fit(text, 408.0, SAY), SAY, l.ink).center());
        pen.put(words(CENTRE, y + 31.0, name, SMALL, l.quiet).center().steady());
    };
    if let Some(place) = player.and_then(|p| p.place.as_ref()) {
        let law = match place.law.as_deref() {
            None => "None",
            Some("") => "Not known",
            Some(law) => law,
        };
        line(506.0, law, "Law".to_string());
    }
    if let Some(contract) = &readouts.contract {
        let left = contract.seconds_left.map(|left| format!(", {} left", format::time(left)));
        line(588.0, &contract.title, format!("Contract{}", left.unwrap_or_default()));
    }
}
