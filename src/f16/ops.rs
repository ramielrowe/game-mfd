//! The pages that control the game.
//!
//! What the buttons send is in [`crate::actions`]; here is where they are, what
//! they say and what the pages show.

use super::star_citizen::*;
use super::{Page, PageId};
use crate::actions::*;
use crate::buttons::{ButtonKind, Face, GameAction};
use crate::classic::readout::{Gauge, Line};
use crate::limits::Level;
use crate::ship::{
    Controls, Deploy, MasterMode, QuantumPhase, RADAR, Reading, SYSTEMS, SeatMode, ShipState, Tool,
};
use crate::trade::{Panel, TradeKey};

fn vjoy(label: &str, vbutton: u32) -> ButtonKind {
    ButtonKind::VJoy { label: label.into(), vbutton }
}

/// A button that triggers the same game action whatever the state.
fn action(label: &str, action: GameAction) -> ButtonKind {
    ButtonKind::GameAction { label: label.into(), action }
}

// Faces of the `ButtonKind::Live` buttons. With no state to go on they show the
// bare label.

fn face(label: impl Into<String>, highlighted: bool, action: GameAction) -> Option<Face> {
    let action = Some(action);
    Some(Face { label: label.into(), highlighted, action, goes_to: None, caption: None })
}

/// A button that only opens a page. Highlighted, it is the page being shown and
/// goes back up to `destination`.
pub(super) fn link(label: impl Into<String>, highlighted: bool, destination: PageId) -> Option<Face> {
    let (label, goes_to) = (label.into(), Some(destination));
    Some(Face { label, highlighted, action: None, goes_to, caption: None })
}

/// Something that is on or off, highlighted while on.
fn switch(label: &str, state: Reading<bool>, actions: Switch) -> Option<Face> {
    face(label, state == Reading::Is(true), actions.press(state)?)
}

/// A choice of two named settings, showing the current one under the label.
/// `words` are for on and off.
fn choice(label: &str, state: Reading<bool>, words: [&str; 2], actions: Switch) -> Option<Face> {
    let word = match state {
        Reading::Is(on) => Some(words[usize::from(!on)]),
        _ => None,
    };
    face(two_lines(label, word), false, actions.press(state)?)
}

/// A moving part. `words` are for deployed and retracted.
fn part(label: &str, state: Reading<Deploy>, words: [&str; 2], actions: Switch) -> Option<Face> {
    let face = choice(label, deployed(state), words, actions)?;
    let moving = state == Reading::Is(Deploy::Moving);
    Some(if moving { Face { label: format!("{label}\nMOVE"), ..face } } else { face })
}

fn gear(c: &Controls) -> Option<Face> {
    part("GEAR", c.gear, ["DN", "UP"], GEAR)
}

fn wings(c: &Controls) -> Option<Face> {
    part("WING", c.wings, ["OUT", "IN"], WINGS)
}

fn vtol(c: &Controls) -> Option<Face> {
    part("VTOL", c.vtol, ["ON", "OFF"], VTOL)
}

fn lights(c: &Controls) -> Option<Face> {
    switch("LIGHTS", c.lights, LIGHTS)
}

fn eject() -> ButtonKind {
    action("EJECT", EJECT)
}

/// Shown in place of figures the game isn't sending.
fn no_data() -> Vec<Line> {
    vec![Line::text("NO DATA")]
}

/// `NavOpsPage` — flying, quantum travel, taking off and landing. The parts of the
/// ship that move are on the left, what is asked of the station on the right.
pub(super) fn nav_page() -> Page {
    format_row(Page::new())
        .with(0, ButtonKind::Live(gear))
        .with(1, ButtonKind::Live(wings))
        .with(2, ButtonKind::Live(vtol))
        .with(3, vjoy("JUMP", VBUTTON_JUMP))
        .with(4, ButtonKind::Live(lights))
        .with(10, action("SHIP\nSEAT", LEAVE_SEAT))
        .with(11, action("LOAD\nAREA", LOADING_AREA))
        .with(12, action("DOCK\nREQ", DOCKING))
        .with(13, action("ATC", ATC))
        .with(14, action("RDY", FLIGHT_READY))
        .with(15, page_select("CNTL", PG_FLIGHT_CONTROLS))
        .with(16, ButtonKind::Live(master_mode))
        .with(17, mode::<Nav>())
        .with(18, ButtonKind::Live(quantum_drive))
        .with(19, action("MAP", STAR_MAP))
        .with_readout(nav_readout)
}

fn two_lines(label: &str, value: Option<&str>) -> String {
    match value {
        Some(value) => format!("{label}\n{value}"),
        None => label.to_string(),
    }
}

fn master_mode(c: &Controls) -> Option<Face> {
    let word = match c.master_mode {
        Reading::Is(MasterMode::Nav) => Some("NAV"),
        Reading::Is(MasterMode::Scm) => Some("SCM"),
        Reading::Is(MasterMode::Stealth) => Some("STLTH"),
        Reading::Is(MasterMode::Smp) => Some("SMP"),
        Reading::NotFitted | Reading::Unknown => None,
    };
    face(two_lines("MSTR", word), false, crate::actions::master_mode(c)?)
}

/// The drive's status, and the next step of a quantum trip.
fn quantum_drive(c: &Controls) -> Option<Face> {
    use QuantumPhase as Phase;
    let word = match c.quantum {
        Reading::NotFitted | Reading::Unknown => None,
        Reading::Is(phase) => Some(match phase {
            Phase::Off => "OFF",
            Phase::Standby => "STBY",
            Phase::Spooling => "SPOOL",
            Phase::Spooled => "SPLD",
            Phase::Calibrating => "CAL",
            Phase::Ready => "RDY",
            Phase::Aligning => "ALGN",
            Phase::Traveling => "TRVL",
            Phase::Cooldown => "COOL",
        }),
    };
    face(two_lines("QD", word), false, quantum_step(c)?)
}

fn seat_mode_word(c: &Controls) -> Option<&'static str> {
    c.seat_mode.map(|mode| match mode {
        SeatMode::Inactive => "NONE",
        SeatMode::Flight => "FLT",
        SeatMode::Guns => "GUNS",
        SeatMode::Turret => "TRRT",
        SeatMode::Missile => "MSL",
        SeatMode::Scan => "SCAN",
        SeatMode::Mining => "MINE",
        SeatMode::Quantum => "QT",
        SeatMode::Refuel => "RFUEL",
        SeatMode::Salvage => "SALV",
    })
}

/// A height, in kilometres where the metres no longer matter.
fn height(metres: i32) -> String {
    match metres {
        -9_999..=9_999 => format!("{metres} M"),
        // Too long for the corner of the compass with a decimal.
        ..=-100_000 | 1_000_000.. => format!("{} KM", metres / 1000),
        _ => format!("{:.1} KM", f64::from(metres) / 1000.0),
    }
}

/// A speed of at most eight characters, for the corner of the compass. Quantum
/// travel is measured in thousands of kilometres per second.
fn speed(metres: i32) -> String {
    match metres.unsigned_abs() {
        ..10_000 => format!("{metres} M/S"),
        ..1_000_000 => format!("{} KM/S", metres / 1000),
        _ => format!("{} MM/S", metres / 1_000_000),
    }
}

/// Minutes and seconds, or hours, minutes and seconds.
fn countdown(seconds: u32) -> String {
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    match minutes / 60 {
        0 => format!("{minutes}:{seconds:02}"),
        hours => format!("{hours}:{:02}:{seconds:02}", minutes % 60),
    }
}

/// A distance through space.
fn distance(metres: f64) -> String {
    if metres >= 1e9 {
        format!("{:.1} GM", metres / 1e9)
    } else if metres >= 1e6 {
        format!("{:.0} MM", metres / 1e6)
    } else {
        format!("{:.0} KM", metres / 1e3)
    }
}

fn nav_readout(ship: &ShipState) -> Vec<Line> {
    // Fuel, flight and quantum travel, each always in the same place.
    let mut lines = Vec::new();
    if let Some(flight) = &ship.readouts.flight {
        let mut gauges = Vec::from_iter(flight.hydrogen_fuel.map(|fuel| Gauge::fuel("H2", fuel)));
        gauges.extend(flight.quantum_fuel.map(|fuel| Gauge::fuel("QF", fuel)));
        gauges.extend(flight.boost.map(|boost| Gauge {
            level: if boost.low { Level::Low } else { Level::Fine },
            ..Gauge::new("BOOST", boost.reserve)
        }));
        lines.extend([Line::Gauges(gauges), Line::Gap]);

        // Climbing means something only where there is an up.
        let climb = flight.climb.filter(|_| flight.altitude.is_some());
        let climb = climb.map(|c| format!("{}{}", if c < 0 { "" } else { "+" }, speed(c)));
        let corners = [
            Some(("SPD", speed(flight.speed))),
            flight.altitude.map(|altitude| ("ALT", height(altitude))),
            climb.map(|climb| ("VS", climb)),
            flight.radar_altitude.map(|altitude| ("RALT", height(altitude))),
        ];
        lines.extend([Line::Compass { heading: flight.heading, corners }, Line::Gap]);
    }
    if let Some(quantum) = &ship.readouts.quantum {
        if let Some(destination) = &quantum.destination {
            lines.push(Line::text(format!("TO {}", destination.to_uppercase())));
        }
        if let Some(eta) = quantum.eta_seconds {
            lines.push(Line::pair("ETA", countdown(eta)));
        }
        if let Some(metres) = quantum.metres {
            lines.push(Line::pair("DIST", distance(metres)));
        }
        if let Reading::Is(
            QuantumPhase::Spooling
            | QuantumPhase::Spooled
            | QuantumPhase::Calibrating
            | QuantumPhase::Ready,
        ) = ship.controls.quantum {
            lines.push(Line::Gauges(vec![
                Gauge::filling("SPOOL", quantum.spool),
                Gauge::filling("CAL", quantum.calibration),
            ]));
        }
    }
    if lines.is_empty() {
        return no_data();
    }
    lines.push(Line::Fill);
    lines
}

/// The flight control settings, reached from NAV and returning there: too many
/// to share its page, and mostly set once.
///
/// Highlighted means switched on, even while the ship holds the setting back.
pub(super) fn flight_controls_page() -> Page {
    format_row(Page::new())
        // Left: how the ship answers to the stick.
        .with(0, ButtonKind::Live(|c| switch("CPLD", c.coupled, COUPLED)))
        .with(1, ButtonKind::Live(|c| switch("STAB", c.stability, STABILITY)))
        .with(2, ButtonKind::Live(|c| switch("CMD", c.command_behaviour, COMMAND_BEHAVIOUR)))
        .with(3, ButtonKind::Live(|c| switch("ESP", c.esp, ESP)))
        .with(4, ButtonKind::Live(|c| {
            switch("LT\nAMP", c.light_amplification, LIGHT_AMPLIFICATION)
        }))
        // Right: how fast it goes.
        .with(10, ButtonKind::Live(|c| switch("PROX", c.proximity_assist, PROXIMITY_ASSIST)))
        .with(11, ButtonKind::Live(|c| switch("CRUIS", c.cruise, CRUISE)))
        // Arrowheads, unlike the triangles of a step, are for holding down. The
        // font has no wedge that points down.
        .with(12, action("V", SPEED_LIMIT_DOWN))
        .with(13, action("Λ", SPEED_LIMIT_UP))
        .with(14, ButtonKind::Live(|c| switch("SPD\nLIM", c.speed_limiter, SPEED_LIMITER)))
        .with(15, ButtonKind::Live(|_| link("CNTL", true, PG_NAV_OPS)))
        // Top: what pulls at the ship.
        .with(16, action("G\nRST", G_METER_RESET))
        .with(17, ButtonKind::Live(|c| switch("G\nSAFE", c.g_safe, G_SAFE)))
        .with(18, ButtonKind::Live(|c| switch("WIND", c.wind_compensation, WIND_COMPENSATION)))
        .with(19, ButtonKind::Live(|c| {
            switch("G\nCOMP", c.gravity_compensation, GRAVITY_COMPENSATION)
        }))
        .with_readout(|ship| {
            let Some(flight) = &ship.readouts.flight else { return no_data() };
            let mut lines = Vec::new();
            if let Some((current, peak)) = flight.g {
                let g = |tenths: i32| format!("{:.1}", f64::from(tenths) / 10.0);
                lines.push(Line::pair("G", g(current)));
                lines.push(Line::pair("G PEAK", g(peak)));
            }
            lines.push(Line::pair("SPD", format!("{} M/S", flight.speed)));
            lines
        })
}

/// A page with MODE on it, and so with a seat mode menu of its own below it. A
/// type, as the faces are plain functions and can't capture which page it is.
pub(super) trait AboveModes {
    const PAGE: PageId;
    const MENU: PageId;
}
pub(super) struct Nav;
impl AboveModes for Nav {
    const PAGE: PageId = PG_NAV_OPS;
    const MENU: PageId = PG_SEAT_MODE;
}
pub(super) struct Weapons;
impl AboveModes for Weapons {
    const PAGE: PageId = PG_WEAPON_OPS;
    const MENU: PageId = PG_WEAPON_SEAT_MODE;
}
pub(super) struct Util;
impl AboveModes for Util {
    const PAGE: PageId = PG_UTIL_OPS;
    const MENU: PageId = PG_UTIL_SEAT_MODE;
}

/// MODE, which opens the seat mode menu below the page `A`.
fn mode<A: AboveModes>() -> ButtonKind {
    ButtonKind::Live(|c| link(two_lines("MODE", seat_mode_word(c)), false, A::MENU))
}

/// The seat modes, laid out like the F-16's master menu, and the ship's remote
/// turrets. A choice goes back up to the page `A`, and so does the highlighted
/// MODE, which is in the same place there.
pub(super) fn seat_mode_page<A: AboveModes>() -> Page {
    /// One mode: highlighted while it is the current one.
    fn pick<A: AboveModes>(
        c: &Controls,
        label: &str,
        mode: SeatMode,
        action: GameAction,
    ) -> Option<Face> {
        let face = face(label, c.seat_mode == Some(mode), action)?;
        Some(Face { goes_to: Some(A::PAGE), ..face })
    }
    /// A remote turret. The game doesn't say which one the player is in.
    fn turret<A: AboveModes>(label: &str, action: GameAction) -> Option<Face> {
        Some(Face { goes_to: Some(A::PAGE), ..face(label, false, action)? })
    }
    format_row(Page::new())
        .with(0, ButtonKind::Live(|c| {
            pick::<A>(c, "FLT", SeatMode::Flight, FLIGHT_MODE)
        }))
        .with(1, ButtonKind::Live(|c| {
            pick::<A>(c, "GUNS", SeatMode::Guns, GUNS_MODE)
        }))
        .with(2, ButtonKind::Live(|c| {
            pick::<A>(c, "SCAN", SeatMode::Scan, SCAN_MODE)
        }))
        .with(3, ButtonKind::Live(|c| {
            pick::<A>(c, "MINE", SeatMode::Mining, MINING_MODE)
        }))
        .with(4, ButtonKind::Live(|c| {
            pick::<A>(c, "SALV", SeatMode::Salvage, SALVAGE_MODE)
        }))
        .with(10, ButtonKind::Live(|_| turret::<A>("TRRT 3", TURRET_3)))
        .with(11, ButtonKind::Live(|_| turret::<A>("TRRT 2", TURRET_2)))
        .with(12, ButtonKind::Live(|_| turret::<A>("TRRT 1", TURRET_1)))
        .with(13, ButtonKind::Live(|c| {
            pick::<A>(c, "RFUEL", SeatMode::Refuel, REFUEL_MODE)
        }))
        .with(14, ButtonKind::Live(|c| {
            pick::<A>(c, "QT", SeatMode::Quantum, QUANTUM_MODE)
        }))
        .with(17, ButtonKind::Live(|c| {
            link(two_lines("MODE", seat_mode_word(c)), true, A::PAGE)
        }))
}

/// The state of the ship: doors and power, with the last resorts, ejecting and
/// self-destruct, in the bottom corners.
pub(super) fn ship_page() -> Page {
    format_row(Page::new())
        .with(0, ButtonKind::Live(|c| choice("DOOR", c.doors_open, ["OPEN", "CLSD"], DOORS)))
        .with(1, ButtonKind::Live(|c| choice("LOCKS", c.doors_locked, ["LKD", "UNLK"], LOCKS)))
        .with(4, action("SELF\nDEST", SELF_DESTRUCT))
        .with(9, eject())
        // 10 is blank, as on WPN. Each power switch from 12 on is where WPN has
        // the MAX button of the same system.
        .with(11, ButtonKind::Live(|c| power("ALL", c.all_power, any_power(c), ALL_POWER)))
        .with(12, ButtonKind::Live(|c| power("SHLD", c.shields, may_be_on(c.shields), SHIELD_POWER)))
        .with(13, ButtonKind::Live(|c| power("ENG", c.engines, may_be_on(c.engines), ENGINE_POWER)))
        .with(14, ButtonKind::Live(|c| power("WPN", c.weapons, may_be_on(c.weapons), WEAPON_POWER)))
        .with_readout(ship_readout)
}

/// A power switch, blank if the ship lacks the group. See [`power_press`].
fn power(label: &str, state: Reading<bool>, may_be: bool, group: GameAction) -> Option<Face> {
    face(format!("{label}\nPWR"), state == Reading::Is(true), power_press(state, may_be, group)?)
}

/// The hull with the shields around it, each on its own side, and the lights of
/// the ship's systems below. Of the other lights, RADR is on WPN, and the rest
/// come up on every page when they are lit.
fn ship_readout(ship: &ShipState) -> Vec<Line> {
    let hull = ship.readouts.hull.map(Gauge::hull);
    let row = |gauges: &[Option<Gauge>]| {
        let gauges: Vec<_> = gauges.iter().copied().flatten().collect();
        (!gauges.is_empty()).then_some(Line::Gauges(gauges))
    };
    let side = |name, percent| Some(Gauge::shield(name, percent));
    let title = Some(Line::text("SHIELDS"));
    let lines = match ship.readouts.shield_faces[..] {
        [front, back, left, right] => vec![
            title,
            row(&[side("FRONT", front)]),
            row(&[side("LEFT", left), hull, side("RIGHT", right)]),
            row(&[side("BACK", back)]),
        ],
        [front, back] => {
            vec![title, row(&[side("FRONT", front)]), row(&[hull]), row(&[side("BACK", back)])]
        }
        [all] => vec![row(&[side("SHIELD", all), hull])],
        // No shields, or a layout that the game doesn't have.
        _ => vec![row(&[hull])],
    };
    let mut lines: Vec<_> = lines.into_iter().flatten().collect();
    let lights: Vec<_> = SYSTEMS.iter().filter_map(|name| ship.readouts.light(name)).collect();
    if !lights.is_empty() {
        if !lines.is_empty() {
            lines.push(Line::Gap);
        }
        lines.push(Line::Warnings(lights));
    }
    if lines.is_empty() {
        return no_data();
    }
    lines.push(Line::Fill);
    lines
}

/// `UtilOpsPage` — the mining, salvage or scanning tools, whichever are in use,
/// and the ore prices. In any other mode there are no tools to show; while the
/// mode is unknown, or a turret, which may be a mining one, the last tools stay.
pub(super) fn util_page() -> Page {
    fn tool(c: &Controls, tool: Tool, label: &str, action: GameAction) -> Option<Face> {
        face(label, false, action).filter(|_| c.tool() == Some(tool))
    }
    fn mining(c: &Controls, label: &str, action: GameAction) -> Option<Face> {
        tool(c, Tool::Mining, label, action)
    }
    fn salvage(c: &Controls, label: &str, action: GameAction) -> Option<Face> {
        tool(c, Tool::Salvage, label, action)
    }
    fn scan(c: &Controls, label: &str, action: GameAction) -> Option<Face> {
        tool(c, Tool::Scan, label, action)
    }
    /// The upper button of a pair, naming what they change.
    fn pair(caption: &'static str, face: Option<Face>) -> Option<Face> {
        face.map(|face| Face { caption: Some(caption), ..face })
    }
    format_row(Page::new())
        // With salvage heads, what belongs to the left one is on the left and to
        // the right one on the right, each head above its modules.
        .with(0, ButtonKind::Live(|c| {
            mining(c, "HEAD", MINING_HEAD)
                .or_else(|| salvage(c, "LEFT", SALVAGE_LEFT))
                .or_else(|| pair("FOCUS", scan(c, "▲", SCAN_FOCUS_UP)))
        }))
        .with(1, ButtonKind::Live(|c| {
            mining(c, "MOD1", MINING_MODULES[0])
                .or_else(|| salvage(c, "L\nMOD", SALVAGE_LEFT_MODULE))
                .or_else(|| scan(c, "▼", SCAN_FOCUS_DOWN))
        }))
        .with(2, ButtonKind::Live(|c| {
            mining(c, "MOD2", MINING_MODULES[1])
                .or_else(|| pair("SPACE", salvage(c, "▲", SALVAGE_WIDER)))
                .or_else(|| scan(c, "SCAN", SCAN))
        }))
        .with(3, ButtonKind::Live(|c| {
            mining(c, "MOD3", MINING_MODULES[2])
                .or_else(|| salvage(c, "▼", SALVAGE_NARROWER))
        }))
        .with(4, ButtonKind::Live(|c| salvage(c, "AIM", SALVAGE_AIM)))
        .with(9, ButtonKind::Live(|c| {
            // Volatile cargo comes from mining, so salvage has the slot, but only
            // for certain: the tools shown can be those of the seat before.
            salvage(c, "ALL\nHEADS", SALVAGE_ALL_HEADS)
                .filter(|_| c.seat_mode == Some(SeatMode::Salvage))
                .or_else(|| {
                    face("S-J", false, JETTISON_VOLATILE)
                })
        }))
        .with(10, ButtonKind::Live(|c| {
            mining(c, "PERM\nMOD", MINING_PERMANENT_MODULE)
                .or_else(|| salvage(c, "STRUC\nMOD", SALVAGE_STRUCTURAL_MODULE))
        }))
        .with(11, ButtonKind::Live(|c| salvage(c, "DSNTG", SALVAGE_DISINTEGRATE)))
        .with(12, ButtonKind::Live(|c| salvage(c, "FRACT", SALVAGE_FRACTURE)))
        .with(13, ButtonKind::LiveOrTrade(
            |c| salvage(c, "R\nMOD", SALVAGE_RIGHT_MODULE),
            TradeKey::Down(Panel::Ore),
        ))
        .with(14, ButtonKind::LiveOrTrade(
            |c| salvage(c, "RIGHT", SALVAGE_RIGHT),
            TradeKey::Up(Panel::Ore),
        ))
        .with(15, ButtonKind::LiveOrTrade(
            |c| salvage(c, "HEAD\nMOD", SALVAGE_HEAD_MODULE),
            TradeKey::OneOre { open: false },
        ))
        .with(16, ButtonKind::LiveOrTrade(
            |c| salvage(c, "AXIS", SALVAGE_AXIS),
            TradeKey::Ores,
        ))
        .with(17, mode::<Util>())
        .with(18, ButtonKind::Live(lights))
        // The radar works in any mode.
        .with(19, action("PING", PING))
        .with_panel(Panel::Ore)
        .with_panel_when(|c| c.tool() != Some(Tool::Salvage))
}

/// `PlayerOpsPage` — the player on foot. The game doesn't report the state of
/// any of these controls, so the buttons are plain.
pub(super) fn player_page() -> Page {
    format_row(Page::new())
        .with(0, action("HELMET", HELMET))
        .with(1, action("VISOR\nWIPE", WIPE_VISOR))
        .with(2, vjoy("GUN\nMODE", VBUTTON_GUN_MODE))
        .with(4, action("LIGHT", FLASHLIGHT))
        .with(10, vjoy("PLAY\nSEAT", VBUTTON_PLAYER_EXIT_SEAT))
        .with(11, vjoy("PIT", VBUTTON_PIT_MENU))
        .with(13, action("HEAD\nRST", HEAD_TRACKING_RESET))
        .with(14, action("HEAD\nTRACK", HEAD_TRACKING))
        .with(15, vjoy("RESPAWN", VBUTTON_RESPAWN))
        .with(17, action("INV", INVENTORY))
        .with(18, action("MOBI\nGLAS", MOBIGLAS))
        .with(19, action("MAP", STAR_MAP))
        .with_readout(player_readout)
}

fn player_readout(ship: &ShipState) -> Vec<Line> {
    let Some(player) = &ship.readouts.player else { return no_data() };
    let mut lines = Vec::new();
    // What can kill in seconds is above what takes hours.
    let vital = |name, percent: Option<u8>| percent.map(|percent| Gauge::vital(name, percent));
    let supply = |name, percent: Option<u8>| percent.map(|percent| Gauge::supply(name, percent));
    let rows = [
        [vital("HEALTH", player.health), vital("O2", player.oxygen)],
        [supply("FOOD", player.food), supply("WATER", player.water)],
    ];
    for row in rows {
        let gauges: Vec<Gauge> = row.into_iter().flatten().collect();
        if !gauges.is_empty() {
            lines.extend([Line::Gauges(gauges), Line::Gap]);
        }
    }
    if let Some(breathable) = player.breathable {
        lines.push(Line::pair("AIR", if breathable { "SAFE" } else { "UNSAFE" }));
    }
    if let Some(crime_stat) = player.crime_stat {
        lines.push(Line::pair("CRIME", crime_stat.to_string()));
    }
    if let Some(place) = &player.place {
        let law = match place.law.as_deref() {
            None => "NONE".to_string(),
            Some("") => "UNKNOWN".to_string(),
            Some(law) => law.to_uppercase(),
        };
        lines.push(Line::pair_of_words("LAW", &law));
        lines.push(Line::pair("ARMISTICE", if place.armistice { "YES" } else { "NO" }));
    }
    if let Some(contract) = &ship.readouts.contract {
        lines.push(Line::Gap);
        lines.extend(Line::wrapped(&contract.title.to_uppercase(), 2));
        lines.extend(contract.seconds_left.map(|left| Line::pair("TIME", countdown(left))));
    }
    if lines.is_empty() {
        return no_data();
    }
    lines.push(Line::Fill);
    lines
}

/// The aiming mark: leading the target or lagging behind it, and one for each gun
/// or one for the group.
fn pip(c: &Controls) -> Option<Face> {
    let word = match (c.lag_pips, c.single_pips) {
        (Reading::Is(false), Reading::Is(false)) => Some("LEAD GRP"),
        (Reading::Is(false), Reading::Is(true)) => Some("LEAD EACH"),
        (Reading::Is(true), Reading::Is(true)) => Some("LAG EACH"),
        (Reading::Is(true), Reading::Is(false)) => Some("LAG GRP"),
        _ => None,
    };
    face(two_lines("PIP", word), false, next_pip(c))
}

/// `WeaponOpsPage` — everything for a fight: targets and aiming, the capacitor
/// split, which the game doesn't report, and an F-16 style stores list.
pub(super) fn weapon_page() -> Page {
    format_row(Page::new())
        // An increment/decrement pair, where the F-16 radar has its range scale.
        .with(0, vjoy("▲", VBUTTON_TGT_CYCLE_ALL_FORWARD))
        .with(1, vjoy("▼", VBUTTON_TGT_CYCLE_ALL_BACK))
        .with_caption(0, "TGT ALL")
        .with(2, vjoy("TGT\nRST", VBUTTON_TGT_CYCLE_ALL_RESET))
        .with(3, ButtonKind::Live(pip))
        .with(4, ButtonKind::Live(|c| switch("PREC", c.precision_lines, PRECISION_LINES)))
        .with(9, eject())
        // 10 is blank: it gets the player up on the pages that have a seat button.
        .with(11, vjoy("PWR\nRST", VBUTTON_POWER_RESET))
        .with(12, vjoy("SHLD\nMAX", VBUTTON_SHIELDS_MAX))
        .with(13, vjoy("ENG\nMAX", VBUTTON_ENGINE_MAX))
        .with(14, vjoy("WPN\nMAX", VBUTTON_WEAPONS_MAX))
        // It calls the target, which is picked here.
        .with(15, action("HAIL", HAIL))
        .with(16, ButtonKind::Live(master_mode))
        .with(17, mode::<Weapons>())
        .with(18, ButtonKind::Live(|c| switch("STGR", c.staggered_fire, STAGGERED_FIRE)))
        .with(19, ButtonKind::Live(|c| {
            choice("GMBL", c.gimbals_locked, ["FIX", "FREE"], GIMBALS)
        }))
        .with_readout(stores_readout)
}

/// Guns that fit in the centre. A ship with more lists one less, and how many are
/// left out.
const GUNS_SHOWN: usize = 10;

/// How well the ship stands, what is left against missiles and whose radar is on
/// it, and the guns: those in the active group highlighted, each with its status:
/// RDY, OFF for no power, or blank.
fn stores_readout(ship: &ShipState) -> Vec<Line> {
    let readouts = &ship.readouts;
    let mut parts = Vec::new();

    let shield = readouts.shield_level.map(|level| Gauge::shield("SHLD", level));
    let gauges: Vec<_> = shield.into_iter().chain(readouts.hull.map(Gauge::hull)).collect();
    if !gauges.is_empty() {
        parts.push(vec![Line::Gauges(gauges)]);
    }

    let stores = readouts.stores.as_ref();
    let charges = |name, left: Option<u32>| left.map_or(String::new(), |left| format!("{name} {left}"));
    let left = charges("DECOY", stores.and_then(|s| s.decoys));
    let right = charges("NOISE", stores.and_then(|s| s.noise));
    let light = readouts.light(RADAR);
    if light.is_some() || !left.is_empty() || !right.is_empty() {
        parts.push(vec![Line::Flanked { left, light, right }]);
    }

    if let Some(stores) = stores {
        let mut lines = Vec::new();
        if !stores.group.is_empty() {
            lines.push(Line::text(stores.group.to_uppercase()));
        }
        let fits = stores.guns.len() <= GUNS_SHOWN;
        let shown = if fits { GUNS_SHOWN } else { GUNS_SHOWN - 1 };
        for gun in stores.guns.iter().take(shown) {
            let status = match (gun.powered, gun.ready) {
                (false, _) => "OFF",
                (true, true) => "RDY",
                (true, false) => "",
            };
            lines.push(Line::entry(gun.name.to_uppercase(), status, gun.selected));
        }
        if !fits {
            lines.push(Line::text(format!("+{} MORE", stores.guns.len() - shown)));
        }
        if !lines.is_empty() {
            parts.push(lines);
        }
    }

    if parts.is_empty() {
        return no_data();
    }
    let mut lines = parts.join(&Line::Gap);
    lines.push(Line::Fill);
    lines
}

/// Every vJoy button in one place, so they can be bound one after another in the
/// game's keybinding menu. Labels start with the vJoy button number, which is
/// how the game names the input. API buttons need no binding, so aren't here.
pub(super) fn binds_page() -> Page {
    fn bind(name: &str, vbutton: u32) -> ButtonKind {
        vjoy(&format!("{vbutton} {name}"), vbutton)
    }
    format_row(Page::new())
        // Left: power, then jump.
        .with(0, bind("ENG MAX", VBUTTON_ENGINE_MAX))
        .with(1, bind("SHLD MAX", VBUTTON_SHIELDS_MAX))
        .with(2, bind("WPN MAX", VBUTTON_WEAPONS_MAX))
        .with(3, bind("PWR RST", VBUTTON_POWER_RESET))
        .with(4, bind("JUMP", VBUTTON_JUMP))
        // Right, bottom to top: on foot, targeting.
        .with(10, bind("RESPAWN", VBUTTON_RESPAWN))
        .with(11, bind("GUN MODE", VBUTTON_GUN_MODE))
        .with(12, bind("TGT RST", VBUTTON_TGT_CYCLE_ALL_RESET))
        .with(13, bind("TGT -", VBUTTON_TGT_CYCLE_ALL_BACK))
        .with(14, bind("TGT +", VBUTTON_TGT_CYCLE_ALL_FORWARD))
        // Top, right to left: PIT, then the PLAYER seat button.
        .with(15, bind("PIT", VBUTTON_PIT_MENU))
        .with(17, bind("PLAY SEAT", VBUTTON_PLAYER_EXIT_SEAT))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::f16::PageRegistry;
    use crate::f16::formats::FormatKey;
    use crate::buttons::{GameOutput, Press};
    use crate::classic::prompts::prompt;
    use std::collections::BTreeSet;
    use std::time::Duration;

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

    /// The game knows these only by number, so a swapped one shows up nowhere else.
    #[test]
    fn every_vjoy_button_has_its_own_number_on_its_page_and_on_binds() {
        #[rustfmt::skip]
        let table: &[(fn() -> Page, u8, &str, u32)] = &[
            (nav_page, 3, "JUMP", 96),
            (weapon_page, 0, "▲", 86),
            (weapon_page, 1, "▼", 87),
            (weapon_page, 2, "TGT RST", 88),
            (weapon_page, 11, "PWR RST", 57),
            (weapon_page, 12, "SHLD MAX", 52),
            (weapon_page, 13, "ENG MAX", 49),
            (weapon_page, 14, "WPN MAX", 55),
            (player_page, 2, "GUN MODE", 95),
            (player_page, 10, "PLAY SEAT", 76),
            (player_page, 11, "PIT", 82),
            (player_page, 15, "RESPAWN", 75),
        ];
        let binds: Vec<String> = binds_page()
            .buttons
            .values()
            .filter_map(|button| match button {
                ButtonKind::VJoy { label, vbutton } => {
                    let label = label.replace('\n', " ");
                    assert!(label.starts_with(&format!("{vbutton} ")), "{label}");
                    Some(label)
                }
                _ => None,
            })
            .collect();
        assert_eq!(binds.len(), table.len());
        for (page, slot, name, number) in table {
            let page = page();
            let Some(ButtonKind::VJoy { label, vbutton }) = page.get(*slot) else {
                panic!("{name} isn't at {slot}")
            };
            assert_eq!((&*label.replace('\n', " "), vbutton), (*name, number));
            let on_binds = match *name {
                "▲" => "TGT +",
                "▼" => "TGT -",
                name => name,
            };
            let wanted = format!("{number} {on_binds}");
            assert!(binds.contains(&wanted), "{wanted} not in {binds:?}");
        }
    }

    /// What `slot` shows and does: label, highlighted, action name.
    fn live(page: &Page, slot: u8, controls: &Controls) -> Option<(String, bool, &'static str)> {
        let Some(ButtonKind::Live(face) | ButtonKind::LiveOrTrade(face, _)) = page.get(slot) else { panic!("slot {slot} isn't live") };
        face(controls).map(|f| (f.label, f.highlighted, f.action.map_or("", |a| a.name)))
    }

    #[test]
    fn a_known_state_sends_the_opposite_and_an_unknown_one_toggles() {
        let page = nav_page();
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
        let page = weapon_page();
        let show = |staggered_fire| {
            live(&page, 18, &Controls { staggered_fire, ..Default::default() }).unwrap()
        };
        assert_eq!(show(Reading::Is(true)), ("STGR".into(), true, "v_weapon_staggered_fire_off"));
        assert_eq!(show(Reading::Is(false)), ("STGR".into(), false, "v_weapon_staggered_fire_on"));
        assert_eq!(show(Reading::Unknown), ("STGR".into(), false, "v_weapon_staggered_fire_toggle"));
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
            ..Default::default()
        };
        let shown = |page: &Page, slot| {
            let (label, _, action) = live(page, slot, &controls).unwrap();
            (label.replace('\n', " "), action)
        };
        let (ship, weapon) = (ship_page(), weapon_page());
        assert_eq!(shown(&ship, 0), ("DOOR OPEN".into(), "v_close_all_doors"));
        assert_eq!(shown(&ship, 1), ("LOCKS LKD".into(), "v_unlock_all_doors"));
        assert_eq!(shown(&weapon, 19), ("GMBL FIX".into(), "v_weapon_gimbals_state_set_unlocked"));
    }

    /// Four presses go through all four settings, each changing one of the two.
    #[test]
    fn pip_steps_through_its_settings_one_change_at_a_time() {
        let page = weapon_page();
        let show = |lag_pips, single_pips| {
            live(&page, 3, &Controls { lag_pips, single_pips, ..Default::default() }).unwrap()
        };
        let (mut lag, mut each) = (false, false);
        let mut seen = Vec::new();
        for _ in 0..4 {
            let (label, lit, action) = show(Reading::Is(lag), Reading::Is(each));
            assert!(!lit);
            seen.push(label);
            match action {
                "v_weapon_pip_set_lag" => lag = true,
                "v_weapon_pip_set_lead" => lag = false,
                "v_weapon_pip_combination_type_set_single" => each = true,
                "v_weapon_pip_combination_type_set_combined_weapon_group" => each = false,
                other => panic!("{other}"),
            }
        }
        assert_eq!(seen, ["PIP\nLEAD GRP", "PIP\nLEAD EACH", "PIP\nLAG EACH", "PIP\nLAG GRP"]);
        assert_eq!((lag, each), (false, false), "back where it started");
        let unknown = ("PIP".to_string(), false, "v_weapon_pip_toggle_lead_lag");
        assert_eq!(show(Reading::Unknown, Reading::Unknown), unknown);
    }

    /// Each switch reads its own system and turns that one on or off, and never
    /// turns it off with a tap.
    #[test]
    fn turning_power_off_always_takes_a_hold() {
        let page = ship_page();
        let states = [Reading::Unknown, Reading::NotFitted, Reading::Is(true), Reading::Is(false)];
        let base = Controls::default();
        type With = fn(Controls, Reading<bool>) -> Controls;
        #[rustfmt::skip]
        let table: [(u8, &str, &str, &str, With); 4] = [
            (11, "ALL\nPWR", "ALL POWER OFF", "v_power_set", |c, all_power| Controls { all_power, ..c }),
            (12, "SHLD\nPWR", "SHIELD POWER OFF", "v_power_set_shields", |c, shields| Controls { shields, ..c }),
            (13, "ENG\nPWR", "ENGINE POWER OFF", "v_power_set_thrusters", |c, engines| Controls { engines, ..c }),
            (14, "WPN\nPWR", "WEAPON POWER OFF", "v_power_set_weapons", |c, weapons| Controls { weapons, ..c }),
        ];
        for (slot, label, title, name, with) in table {
            for state in states {
                let Some(ButtonKind::Live(face)) = page.get(slot) else { panic!("slot {slot}") };
                let face = face(&with(base, state));
                assert_eq!(face.is_none(), state == Reading::NotFitted);
                let Some(face) = face else { continue };
                assert_eq!((&*face.label, face.highlighted), (label, state == Reading::Is(true)));
                let (action, on) = (face.action.unwrap(), format!("{name}_on"));
                // The three groups can be on, whatever is said of them all.
                if state == Reading::Is(false) && slot != 11 {
                    assert_eq!((action.name, action.press), (&*on, Press::Tap));
                    continue;
                }
                assert_eq!(action.name, format!("{name}_off"));
                let Press::Confirm { hold, tap, tap_within, .. } = action.press else { panic!("no hold") };
                assert_eq!(prompt(action.name).title, title);
                assert_eq!((hold, tap.unwrap()), (Duration::from_secs(1), &*on));
                assert_eq!(tap_within, Some(POWER_TAP));
            }
        }
    }

    /// The buttons that always send the same action, by page and slot. A swapped
    /// or misspelt name shows up nowhere else.
    #[test]
    fn every_plain_button_sends_what_it_says() {
        #[rustfmt::skip]
        let pages: &[(Page, &[(u8, &str, &str)])] = &[
            (nav_page(), &[
                (10, "SHIP SEAT", "v_emergency_exit"),
                (11, "LOAD AREA", "v_atc_loading_area_request"),
                (12, "DOCK REQ", "v_toggle_docking_request"),
                (13, "ATC", "v_atc_request"),
                (14, "RDY", "v_flightready"),
                (19, "MAP", "v_starmap"),
            ]),
            (weapon_page(), &[(9, "EJECT", "v_eject"), (15, "HAIL", "v_target_hail")]),
            (ship_page(), &[(4, "SELF DEST", "v_self_destruct"), (9, "EJECT", "v_eject")]),
            (player_page(), &[
                (0, "HELMET", "toggleEquipHelmet"),
                (1, "VISOR WIPE", "visor_wipe"),
                (4, "LIGHT", "toggle_flashlight"),
                (13, "HEAD RST", "headtrack_recenter_device"),
                (14, "HEAD TRACK", "headtrack_enabled"),
                (17, "INV", "pc_pit_inventory"),
                (18, "MOBI GLAS", "mobiglas"),
                (19, "MAP", "v_starmap"),
            ]),
            (flight_controls_page(), &[
                (12, "V", "v_ifcs_speed_limiter_down"),
                (13, "Λ", "v_ifcs_speed_limiter_up"),
                (16, "G RST", "v_ifcs_reset_gmeter_max"),
            ]),
            (util_page(), &[(19, "PING", "v_invoke_ping")]),
        ];
        for (page, wanted) in pages {
            let mut found: Vec<_> = page
                .buttons
                .iter()
                .filter_map(|(slot, button)| match button {
                    ButtonKind::GameAction { label, action } => {
                        // The prompt has room for more, but must name the same thing.
                        if let Press::Confirm { .. } = action.press {
                            assert_eq!(prompt(action.name).title[..2], label[..2]);
                        }
                        Some((*slot, label.replace('\n', " "), action.name))
                    }
                    _ => None,
                })
                .collect();
            found.sort();
            let found: Vec<_> = found.iter().map(|(at, label, name)| (*at, &**label, *name)).collect();
            assert_eq!(found, *wanted);
        }
    }

    #[test]
    fn the_mode_menu_highlights_the_current_mode_and_returns_to_its_page() {
        let mut registry = PageRegistry::default();
        register(&mut registry);
        let controls = Controls { seat_mode: Some(SeatMode::Mining), ..Default::default() };
        for (above, menu) in [
            (PG_NAV_OPS, PG_SEAT_MODE),
            (PG_WEAPON_OPS, PG_WEAPON_SEAT_MODE),
            (PG_UTIL_OPS, PG_UTIL_SEAT_MODE),
        ] {
            // MODE is in the same place on both, so that a second press goes back.
            let Some(ButtonKind::Live(mode)) = registry.get(above).unwrap().get(17) else {
                panic!("{above:?} has no MODE")
            };
            let mode = mode(&controls).unwrap();
            assert_eq!((mode.label.as_str(), mode.goes_to), ("MODE\nMINE", Some(menu)));
            assert_eq!((mode.highlighted, mode.action), (false, None));

            let page = registry.get(menu).unwrap();
            let faces: Vec<Face> = page
                .buttons
                .values()
                .filter_map(|b| if let ButtonKind::Live(face) = b { face(&controls) } else { None })
                .collect();
            assert_eq!(faces.len(), 11);
            assert!(faces.iter().all(|f| f.goes_to == Some(above)));
            let mut lit: Vec<_> =
                faces.iter().filter(|f| f.highlighted).map(|f| f.label.as_str()).collect();
            lit.sort();
            assert_eq!(lit, ["MINE", "MODE\nMINE"]);
            assert!(live(page, 17, &controls).unwrap().1, "MODE is lit on the menu");
        }
    }

    /// In every state of the drive: from the seat for flying, in quantum mode, in
    /// a turret and with the mode not reported.
    #[test]
    fn qd_takes_the_next_step_of_a_quantum_trip() {
        use QuantumPhase as Phase;
        let page = nav_page();
        let (go, quantum) = ("v_toggle_qdrive_engagement", "v_set_quantum_mode");
        let nav = "v_master_mode_set_nav";
        for (phase, word, in_flight, in_quantum) in [
            (Phase::Off, "OFF", go, go),
            (Phase::Standby, "STBY", nav, nav),
            (Phase::Spooling, "SPOOL", quantum, go),
            (Phase::Spooled, "SPLD", quantum, go),
            (Phase::Calibrating, "CAL", go, go),
            (Phase::Ready, "RDY", go, go),
            (Phase::Aligning, "ALGN", go, go),
            (Phase::Traveling, "TRVL", go, go),
            (Phase::Cooldown, "COOL", go, "v_set_flight_mode"),
        ] {
            let show = |seat_mode| {
                let quantum = Reading::Is(phase);
                live(&page, 18, &Controls { quantum, seat_mode, ..Default::default() }).unwrap()
            };
            let is = |action| (format!("QD\n{word}"), false, action);
            assert_eq!(show(Some(SeatMode::Flight)), is(in_flight));
            assert_eq!(show(Some(SeatMode::Quantum)), is(in_quantum));
            let unsure = if phase == Phase::Standby { nav } else { go };
            assert_eq!(show(Some(SeatMode::Turret)), is(unsure));
            assert_eq!(show(None), is(unsure));
        }
        // From any other seat that flies, as from the one for flying.
        for seat_mode in [SeatMode::Guns, SeatMode::Scan, SeatMode::Mining, SeatMode::Salvage] {
            let quantum = Reading::Is(Phase::Spooled);
            let controls = Controls { quantum, seat_mode: Some(seat_mode), ..Default::default() };
            assert_eq!(live(&page, 18, &controls).unwrap().2, "v_set_quantum_mode");
        }
        let show = |quantum| live(&page, 18, &Controls { quantum, ..Default::default() });
        assert_eq!(show(Reading::Unknown), Some(("QD".into(), false, go)));
        assert_eq!(show(Reading::NotFitted), None);
    }

    #[test]
    fn nav_shows_the_flight_and_only_what_the_game_reports() {
        use crate::ship::{Boost, Flight, Quantum, Readouts};
        let flight = Flight {
            speed: 210,
            radar_altitude: None,
            altitude: None,
            climb: Some(12),
            boost: None,
            heading: 7,
            hydrogen_fuel: Some(80),
            quantum_fuel: None,
            g: None,
        };
        let quantum = Quantum {
            spool: 100,
            calibration: 40,
            destination: Some("Hurston".into()),
            eta_seconds: Some(125),
            metres: None,
        };
        let readouts =
            Readouts { flight: Some(flight), quantum: Some(quantum), ..Default::default() };
        let controls =
            Controls { quantum: Reading::Is(QuantumPhase::Calibrating), ..Default::default() };
        let mut ship = ShipState { controls, readouts, ..Default::default() };
        let gauges = |gauges: &[Gauge]| vec![Line::Gauges(gauges.to_vec())];
        let compass = |corners: [Option<(&'static str, &str)>; 4]| {
            let corners = corners.map(|corner| corner.map(|(name, value)| (name, value.into())));
            vec![Line::Gap, Line::Compass { heading: 7, corners }, Line::Gap]
        };
        assert_eq!(
            nav_readout(&ship),
            [
                gauges(&[Gauge::fuel("H2", 80)]),
                compass([Some(("SPD", "210 M/S")), None, None, None]),
                vec![Line::text("TO HURSTON"), Line::pair("ETA", "2:05")],
                gauges(&[Gauge::filling("SPOOL", 100), Gauge::filling("CAL", 40)]),
                vec![Line::Fill],
            ]
            .concat()
        );
        assert_eq!(nav_readout(&ShipState::default()), [Line::text("NO DATA")]);

        // Ready to go, both are full; on the way, they say nothing any more.
        for (phase, shown) in [
            (QuantumPhase::Standby, false),
            (QuantumPhase::Spooling, true),
            (QuantumPhase::Ready, true),
            (QuantumPhase::Aligning, false),
            (QuantumPhase::Traveling, false),
        ] {
            ship.controls.quantum = Reading::Is(phase);
            let dials = nav_readout(&ship).iter().filter(|l| matches!(l, Line::Gauges(_))).count();
            assert_eq!(dials, if shown { 2 } else { 1 }, "{phase:?}");
        }

        ship.readouts.quantum = None;
        let flight = ship.readouts.flight.as_mut().unwrap();
        flight.radar_altitude = Some(900);
        flight.altitude = Some(25_340);
        flight.quantum_fuel = Some(63);
        flight.boost = Some(Boost { reserve: 9, low: true });
        let low = Gauge { level: Level::Low, ..Gauge::new("BOOST", 9) };
        assert_eq!(
            nav_readout(&ship),
            [
                gauges(&[Gauge::fuel("H2", 80), Gauge::fuel("QF", 63), low]),
                compass([
                    Some(("SPD", "210 M/S")),
                    Some(("ALT", "25.3 KM")),
                    Some(("VS", "+12 M/S")),
                    Some(("RALT", "900 M")),
                ]),
                vec![Line::Fill],
            ]
            .concat()
        );
    }

    #[test]
    fn distances_pick_a_readable_unit() {
        assert_eq!(distance(19.24e9), "19.2 GM");
        assert_eq!(distance(42.4e6), "42 MM");
        assert_eq!(distance(1500.0), "2 KM");
    }

    #[test]
    fn speeds_and_heights_fit_beside_the_compass() {
        assert_eq!(speed(9_999), "9999 M/S");
        assert_eq!(speed(-10_000), "-10 KM/S");
        assert_eq!(speed(999_999), "999 KM/S");
        assert_eq!(speed(299_792_458), "299 MM/S");
        assert_eq!(height(999_949), "999.9 KM");
        assert_eq!(height(1_234_567), "1234 KM");
        for metres in [-9_999, -10_000, -99_949, -100_000, 9_999, 10_000, 999_949, 1_000_000] {
            assert!(height(metres).len() <= 8, "{}", height(metres));
        }
    }

    #[test]
    fn the_shields_are_around_the_hull_as_on_the_ship() {
        use crate::ship::Readouts;
        let show = |shield_faces: &[u8], hull| {
            let readouts =
                Readouts { shield_faces: shield_faces.to_vec(), hull, ..Default::default() };
            let mut lines = ship_readout(&ShipState { readouts, ..Default::default() });
            // At the end, to keep the rest at the top.
            lines.pop_if(|line| *line == Line::Fill);
            lines
        };
        let row = |gauges: &[(&'static str, u8)]| {
            let gauge = |(name, percent): &(&'static str, u8)| match *name {
                "HULL" => Gauge::hull(*percent),
                _ => Gauge::shield(name, *percent),
            };
            Line::Gauges(gauges.iter().map(gauge).collect())
        };
        // The game's order is front, back, left, right.
        assert_eq!(
            show(&[1, 2, 3, 4], Some(87)),
            [
                Line::text("SHIELDS"),
                row(&[("FRONT", 1)]),
                row(&[("LEFT", 3), ("HULL", 87), ("RIGHT", 4)]),
                row(&[("BACK", 2)]),
            ]
        );
        assert_eq!(
            show(&[1, 2], Some(87)),
            [Line::text("SHIELDS"), row(&[("FRONT", 1)]), row(&[("HULL", 87)]), row(&[("BACK", 2)])]
        );
        assert_eq!(show(&[1], Some(87)), [row(&[("SHIELD", 1), ("HULL", 87)])]);
        assert_eq!(show(&[], Some(87)), [row(&[("HULL", 87)])]);
        assert_eq!(show(&[1], None), [row(&[("SHIELD", 1)])]);
        assert_eq!(show(&[], None), [Line::text("NO DATA")]);
    }

    #[test]
    fn the_ship_page_has_the_lights_of_its_own_systems() {
        use crate::ship::{Readouts, Warning};
        let show = |hull, warnings: &[(&'static str, Warning)]| {
            let readouts = Readouts { hull, warnings: warnings.to_vec(), ..Default::default() };
            ship_readout(&ShipState { readouts, ..Default::default() })
        };
        let (minor, off, major) = (Warning::Minor, Warning::Off, Warning::Major);
        let lights = [("PWR", minor), ("SHLD", off), ("RADR", major), ("HIT", major)];
        let own = Line::Warnings(vec![("PWR", minor), ("SHLD", off)]);
        assert_eq!(
            show(Some(87), &lights),
            [Line::Gauges(vec![Gauge::hull(87)]), Line::Gap, own.clone(), Line::Fill]
        );
        assert_eq!(show(None, &lights), [own, Line::Fill]);
        assert_eq!(show(None, &[("RADR", major)]), no_data());
    }

    #[test]
    fn the_weapon_page_shows_the_ship_the_threats_and_the_guns() {
        use crate::ship::{Gun, Readouts, Stores, Warning};
        let gun = |name: &str, powered, ready, selected| Gun {
            name: name.into(),
            powered,
            ready,
            selected,
        };
        let guns = vec![
            gun("Panther", true, true, true),
            gun("Panther", true, false, false),
            gun("Gatling", false, true, false),
        ];
        let stores = Stores { group: "Group 1".into(), guns, decoys: Some(24), noise: Some(0) };
        let mut readouts = Readouts {
            // Not the average, which is 85.
            shield_faces: vec![100, 70],
            shield_level: Some(60),
            hull: Some(87),
            stores: Some(stores),
            warnings: vec![("PWR", Warning::Major), ("RADR", Warning::Minor)],
            ..Default::default()
        };
        let show = |readouts: &Readouts| {
            stores_readout(&ShipState { readouts: readouts.clone(), ..Default::default() })
        };
        let flanked = |left: &str, light, right: &str| Line::Flanked {
            left: left.into(),
            light,
            right: right.into(),
        };
        let radar = Some(("RADR", Warning::Minor));
        assert_eq!(
            show(&readouts),
            [
                Line::Gauges(vec![Gauge::shield("SHLD", 60), Gauge::hull(87)]),
                Line::Gap,
                flanked("DECOY 24", radar, "NOISE 0"),
                Line::Gap,
                Line::text("GROUP 1"),
                Line::entry("PANTHER", "RDY", true),
                Line::entry("PANTHER", "", false),
                Line::entry("GATLING", "OFF", false),
                Line::Fill,
            ]
        );

        // As many as fit, and then one less to make room for the number left out.
        let guns_shown = |readouts: &mut Readouts, count| {
            readouts.stores.as_mut().unwrap().guns = vec![gun("Panther", true, true, true); count];
            let lines = show(readouts);
            let more = lines.contains(&Line::text(format!("+{} MORE", count - count.min(9))));
            (lines.iter().filter(|line| matches!(line, Line::Pair { .. })).count(), more)
        };
        assert_eq!(guns_shown(&mut readouts, 10), (10, false));
        assert_eq!(guns_shown(&mut readouts, 11), (9, true));

        readouts.stores = Some(Stores { decoys: None, noise: None, ..Default::default() });
        readouts.shield_level = None;
        let expected = [
            Line::Gauges(vec![Gauge::hull(87)]),
            Line::Gap,
            flanked("", radar, ""),
            Line::Fill,
        ];
        assert_eq!(show(&readouts), expected);
        assert_eq!(show(&Readouts::default()), no_data());
    }

    #[test]
    fn the_player_page_has_a_gauge_for_each_vital_the_game_gives() {
        use crate::ship::{Player, Readouts};
        let show = |[health, oxygen, food, water]: [Option<u8>; 4]| {
            let (breathable, crime_stat, place) = (None, None, None);
            let player =
                Some(Player { health, oxygen, food, water, breathable, crime_stat, place });
            let readouts = Readouts { player, ..Default::default() };
            player_readout(&ShipState { readouts, ..Default::default() })
        };
        assert_eq!(
            show([Some(92), Some(100), Some(61), Some(48)]),
            [
                Line::Gauges(vec![Gauge::vital("HEALTH", 92), Gauge::vital("O2", 100)]),
                Line::Gap,
                Line::Gauges(vec![Gauge::supply("FOOD", 61), Gauge::supply("WATER", 48)]),
                Line::Gap,
                Line::Fill,
            ]
        );
        assert_eq!(
            show([None, None, None, Some(5)]),
            [Line::Gauges(vec![Gauge::supply("WATER", 5)]), Line::Gap, Line::Fill]
        );
        assert_eq!(show([None; 4]), no_data());
    }

    #[test]
    fn the_player_page_shows_the_law_and_the_contract() {
        use crate::ship::{Contract, Place, Player, Readouts};
        let place = |law: Option<&str>, armistice| {
            Some(Place { law: law.map(str::to_string), armistice })
        };
        let show = |place, contract| {
            let player = Some(Player {
                health: Some(90),
                oxygen: None,
                food: None,
                water: None,
                breathable: None,
                crime_stat: None,
                place,
            });
            let readouts = Readouts { player, contract, ..Default::default() };
            let lines = player_readout(&ShipState { readouts, ..Default::default() });
            // Without the health gauge, the space below it, and the one at the end.
            assert_eq!(lines.last(), Some(&Line::Fill));
            lines[2..lines.len() - 1].to_vec()
        };
        assert_eq!(show(None, None), []);
        assert_eq!(
            show(place(None, false), None),
            [Line::pair("LAW", "NONE"), Line::pair("ARMISTICE", "NO")]
        );
        assert_eq!(show(place(Some(""), false), None)[0], Line::pair("LAW", "UNKNOWN"));
        let title = "Combat Gauntlet - Scenario #3".to_string();
        assert_eq!(
            show(place(Some("UEE"), true), Some(Contract { title, seconds_left: Some(3_725) })),
            [
                Line::pair("LAW", "UEE"),
                Line::pair("ARMISTICE", "YES"),
                Line::Gap,
                Line::text("COMBAT GAUNTLET - SCENARIO"),
                Line::text("#3"),
                Line::pair("TIME", "1:02:05"),
            ]
        );
    }

    /// The row's own slots must be free on every page that has it, and every
    /// page must lead back to the menu one way or another.
    #[test]
    fn every_page_in_the_menu_has_a_way_back_to_it() {
        let mut registry = PageRegistry::default();
        register(&mut registry);
        let picks: Vec<PageId> = registry
            .get(PG_ROOT)
            .unwrap()
            .buttons
            .values()
            .filter_map(|b| match b {
                ButtonKind::Format(FormatKey::Pick(page)) => Some(*page),
                _ => None,
            })
            .collect();
        assert_eq!(picks.len(), 7);
        let all = [
            (PG_NAV_OPS, "NAV"),
            (PG_WEAPON_OPS, "WPN"),
            (PG_SHIP_OPS, "SHIP"),
            (PG_UTIL_OPS, "UTIL"),
            (PG_PLAYER_OPS, "PLYR"),
            (PG_COMMODITY, "TRDE"),
            (PG_BINDS, "BINDS"),
        ];
        for (page, name) in all {
            assert!(picks.contains(&page), "{name} isn't in the menu");
            let face = crate::f16::formats::Formats::default().face(FormatKey::Pick(page), false);
            assert_eq!(face.unwrap().0, name);
        }
        for id in picks.into_iter().chain([
            PG_FLIGHT_CONTROLS,
            PG_SEAT_MODE,
            PG_WEAPON_SEAT_MODE,
            PG_UTIL_SEAT_MODE,
            PG_UTIL_ORE,
            PG_COMMODITY_CONTROL,
            PG_COMMODITY_PLANETS,
        ]) {
            let page = registry.get(id).unwrap();
            let row = [
                (5, FormatKey::Swap),
                (6, FormatKey::Slot(0)),
                (7, FormatKey::Slot(1)),
                (8, FormatKey::Slot(2)),
            ];
            let has_row = row.iter().all(|(slot, key)| {
                matches!(page.get(*slot), Some(ButtonKind::Format(k)) if k == key)
            });
            assert!(has_row, "{id:?}");
        }
    }

    /// A second press of SWAP must swap back, whatever page came over.
    #[test]
    fn swap_is_in_the_same_place_on_every_game_page() {
        let mut registry = PageRegistry::default();
        register(&mut registry);
        for page in registry.pages_mut() {
            let is_swap = matches!(page.get(5), Some(ButtonKind::Format(FormatKey::Swap)));
            assert!(is_swap, "slot 5 is {:?}", page.get(5));
        }
    }

    /// A hand finds a button without looking, so one that is on several pages is in
    /// the same place on each.
    #[test]
    fn a_button_is_in_the_same_place_on_every_page_that_has_it() {
        use std::collections::BTreeMap;
        let pages = [
            nav_page(),
            flight_controls_page(),
            weapon_page(),
            ship_page(),
            util_page(),
            player_page(),
        ];
        let mut places: BTreeMap<String, BTreeSet<u8>> = BTreeMap::new();
        for (slot, button) in pages.iter().flat_map(|page| &page.buttons) {
            for tool in [Tool::Mining, Tool::Salvage] {
                let controls = Controls { last_tool: tool, ..Default::default() };
                let name = match button {
                    ButtonKind::Live(face) | ButtonKind::LiveOrTrade(face, _) => {
                        let Some(face) = face(&controls) else { continue };
                        if !matches!(&*face.label, "▲" | "▼") { face.label } else { continue }
                    }
                    ButtonKind::VJoy { vbutton, .. } => format!("vJoy {vbutton}"),
                    ButtonKind::GameAction { action, .. } => action.name.to_string(),
                    ButtonKind::PageSelect { label, .. } => label.clone(),
                    _ => continue,
                };
                places.entry(name).or_default().insert(*slot);
            }
        }
        // On UTIL it is next to PING instead.
        assert_eq!(places.remove("LIGHTS"), Some([4, 18].into()));
        let several: Vec<_> = places.iter().filter(|(_, slots)| slots.len() > 1).collect();
        assert!(several.is_empty(), "{several:?}");
        assert_eq!(places["v_eject"], [9].into());
        // Where WPN has a MAX button, SHIP has the power switch of the same system.
        let at = |page: &Page, slot| match page.get(slot) {
            Some(ButtonKind::VJoy { label, .. }) => label.split('\n').next().unwrap().to_string(),
            Some(ButtonKind::Live(face)) => {
                face(&Controls::default()).unwrap().label.split('\n').next().unwrap().to_string()
            }
            other => panic!("{other:?}"),
        };
        for slot in 12..=14 {
            assert_eq!(at(&weapon_page(), slot), at(&ship_page(), slot));
        }
        for page in [weapon_page(), ship_page()] {
            assert!(page.get(10).is_none(), "a seat button's place on other pages");
        }
    }

    /// Every button that shows a setting: what it sends with the setting
    /// unknown, off and on.
    #[test]
    fn every_setting_sends_the_right_action_in_every_state() {
        fn all(on: Reading<bool>) -> Controls {
            let part = match on {
                Reading::Is(true) => Reading::Is(Deploy::Deployed),
                Reading::Is(false) => Reading::Is(Deploy::Retracted),
                _ => Reading::Unknown,
            };
            Controls {
                gear: part,
                vtol: part,
                wings: part,
                lights: on,
                doors_open: on,
                doors_locked: on,
                coupled: on,
                esp: on,
                gravity_compensation: on,
                g_safe: on,
                cruise: on,
                speed_limiter: on,
                proximity_assist: on,
                stability: on,
                wind_compensation: on,
                command_behaviour: on,
                light_amplification: on,
                gimbals_locked: on,
                precision_lines: on,
                staggered_fire: on,
                ..Default::default()
            }
        }
        // page, slot, name, unknown, off, on
        #[rustfmt::skip]
        let table: &[(fn() -> Page, u8, &str, &str, &str, &str)] = &[
            (nav_page, 0, "GEAR", "v_toggle_landing_system", "v_deploy_landing_system", "v_retract_landing_system"),
            (nav_page, 1, "WING", "v_transform_cycle", "v_transform_deploy", "v_transform_retract"),
            (nav_page, 4, "LIGHTS", "v_lights", "v_lights_on", "v_lights_off"),
            (nav_page, 2, "VTOL", "v_vtol_toggle", "v_vtol_on", "v_vtol_off"),
            (ship_page, 0, "DOOR", "v_toggle_all_doors", "v_open_all_doors", "v_close_all_doors"),
            (ship_page, 1, "LOCKS", "v_toggle_all_doorlocks", "v_lock_all_doors", "v_unlock_all_doors"),
            (util_page, 18, "LIGHTS", "v_lights", "v_lights_on", "v_lights_off"),
            (weapon_page, 4, "PREC", "v_weapon_pip_prec_line_toggle", "v_weapon_pip_prec_line_on", "v_weapon_pip_prec_line_off"),
            (weapon_page, 18, "STGR", "v_weapon_staggered_fire_toggle", "v_weapon_staggered_fire_on", "v_weapon_staggered_fire_off"),
            (weapon_page, 19, "GMBL", "v_weapon_gimbals_state_toggle", "v_weapon_gimbals_state_set_locked", "v_weapon_gimbals_state_set_unlocked"),
            (flight_controls_page, 4, "LT AMP", "v_light_amplification_toggle", "v_light_amplification_on", "v_light_amplification_off"),
            (flight_controls_page, 11, "CRUIS", "v_ifcs_throttle_swap_mode", "v_ifcs_throttle_swap_mode", "v_ifcs_throttle_swap_mode"),
            (flight_controls_page, 10, "PROX", "v_ifcs_proximity_assist_toggle", "v_ifcs_proximity_assist_toggle", "v_ifcs_proximity_assist_toggle"),
            (flight_controls_page, 18, "WIND", "v_ifcs_wind_compensation_toggle", "v_ifcs_wind_compensation_toggle", "v_ifcs_wind_compensation_toggle"),
            (flight_controls_page, 2, "CMD", "v_ifcs_command_toggle", "v_ifcs_command_on", "v_ifcs_command_off"),
            (flight_controls_page, 1, "STAB", "v_ifcs_stability_toggle", "v_ifcs_stability_toggle", "v_ifcs_stability_toggle"),
            (flight_controls_page, 0, "CPLD", "v_ifcs_vector_decoupling_toggle", "v_ifcs_vector_decoupling_toggle", "v_ifcs_vector_decoupling_toggle"),
            (flight_controls_page, 14, "SPD LIM", "v_ifcs_speed_limiter_toggle", "v_ifcs_speed_limiter_toggle", "v_ifcs_speed_limiter_toggle"),
            (flight_controls_page, 3, "ESP", "v_ifcs_toggle_esp", "v_ifcs_toggle_esp", "v_ifcs_toggle_esp"),
            (flight_controls_page, 17, "G SAFE", "v_ifcs_toggle_gforce_safety", "v_ifcs_toggle_gforce_safety", "v_ifcs_toggle_gforce_safety"),
            (flight_controls_page, 19, "G COMP", "v_ifcs_gravity_compensation_toggle", "v_ifcs_gravity_compensation_toggle", "v_ifcs_gravity_compensation_toggle"),
        ];
        for (page, slot, name, unknown, off, on) in table {
            let page = page();
            let states = [Reading::Unknown, Reading::Is(false), Reading::Is(true)];
            let sent = states.map(|state| live(&page, *slot, &all(state)).unwrap());
            assert_eq!(sent.each_ref().map(|(_, _, action)| *action), [*unknown, *off, *on]);
            // One state, one way of showing it: a word or a highlight.
            let [unknown, off, on] = sent;
            assert!(unknown.0.replace('\n', " ").starts_with(name), "{} at {name}", unknown.0);
            assert!(!unknown.1 && !off.1, "{}", off.0);
            assert_ne!(on.0 != off.0, on.1, "{} / {}", off.0, on.0);
            assert_eq!(on.0 == unknown.0, on.1, "{} / {}", unknown.0, on.0);
        }
    }

    /// Each setting is read from its own field: with only that one on, only its
    /// own button lights up.
    #[test]
    fn each_highlight_follows_its_own_setting() {
        let on = Reading::Is(true);
        let base = Controls::default();
        #[rustfmt::skip]
        let table: &[(fn() -> Page, u8, Controls)] = &[
            (ship_page, 13, Controls { engines: on, ..base }),
            (ship_page, 12, Controls { shields: on, ..base }),
            (ship_page, 11, Controls { all_power: on, ..base }),
            (ship_page, 14, Controls { weapons: on, ..base }),
            (weapon_page, 4, Controls { precision_lines: on, ..base }),
            (weapon_page, 18, Controls { staggered_fire: on, ..base }),
            (flight_controls_page, 11, Controls { cruise: on, ..base }),
            (flight_controls_page, 10, Controls { proximity_assist: on, ..base }),
            (flight_controls_page, 18, Controls { wind_compensation: on, ..base }),
            (flight_controls_page, 2, Controls { command_behaviour: on, ..base }),
            (flight_controls_page, 4, Controls { light_amplification: on, ..base }),
            (flight_controls_page, 1, Controls { stability: on, ..base }),
            (flight_controls_page, 0, Controls { coupled: on, ..base }),
            (flight_controls_page, 14, Controls { speed_limiter: on, ..base }),
            (flight_controls_page, 3, Controls { esp: on, ..base }),
            (flight_controls_page, 17, Controls { g_safe: on, ..base }),
            (flight_controls_page, 19, Controls { gravity_compensation: on, ..base }),
        ];
        for (page, slot, controls) in table {
            let page = page();
            let lit: Vec<u8> = (0..20)
                .filter(|slot| match page.get(*slot) {
                    Some(ButtonKind::Live(face)) => {
                        face(controls).is_some_and(|f| f.highlighted && f.action.is_some())
                    }
                    _ => false,
                })
                .collect();
            assert_eq!(lit, [*slot]);
        }
    }

    #[test]
    fn risky_actions_need_a_hold_and_have_no_tap() {
        let mut registry = PageRegistry::default();
        register(&mut registry);
        let mut guarded = Vec::new();
        for button in registry.pages_mut().flat_map(|page| page.buttons.values()) {
            let Some(GameOutput::Action(action)) = button.output(&Controls::default()) else {
                continue;
            };
            let final_ones =
                ["v_self_destruct", "v_jettison_volatile_cargo", "v_eject", "v_emergency_exit"];
            if final_ones.contains(&action.name) {
                let Press::Confirm { hold, tap, .. } = action.press else {
                    panic!("{} fires on a tap", action.name)
                };
                assert_eq!((hold, tap), (CONFIRM_HOLD, None));
                guarded.push(action.name);
            }
        }
        guarded.sort();
        guarded.dedup();
        let all = ["v_eject", "v_emergency_exit", "v_jettison_volatile_cargo", "v_self_destruct"];
        assert_eq!(guarded, all);
    }

    #[test]
    fn util_shows_the_tools_of_the_current_mode() {
        let page = util_page();
        let shown = |seat_mode, last_tool| {
            let controls = Controls { seat_mode, last_tool, ..Default::default() };
            let mut labels: Vec<String> = [0, 1, 2, 3, 4, 9, 10, 11, 12, 13, 14, 15, 16]
                .into_iter()
                .filter_map(|slot| live(&page, slot, &controls))
                .map(|(label, on, action)| {
                    format!("{}{} {action}", label.replace('\n', " "), if on { "*" } else { "" })
                })
                .collect();
            labels.push(format!("ores {}", page.shown_panel(&controls).is_some()));
            labels
        };
        let mining = [
            "HEAD v_toggle_mining_laser_type",
            "MOD1 v_mining_use_consumable1",
            "MOD2 v_mining_use_consumable2",
            "MOD3 v_mining_use_consumable3",
            "S-J v_jettison_volatile_cargo",
            "PERM MOD v_mining_use_permanent_modifier",
        ];
        let scan = [
            "▲ v_inc_scan_focus_level",
            "▼ v_dec_scan_focus_level",
            "SCAN v_scanning_trigger_scan",
            "S-J v_jettison_volatile_cargo",
        ];
        let salvage = [
            "LEFT v_salvage_focus_left",
            "L MOD v_salvage_cycle_modifiers_left",
            "▲ v_salvage_increase_beam_spacing",
            "▼ v_salvage_decrease_beam_spacing",
            "AIM v_salvage_toggle_gimbal_mode",
            "ALL HEADS v_salvage_focus_all_heads",
            "STRUC MOD v_salvage_cycle_modifiers_structural",
            "DSNTG v_salvage_focus_disintegrate",
            "FRACT v_salvage_focus_fracture",
            "R MOD v_salvage_cycle_modifiers_right",
            "RIGHT v_salvage_focus_right",
            "HEAD MOD v_salvage_cycle_modifiers_focused",
            "AXIS v_salvage_toggle_beam_spacing_axis",
        ];
        let other = ["S-J v_jettison_volatile_cargo"];
        let both = |tools: &[&'static str], ores| [tools, &[ores]].concat();
        let (ores, none) = ("ores true", "ores false");
        assert_eq!(shown(Some(SeatMode::Mining), Tool::Salvage), both(&mining, ores));
        assert_eq!(shown(Some(SeatMode::Salvage), Tool::Mining), both(&salvage, none));
        for last in [Tool::Mining, Tool::Salvage] {
            assert_eq!(shown(Some(SeatMode::Flight), last), both(&other, ores));
            assert_eq!(shown(Some(SeatMode::Scan), last), both(&scan, ores));
        }
        for unsure in [None, Some(SeatMode::Turret)] {
            assert_eq!(shown(unsure, Tool::Mining), both(&mining, ores));
            let salvage = salvage.map(|tool| match tool {
                "ALL HEADS v_salvage_focus_all_heads" => "S-J v_jettison_volatile_cargo",
                tool => tool,
            });
            assert_eq!(shown(unsure, Tool::Salvage), both(&salvage, none));
        }
    }

    /// A tap would let go of the scan at once.
    #[test]
    fn scan_holds_the_control_and_the_pairs_are_captioned() {
        let page = util_page();
        let face = |slot, mode| {
            let Some(ButtonKind::Live(face)) = page.get(slot) else { panic!("slot {slot}") };
            face(&Controls { seat_mode: Some(mode), ..Default::default() }).unwrap()
        };
        let press = face(2, SeatMode::Scan).action.unwrap().press;
        assert_eq!(press, Press::HoldFor(SCAN_HOLD));
        assert!(SCAN_HOLD <= Duration::from_secs(10), "the most the game allows");
        assert_eq!(face(0, SeatMode::Scan).caption, Some("FOCUS"));
        assert_eq!(face(2, SeatMode::Salvage).caption, Some("SPACE"));
        assert_eq!(face(0, SeatMode::Mining).caption, None);
    }

    #[test]
    fn the_mode_buttons_name_the_mode_and_send_the_next() {
        let nav = nav_page();
        let master = |mode| {
            let (label, on, action) =
                live(&nav, 16, &Controls { master_mode: mode, ..Default::default() }).unwrap();
            assert!(!on);
            (label.replace('\n', " "), action)
        };
        let is = |label: &str, action| (label.to_string(), action);
        assert_eq!(master(Reading::Is(MasterMode::Nav)), is("MSTR NAV", "v_master_mode_set_scm"));
        assert_eq!(master(Reading::Is(MasterMode::Scm)), is("MSTR SCM", "v_master_mode_set_nav"));
        assert_eq!(master(Reading::Is(MasterMode::Smp)), is("MSTR SMP", "v_master_mode_set_scm"));
        assert_eq!(master(Reading::Unknown), is("MSTR", "v_master_mode_cycle"));

        let menu = seat_mode_page::<Nav>();
        let picks = [
            (0, "v_set_flight_mode"),
            (1, "v_set_guns_mode"),
            (2, "v_set_scan_mode"),
            (3, "v_set_mining_mode"),
            (4, "v_set_salvage_mode"),
            (13, "v_set_refuel_mode"),
            (14, "v_set_quantum_mode"),
            (12, "v_enter_remote_turret_1"),
            (11, "v_enter_remote_turret_2"),
            (10, "v_enter_remote_turret_3"),
        ];
        for (slot, action) in picks {
            assert_eq!(live(&menu, slot, &Controls::default()).unwrap().2, action);
        }
    }

    #[test]
    fn the_speed_limiter_arrows_go_their_own_way_and_repeat() {
        let page = flight_controls_page();
        let sends = |slot| page.get(slot).unwrap().output(&Controls::default());
        let repeat = |name| Some(GameOutput::Action(GameAction { name, press: Press::Repeat }));
        assert_eq!(sends(13), repeat("v_ifcs_speed_limiter_up"));
        assert_eq!(sends(12), repeat("v_ifcs_speed_limiter_down"));
    }
}
