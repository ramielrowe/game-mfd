//! Star Citizen control pages — the Rust port of `mfd_pages/star_citizen/`.
//!
//! Each page is a static grid of control buttons plus `PageSelect` navigation.
//! Most buttons trigger a named game action through the telemetry API
//! ([`crate::telemetry`]). The API has no action for the rest, so those drive a
//! `VBUTTON_*` virtual joystick button (todo-01), which the Star Citizen keybind
//! profile maps to a game action.
//!
//! The ore-price table on the UTIL page is deferred to todo-09; the commodity
//! pages are todo-10. The UTIL page's GAIN up/down are already bound to the
//! (todo-09) table scroll actions here, so they light up for free once the
//! table lands.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::time::Duration;

use bevy::prelude::*;

use crate::buttons::{
    ButtonAction, ButtonKind, CycleState, CycleValue, GameAction, Indicator, Press, Prompt,
};
use crate::pages::{Page, PageId, PageRegistry};
use crate::settings::ColorClass;
use crate::table::{Cell, Table};
use crate::uex::{AggMode, CommodityFilter, TerminalCommodity, UexData};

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

// Star Citizen page ids — mirrors the `PG_*` strings in `const.py`.
pub const PG_ROOT: PageId = PageId("star_citizen");
pub const PG_NAV_OPS: PageId = PageId("star_citizen_nav_ops");
pub const PG_HULL_OPS: PageId = PageId("star_citizen_hull_ops");
pub const PG_POWER_OPS: PageId = PageId("star_citizen_power_ops");
pub const PG_UTIL_OPS: PageId = PageId("star_citizen_util_ops");
pub const PG_PLAYER_OPS: PageId = PageId("star_citizen_player_ops");
pub const PG_WEAPON_OPS: PageId = PageId("star_citizen_weapon_ops");
/// Every vJoy button on one page, for binding them in the game.
pub const PG_BINDS: PageId = PageId("star_citizen_binds");
/// The commodity browser — a filtered, paginated price table.
pub const PG_COMMODITY: PageId = PageId("star_citizen_commodity");
/// The commodity filter-configuration page (size / system / agg / buy / sell).
pub const PG_COMMODITY_CONFIG: PageId = PageId("star_citizen_commodity_config");
/// Per-system planet filter pages reached from [`PG_COMMODITY_CONFIG`].
pub const PG_COMMODITY_CONFIG_PLANET_STANTON: PageId =
    PageId("star_citizen_commodity_config_planet_stanton");
pub const PG_COMMODITY_CONFIG_PLANET_PYRO: PageId =
    PageId("star_citizen_commodity_config_planet_pyro");
pub const PG_COMMODITY_CONFIG_PLANET_NYX: PageId =
    PageId("star_citizen_commodity_config_planet_nyx");

/// Registers every Star Citizen page, including the five commodity pages
/// (todo-10). The commodity table itself is filled by [`populate_commodity_table`].
pub fn register(reg: &mut PageRegistry) {
    reg.register(PG_ROOT, root_page());
    reg.register(PG_NAV_OPS, nav_ops_page());
    reg.register(PG_HULL_OPS, hull_ops_page());
    reg.register(PG_POWER_OPS, power_ops_page());
    reg.register(PG_UTIL_OPS, util_ops_page());
    reg.register(PG_PLAYER_OPS, player_ops_page());
    reg.register(PG_WEAPON_OPS, weapon_ops_page());
    reg.register(PG_BINDS, binds_page());
    reg.register(PG_COMMODITY, commodity_page());
    reg.register(PG_COMMODITY_CONFIG, commodity_config_page());
    reg.register(PG_COMMODITY_CONFIG_PLANET_STANTON, commodity_config_planet_stanton_page());
    reg.register(PG_COMMODITY_CONFIG_PLANET_PYRO, commodity_config_planet_pyro_page());
    reg.register(PG_COMMODITY_CONFIG_PLANET_NYX, commodity_config_planet_nyx_page());
}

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

fn page_select(label: &str, dest: PageId) -> ButtonKind {
    ButtonKind::PageSelect { label: label.into(), destination: dest, color: None }
}

/// SC root — `star_citizen/root.py`.
fn root_page() -> Page {
    Page::new()
        .with(0, page_select("NAV", PG_NAV_OPS))
        .with(1, page_select("POWER", PG_POWER_OPS))
        .with(2, page_select("HULL", PG_HULL_OPS))
        .with(5, page_select("BINDS", PG_BINDS))
        .with(7, page_select("GAMES", PageId::GAMES))
        .with(9, page_select("PLAYER", PG_PLAYER_OPS))
        .with(12, page_select("COMMODITY", PG_COMMODITY))
        .with(13, page_select("UTIL", PG_UTIL_OPS))
        .with(14, page_select("WPN", PG_WEAPON_OPS))
}

/// `NavOpsPage` — flight / navigation controls.
fn nav_ops_page() -> Page {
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
fn hull_ops_page() -> Page {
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
fn power_ops_page() -> Page {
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

/// Ore name column width, in characters — the Python `ore_name_max_length`.
const ORE_NAME_MAX: usize = 10;
/// Ore price column width, in characters — the Python `ore_price_max_lenth`.
const ORE_PRICE_MAX: usize = 6;
/// Sell price below which an ore renders in the secondary (rather than
/// highlight) colour — the threshold from the Python `get_ore_rows`.
const ORE_HIGHLIGHT_THRESHOLD: i64 = 8000;

/// The empty ore-price table mounted on the UTIL page. Filled each UEX refresh
/// by [`populate_ore_table`]; paged by GAIN up/down via `ButtonAction::ScrollTable`.
fn ore_table() -> Table {
    Table::new(15.0, vec![ORE_NAME_MAX, ORE_PRICE_MAX], 2, Some(10)).at(170.0, 130.0)
}

/// `UtilOpsPage` — mining / salvage, with the ore-price table down the centre.
/// GAIN up/down page the table via the pre-bound `ScrollTable` actions.
fn util_ops_page() -> Page {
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

/// Formats `n` with thousands separators (`12345` → `"12,345"`) — the Rust
/// counterpart of Python's `f"{n:,}"`.
fn format_thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// Builds the UTIL page's ore-price rows from the latest UEX data — the port
/// of `UtilOpsPage.get_ore_rows`. Filters to raw minerals, keeps each ore's
/// best sell price, and sorts the rows by price, descending.
fn ore_rows(uex: &UexData) -> Vec<Vec<Cell>> {
    let filter = CommodityFilter {
        mineral: Some(true),
        raw: Some(false),
        harvestable: Some(false),
        agg: Some(AggMode::BestSellPrice),
        ..Default::default()
    };

    let mut ores: Vec<(String, i64)> = uex
        .filter_terminal_commodities(&filter)
        .into_iter()
        .map(|tc| (tc.commodity.name.clone(), tc.sell_price()))
        .collect();
    ores.sort_by(|a, b| b.1.cmp(&a.1));

    ores
        .into_iter()
        .map(|(name, price)| {
            // Below the threshold an ore is dim (secondary); at or above it is
            // worth flagging (highlight) — both cells in the row share it.
            let color = if price < ORE_HIGHLIGHT_THRESHOLD {
                ColorClass::Secondary
            } else {
                ColorClass::Highlight
            };
            let name: String = name.chars().take(ORE_NAME_MAX).collect();
            let price = format!("{:>ORE_PRICE_MAX$}", format_thousands(price));
            vec![Cell::new(name, color), Cell::new(price, color)]
        })
        .collect()
}

/// Refills the UTIL page's ore table whenever the shared [`UexData`] changes —
/// the Rust counterpart of `UtilOpsPage.update` calling `table.update_rows`.
///
/// `PageUpdate` (the per-frame page tick) is a bare `fn` pointer and so cannot
/// reach the `UexData` resource; this dedicated system bridges that gap. It is
/// gated on `UexData::is_changed`, so it touches the registry only on the
/// 30-minute refresh (and once at startup) rather than every frame.
pub fn populate_ore_table(uex: Res<UexData>, mut registry: ResMut<PageRegistry>) {
    if !uex.is_changed() {
        return;
    }
    let Some(page) = registry.get_mut(PG_UTIL_OPS) else { return };
    let Some(table) = page.table.as_mut() else { return };
    table.update_rows(ore_rows(&uex));
}

/// `PlayerOpsPage` — on-foot / character controls.
fn player_ops_page() -> Page {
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
fn weapon_ops_page() -> Page {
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
fn binds_page() -> Page {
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

// ===========================================================================
// Commodity pages — the Rust port of `mfd_pages/star_citizen/commodity.py` and
// `config.py` (todo-10).
//
// The Python `CommodityConfigButtons` is a bag of shared `CycleTextButton`s
// that the commodity page and its three config pages all reference. Here the
// shared state *is* the `PageRegistry`: each filter button lives as a
// `ButtonKind::Cycle` on exactly one page (just as in Python), and the table
// builder reads every filter button straight out of the registry — so a filter
// toggled on a config page is seen by the commodity page on the next frame.
// ===========================================================================

/// Commodity-name column width, in characters — Python `COMM_NAME_MAX_LENGTH`.
const COMM_NAME_MAX: usize = 13;
/// Terminal-name column width, in characters — Python `COMM_TERMINAL_MAX_LENGTH`.
const COMM_TERMINAL_MAX: usize = 12;
/// Price column width, in characters — Python `COMM_PRICE_MAX_LENGTH`.
const COMM_PRICE_MAX: usize = 10;

/// A `PageSelect` button rendered in an explicit colour — the colour-carrying
/// counterpart of [`page_select`].
fn page_select_c(label: &str, dest: PageId, color: ColorClass) -> ButtonKind {
    ButtonKind::PageSelect { label: label.into(), destination: dest, color: Some(color) }
}

/// Wraps a list of cycle states into a `ButtonKind::Cycle` starting at state 0.
fn cycle(states: Vec<CycleState>) -> ButtonKind {
    ButtonKind::Cycle { states, current: 0 }
}

/// The three states of a tri-state filter button — the Rust port of the Python
/// `new_button_states`: unset (no filter), include (outlined), exclude (a red
/// crossed-out outline). The carried [`CycleValue::Flag`] is what
/// [`read_commodity_filter`] reads back into a [`CommodityFilter`] field.
fn tristate(label: &str) -> Vec<CycleState> {
    vec![
        CycleState::simple(label),
        CycleState::simple(label)
            .with_value(CycleValue::Flag(true))
            .with_outline(ColorClass::Primary),
        CycleState::simple(label)
            .with_value(CycleValue::Flag(false))
            .with_outline(ColorClass::Negative)
            .with_cross(),
    ]
}

/// States for the minimum-container-size cycle button — 32 SCU down to 0 SCU.
fn size_states() -> Vec<CycleState> {
    [32, 24, 16, 8, 4, 2, 1, 0]
        .into_iter()
        .map(|scu| {
            CycleState::simple(format!("{scu} SCU"))
                .with_label_color(ColorClass::Secondary)
                .with_value(CycleValue::Int(scu))
        })
        .collect()
}

/// States for the star-system cycle button. `None` selects every system; the
/// text values are the `star_system_name`s the filter matches terminals on.
fn system_states() -> Vec<CycleState> {
    vec![
        CycleState::simple("ALL SYSTEMS").with_label_color(ColorClass::Secondary),
        CycleState::simple("STANTON")
            .with_label_color(ColorClass::Secondary)
            .with_value(CycleValue::Text("Stanton")),
        CycleState::simple("PYRO")
            .with_label_color(ColorClass::Secondary)
            .with_value(CycleValue::Text("Pyro")),
        CycleState::simple("NYX")
            .with_label_color(ColorClass::Secondary)
            .with_value(CycleValue::Text("Nyx")),
    ]
}

/// States for the aggregation-mode cycle button. The text tags map to
/// [`AggMode`] in [`commodity_agg_mode`] — the two `*PriceAgg` classes in the
/// Python `config.py`.
fn agg_states() -> Vec<CycleState> {
    vec![
        CycleState::simple("BEST SELL PRICE")
            .with_label_color(ColorClass::Secondary)
            .with_value(CycleValue::Text("best_sell")),
        CycleState::simple("BEST BUY PRICE")
            .with_label_color(ColorClass::Secondary)
            .with_value(CycleValue::Text("best_buy")),
    ]
}

/// The empty, paginated commodity price table mounted on [`PG_COMMODITY`].
/// Filled each frame by [`populate_commodity_table`]; paged by GAIN up/down.
fn commodity_table() -> Table {
    // 3 columns + 3-char gaps → ~606px wide; centred in the 728px content
    // frame. 17 rows per page is the most that fits its height.
    Table::new(15.0, vec![COMM_NAME_MAX, COMM_TERMINAL_MAX, COMM_PRICE_MAX], 3, Some(17))
        .at(61.0, 60.0)
}

/// `CommodityPage` — the filtered price table plus the five commodity-type
/// filter buttons, RESET, and navigation. GAIN up/down page the table.
fn commodity_page() -> Page {
    Page::new()
        .with(5, ButtonKind::Action {
            label: "RESET".into(),
            selected: false,
            action: ButtonAction::ResetCommodityFilters,
        })
        .with(6, page_select("CFG", PG_COMMODITY_CONFIG))
        .with(7, page_select("BACK", PG_ROOT))
        .with(15, cycle(tristate("ILLEGAL")))
        .with(16, cycle(tristate("HARVEST")))
        .with(17, cycle(tristate("RAW")))
        .with(18, cycle(tristate("REFINED")))
        .with(19, cycle(tristate("MINERAL")))
        .with_table(commodity_table())
        .with_gain(ButtonAction::ScrollTable(-1), ButtonAction::ScrollTable(1))
}

/// `CommodityConfigPage` — container size, star system, aggregation mode, the
/// buy/sell filters, and a link into the per-system planet filter pages.
fn commodity_config_page() -> Page {
    Page::new()
        .with(0, cycle(size_states()))
        .with(2, page_select_c("PLANETS", PG_COMMODITY_CONFIG_PLANET_STANTON, ColorClass::Secondary))
        .with(3, cycle(system_states()))
        .with(4, cycle(agg_states()))
        .with(7, page_select("BACK", PG_COMMODITY))
        .with(18, cycle(tristate("BUY")))
        .with(19, cycle(tristate("SELL")))
}

/// `CommodityConfigPlanetStantonPage` — the four Stanton planet filters.
fn commodity_config_planet_stanton_page() -> Page {
    Page::new()
        .with(0, cycle(tristate("ARC CORP")))
        .with(1, cycle(tristate("CRUSADER")))
        // The Python source labels this "HURSON"; fixed to the real planet name.
        .with(2, cycle(tristate("HURSTON")))
        .with(3, cycle(tristate("MICROTECH")))
        .with(5, page_select("COMMODITY", PG_COMMODITY))
        .with(7, page_select("BACK", PG_COMMODITY_CONFIG))
        // Slot 17 cycles the planet pages Stanton → Pyro → Nyx → Stanton. The
        // Python source labels each switch button with the page it leaves
        // rather than the one it opens; kept verbatim.
        .with(17, page_select_c("STANTON", PG_COMMODITY_CONFIG_PLANET_PYRO, ColorClass::Secondary))
}

/// `CommodityConfigPlanetPyroPage` — the six Pyro planet filters.
fn commodity_config_planet_pyro_page() -> Page {
    Page::new()
        .with(0, cycle(tristate("PYRO I")))
        .with(1, cycle(tristate("MONOX")))
        .with(2, cycle(tristate("BLOOM")))
        .with(3, cycle(tristate("PYRO IV")))
        .with(5, page_select("COMMODITY", PG_COMMODITY))
        .with(7, page_select("BACK", PG_COMMODITY_CONFIG))
        .with(13, cycle(tristate("PYRO V")))
        .with(14, cycle(tristate("TERMINUS")))
        // See the note on the Stanton page — label is the page being left.
        .with(17, page_select_c("PYRO", PG_COMMODITY_CONFIG_PLANET_NYX, ColorClass::Secondary))
}

/// `CommodityConfigPlanetNyxPage` — the four Nyx planet filters.
///
/// NOTE: these buttons render and reset like the other planet filters, but
/// UEX currently attributes *no* Nyx terminal to a planet (`id_planet == 0`
/// for all 103 of them), so `TerminalCommodity::planet` is always `None` for
/// Nyx rows. Selecting a planet here therefore has no effect in exclude mode
/// and hides every Nyx row in include mode. They become live if UEX starts
/// populating `id_planet`; the working Nyx filter today is the NYX entry on
/// the config page's star-system cycle button.
fn commodity_config_planet_nyx_page() -> Page {
    Page::new()
        .with(0, cycle(tristate("NYX I")))
        .with(1, cycle(tristate("NYX II")))
        .with(2, cycle(tristate("NYX III")))
        .with(3, cycle(tristate("DELAMAR")))
        .with(5, page_select("COMMODITY", PG_COMMODITY))
        .with(7, page_select("BACK", PG_COMMODITY_CONFIG))
        // See the note on the Stanton page — label is the page being left.
        .with(17, page_select_c("NYX", PG_COMMODITY_CONFIG_PLANET_STANTON, ColorClass::Secondary))
}

/// Maps each planet filter button's `(page, slot)` to the UEX `planet.name` it
/// filters on — the planet keys of the Python `CommodityConfigButtons.planet_names`.
const PLANET_KEYS: &[(PageId, u8, &str)] = &[
    (PG_COMMODITY_CONFIG_PLANET_STANTON, 0, "ArcCorp"),
    (PG_COMMODITY_CONFIG_PLANET_STANTON, 1, "Crusader"),
    (PG_COMMODITY_CONFIG_PLANET_STANTON, 2, "Hurston"),
    (PG_COMMODITY_CONFIG_PLANET_STANTON, 3, "MicroTech"),
    (PG_COMMODITY_CONFIG_PLANET_PYRO, 0, "Pyro I"),
    (PG_COMMODITY_CONFIG_PLANET_PYRO, 1, "Monox"),
    (PG_COMMODITY_CONFIG_PLANET_PYRO, 2, "Bloom"),
    (PG_COMMODITY_CONFIG_PLANET_PYRO, 3, "Pyro IV"),
    (PG_COMMODITY_CONFIG_PLANET_PYRO, 13, "Pyro V"),
    (PG_COMMODITY_CONFIG_PLANET_PYRO, 14, "Terminus"),
    (PG_COMMODITY_CONFIG_PLANET_NYX, 0, "Nyx I"),
    (PG_COMMODITY_CONFIG_PLANET_NYX, 1, "Nyx II"),
    (PG_COMMODITY_CONFIG_PLANET_NYX, 2, "Nyx III"),
    (PG_COMMODITY_CONFIG_PLANET_NYX, 3, "Delamar"),
];

/// The [`CycleValue`] of the cycle button at `(page, slot)`, or
/// [`CycleValue::None`] when that slot holds no cycle button.
fn cycle_value(reg: &PageRegistry, page: PageId, slot: u8) -> CycleValue {
    match reg.get(page).and_then(|p| p.get(slot)) {
        Some(ButtonKind::Cycle { states, current }) => states[*current].value.clone(),
        _ => CycleValue::None,
    }
}

/// Reads the aggregation mode selected on the config page — defaulting to
/// `BestSellPrice`, the config button's first state.
fn commodity_agg_mode(reg: &PageRegistry) -> AggMode {
    match cycle_value(reg, PG_COMMODITY_CONFIG, 4) {
        CycleValue::Text("best_buy") => AggMode::BestBuyPrice,
        _ => AggMode::BestSellPrice,
    }
}

/// Gathers every commodity filter button's state out of the registry into a
/// [`CommodityFilter`] — the Rust port of how `CommodityPage.get_rows` reads
/// the shared `CommodityConfigButtons`.
fn read_commodity_filter(reg: &PageRegistry) -> CommodityFilter {
    // A tri-state filter button reads back as `Some(true/false)` (include/
    // exclude) or `None` (unset → don't filter on this).
    let flag = |page, slot| match cycle_value(reg, page, slot) {
        CycleValue::Flag(b) => Some(b),
        _ => None,
    };

    // Planet buttons that are still unset contribute no entry; an empty map
    // means "no planet filter" (Python returns `None`).
    let mut planet_names: HashMap<String, bool> = HashMap::new();
    for &(page, slot, key) in PLANET_KEYS {
        if let CycleValue::Flag(b) = cycle_value(reg, page, slot) {
            planet_names.insert(key.to_string(), b);
        }
    }

    let star_system_name = match cycle_value(reg, PG_COMMODITY_CONFIG, 3) {
        CycleValue::Text(s) => Some(s.to_string()),
        _ => None,
    };
    let min_container_size = match cycle_value(reg, PG_COMMODITY_CONFIG, 0) {
        CycleValue::Int(scu) => Some(scu),
        _ => None,
    };

    CommodityFilter {
        mineral: flag(PG_COMMODITY, 19),
        harvestable: flag(PG_COMMODITY, 16),
        raw: flag(PG_COMMODITY, 17),
        refined: flag(PG_COMMODITY, 18),
        illegal: flag(PG_COMMODITY, 15),
        buyable: flag(PG_COMMODITY_CONFIG, 18),
        sellable: flag(PG_COMMODITY_CONFIG, 19),
        star_system_name,
        planet_names: if planet_names.is_empty() { None } else { Some(planet_names) },
        min_container_size,
        agg: Some(commodity_agg_mode(reg)),
    }
}

/// Formats one filtered `TerminalCommodity` into a table row — name, terminal,
/// and the buy or sell price for the active aggregation. The port of the two
/// `*PriceAgg.cells` methods; both columns are truncated to their table width.
fn commodity_cells(tc: &TerminalCommodity, agg: AggMode) -> Vec<Cell> {
    let name: String = tc.commodity.name.chars().take(COMM_NAME_MAX).collect();
    let terminal: String =
        tc.prices.terminal_name.chars().take(COMM_TERMINAL_MAX).collect();
    let price = match agg {
        AggMode::BestSellPrice => tc.sell_price(),
        AggMode::BestBuyPrice => tc.buy_price(),
    };
    let price = format!("{:>COMM_PRICE_MAX$}", format_thousands(price));
    vec![
        Cell::new(name, ColorClass::Secondary),
        Cell::new(terminal, ColorClass::Secondary),
        Cell::new(price, ColorClass::Secondary),
    ]
}

/// Builds the commodity table's rows from the latest UEX data and `filter` —
/// the port of `CommodityPage.get_rows`. Filters + aggregates via
/// [`UexData::filter_terminal_commodities`], then sorts by the active price
/// (descending) before formatting.
fn commodity_rows(uex: &UexData, filter: &CommodityFilter) -> Vec<Vec<Cell>> {
    let agg = filter.agg.unwrap_or(AggMode::BestSellPrice);
    let mut tcs = uex.filter_terminal_commodities(filter);
    // Sort by the active price, descending (`Reverse`).
    match agg {
        AggMode::BestSellPrice => tcs.sort_by_key(|tc| Reverse(tc.sell_price())),
        AggMode::BestBuyPrice => tcs.sort_by_key(|tc| Reverse(tc.buy_price())),
    }
    tcs.iter().map(|tc| commodity_cells(tc, agg)).collect()
}

/// Refills [`PG_COMMODITY`]'s table from the current filter state — the Rust
/// counterpart of `CommodityPage.update` calling `table.update_rows`.
///
/// Like [`populate_ore_table`] this bridges the gap that the bare-`fn`
/// `PageUpdate` hook cannot reach the [`UexData`] resource. Unlike the ore
/// table, the commodity table also reacts to *filter* changes, which can
/// happen any frame, so it cannot simply gate on `UexData::is_changed`.
/// Instead it memos the last-applied filter in a `Local` and rewrites the
/// table only when the filter or the UEX data actually changed — keeping the
/// registry (and so `rebuild_pages`) quiet on idle frames.
pub fn populate_commodity_table(
    uex: Res<UexData>,
    mut registry: ResMut<PageRegistry>,
    mut last_filter: Local<Option<CommodityFilter>>,
) {
    let filter = read_commodity_filter(&registry);
    if !uex.is_changed() && last_filter.as_ref() == Some(&filter) {
        return;
    }
    let rows = commodity_rows(&uex, &filter);
    *last_filter = Some(filter);

    let Some(page) = registry.get_mut(PG_COMMODITY) else { return };
    let Some(table) = page.table.as_mut() else { return };
    table.update_rows(rows);
}

/// Resets every commodity filter cycle button — across all four commodity
/// pages — to its first (unset) state. The port of `CommodityConfigButtons.reset()`,
/// driven by the commodity page's RESET button via
/// [`ButtonAction::ResetCommodityFilters`](crate::buttons::ButtonAction::ResetCommodityFilters).
pub fn reset_commodity_filters(registry: &mut PageRegistry) {
    for id in [
        PG_COMMODITY,
        PG_COMMODITY_CONFIG,
        PG_COMMODITY_CONFIG_PLANET_STANTON,
        PG_COMMODITY_CONFIG_PLANET_PYRO,
        PG_COMMODITY_CONFIG_PLANET_NYX,
    ] {
        let Some(page) = registry.get_mut(id) else { continue };
        for kind in page.buttons.values_mut() {
            if let ButtonKind::Cycle { current, .. } = kind {
                *current = 0;
            }
        }
    }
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
