//! What the buttons send to the game, whatever they look like and wherever they
//! are: the game's own names for its actions, the numbers of the vJoy buttons, how
//! long a hold takes, and which action fits the state the ship is in.
//!
//! Most actions go through the telemetry API ([`crate::telemetry`]). The API has
//! none for the rest, so those drive a `VBUTTON_*` virtual joystick button, which
//! the player binds in the game.

use std::time::Duration;

use crate::buttons::{GameAction, Press};
use crate::ship::{Controls, Deploy, MasterMode, QuantumPhase, Reading, SeatMode};

// vJoy button ids for the controls the telemetry API can't trigger. Numbers
// match `star_citizen/const.py` and the player's in-game keybinds, so the gaps
// left by buttons that moved to the API are deliberate.
pub const VBUTTON_ENGINE_MAX: u32 = 49;
pub const VBUTTON_SHIELDS_MAX: u32 = 52;
pub const VBUTTON_WEAPONS_MAX: u32 = 55;
pub const VBUTTON_POWER_RESET: u32 = 57;
pub const VBUTTON_RESPAWN: u32 = 75;
pub const VBUTTON_PLAYER_EXIT_SEAT: u32 = 76;
pub const VBUTTON_PIT_MENU: u32 = 82;
pub const VBUTTON_TGT_CYCLE_ALL_FORWARD: u32 = 86;
pub const VBUTTON_TGT_CYCLE_ALL_BACK: u32 = 87;
pub const VBUTTON_TGT_CYCLE_ALL_RESET: u32 = 88;
pub const VBUTTON_GUN_MODE: u32 = 95;
/// The game's "Jump Drive - Request Jump", for jump points. Quantum travel is
/// started with [`QUANTUM_GO`].
pub const VBUTTON_JUMP: u32 = 96;

const fn tap(name: &'static str) -> GameAction {
    GameAction::tap(name)
}

// Actions that need a long press, as they can't be undone.

/// A long press. See [`GameAction::alone`] and [`GameAction::tap_within`] for the
/// stricter kinds.
const fn confirm(hold: Duration, tap: Option<&'static str>) -> Press {
    Press::Confirm { hold, tap, tap_within: None, alone: false }
}

/// How long a button that can't be undone must be held.
pub const CONFIRM_HOLD: Duration = Duration::from_millis(1500);

/// The action `name`, sent only after a long press. Any other button ends it.
pub const fn confirmed(name: &'static str) -> GameAction {
    GameAction { name, press: confirm(CONFIRM_HOLD, None) }.alone()
}

pub const EJECT: GameAction = confirmed("v_eject");
pub const SELF_DESTRUCT: GameAction = confirmed("v_self_destruct");
/// The game gets you up at once, also in flight, so it takes a hold.
pub const LEAVE_SEAT: GameAction = confirmed("v_emergency_exit");
pub const JETTISON_VOLATILE: GameAction = confirmed("v_jettison_volatile_cargo");

/// How long a power switch must be held to turn something off.
pub const POWER_HOLD: Duration = Duration::from_secs(1);

/// How soon a power switch must be let go to turn something on, in a design that
/// takes anything longer for a hold that was given up.
pub const POWER_TAP: Duration = Duration::from_millis(300);

/// On with a tap, off with a hold, whatever the state is. A press meant for a page
/// that has other buttons here then never turns anything off. And a ship that
/// lacks one of the power groups never reports all of them on, but can still be
/// turned off.
pub const fn power_off(on: &'static str, off: &'static str) -> GameAction {
    GameAction { name: off, press: confirm(POWER_HOLD, Some(on)) }
}

pub const ALL_POWER: GameAction = power_off("v_power_set_on", "v_power_set_off");
pub const SHIELD_POWER: GameAction = power_off("v_power_set_shields_on", "v_power_set_shields_off");
pub const ENGINE_POWER: GameAction =
    power_off("v_power_set_thrusters_on", "v_power_set_thrusters_off");
pub const WEAPON_POWER: GameAction = power_off("v_power_set_weapons_on", "v_power_set_weapons_off");

/// What a press on a power group does now. It only ever turns it on. Off is a hold, and only
/// while there `may_be` something to turn off: without that it is a plain press. `None` if
/// the ship has no such group.
pub fn power_press(state: Reading<bool>, may_be: bool, group: GameAction) -> Option<GameAction> {
    let Press::Confirm { tap: Some(on), .. } = group.press else { return None };
    match state {
        Reading::NotFitted => None,
        _ if may_be => Some(group.tap_within(POWER_TAP)),
        _ => Some(tap(on)),
    }
}

/// Whether there may be something to turn off: it is on, or nobody can tell.
pub fn may_be_on(state: Reading<bool>) -> bool {
    matches!(state, Reading::Is(true) | Reading::Unknown)
}

/// Whether [`ALL_POWER`] may have something to turn off.
pub fn any_power(c: &Controls) -> bool {
    [c.engines, c.shields, c.weapons].into_iter().any(may_be_on)
}

// What can be set one way or the other.

/// The actions that set something one way or the other, and the one that flips it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switch {
    pub on: &'static str,
    pub off: &'static str,
    pub toggle: &'static str,
}

impl Switch {
    /// For a setting of the flight computer. These always send the toggle, which
    /// works from the game's own value: PROX changes a setting that isn't the
    /// reported one on some ships.
    const fn always_toggle(name: &'static str) -> Self {
        Self { on: name, off: name, toggle: name }
    }

    /// The action for the other setting than `now`, so that a quick second press
    /// can't undo the first the way a toggle would. With no state to go on it is
    /// the toggle. None if the ship has no such thing.
    pub fn press(&self, now: Reading<bool>) -> Option<GameAction> {
        let name = match now {
            Reading::NotFitted => return None,
            Reading::Unknown => self.toggle,
            Reading::Is(true) => self.off,
            Reading::Is(false) => self.on,
        };
        Some(tap(name))
    }
}

/// Whether a moving part is out. Between the two there is no opposite to send, so
/// for a [`Switch`] that is the same as not knowing.
pub fn deployed(part: Reading<Deploy>) -> Reading<bool> {
    match part {
        Reading::Is(Deploy::Deployed) => Reading::Is(true),
        Reading::Is(Deploy::Retracted) => Reading::Is(false),
        Reading::Is(Deploy::Moving) | Reading::Unknown => Reading::Unknown,
        Reading::NotFitted => Reading::NotFitted,
    }
}

pub const GEAR: Switch = Switch {
    on: "v_deploy_landing_system",
    off: "v_retract_landing_system",
    toggle: "v_toggle_landing_system",
};
pub const WINGS: Switch = Switch {
    on: "v_transform_deploy",
    off: "v_transform_retract",
    toggle: "v_transform_cycle",
};
pub const VTOL: Switch =
    Switch { on: "v_vtol_on", off: "v_vtol_off", toggle: "v_vtol_toggle" };
pub const LIGHTS: Switch =
    Switch { on: "v_lights_on", off: "v_lights_off", toggle: "v_lights" };
/// On is open.
pub const DOORS: Switch = Switch {
    on: "v_open_all_doors",
    off: "v_close_all_doors",
    toggle: "v_toggle_all_doors",
};
/// On is locked.
pub const LOCKS: Switch = Switch {
    on: "v_lock_all_doors",
    off: "v_unlock_all_doors",
    toggle: "v_toggle_all_doorlocks",
};
/// Not a flight setting, and reported plainly.
pub const LIGHT_AMPLIFICATION: Switch = Switch {
    on: "v_light_amplification_on",
    off: "v_light_amplification_off",
    toggle: "v_light_amplification_toggle",
};

pub const COUPLED: Switch = Switch::always_toggle("v_ifcs_vector_decoupling_toggle");
pub const STABILITY: Switch = Switch::always_toggle("v_ifcs_stability_toggle");
/// The game's own toggle sets this to the opposite of [`STABILITY`].
pub const COMMAND_BEHAVIOUR: Switch = Switch {
    on: "v_ifcs_command_on",
    off: "v_ifcs_command_off",
    toggle: "v_ifcs_command_toggle",
};
pub const ESP: Switch = Switch::always_toggle("v_ifcs_toggle_esp");
pub const PROXIMITY_ASSIST: Switch = Switch::always_toggle("v_ifcs_proximity_assist_toggle");
pub const CRUISE: Switch = Switch::always_toggle("v_ifcs_throttle_swap_mode");
pub const SPEED_LIMITER: Switch = Switch::always_toggle("v_ifcs_speed_limiter_toggle");
pub const G_SAFE: Switch = Switch::always_toggle("v_ifcs_toggle_gforce_safety");
pub const WIND_COMPENSATION: Switch = Switch::always_toggle("v_ifcs_wind_compensation_toggle");
pub const GRAVITY_COMPENSATION: Switch =
    Switch::always_toggle("v_ifcs_gravity_compensation_toggle");

pub const PRECISION_LINES: Switch = Switch {
    on: "v_weapon_pip_prec_line_on",
    off: "v_weapon_pip_prec_line_off",
    toggle: "v_weapon_pip_prec_line_toggle",
};
pub const STAGGERED_FIRE: Switch = Switch {
    on: "v_weapon_staggered_fire_on",
    off: "v_weapon_staggered_fire_off",
    toggle: "v_weapon_staggered_fire_toggle",
};
/// On is locked.
pub const GIMBALS: Switch = Switch {
    on: "v_weapon_gimbals_state_set_locked",
    off: "v_weapon_gimbals_state_set_unlocked",
    toggle: "v_weapon_gimbals_state_toggle",
};
/// The aiming mark: on is lagging behind the target, off is leading it.
pub const LAG_PIPS: Switch = Switch {
    on: "v_weapon_pip_set_lag",
    off: "v_weapon_pip_set_lead",
    toggle: "v_weapon_pip_toggle_lead_lag",
};
// "Single" is a pip for each weapon, not one for all of them. There is no toggle
// here that is known to work, so while the state is unknown there is nothing safe
// to send.
pub const PIP_FOR_EACH: GameAction = tap("v_weapon_pip_combination_type_set_single");
pub const PIP_FOR_GROUP: GameAction =
    tap("v_weapon_pip_combination_type_set_combined_weapon_group");

/// The next of the four settings of the aiming mark: leading or lagging, and one
/// for each gun or one for the group. They are in an order that changes only one
/// of the two at a time, so that a press sends one action.
pub fn next_pip(c: &Controls) -> GameAction {
    match (c.lag_pips, c.single_pips) {
        (Reading::Is(false), Reading::Is(false)) => PIP_FOR_EACH,
        (Reading::Is(false), Reading::Is(true)) => tap(LAG_PIPS.on),
        (Reading::Is(true), Reading::Is(true)) => PIP_FOR_GROUP,
        (Reading::Is(true), Reading::Is(false)) => tap(LAG_PIPS.off),
        // Both come in one message, so neither is known.
        _ => tap(LAG_PIPS.toggle),
    }
}

// Quantum travel.

const NAV_MODE: GameAction = tap("v_master_mode_set_nav");
const SCM_MODE: GameAction = tap("v_master_mode_set_scm");
const MASTER_MODE_CYCLE: GameAction = tap("v_master_mode_cycle");
/// Starts the trip, and aborts it while the ship turns or travels, so one press
/// must never send it twice.
pub const QUANTUM_GO: GameAction = tap("v_toggle_qdrive_engagement");

/// To NAV from SCM, and to SCM from anything else. None if the ship has only one.
pub fn master_mode(c: &Controls) -> Option<GameAction> {
    Some(match c.master_mode {
        Reading::NotFitted => return None,
        Reading::Unknown => MASTER_MODE_CYCLE,
        Reading::Is(MasterMode::Scm) => NAV_MODE,
        // Cycling does nothing from SMP, and also goes to SCM from stealth.
        Reading::Is(MasterMode::Nav | MasterMode::Stealth | MasterMode::Smp) => SCM_MODE,
    })
}

/// The next step of a quantum trip: NAV, quantum mode, go, and flight mode again.
/// The steps before and after the trip set a mode, so that a second press can't
/// undo them. None without a quantum drive.
pub fn quantum_step(c: &Controls) -> Option<GameAction> {
    use QuantumPhase as Phase;
    let phase = match c.quantum {
        Reading::NotFitted => return None,
        Reading::Unknown => return Some(QUANTUM_GO),
        Reading::Is(phase) => phase,
    };
    // Setting quantum mode may take the player out of a turret.
    let sure = !matches!(c.seat_mode, None | Some(SeatMode::Turret));
    let in_quantum_mode = c.seat_mode == Some(SeatMode::Quantum);
    Some(match phase {
        Phase::Standby => NAV_MODE,
        Phase::Spooling | Phase::Spooled if sure && !in_quantum_mode => QUANTUM_MODE,
        Phase::Cooldown if in_quantum_mode => FLIGHT_MODE,
        Phase::Off
        | Phase::Spooling
        | Phase::Spooled
        | Phase::Calibrating
        | Phase::Ready
        | Phase::Aligning
        | Phase::Traveling
        | Phase::Cooldown => QUANTUM_GO,
    })
}

// Seat modes and the ship's remote turrets. The game doesn't say which turret the
// player is in.

pub const FLIGHT_MODE: GameAction = tap("v_set_flight_mode");
pub const GUNS_MODE: GameAction = tap("v_set_guns_mode");
pub const SCAN_MODE: GameAction = tap("v_set_scan_mode");
pub const MINING_MODE: GameAction = tap("v_set_mining_mode");
pub const SALVAGE_MODE: GameAction = tap("v_set_salvage_mode");
pub const REFUEL_MODE: GameAction = tap("v_set_refuel_mode");
pub const QUANTUM_MODE: GameAction = tap("v_set_quantum_mode");
pub const TURRET_1: GameAction = tap("v_enter_remote_turret_1");
pub const TURRET_2: GameAction = tap("v_enter_remote_turret_2");
pub const TURRET_3: GameAction = tap("v_enter_remote_turret_3");

// Flying.

pub const LOADING_AREA: GameAction = tap("v_atc_loading_area_request");
pub const DOCKING: GameAction = tap("v_toggle_docking_request");
pub const ATC: GameAction = tap("v_atc_request");
pub const FLIGHT_READY: GameAction = tap("v_flightready");
pub const STAR_MAP: GameAction = tap("v_starmap");
pub const G_METER_RESET: GameAction = tap("v_ifcs_reset_gmeter_max");
pub const SPEED_LIMIT_UP: GameAction =
    GameAction { name: "v_ifcs_speed_limiter_up", press: Press::Repeat };
pub const SPEED_LIMIT_DOWN: GameAction =
    GameAction { name: "v_ifcs_speed_limiter_down", press: Press::Repeat };
pub const HAIL: GameAction = tap("v_target_hail");

// Scanning, mining and salvage.

/// The radar works in any mode.
pub const PING: GameAction = tap("v_invoke_ping");
/// How long one press of [`SCAN`] holds the game's scan control, which must stay
/// held until the scan is complete. How long that takes isn't known: too long
/// only delays the next scan, while too short would never finish one.
pub const SCAN_HOLD: Duration = Duration::from_secs(5);
pub const SCAN: GameAction =
    GameAction { name: "v_scanning_trigger_scan", press: Press::HoldFor(SCAN_HOLD) };
pub const SCAN_FOCUS_UP: GameAction = tap("v_inc_scan_focus_level");
pub const SCAN_FOCUS_DOWN: GameAction = tap("v_dec_scan_focus_level");

pub const MINING_HEAD: GameAction = tap("v_toggle_mining_laser_type");
pub const MINING_MODULES: [GameAction; 3] = [
    tap("v_mining_use_consumable1"),
    tap("v_mining_use_consumable2"),
    tap("v_mining_use_consumable3"),
];
pub const MINING_PERMANENT_MODULE: GameAction = tap("v_mining_use_permanent_modifier");

pub const SALVAGE_LEFT: GameAction = tap("v_salvage_focus_left");
pub const SALVAGE_RIGHT: GameAction = tap("v_salvage_focus_right");
pub const SALVAGE_ALL_HEADS: GameAction = tap("v_salvage_focus_all_heads");
pub const SALVAGE_FRACTURE: GameAction = tap("v_salvage_focus_fracture");
pub const SALVAGE_DISINTEGRATE: GameAction = tap("v_salvage_focus_disintegrate");
pub const SALVAGE_LEFT_MODULE: GameAction = tap("v_salvage_cycle_modifiers_left");
pub const SALVAGE_RIGHT_MODULE: GameAction = tap("v_salvage_cycle_modifiers_right");
pub const SALVAGE_HEAD_MODULE: GameAction = tap("v_salvage_cycle_modifiers_focused");
pub const SALVAGE_STRUCTURAL_MODULE: GameAction = tap("v_salvage_cycle_modifiers_structural");
pub const SALVAGE_WIDER: GameAction = tap("v_salvage_increase_beam_spacing");
pub const SALVAGE_NARROWER: GameAction = tap("v_salvage_decrease_beam_spacing");
pub const SALVAGE_AXIS: GameAction = tap("v_salvage_toggle_beam_spacing_axis");
pub const SALVAGE_AIM: GameAction = tap("v_salvage_toggle_gimbal_mode");

// On foot. The game doesn't report the state of any of these.

pub const HELMET: GameAction = tap("toggleEquipHelmet");
pub const WIPE_VISOR: GameAction = tap("visor_wipe");
pub const FLASHLIGHT: GameAction = tap("toggle_flashlight");
pub const HEAD_TRACKING_RESET: GameAction = tap("headtrack_recenter_device");
pub const HEAD_TRACKING: GameAction = tap("headtrack_enabled");
pub const INVENTORY: GameAction = tap("pc_pit_inventory");
pub const MOBIGLAS: GameAction = tap("mobiglas");

// Everything there is, to check a design's keys against.

pub const VBUTTONS: &[u32] = &[
    VBUTTON_ENGINE_MAX,
    VBUTTON_SHIELDS_MAX,
    VBUTTON_WEAPONS_MAX,
    VBUTTON_POWER_RESET,
    VBUTTON_RESPAWN,
    VBUTTON_PLAYER_EXIT_SEAT,
    VBUTTON_PIT_MENU,
    VBUTTON_TGT_CYCLE_ALL_FORWARD,
    VBUTTON_TGT_CYCLE_ALL_BACK,
    VBUTTON_TGT_CYCLE_ALL_RESET,
    VBUTTON_GUN_MODE,
    VBUTTON_JUMP,
];

pub const SWITCHES: &[Switch] = &[
    GEAR,
    WINGS,
    VTOL,
    LIGHTS,
    DOORS,
    LOCKS,
    LIGHT_AMPLIFICATION,
    COUPLED,
    STABILITY,
    COMMAND_BEHAVIOUR,
    ESP,
    PROXIMITY_ASSIST,
    CRUISE,
    SPEED_LIMITER,
    G_SAFE,
    WIND_COMPENSATION,
    GRAVITY_COMPENSATION,
    PRECISION_LINES,
    STAGGERED_FIRE,
    GIMBALS,
    LAG_PIPS,
];

pub const ACTIONS: &[GameAction] = &[
    EJECT,
    SELF_DESTRUCT,
    LEAVE_SEAT,
    JETTISON_VOLATILE,
    ALL_POWER,
    SHIELD_POWER,
    ENGINE_POWER,
    WEAPON_POWER,
    PIP_FOR_EACH,
    PIP_FOR_GROUP,
    NAV_MODE,
    SCM_MODE,
    QUANTUM_GO,
    FLIGHT_MODE,
    GUNS_MODE,
    SCAN_MODE,
    MINING_MODE,
    SALVAGE_MODE,
    REFUEL_MODE,
    QUANTUM_MODE,
    TURRET_1,
    TURRET_2,
    TURRET_3,
    LOADING_AREA,
    DOCKING,
    ATC,
    FLIGHT_READY,
    STAR_MAP,
    G_METER_RESET,
    SPEED_LIMIT_UP,
    SPEED_LIMIT_DOWN,
    HAIL,
    PING,
    SCAN,
    SCAN_FOCUS_UP,
    SCAN_FOCUS_DOWN,
    MINING_HEAD,
    MINING_PERMANENT_MODULE,
    SALVAGE_LEFT,
    SALVAGE_RIGHT,
    SALVAGE_ALL_HEADS,
    SALVAGE_FRACTURE,
    SALVAGE_DISINTEGRATE,
    SALVAGE_LEFT_MODULE,
    SALVAGE_RIGHT_MODULE,
    SALVAGE_HEAD_MODULE,
    SALVAGE_STRUCTURAL_MODULE,
    SALVAGE_WIDER,
    SALVAGE_NARROWER,
    SALVAGE_AXIS,
    SALVAGE_AIM,
    HELMET,
    WIPE_VISOR,
    FLASHLIGHT,
    HEAD_TRACKING_RESET,
    HEAD_TRACKING,
    INVENTORY,
    MOBIGLAS,
    MINING_MODULES[0],
    MINING_MODULES[1],
    MINING_MODULES[2],
    MASTER_MODE_CYCLE,
];

/// Whether `action` is one of those here, held the way it should be or more
/// strictly.
pub fn is_known(action: &GameAction) -> bool {
    let fits = |known: &GameAction| match (known.press, action.press) {
        (Press::Confirm { hold, tap, alone, .. }, Press::Confirm { hold: long, tap: on, alone: strict, .. }) => {
            (known.name, hold, tap) == (action.name, long, on) && (strict || !alone)
        }
        _ => known == action,
    };
    let of_a_switch = |switch: &Switch| {
        [switch.on, switch.off, switch.toggle].into_iter().any(|name| *action == tap(name))
    };
    ACTIONS.iter().any(fits) || SWITCHES.iter().any(of_a_switch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buttons::{ButtonKind, GameOutput};
    use crate::f16::{PageRegistry, star_citizen::register};
    use crate::ship::Tool;
    use std::collections::BTreeSet;

    /// What the pages send in the states that change it, and nothing else.
    #[test]
    fn the_lists_have_everything_the_pages_send() {
        let mut registry = PageRegistry::default();
        register(&mut registry);
        let states = [Reading::Unknown, Reading::Is(true), Reading::Is(false)];
        let tools = [Tool::Mining, Tool::Salvage, Tool::Scan];
        let modes = [None, Some(SeatMode::Salvage), Some(SeatMode::Quantum)];
        let drives = [QuantumPhase::Standby, QuantumPhase::Spooled, QuantumPhase::Cooldown];
        let masters = [
            Reading::Unknown,
            Reading::Is(MasterMode::Nav),
            Reading::Is(MasterMode::Scm),
        ];
        let (mut buttons, mut names) = (BTreeSet::new(), BTreeSet::new());
        // One digit of the number for each choice of three.
        for number in 0..3usize.pow(5) {
            let digit = |place| number / 3usize.pow(place) % 3;
            let (state, tool, seat_mode) = (states[digit(0)], tools[digit(1)], modes[digit(2)]);
            let (drive, pips, master_mode) = (drives[digit(3)], states[digit(4)], masters[digit(0)]);
            let part = match state {
                Reading::Is(true) => Reading::Is(Deploy::Deployed),
                Reading::Is(false) => Reading::Is(Deploy::Retracted),
                _ => Reading::Unknown,
            };
            let c = Controls {
                gear: part,
                vtol: part,
                wings: part,
                lights: state,
                doors_open: state,
                doors_locked: state,
                seat_mode,
                last_tool: tool,
                was_scanning: tool == Tool::Scan,
                master_mode,
                quantum: Reading::Is(drive),
                coupled: state,
                esp: state,
                gravity_compensation: state,
                g_safe: state,
                cruise: state,
                speed_limiter: state,
                proximity_assist: state,
                stability: state,
                wind_compensation: state,
                command_behaviour: state,
                light_amplification: state,
                gimbals_locked: state,
                lag_pips: state,
                single_pips: pips,
                precision_lines: state,
                staggered_fire: state,
                ..Default::default()
            };
            for button in registry.pages_mut().flat_map(|page| page.buttons.values()) {
                match button.output(&c) {
                    Some(GameOutput::VJoy(number)) => {
                        assert!(VBUTTONS.contains(&number), "{number}");
                        buttons.insert(number);
                    }
                    Some(GameOutput::Action(action)) => {
                        assert!(is_known(&action), "{action:?}");
                        names.insert(action.name);
                    }
                    None => assert!(!matches!(button, ButtonKind::GameAction { .. })),
                }
            }
        }
        assert_eq!(buttons, VBUTTONS.iter().copied().collect());
        let of_switches = SWITCHES.iter().flat_map(|s| [s.on, s.off, s.toggle]);
        let listed: BTreeSet<_> = ACTIONS.iter().map(|a| a.name).chain(of_switches).collect();
        assert_eq!(names, listed);
        assert!(!is_known(&tap("v_eject")), "not without a hold");
        assert!(!is_known(&GameAction { press: confirm(CONFIRM_HOLD, None), ..EJECT }), "not beside others");
        assert!(is_known(&EJECT) && is_known(&ALL_POWER.tap_within(POWER_TAP)));
    }
}
