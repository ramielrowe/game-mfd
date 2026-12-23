//! The pages that control the game.
//!
//! Most buttons trigger a named game action through the telemetry API
//! ([`crate::telemetry`]). The API has no action for the rest, so those drive a
//! `VBUTTON_*` virtual joystick button, which the player binds in the game.

use std::time::Duration;

use super::*;
use crate::buttons::{GameAction, Indicator, Press, Prompt};

// vJoy button ids for the controls the telemetry API can't trigger. Numbers
// match `star_citizen/const.py` and the player's in-game keybinds, so the gaps
// left by buttons that moved to the API are deliberate.
pub const VBUTTON_ENGINE_MAX: u32 = 49;
pub const VBUTTON_SHIELDS_MAX: u32 = 52;
pub const VBUTTON_WEAPONS_MAX: u32 = 55;
pub const VBUTTON_POWER_RESET: u32 = 57;
pub const VBUTTON_EXIT_SEAT: u32 = 68;
pub const VBUTTON_RESPAWN: u32 = 75;
pub const VBUTTON_PLAYER_EXIT_SEAT: u32 = 76;
pub const VBUTTON_PIT_MENU: u32 = 82;
pub const VBUTTON_TGT_CYCLE_ALL_FORWARD: u32 = 86;
pub const VBUTTON_TGT_CYCLE_ALL_BACK: u32 = 87;
pub const VBUTTON_TGT_CYCLE_ALL_RESET: u32 = 88;
pub const VBUTTON_GUN_MODE: u32 = 95;

fn vjoy(label: &str, vbutton: u32) -> ButtonKind {
    ButtonKind::VJoy { label: label.into(), vbutton, selected: false }
}

/// How long a button that can't be undone must be held.
const CONFIRM_HOLD: Duration = Duration::from_millis(1500);

fn game_action(label: &str, action: GameAction, indicator: Option<Indicator>) -> ButtonKind {
    ButtonKind::GameAction {
        label: label.into(),
        action,
        selected: false,
        indicator,
        lit: false,
    }
}

/// A button that triggers the game action `name` when pressed.
fn action(label: &str, name: &'static str) -> ButtonKind {
    game_action(label, GameAction::tap(name), None)
}

/// An [`action`] that needs a long press, for actions that can't be undone.
fn guarded_action(label: &'static str, name: &'static str) -> ButtonKind {
    let prompt = Prompt { heading: "HOLD", title: label, let_go: "CANCEL" };
    let press = Press::Confirm { hold: CONFIRM_HOLD, prompt, tap: None };
    game_action(label, GameAction { name, press }, None)
}

/// An [`action`] that lights up while the ship is in the `indicator` state.
fn indicator_action(label: &str, name: &'static str, indicator: Indicator) -> ButtonKind {
    game_action(label, GameAction::tap(name), Some(indicator))
}

/// `NavOpsPage` — flight / navigation controls.
pub(super) fn nav_page() -> Page {
    Page::new()
        .with(0, action("LDG GEAR", "v_toggle_landing_system"))
        .with(1, action("WING CFG", "v_transform_cycle"))
        .with(3, action("HAIL", "v_target_hail"))
        .with(4, action("ATC", "v_atc_request"))
        .with(5, vjoy("SHIP SEAT", VBUTTON_EXIT_SEAT))
        .with(7, page_select("BACK", PG_ROOT))
        .with(9, action("RDY", "v_flightready"))
        .with(11, action("GRAV COMP", "v_ifcs_gravity_compensation_toggle"))
        .with(12, action("G SAFE", "v_ifcs_toggle_gforce_safety"))
        .with(13, action("ESP", "v_ifcs_toggle_esp"))
        .with(14, action("LIGHTS", "v_lights"))
        .with(15, action("MAP", "v_starmap"))
        .with(16, action("QT", "v_set_quantum_mode"))
        .with(18, action("QD ENG", "v_toggle_qdrive_engagement"))
        .with(19, action("VTOL", "v_vtol_toggle"))
}

/// `HullOpsPage` — doors, locks, self-destruct.
pub(super) fn hull_page() -> Page {
    Page::new()
        .with(0, action("LDG GEAR", "v_toggle_landing_system"))
        .with(1, action("WING CFG", "v_transform_cycle"))
        .with(3, action("DOORS OPEN", "v_open_all_doors"))
        .with(4, action("DOORS CLOSE", "v_close_all_doors"))
        .with(5, action("LOCK", "v_lock_all_doors"))
        .with(6, action("UNLOCK", "v_unlock_all_doors"))
        .with(7, page_select("BACK", PG_ROOT))
        .with(10, guarded_action("SELF DESTRUCT", "v_self_destruct"))
        .with(14, action("LIGHTS", "v_lights"))
        .with(15, action("MAP", "v_starmap"))
        .with(19, action("VTOL", "v_vtol_toggle"))
}

/// `PowerOpsPage` — engine / shield / weapon power triage.
pub(super) fn power_page() -> Page {
    Page::new()
        .with(0, action("ENGINE ON", "v_power_set_thrusters_on"))
        .with(1, vjoy("ENGINE MAX", VBUTTON_ENGINE_MAX))
        .with(2, action("ENGINE OFF", "v_power_set_thrusters_off"))
        .with(5, action("ALL", "v_power_toggle"))
        .with(6, action("ON", "v_power_set_on"))
        .with(7, page_select("BACK", PG_ROOT))
        .with(8, action("OFF", "v_power_set_off"))
        .with(9, action("RDY", "v_flightready"))
        .with(12, action("SHIELD OFF", "v_power_set_shields_off"))
        .with(13, vjoy("SHIELD MAX", VBUTTON_SHIELDS_MAX))
        .with(14, action("SHIELD ON", "v_power_set_shields_on"))
        .with(16, action("WPN OFF", "v_power_set_weapons_off"))
        .with(17, vjoy("WPN MAX", VBUTTON_WEAPONS_MAX))
        .with(18, action("WPN ON", "v_power_set_weapons_on"))
        .with(19, vjoy("RST", VBUTTON_POWER_RESET))
}

/// `UtilOpsPage` — mining / salvage, with the ore-price table down the centre.
/// GAIN up/down page the table via the pre-bound `ScrollTable` actions.
pub(super) fn util_page() -> Page {
    Page::new()
        .with(0, action("HEAD", "v_toggle_mining_laser_type"))
        .with(1, action("MOD1", "v_mining_use_consumable1"))
        .with(2, action("MOD2", "v_mining_use_consumable2"))
        .with(3, action("MOD3", "v_mining_use_consumable3"))
        .with(5, guarded_action("JETT", "v_jettison_volatile_cargo"))
        .with(6, action("LIGHTS", "v_lights"))
        .with(7, page_select("BACK", PG_ROOT))
        .with(8, action("LEFT", "v_salvage_focus_left"))
        .with(9, action("RIGHT", "v_salvage_focus_right"))
        .with(10, action("R MOD", "v_salvage_cycle_modifiers_right"))
        .with(11, action("L MOD", "v_salvage_cycle_modifiers_left"))
        .with(12, action("DISINTEGRATE", "v_salvage_focus_disintegrate"))
        .with(13, action("FRACTURE", "v_salvage_focus_fracture"))
        .with(14, action("FOCUS", "v_salvage_cycle_modifiers_focused"))
        .with(15, action("STRUCT", "v_salvage_cycle_modifiers_structural"))
        .with(16, action("SALVAGE", "v_set_salvage_mode"))
        .with(19, action("MINING", "v_set_mining_mode"))
        .with_table(ore_table())
        .with_gain(ButtonAction::ScrollTable(-1), ButtonAction::ScrollTable(1))
}

/// `PlayerOpsPage` — on-foot / character controls.
pub(super) fn player_page() -> Page {
    Page::new()
        .with(0, action("HEADTRACKING", "headtrack_enabled"))
        .with(1, action("HEAD RESET", "headtrack_recenter_device"))
        .with(2, action("HELMET", "toggleEquipHelmet"))
        .with(3, action("LIGHT", "toggle_flashlight"))
        .with(4, vjoy("GUN MODE", VBUTTON_GUN_MODE))
        .with(5, vjoy("PLAY SEAT", VBUTTON_PLAYER_EXIT_SEAT))
        .with(7, page_select("BACK", PG_ROOT))
        .with(9, vjoy("PIT", VBUTTON_PIT_MENU))
        .with(15, vjoy("RESPAWN", VBUTTON_RESPAWN))
        .with(17, action("INV", "pc_pit_inventory"))
        .with(19, action("MAP", "v_starmap"))
}

/// `WeaponOpsPage` — targeting / gimbal / PIP controls.
pub(super) fn weapon_page() -> Page {
    Page::new()
        .with(0, vjoy("TGT ALL +", VBUTTON_TGT_CYCLE_ALL_FORWARD))
        .with(1, vjoy("TGT ALL -", VBUTTON_TGT_CYCLE_ALL_BACK))
        .with(2, vjoy("TGT ALL RST", VBUTTON_TGT_CYCLE_ALL_RESET))
        .with(3, action("COMBO", "v_weapon_pip_combination_type_toggle"))
        .with(4, action("PRECISION", "v_weapon_pip_prec_line_toggle"))
        .with(7, page_select("BACK", PG_ROOT))
        .with(10, action("LEAD", "v_weapon_pip_set_lead"))
        .with(11, action("LAG", "v_weapon_pip_set_lag"))
        // The API knows only locked and unlocked gimbals, so the old MANUAL and
        // AUTO are one button. Whichever state the ship is in is lit.
        .with(
            13,
            indicator_action(
                "GIMBAL FIXED",
                "v_weapon_gimbals_state_set_locked",
                Indicator::GimbalsLocked,
            ),
        )
        .with(
            14,
            indicator_action(
                "GIMBAL FREE",
                "v_weapon_gimbals_state_set_unlocked",
                Indicator::GimbalsFree,
            ),
        )
}

/// Every vJoy button in one place, so they can be bound one after another in the
/// game's keybinding menu. Labels start with the vJoy button number, which is
/// how the game names the input. API buttons need no binding, so aren't here.
pub(super) fn binds_page() -> Page {
    fn bind(name: &str, vbutton: u32) -> ButtonKind {
        vjoy(&format!("{vbutton} {name}"), vbutton)
    }
    Page::new()
        // Left: power.
        .with(0, bind("ENG MAX", VBUTTON_ENGINE_MAX))
        .with(1, bind("SHLD MAX", VBUTTON_SHIELDS_MAX))
        .with(2, bind("WPN MAX", VBUTTON_WEAPONS_MAX))
        .with(3, bind("PWR RST", VBUTTON_POWER_RESET))
        .with(7, page_select("BACK", PG_ROOT))
        // Right, bottom to top: on foot, targeting.
        .with(10, bind("RESPAWN", VBUTTON_RESPAWN))
        .with(11, bind("GUN MODE", VBUTTON_GUN_MODE))
        .with(12, bind("TGT RST", VBUTTON_TGT_CYCLE_ALL_RESET))
        .with(13, bind("TGT -", VBUTTON_TGT_CYCLE_ALL_BACK))
        .with(14, bind("TGT +", VBUTTON_TGT_CYCLE_ALL_FORWARD))
        // Top, right to left: PIT, then the PLAYER and NAV seat buttons.
        .with(15, bind("PIT", VBUTTON_PIT_MENU))
        .with(17, bind("PLAY SEAT", VBUTTON_PLAYER_EXIT_SEAT))
        .with(19, bind("SHIP SEAT", VBUTTON_EXIT_SEAT))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn vbuttons<'a>(pages: impl Iterator<Item = &'a mut Page>) -> BTreeSet<u32> {
        pages
            .flat_map(|page| page.buttons.values())
            .filter_map(|button| match button {
                ButtonKind::VJoy { vbutton, .. } => Some(*vbutton),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_binds_page_has_exactly_the_vjoy_buttons_the_other_pages_use() {
        let mut registry = PageRegistry::default();
        register(&mut registry);
        let binds = vbuttons(registry.get_mut(PG_BINDS).into_iter());
        registry.register(PG_BINDS, Page::new());
        assert_eq!(binds, vbuttons(registry.pages_mut()));
    }
}
