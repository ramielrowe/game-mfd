//! The pages that control the game.
//!
//! Most buttons trigger a named game action through the telemetry API
//! ([`crate::telemetry`]). The API has no action for the rest, so those drive a
//! `VBUTTON_*` virtual joystick button, which the player binds in the game.

use std::time::Duration;

use super::*;
use crate::buttons::{Face, GameAction, Press, Prompt};
use crate::readout::Line;
use crate::ship::{Controls, Deploy, Reading, ShipState};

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
    ButtonKind::VJoy { label: label.into(), vbutton }
}

/// A button that triggers the game action `name` when pressed.
fn action(label: &str, name: &'static str) -> ButtonKind {
    ButtonKind::GameAction { label: label.into(), action: GameAction::tap(name) }
}

/// How long a button that can't be undone must be held.
const CONFIRM_HOLD: Duration = Duration::from_millis(1500);

/// An [`action`] that needs a long press, for actions that can't be undone.
/// `heading` and `title` show while it is held.
fn guarded_action(
    label: &str,
    name: &'static str,
    heading: &'static str,
    title: &'static str,
) -> ButtonKind {
    let prompt = Prompt { heading, title, let_go: "CANCEL" };
    let press = Press::Confirm { hold: CONFIRM_HOLD, prompt, tap: None };
    ButtonKind::GameAction { label: label.into(), action: GameAction { name, press } }
}

// Faces of the `ButtonKind::Live` buttons. Each picks the action from the state
// it shows, so a quick second press can't undo the first the way a toggle would.
// With no state to go on they show the bare label and fall back to the toggle.

/// The actions that set something one way or the other, and the one that flips it.
struct Actions {
    on: &'static str,
    off: &'static str,
    toggle: &'static str,
}

fn face(label: impl Into<String>, highlighted: bool, name: &'static str) -> Option<Face> {
    Some(Face { label: label.into(), highlighted, action: GameAction::tap(name) })
}

/// Something that is on or off, highlighted while on.
fn switch(label: &str, state: Reading<bool>, actions: Actions) -> Option<Face> {
    match state {
        Reading::NotFitted => None,
        Reading::Unknown => face(label, false, actions.toggle),
        Reading::Is(on) => face(label, on, if on { actions.off } else { actions.on }),
    }
}

/// A choice of two named settings, showing the current one under the label.
/// `words` are for true and false; `on` in `actions` selects true.
fn choice(label: &str, state: Reading<bool>, words: [&str; 2], actions: Actions) -> Option<Face> {
    match state {
        Reading::NotFitted => None,
        Reading::Unknown => face(label, false, actions.toggle),
        Reading::Is(true) => face(format!("{label}\n{}", words[0]), false, actions.off),
        Reading::Is(false) => face(format!("{label}\n{}", words[1]), false, actions.on),
    }
}

/// A moving part. `words` are for deployed and retracted.
fn part(label: &str, state: Reading<Deploy>, words: [&str; 2], actions: Actions) -> Option<Face> {
    let state = match state {
        // Between the two there is no opposite to send.
        Reading::Is(Deploy::Moving) => return face(format!("{label}\nMOVE"), false, actions.toggle),
        Reading::Is(Deploy::Deployed) => Reading::Is(true),
        Reading::Is(Deploy::Retracted) => Reading::Is(false),
        Reading::NotFitted => Reading::NotFitted,
        Reading::Unknown => Reading::Unknown,
    };
    choice(label, state, words, actions)
}

fn gear(c: &Controls) -> Option<Face> {
    let actions = Actions {
        on: "v_deploy_landing_system",
        off: "v_retract_landing_system",
        toggle: "v_toggle_landing_system",
    };
    part("GEAR", c.gear, ["DN", "UP"], actions)
}

fn wings(c: &Controls) -> Option<Face> {
    let actions =
        Actions { on: "v_transform_deploy", off: "v_transform_retract", toggle: "v_transform_cycle" };
    part("WING", c.wings, ["OUT", "IN"], actions)
}

fn vtol(c: &Controls) -> Option<Face> {
    let actions = Actions { on: "v_vtol_on", off: "v_vtol_off", toggle: "v_vtol_toggle" };
    part("VTOL", c.vtol, ["ON", "OFF"], actions)
}

fn lights(c: &Controls) -> Option<Face> {
    let actions = Actions { on: "v_lights_on", off: "v_lights_off", toggle: "v_lights" };
    switch("LIGHTS", c.lights, actions)
}

/// Shown in place of figures the game isn't sending.
fn no_data() -> Vec<Line> {
    vec![Line::text("NO DATA")]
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
        .with(0, ButtonKind::Live(gear))
        .with(1, ButtonKind::Live(wings))
        .with(3, ButtonKind::Live(|c| {
            let actions = Actions {
                on: "v_open_all_doors",
                off: "v_close_all_doors",
                toggle: "v_toggle_all_doors",
            };
            choice("DOOR", c.doors_open, ["OPEN", "CLSD"], actions)
        }))
        .with(4, ButtonKind::Live(|c| {
            let actions = Actions {
                on: "v_lock_all_doors",
                off: "v_unlock_all_doors",
                toggle: "v_toggle_all_doorlocks",
            };
            choice("LOCKS", c.doors_locked, ["LKD", "UNLK"], actions)
        }))
        .with(7, page_select("BACK", PG_ROOT))
        .with(10, guarded_action("SELF\nDEST", "v_self_destruct", "E-J", "SELF DESTRUCT"))
        .with(14, ButtonKind::Live(lights))
        .with(15, action("MAP", "v_starmap"))
        .with(19, ButtonKind::Live(vtol))
        .with_readout(hull_readout)
}

fn hull_readout(ship: &ShipState) -> Vec<Line> {
    let mut lines = Vec::new();
    let faces = &ship.readouts.shield_faces;
    if !faces.is_empty() {
        lines.push(Line::text("SHIELDS"));
    }
    match faces[..] {
        [front, back, left, right] => lines.extend([
            Line::text(format!("F {front}%")),
            Line::pair(format!("L {left}%"), format!("R {right}%")),
            Line::text(format!("B {back}%")),
        ]),
        [front, back] => {
            lines.extend([Line::text(format!("F {front}%")), Line::text(format!("B {back}%"))]);
        }
        _ => lines.extend(faces.iter().map(|face| Line::text(format!("{face}%")))),
    }
    if let Some(hull) = ship.readouts.hull {
        lines.extend([Line::Gap, Line::pair("HULL", format!("{hull}%")), Line::Bar(hull)]);
    }
    if lines.is_empty() { no_data() } else { lines }
}

/// `PowerOpsPage` — engine / shield / weapon power triage. The MAX and RST
/// buttons move the capacitor split, which the game doesn't report.
pub(super) fn power_page() -> Page {
    Page::new()
        .with(0, ButtonKind::Live(|c| {
            let actions = Actions {
                on: "v_power_set_thrusters_on",
                off: "v_power_set_thrusters_off",
                toggle: "v_power_toggle_thrusters",
            };
            switch("ENG", c.engines, actions)
        }))
        .with(1, vjoy("ENG\nMAX", VBUTTON_ENGINE_MAX))
        .with(7, page_select("BACK", PG_ROOT))
        .with(10, action("RDY", "v_flightready"))
        .with(13, vjoy("SHLD\nMAX", VBUTTON_SHIELDS_MAX))
        .with(14, ButtonKind::Live(|c| {
            let actions = Actions {
                on: "v_power_set_shields_on",
                off: "v_power_set_shields_off",
                toggle: "v_power_toggle_shields",
            };
            switch("SHLD", c.shields, actions)
        }))
        .with(15, ButtonKind::Live(|c| Some(all_power(c))))
        .with(17, vjoy("WPN\nMAX", VBUTTON_WEAPONS_MAX))
        .with(18, ButtonKind::Live(|c| {
            let actions = Actions {
                on: "v_power_set_weapons_on",
                off: "v_power_set_weapons_off",
                toggle: "v_power_toggle_weapons",
            };
            switch("WPN", c.weapons, actions)
        }))
        .with(19, vjoy("RST", VBUTTON_POWER_RESET))
        .with_readout(|ship| match &ship.readouts.warnings[..] {
            [] => no_data(),
            warnings => vec![Line::Warnings(warnings.to_vec())],
        })
}

/// Everything on with a tap, everything off with a hold. The press never depends
/// on the state shown: a ship that lacks one of the power groups never reports
/// all of them on, and would otherwise have no way to turn off.
fn all_power(c: &Controls) -> Face {
    let on = "v_power_set_on";
    let prompt = Prompt { heading: "HOLD", title: "ALL POWER OFF", let_go: "TURN ALL ON" };
    let press = Press::Confirm { hold: Duration::from_secs(1), prompt, tap: Some(on) };
    Face {
        label: "ALL\nPWR".into(),
        highlighted: c.all_power == Reading::Is(true),
        action: GameAction { name: "v_power_set_off", press },
    }
}

/// `UtilOpsPage` — mining / salvage, with the ore-price table down the centre.
/// GAIN up/down page the table via the pre-bound `ScrollTable` actions.
pub(super) fn util_page() -> Page {
    Page::new()
        .with(0, action("HEAD", "v_toggle_mining_laser_type"))
        .with(1, action("MOD1", "v_mining_use_consumable1"))
        .with(2, action("MOD2", "v_mining_use_consumable2"))
        .with(3, action("MOD3", "v_mining_use_consumable3"))
        .with(5, guarded_action("JETT", "v_jettison_volatile_cargo", "S-J", "VOLATILE CARGO"))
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

/// `WeaponOpsPage` — targeting / gimbal / PIP controls around an F-16 style
/// stores list.
pub(super) fn weapon_page() -> Page {
    Page::new()
        // An increment/decrement pair, where the F-16 radar has its range scale.
        .with(0, vjoy("▲", VBUTTON_TGT_CYCLE_ALL_FORWARD))
        .with(1, vjoy("▼", VBUTTON_TGT_CYCLE_ALL_BACK))
        .with_caption(0, "TGT ALL")
        .with(2, vjoy("TGT\nRST", VBUTTON_TGT_CYCLE_ALL_RESET))
        .with(3, ButtonKind::Live(|c| {
            let actions = Actions {
                on: "v_weapon_pip_combination_type_set_single",
                off: "v_weapon_pip_combination_type_set_combined_weapon_group",
                toggle: "v_weapon_pip_combination_type_toggle",
            };
            choice("COMBO", c.single_pips, ["ONE", "GRP"], actions)
        }))
        .with(4, ButtonKind::Live(|c| {
            let actions = Actions {
                on: "v_weapon_pip_prec_line_on",
                off: "v_weapon_pip_prec_line_off",
                toggle: "v_weapon_pip_prec_line_toggle",
            };
            switch("PREC", c.precision_lines, actions)
        }))
        .with(7, page_select("BACK", PG_ROOT))
        .with(10, ButtonKind::Live(|c| {
            let actions = Actions {
                on: "v_weapon_pip_set_lag",
                off: "v_weapon_pip_set_lead",
                toggle: "v_weapon_pip_toggle_lead_lag",
            };
            choice("PIP", c.lag_pips, ["LAG", "LEAD"], actions)
        }))
        .with(12, ButtonKind::Live(|c| {
            let actions = Actions {
                on: "v_weapon_staggered_fire_on",
                off: "v_weapon_staggered_fire_off",
                toggle: "v_weapon_staggered_fire_toggle",
            };
            switch("STGR", c.staggered_fire, actions)
        }))
        .with(14, ButtonKind::Live(|c| {
            let actions = Actions {
                on: "v_weapon_gimbals_state_set_locked",
                off: "v_weapon_gimbals_state_set_unlocked",
                toggle: "v_weapon_gimbals_state_toggle",
            };
            choice("GMBL", c.gimbals_locked, ["FIX", "FREE"], actions)
        }))
        .with_readout(stores_readout)
}

/// Guns that fit in the centre. Ships with more list only how many are left out.
const GUNS_SHOWN: usize = 10;

/// The guns, those in the active group highlighted, each with its status: RDY,
/// OFF for no power, or blank. Below them the countermeasures.
fn stores_readout(ship: &ShipState) -> Vec<Line> {
    let Some(stores) = &ship.readouts.stores else { return no_data() };
    let mut lines = Vec::new();
    if !stores.group.is_empty() {
        lines.push(Line::text(stores.group.to_uppercase()));
    }
    for gun in stores.guns.iter().take(GUNS_SHOWN) {
        let status = match (gun.powered, gun.ready) {
            (false, _) => "OFF",
            (true, true) => "RDY",
            (true, false) => "",
        };
        lines.push(Line::entry(gun.name.to_uppercase(), status, gun.selected));
    }
    if stores.guns.len() > GUNS_SHOWN {
        lines.push(Line::text(format!("+{} MORE", stores.guns.len() - GUNS_SHOWN)));
    }
    lines.push(Line::Gap);
    for (name, left) in [("DECOY", stores.decoys), ("NOISE", stores.noise)] {
        lines.extend(left.map(|left| Line::pair(name, left.to_string())));
    }
    lines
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

    /// What `slot` shows and does: label, highlighted, action name.
    fn live(page: &Page, slot: u8, controls: &Controls) -> Option<(String, bool, &'static str)> {
        let Some(ButtonKind::Live(face)) = page.get(slot) else { panic!("slot {slot} isn't live") };
        face(controls).map(|f| (f.label, f.highlighted, f.action.name))
    }

    #[test]
    fn a_known_state_sends_the_opposite_and_an_unknown_one_toggles() {
        let page = hull_page();
        let show = |gear| live(&page, 0, &Controls { gear, ..Default::default() });
        let is = |label: &str, action| Some((label.to_string(), false, action));
        assert_eq!(show(Reading::Is(Deploy::Deployed)), is("GEAR\nDN", "v_retract_landing_system"));
        assert_eq!(show(Reading::Is(Deploy::Retracted)), is("GEAR\nUP", "v_deploy_landing_system"));
        assert_eq!(show(Reading::Is(Deploy::Moving)), is("GEAR\nMOVE", "v_toggle_landing_system"));
        assert_eq!(show(Reading::Unknown), is("GEAR", "v_toggle_landing_system"));
        assert_eq!(show(Reading::NotFitted), None);
    }

    #[test]
    fn a_switch_is_highlighted_only_while_known_to_be_on() {
        let page = power_page();
        let show = |weapons| live(&page, 18, &Controls { weapons, ..Default::default() }).unwrap();
        assert_eq!(show(Reading::Is(true)), ("WPN".into(), true, "v_power_set_weapons_off"));
        assert_eq!(show(Reading::Is(false)), ("WPN".into(), false, "v_power_set_weapons_on"));
        assert_eq!(show(Reading::Unknown), ("WPN".into(), false, "v_power_toggle_weapons"));
    }

    /// The words name the current setting and the action selects the other one,
    /// which is easy to get backwards.
    #[test]
    fn two_way_settings_show_the_current_one_and_send_the_other() {
        let on = Reading::Is(true);
        let controls = Controls {
            doors_open: on,
            doors_locked: on,
            gimbals_locked: on,
            lag_pips: on,
            single_pips: on,
            ..Default::default()
        };
        let shown = |page: &Page, slot| {
            let (label, _, action) = live(page, slot, &controls).unwrap();
            (label.replace('\n', " "), action)
        };
        let (hull, weapon) = (hull_page(), weapon_page());
        assert_eq!(shown(&hull, 3), ("DOOR OPEN".into(), "v_close_all_doors"));
        assert_eq!(shown(&hull, 4), ("LOCKS LKD".into(), "v_unlock_all_doors"));
        assert_eq!(shown(&weapon, 14), ("GMBL FIX".into(), "v_weapon_gimbals_state_set_unlocked"));
        assert_eq!(shown(&weapon, 10), ("PIP LAG".into(), "v_weapon_pip_set_lead"));
        assert_eq!(
            shown(&weapon, 3),
            ("COMBO ONE".into(), "v_weapon_pip_combination_type_set_combined_weapon_group")
        );
    }

    #[test]
    fn turning_all_power_off_always_takes_a_hold() {
        for state in [Reading::Unknown, Reading::NotFitted, Reading::Is(true), Reading::Is(false)] {
            let face = all_power(&Controls { all_power: state, ..Default::default() });
            assert_eq!(face.action.name, "v_power_set_off");
            let Press::Confirm { hold, tap, .. } = face.action.press else { panic!("no hold") };
            assert_eq!((hold, tap), (Duration::from_secs(1), Some("v_power_set_on")));
            assert_eq!(face.highlighted, state == Reading::Is(true));
        }
    }
}
