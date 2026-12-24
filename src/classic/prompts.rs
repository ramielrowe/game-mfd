//! What the screen says while a button is held whose action needs a long press.

use crate::input::Holding;

/// What takes over the screen while a [`Press::Confirm`](crate::buttons::Press)
/// button is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prompt {
    /// The F-16 page this stands in for, e.g. `E-J`.
    pub heading: &'static str,
    /// What will happen.
    pub title: &'static str,
    /// What letting go early does.
    pub let_go: &'static str,
}

/// The words for a hold.
pub fn words(what: Holding) -> Prompt {
    match what {
        Holding::Game { action, .. } => prompt(action),
        Holding::CloseApp => Prompt { heading: "HOLD", title: "CLOSE APP", let_go: "CANCEL" },
    }
}

/// The words for a hold that sends this action.
pub fn prompt(action: &'static str) -> Prompt {
    let (heading, title, let_go) = match action {
        "v_eject" => ("HOLD", "EJECT", "CANCEL"),
        "v_self_destruct" => ("E-J", "SELF DESTRUCT", "CANCEL"),
        "v_emergency_exit" => ("HOLD", "SHIP SEAT EXIT", "CANCEL"),
        "v_jettison_volatile_cargo" => ("S-J", "VOLATILE CARGO", "CANCEL"),
        "v_power_set_off" => ("HOLD", "ALL POWER OFF", "TURN ALL ON"),
        "v_power_set_shields_off" => ("HOLD", "SHIELD POWER OFF", "TURN ON"),
        "v_power_set_thrusters_off" => ("HOLD", "ENGINE POWER OFF", "TURN ON"),
        "v_power_set_weapons_off" => ("HOLD", "WEAPON POWER OFF", "TURN ON"),
        // No button is without words (see the test), but the player has to know.
        other => ("HOLD", other, "CANCEL"),
    };
    Prompt { heading, title, let_go }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buttons::{GameOutput, Press};
    use crate::f16::{PageRegistry, star_citizen::register};
    use crate::ship::{Controls, SeatMode};

    #[test]
    fn every_hold_has_words_that_fit_what_letting_go_does() {
        let mut registry = PageRegistry::default();
        register(&mut registry);
        let modes = [None, Some(SeatMode::Mining), Some(SeatMode::Salvage)];
        let mut found = std::collections::BTreeSet::new();
        for seat_mode in modes {
            let controls = Controls { seat_mode, ..Default::default() };
            for button in registry.pages_mut().flat_map(|page| page.buttons.values()) {
                let Some(GameOutput::Action(action)) = button.output(&controls) else { continue };
                let Press::Confirm { tap, .. } = action.press else { continue };
                let words = prompt(action.name);
                assert_ne!(words.title, action.name, "no words");
                assert_eq!(words.let_go == "CANCEL", tap.is_none(), "{}", action.name);
                found.insert(action.name);
            }
        }
        assert_eq!(found.len(), 8, "{found:?}");
    }
}
