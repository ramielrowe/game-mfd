//! The live ship and player state the MFD pages show, read from telemetry frames.
//!
//! Values are reduced to what the screen shows (whole percent, whole metres), so
//! two frames that would draw the same picture compare equal. [`Controls`] is
//! what decides how buttons look and what they send; [`Readouts`] only fills the
//! centre of a page.
//!
//! [`ShipState::default`] is "nothing known": not connected, stale data, or a
//! game that reports nothing for the current seat.

use crate::limits::{self, Level};
use sc_telemetry_proto::v1::{
    ActorFrame, ActorLocomotionState, ActorOperatorMode, Availability, ContractDetails, Gauge,
    QuantumTravelState,
    TelemetryStreamResponse, VehicleComponentDeploymentState, VehicleFlight, VehicleMasterMode,
    VehiclePowerState, VehicleState, WeaponsFrame, countermeasures::CountermeasureType,
    vehicle_annunciator::AnnunciatorState, vehicle_door_state::{DoorLockState, DoorOpenState},
};

/// One thing the game reports about the ship.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reading<T> {
    /// No current data, so nothing may be claimed about it.
    #[default]
    Unknown,
    /// The game reports that this ship doesn't have it.
    NotFitted,
    Is(T),
}

/// Position of a moving part: gear, VTOL thrusters, wings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deploy {
    Retracted,
    Moving,
    Deployed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MasterMode {
    Nav,
    Scm,
    Stealth,
    /// The game has no value of its own for this one.
    Smp,
}

/// What the quantum drive is doing, as the player thinks of it: the game's own
/// "idle" covers five of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantumPhase {
    Off,
    /// Idle outside NAV master mode, where quantum travel isn't available.
    Standby,
    Spooling,
    /// Spooled, and waiting for a destination.
    Spooled,
    Calibrating,
    /// Spooled and calibrated.
    Ready,
    Aligning,
    Traveling,
    Cooldown,
}

/// The mode of the seat the player is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatMode {
    Inactive,
    Flight,
    Guns,
    Turret,
    Missile,
    Scan,
    Mining,
    Quantum,
    Refuel,
    Salvage,
}

/// State that changes what a button shows or sends.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Controls {
    pub gear: Reading<Deploy>,
    pub vtol: Reading<Deploy>,
    pub wings: Reading<Deploy>,
    pub lights: Reading<bool>,
    pub doors_open: Reading<bool>,
    pub doors_locked: Reading<bool>,

    pub engines: Reading<bool>,
    pub shields: Reading<bool>,
    pub weapons: Reading<bool>,
    /// Every power group on. A ship that lacks one of the groups may never
    /// report this, so nothing should depend on it becoming true.
    pub all_power: Reading<bool>,

    /// `None` when unknown, which includes not being in a seat.
    pub seat_mode: Option<SeatMode>,
    /// The mining or salvage tool last seen in use. The game doesn't send this: it is carried
    /// over from one state to the next by [`Controls::remember_tool`].
    pub last_tool: Tool,
    /// Whether the last known mode was scanning. Carried over the same way.
    pub was_scanning: bool,
    pub master_mode: Reading<MasterMode>,
    pub quantum: Reading<QuantumPhase>,

    pub coupled: Reading<bool>,
    pub esp: Reading<bool>,
    pub gravity_compensation: Reading<bool>,
    pub g_safe: Reading<bool>,
    pub cruise: Reading<bool>,
    pub speed_limiter: Reading<bool>,
    pub proximity_assist: Reading<bool>,
    pub stability: Reading<bool>,
    pub wind_compensation: Reading<bool>,
    pub command_behaviour: Reading<bool>,
    pub light_amplification: Reading<bool>,

    pub gimbals_locked: Reading<bool>,
    pub lag_pips: Reading<bool>,
    pub single_pips: Reading<bool>,
    pub precision_lines: Reading<bool>,
    pub staggered_fire: Reading<bool>,
}

/// The seat modes with tools of their own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Mining,
    Salvage,
    Scan,
}

impl Controls {
    /// The tool whose controls are of use now, if either's are.
    pub fn tool(&self) -> Option<Tool> {
        match self.seat_mode {
            Some(SeatMode::Mining) => Some(Tool::Mining),
            Some(SeatMode::Salvage) => Some(Tool::Salvage),
            Some(SeatMode::Scan) => Some(Tool::Scan),
            None if self.was_scanning => Some(Tool::Scan),
            // A tool can sit in a turret, which may well be reported as one.
            None | Some(SeatMode::Turret) => Some(self.last_tool),
            Some(_) => None,
        }
    }

    /// Fills in [`Controls::last_tool`] from the state before this one.
    pub fn remember_tool(&mut self, before: &Controls) {
        self.last_tool = before.last_tool;
        self.was_scanning = match self.seat_mode {
            None => before.was_scanning,
            Some(mode) => mode == SeatMode::Scan,
        };
        // Any seat can scan, so that says nothing about what a turret is for.
        if let Some(tool @ (Tool::Mining | Tool::Salvage)) = self.tool() {
            self.last_tool = tool;
        }
    }
}

/// The state of a warning light. A flashing light has another cause than a steady
/// one, such as a missile that was launched instead of one that has a lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    Nominal,
    Off,
    Minor,
    MinorFlashing,
    Major,
    MajorFlashing,
}

impl Warning {
    /// Whether anything is wrong.
    pub fn is_lit(self) -> bool {
        !matches!(self, Self::Nominal | Self::Off)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gun {
    pub name: String,
    pub powered: bool,
    pub ready: bool,
    /// In the active weapon group.
    pub selected: bool,
}

/// Figures for the centre of a page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Readouts {
    pub flight: Option<Flight>,
    pub quantum: Option<Quantum>,
    /// The ship's warning lights, in panel order. Empty when there is no panel.
    pub warnings: Vec<(&'static str, Warning)>,
    /// Percent per shield face, in the game's order: front, back, left, right.
    /// One, two or four entries, depending on the ship.
    pub shield_faces: Vec<u8>,
    /// All shields together, in percent. `None` when the ship has none.
    pub shield_level: Option<u8>,
    /// Hull health in percent.
    pub hull: Option<u8>,
    pub stores: Option<Stores>,
    pub player: Option<Player>,
    /// Not read by [`ShipState::from_frame`]: only one frame carries the details,
    /// so they are kept by the connection.
    pub contract: Option<Contract>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Flight {
    /// Metres per second.
    pub speed: i32,
    /// Metres above the ground. `None` out of radar range, as in space.
    pub radar_altitude: Option<i32>,
    /// Metres above sea level. `None` away from a planet.
    pub altitude: Option<i32>,
    /// Metres per second, negative when descending.
    pub climb: Option<i32>,
    pub boost: Option<Boost>,
    /// Degrees, 0 to 359.
    pub heading: u16,
    /// Percent. `None` when the game sends something that is no number.
    pub hydrogen_fuel: Option<u8>,
    /// Percent. `None` when the ship has no quantum fuel tank.
    pub quantum_fuel: Option<u8>,
    /// Current and peak G, in tenths.
    pub g: Option<(i32, i32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Boost {
    /// Percent.
    pub reserve: u8,
    /// Boosting on the last of it: soon cut off until it recovers.
    pub low: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Quantum {
    /// Percent.
    pub spool: u8,
    /// Percent.
    pub calibration: u8,
    pub destination: Option<String>,
    pub eta_seconds: Option<u32>,
    /// The distance that remains. The game sends it only on the way.
    pub metres: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stores {
    /// Name of the active weapon group.
    pub group: String,
    pub guns: Vec<Gun>,
    /// Charges left. `None` when the ship carries no launcher for them, which
    /// is not the same as having run out.
    pub decoys: Option<u32>,
    pub noise: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    /// Percent of each maximum. `None` where the game gives no maximum.
    pub health: Option<u8>,
    pub oxygen: Option<u8>,
    pub food: Option<u8>,
    pub water: Option<u8>,
    pub breathable: Option<bool>,
    /// `None` when the player's own state isn't reported.
    pub crime_stat: Option<u32>,
    /// `None` while the game doesn't know where the player is.
    pub place: Option<Place>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Whose law applies: `None` outside any jurisdiction, and empty when the
    /// game doesn't name it.
    pub law: Option<String>,
    pub armistice: bool,
}

/// The contract the player tracks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contract {
    pub title: String,
    /// `None` when it has no time limit.
    pub seconds_left: Option<u32>,
}

impl Contract {
    /// `now` is the game's clock, from a frame's header.
    pub fn read(details: &ContractDetails, now: i64) -> Self {
        let left = |end: i64| {
            let millis = u64::try_from(end.saturating_sub(now)).unwrap_or(0);
            u32::try_from(millis.div_ceil(1000)).unwrap_or(u32::MAX)
        };
        Self {
            title: details.title.trim().to_string(),
            seconds_left: details.ends_at_unix_ms.filter(|_| now > 0).map(left),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShipState {
    /// Whether the game is sending anything, be it only that nobody is on a ship.
    pub linked: bool,
    /// How many metres the quantum trip had to go when it began. The game doesn't
    /// send this: it is carried over from one state to the next by
    /// [`remember_trip`](Self::remember_trip).
    pub trip_metres: Option<f64>,
    pub controls: Controls,
    pub readouts: Readouts,
}

impl Readouts {
    /// One of the warning lights, if the ship has it.
    pub fn light(&self, name: &str) -> Option<(&'static str, Warning)> {
        self.warnings.iter().copied().find(|(light, _)| *light == name)
    }

    /// The HIT light, which can be on for less than an eye can catch.
    pub fn hit_mut(&mut self) -> Option<&mut Warning> {
        self.warnings.iter_mut().find(|(name, _)| *name == HIT).map(|(_, warning)| warning)
    }

    /// The warnings that need an answer at once, whatever page is showing: a
    /// crash ahead, a missile that is locking on or coming, being fired at, the
    /// loss of the shields, and little fuel. In the order of [`ALERTS`].
    pub fn alerts(&self) -> Vec<(&'static str, Warning)> {
        // One generator less can wait. A misfire can't: the game then shows that
        // light even when all the shields are down.
        let urgent = |name, warning: Warning| {
            warning.is_lit() && (name, warning) != (SHIELDS, Warning::Minor)
        };
        let light = |name| if name == FUEL { self.fuel_light() } else { self.light(name) };
        ALERTS.into_iter().filter_map(light).filter(|(name, w)| urgent(*name, *w)).collect()
    }

    /// The game has no light for fuel, so this one follows the gauges on NAV: the
    /// lower of hydrogen and quantum fuel decides.
    fn fuel_light(&self) -> Option<(&'static str, Warning)> {
        let flight = self.flight.as_ref()?;
        let lowest = flight.hydrogen_fuel.into_iter().chain(flight.quantum_fuel).min()?;
        let warning = match limits::level(lowest, &limits::FUEL) {
            Level::Fine => Warning::Nominal,
            Level::Low => Warning::Minor,
            Level::Critical => Warning::MajorFlashing,
        };
        Some((FUEL, warning))
    }

    /// Keeps a fuel figure of `before` when it has risen past a limit by a single
    /// percent. A tank that hovers there would otherwise make the alert come and
    /// go with every frame.
    pub fn steady_fuel(&mut self, before: &Self) {
        let level = |percent| limits::level(percent, &limits::FUEL);
        let steady = |now: &mut Option<u8>, before: Option<u8>| {
            if let (Some(now), Some(before)) = (now, before)
                && *now == before + 1
                && level(*now) != level(before)
            {
                *now = before;
            }
        };
        if let (Some(now), Some(before)) = (&mut self.flight, &before.flight) {
            steady(&mut now.hydrogen_fuel, before.hydrogen_fuel);
            steady(&mut now.quantum_fuel, before.quantum_fuel);
        }
    }
}

impl ShipState {
    pub fn from_frame(frame: &TelemetryStreamResponse) -> Self {
        let mut state = Self::default();
        if let Some(vehicle) = frame.vehicle.as_ref().and_then(|v| v.state.as_ref()) {
            read_vehicle(vehicle, &mut state);
        }
        if let Some(weapons) = &frame.weapons {
            read_weapons(weapons, &mut state);
        }
        if let Some(actor) = &frame.actor {
            read_actor(actor, &mut state);
        }
        if let Some(turret) = &frame.turret {
            state.controls.light_amplification = Reading::Is(turret.light_amplification);
        }
        state
    }

    /// Fills in [`trip_metres`](Self::trip_metres) from the state before this one.
    ///
    /// Only the drive's state ends a trip. The destination and the distance can
    /// come and go on the way, and nothing at all is reported while the player is
    /// up from the seat. So if someone else ends the trip and starts another in that
    /// time, it still counts from the start of the first.
    pub fn remember_trip(&mut self, before: &ShipState) {
        let distance = self.readouts.quantum.as_ref().and_then(|trip| trip.metres);
        self.trip_metres = match self.controls.quantum {
            // Never less than what is left, or a share of it would make no sense.
            Reading::Is(QuantumPhase::Traveling) => {
                let first = before.trip_metres.into_iter().chain(distance).reduce(f64::max);
                first.filter(|metres| *metres > 0.0)
            }
            Reading::Unknown | Reading::NotFitted => before.trip_metres,
            Reading::Is(_) => None,
        };
    }

    /// How much of the quantum trip is done, from 0 to 1. `None` when there is no
    /// trip or the distance isn't known.
    pub fn trip_done(&self) -> Option<f32> {
        let left = self.readouts.quantum.as_ref()?.metres?;
        Some((1.0 - left / self.trip_metres?).clamp(0.0, 1.0) as f32)
    }
}

/// The warning lights, in panel order.
const WARNING_COUNT: usize = 10;
const HIT: &str = "HIT";
const MISSILE: &str = "MISL";
const PROXIMITY: &str = "PROX";
/// Someone else's radar: aiming at this ship, or locked on to it.
pub const RADAR: &str = "RADR";
const SHIELDS: &str = "SHLD";
const FUEL: &str = "FUEL";

/// The lights of the ship's own systems.
pub const SYSTEMS: [&str; 6] = ["PWR", "THR", "WPN", SHIELDS, "COOL", "QDRV"];

/// The lights that can show on every page, in the order of their places there.
pub const ALERTS: [&str; 5] = [PROXIMITY, MISSILE, HIT, SHIELDS, FUEL];

fn read_vehicle(vehicle: &VehicleState, state: &mut ShipState) {
    let ShipState { controls, readouts, .. } = state;

    controls.lights = Reading::Is(vehicle.lights_enabled);
    match &vehicle.doors {
        None => {
            controls.doors_open = Reading::NotFitted;
            controls.doors_locked = Reading::NotFitted;
        }
        Some(doors) => {
            controls.doors_open = match doors.open_state() {
                DoorOpenState::Opened => Reading::Is(true),
                DoorOpenState::Closed => Reading::Is(false),
                DoorOpenState::Unspecified => Reading::Unknown,
            };
            controls.doors_locked = match doors.lock_state() {
                DoorLockState::Locked => Reading::Is(true),
                DoorLockState::Unlocked => Reading::Is(false),
                DoorLockState::Unspecified => Reading::Unknown,
            };
        }
    }
    if let Some(power) = &vehicle.power {
        controls.engines = Reading::Is(power.engines);
        controls.shields = Reading::Is(power.shield_generators);
        controls.weapons = Reading::Is(power.weapons);
        controls.all_power = Reading::Is(all_power_on(power));
    }
    controls.master_mode = match &vehicle.master_mode {
        None => Reading::NotFitted,
        Some(master) => match VehicleMasterMode::try_from(master.mode) {
            Ok(VehicleMasterMode::Navigation) => Reading::Is(MasterMode::Nav),
            Ok(VehicleMasterMode::Scm) => Reading::Is(MasterMode::Scm),
            Ok(VehicleMasterMode::Stealth) => Reading::Is(MasterMode::Stealth),
            // CIG's field catalog: "SC sends SMP mode as UNSPECIFIED in a
            // present section".
            Ok(VehicleMasterMode::Unspecified) => Reading::Is(MasterMode::Smp),
            Err(_) => Reading::Unknown,
        },
    };
    if let Some(flight) = &vehicle.flight {
        read_flight(flight, controls, readouts);
    }
    match &vehicle.quantum_travel {
        None => controls.quantum = Reading::NotFitted,
        Some(drive) => {
            // Ratios are floats that settle a hair under 1; CIG's own plugin
            // uses the same threshold.
            const FULL: f32 = 0.999;
            controls.quantum = match drive.state() {
                QuantumTravelState::Off => Reading::Is(QuantumPhase::Off),
                QuantumTravelState::Idle => match controls.master_mode {
                    Reading::Unknown => Reading::Unknown,
                    Reading::Is(MasterMode::Scm | MasterMode::Stealth | MasterMode::Smp) => {
                        Reading::Is(QuantumPhase::Standby)
                    }
                    Reading::Is(MasterMode::Nav) | Reading::NotFitted => {
                        Reading::Is(match (drive.spool_ratio, drive.calibration_ratio) {
                            (FULL.., FULL..) => QuantumPhase::Ready,
                            (FULL.., calibration) if calibration > 0.0 => QuantumPhase::Calibrating,
                            (FULL.., _) => QuantumPhase::Spooled,
                            _ => QuantumPhase::Spooling,
                        })
                    }
                },
                QuantumTravelState::Aligning => Reading::Is(QuantumPhase::Aligning),
                QuantumTravelState::Traveling => Reading::Is(QuantumPhase::Traveling),
                QuantumTravelState::Cooldown => Reading::Is(QuantumPhase::Cooldown),
                QuantumTravelState::Unspecified => Reading::Unknown,
            };
            readouts.quantum = Some(Quantum {
                spool: percent(drive.spool_ratio),
                calibration: percent(drive.calibration_ratio),
                destination: drive
                    .destination
                    .as_ref()
                    .map(|d| d.display_name.trim().to_string())
                    .filter(|name| !name.is_empty()),
                eta_seconds: drive
                    .eta_seconds
                    .filter(|s| s.is_finite() && *s >= 0.0)
                    .map(|s| s.ceil() as u32),
                metres: drive.remaining_distance_m.filter(|m| m.is_finite() && *m >= 0.0),
            });
        }
    }

    if let Some(panel) = &vehicle.annunciators {
        let lights: [(&'static str, AnnunciatorState); WARNING_COUNT] = [
            ("PWR", panel.pwr()),
            ("THR", panel.thr()),
            ("WPN", panel.wpn()),
            (SHIELDS, panel.shld()),
            ("COOL", panel.cool()),
            ("QDRV", panel.qdrv()),
            (RADAR, panel.radr()),
            (PROXIMITY, panel.prox()),
            (HIT, panel.hit()),
            (MISSILE, panel.misl()),
        ];
        readouts.warnings = lights
            .into_iter()
            .filter_map(|(name, light)| {
                let warning = match light {
                    AnnunciatorState::Unspecified => return None,
                    AnnunciatorState::Nominal => Warning::Nominal,
                    AnnunciatorState::Off => Warning::Off,
                    AnnunciatorState::MinorOn => Warning::Minor,
                    AnnunciatorState::MinorFlashing => Warning::MinorFlashing,
                    AnnunciatorState::MajorOn => Warning::Major,
                    AnnunciatorState::MajorFlashing => Warning::MajorFlashing,
                };
                Some((name, warning))
            })
            .collect();
    }
    if let Some(shields) = &vehicle.shields {
        readouts.shield_faces = shields.faces.iter().map(|f| percent(*f)).collect();
        readouts.shield_level = (!shields.faces.is_empty()).then(|| percent(shields.level));
    }
    readouts.hull = vehicle.health.filter(|h| h.is_finite()).map(percent);
}

fn read_flight(flight: &VehicleFlight, controls: &mut Controls, readouts: &mut Readouts) {
    if let Some(parts) = &flight.state {
        // Absent means not fitted. Present but unspecified means no reading.
        let deploy = |part: Option<i32>| match part.map(VehicleComponentDeploymentState::try_from) {
            None => Reading::NotFitted,
            Some(Ok(VehicleComponentDeploymentState::Retracted)) => Reading::Is(Deploy::Retracted),
            Some(Ok(VehicleComponentDeploymentState::Deployed)) => Reading::Is(Deploy::Deployed),
            Some(Ok(
                VehicleComponentDeploymentState::Deploying
                | VehicleComponentDeploymentState::Retracting,
            )) => Reading::Is(Deploy::Moving),
            Some(Ok(VehicleComponentDeploymentState::Unspecified) | Err(_)) => Reading::Unknown,
        };
        controls.gear = deploy(parts.gear);
        controls.vtol = deploy(parts.vtol);
        // The game doesn't seem to fill this in for any ship (5.0.4), so its
        // absence says nothing about the wings.
        controls.wings = match deploy(parts.transformation) {
            Reading::NotFitted => Reading::Unknown,
            wings => wings,
        };
    }
    if let Some(settings) = &flight.settings {
        controls.coupled = switched_on(&settings.ifcs_coupled);
        controls.esp = switched_on(&settings.ifcs_esp);
        controls.gravity_compensation = switched_on(&settings.ifcs_gravity_compensation);
        controls.g_safe = switched_on(&settings.ifcs_g_safe);
        controls.cruise = switched_on(&settings.ifcs_cruise_mode);
        controls.speed_limiter = switched_on(&settings.ifcs_speed_limiter);
        controls.proximity_assist = switched_on(&settings.ifcs_proximity_assist);
        controls.stability = switched_on(&settings.ifcs_stability);
        controls.wind_compensation = switched_on(&settings.ifcs_wind_compensation);
        controls.command_behaviour = switched_on(&settings.ifcs_command_behaviour);
        controls.light_amplification = Reading::Is(settings.flight_light_amplification);
    }
    readouts.flight = flight.instruments.as_ref().map(|i| Flight {
        speed: i.speed.round() as i32,
        // The game's "no ground below" is a huge or non-finite number, and it
        // starts out as exactly 0.
        radar_altitude: Some(i.radar_altitude)
            .filter(|metres| metres.abs() < 1e6 && *metres != 0.0)
            .map(|metres| metres.round() as i32),
        altitude: i.altitude.filter(|m| m.abs() < 1e6).map(|metres| metres.round() as i32),
        climb: Some(i.vertical_speed_indicator)
            .filter(|speed| speed.abs() < 1e6)
            .map(|speed| speed.round() as i32),
        // CIG's own plugin ignores `critical` at rest too: it outlasts a burn.
        boost: i.boost.as_ref().map(|boost| Boost {
            reserve: percent(boost.reserves),
            low: boost.critical && boost.engaged,
        }),
        heading: i.heading.round().rem_euclid(360.0) as u16,
        hydrogen_fuel: Some(i.hydrogen_fuel).filter(|fuel| fuel.is_finite()).map(percent),
        quantum_fuel: i.quantum_fuel.filter(|fuel| fuel.is_finite()).map(percent),
        g: i.g_meter.as_ref().map(|g| (tenths(g.current), tenths(g.max))),
    });
}

fn read_weapons(weapons: &WeaponsFrame, state: &mut ShipState) {
    let ShipState { controls, readouts, .. } = state;
    if let Some(settings) = &weapons.settings {
        controls.gimbals_locked = Reading::Is(settings.gimbals_locked);
        controls.lag_pips = Reading::Is(settings.use_lag_pips);
        controls.single_pips = Reading::Is(settings.use_single_pips);
        controls.precision_lines = Reading::Is(settings.precision_lines);
        controls.staggered_fire = Reading::Is(settings.staggered_fire);
    }
    let count = |kind| {
        let pods = weapons.countermeasures.iter().filter(|c| c.r#type() == kind);
        pods.map(|c| c.amount).reduce(|total, amount| total + amount)
    };
    readouts.stores = Some(Stores {
        group: weapons.preset_name.clone(),
        guns: weapons
            .weapons
            .iter()
            .map(|w| Gun {
                name: weapon_name(&w.name),
                powered: w.is_powered,
                ready: w.ready_to_fire,
                selected: w.contained_in_preset,
            })
            .collect(),
        decoys: count(CountermeasureType::Decoy),
        noise: count(CountermeasureType::Noise),
    });
}

/// A weapon's name for the screen. The game is meant to send its display name
/// but in 5.0.4 sends an internal one, such as
/// `KLWE_LaserRepeater_S2_1003628226818`: maker, type, size, and a number of its
/// own. That becomes `Laser Repeater S2`. A name without a size, or with spaces,
/// is taken for a real one and left as it is.
fn weapon_name(name: &str) -> String {
    let name = name.trim();
    let is_number = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
    let is_size = |part: &&str| part.strip_prefix('S').is_some_and(is_number);
    let mut parts: Vec<&str> = name.split('_').filter(|part| !part.is_empty()).collect();
    if name.contains(char::is_whitespace) || !parts.iter().any(is_size) {
        return name.to_string();
    }
    if parts.last().is_some_and(|part| is_number(part)) {
        parts.pop();
    }
    // Makers are always four capitals, as in KLWE, and followed by a type.
    let is_maker = |part: &str| part.len() == 4 && part.chars().all(|c| c.is_ascii_uppercase());
    if parts.len() > 2 && is_maker(parts[0]) {
        parts.remove(0);
    }
    let mut words = String::new();
    for part in parts {
        let mut before = ' ';
        for c in part.chars() {
            let starts_word = before == ' ' || (before.is_lowercase() && c.is_uppercase());
            if starts_word && !words.is_empty() {
                words.push(' ');
            }
            words.push(c);
            before = c;
        }
    }
    words
}

fn read_actor(actor: &ActorFrame, state: &mut ShipState) {
    if let Some(player) = &actor.state
        && player.locomotion() == ActorLocomotionState::Seated
    {
        state.controls.seat_mode =
            player.operator_mode.and_then(|m| ActorOperatorMode::try_from(m).ok()).and_then(|m| {
                Some(match m {
                    ActorOperatorMode::Unspecified => return None,
                    ActorOperatorMode::Inactive => SeatMode::Inactive,
                    ActorOperatorMode::Flight => SeatMode::Flight,
                    ActorOperatorMode::Combat => SeatMode::Guns,
                    ActorOperatorMode::Turret => SeatMode::Turret,
                    ActorOperatorMode::Missile => SeatMode::Missile,
                    ActorOperatorMode::Scanning => SeatMode::Scan,
                    ActorOperatorMode::Mining => SeatMode::Mining,
                    ActorOperatorMode::QuantumNavigation => SeatMode::Quantum,
                    ActorOperatorMode::Refuel => SeatMode::Refuel,
                    ActorOperatorMode::Salvage => SeatMode::Salvage,
                })
            });
    }
    let vitals = actor.vitals.as_ref();
    state.readouts.player = Some(Player {
        health: vitals.and_then(|v| gauge(&v.health)),
        oxygen: vitals.and_then(|v| gauge(&v.oxygen)),
        food: vitals.and_then(|v| gauge(&v.hunger)),
        water: vitals.and_then(|v| gauge(&v.thirst)),
        breathable: actor.environment.as_ref().map(|e| e.breathable_atmosphere),
        crime_stat: actor.state.as_ref().map(|s| s.crime_stat),
        place: actor
            .state
            .as_ref()
            .and_then(|s| s.location.as_ref())
            .filter(|location| !location.hierarchy.is_empty())
            .map(|location| Place {
                law: location.jurisdiction.as_ref().map(|law| law.display_name.trim().to_string()),
                armistice: location.armistice_zone,
            }),
    });
}

/// Whether the pilot has a flight setting switched on, which is what its button
/// changes. In the game client `enabled` is that stored setting, not "installed"
/// as the API definition has it; `active` is whether it is working right now,
/// which the ship can suspend. Nothing says that a ship lacks a setting.
fn switched_on(setting: &Option<Availability>) -> Reading<bool> {
    setting.map_or(Reading::Unknown, |setting| Reading::Is(setting.enabled))
}

/// All nine groups, as CIG's own field catalog defines "all power".
fn all_power_on(p: &VehiclePowerState) -> bool {
    p.powerplants
        && p.engines
        && p.weapons
        && p.coolers
        && p.life_support
        && p.gravity_generators
        && p.sensors
        && p.shield_generators
        && p.shield_emitters
}

/// Whole percent. Only a truly full value reads 100 and only an empty one reads
/// 0, so a shield can't look intact or gone when it isn't.
fn percent(ratio: f32) -> u8 {
    match ratio * 100.0 {
        p if p >= 99.9 => 100,
        p if p > 0.0 => p.round().clamp(1.0, 99.0) as u8,
        _ => 0,
    }
}

fn gauge(gauge: &Option<Gauge>) -> Option<u8> {
    gauge.as_ref().filter(|g| g.max > 0.0 && g.current.is_finite()).map(|g| percent(g.current / g.max))
}

fn tenths(value: f32) -> i32 {
    (value * 10.0).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_telemetry_proto::v1::{
        ActorState, ActorVitals, Countermeasures, LocationName, VehicleDoorState, VehicleFlightInstruments,
        VehicleFlightSettings, VehicleFlightState, VehicleFrame, VehicleMasterModeState,
        VehicleQuantumTravel, VehicleShields,
    };

    fn vehicle(state: VehicleState) -> ShipState {
        ShipState::from_frame(&TelemetryStreamResponse {
            vehicle: Some(VehicleFrame { state: Some(state) }),
            ..Default::default()
        })
    }

    /// Pages ask for a light by name, and get nothing for a name that isn't there.
    #[test]
    fn every_light_has_a_place_to_show() {
        use sc_telemetry_proto::v1::VehicleAnnunciator;
        let on = AnnunciatorState::Nominal.into();
        #[rustfmt::skip]
        let lights = VehicleAnnunciator {
            pwr: on, thr: on, wpn: on, shld: on, cool: on,
            qdrv: on, radr: on, prox: on, hit: on, misl: on,
        };
        let state = vehicle(VehicleState { annunciators: Some(lights), ..Default::default() });
        let mut sent: Vec<_> = state.readouts.warnings.iter().map(|(name, _)| *name).collect();
        let mut shown: Vec<_> = SYSTEMS.into_iter().chain(ALERTS).chain([RADAR]).collect();
        sent.sort();
        shown.sort();
        // FUEL comes from the gauge instead of the panel.
        shown.retain(|name| *name != FUEL);
        // SHLD is both on SHIP and on every page.
        shown.dedup();
        assert_eq!(sent, shown);
    }

    #[test]
    fn an_empty_frame_claims_nothing() {
        assert_eq!(ShipState::from_frame(&TelemetryStreamResponse::default()), ShipState::default());
    }

    #[test]
    fn parts_are_fitted_missing_or_unread() {
        use VehicleComponentDeploymentState as Raw;
        let controls = vehicle(VehicleState {
            flight: Some(VehicleFlight {
                state: Some(VehicleFlightState {
                    gear: Some(Raw::Retracting.into()),
                    vtol: None,
                    transformation: Some(Raw::Unspecified.into()),
                    ..Default::default()
                }),
                settings: Some(VehicleFlightSettings {
                    ifcs_esp: Some(Availability { enabled: true, active: false }),
                    ifcs_g_safe: Some(Availability { enabled: false, active: true }),
                    ifcs_cruise_mode: Some(Availability { enabled: false, active: false }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        })
        .controls;
        assert_eq!(controls.gear, Reading::Is(Deploy::Moving));
        assert_eq!(controls.vtol, Reading::NotFitted);
        assert_eq!(controls.wings, Reading::Unknown);
        assert_eq!(controls.esp, Reading::Is(true), "on, though held back");
        assert_eq!(controls.g_safe, Reading::Is(false));
        assert_eq!(controls.cruise, Reading::Is(false), "off or not fitted: can't tell");
        assert_eq!(controls.stability, Reading::Unknown);
        assert_eq!(controls.doors_open, Reading::NotFitted);
        assert_eq!(controls.engines, Reading::Unknown, "no power report is not 'off'");
    }

    #[test]
    fn internal_weapon_names_are_made_readable_and_real_ones_kept() {
        for (sent, shown) in [
            ("KLWE_LaserRepeater_S2_1003628226818", "Laser Repeater S2"),
            ("HRST_LaserScatterGun_S1", "Laser Scatter Gun S1"),
            ("BEHR_LaserCannon_SF7E_S7_42", "Laser Cannon SF7E S7"),
            ("CF-227 Badger Laser Repeater", "CF-227 Badger Laser Repeater"),
            ("M6A_X Cannon", "M6A_X Cannon"),
            ("EMP_Device_S2_123", "EMP Device S2"),
            ("BEHR_S2", "BEHR S2"),
            ("CF_227", "CF_227"),
            ("KLWE_123_456", "KLWE_123_456"),
            ("_", "_"),
            ("", ""),
        ] {
            assert_eq!(weapon_name(sent), shown, "{sent}");
        }
    }

    /// Each light of the panel comes from its own field.
    #[test]
    fn alerts_are_read_from_their_own_lights() {
        use sc_telemetry_proto::v1::VehicleAnnunciator;
        let alerts = |lights| {
            vehicle(VehicleState { annunciators: Some(lights), ..Default::default() })
                .readouts
                .alerts()
        };
        let lit = AnnunciatorState::MajorFlashing.into();
        let none = VehicleAnnunciator::default();
        let flashing = Warning::MajorFlashing;
        assert_eq!(alerts(VehicleAnnunciator { misl: lit, ..none }), [(MISSILE, flashing)]);
        assert_eq!(alerts(VehicleAnnunciator { hit: lit, ..none }), [(HIT, flashing)]);
        assert_eq!(alerts(VehicleAnnunciator { prox: lit, ..none }), [(PROXIMITY, flashing)]);
        assert_eq!(alerts(VehicleAnnunciator { shld: lit, ..none }), [(SHIELDS, flashing)]);
        let others = VehicleAnnunciator {
            pwr: lit, thr: lit, wpn: lit, cool: lit, qdrv: lit, radr: lit, ..none
        };
        assert_eq!(alerts(others), []);
    }

    /// A missile that is locking on, has a lock, and is on its way.
    #[test]
    fn flashing_and_steady_lights_are_told_apart() {
        use sc_telemetry_proto::v1::VehicleAnnunciator;
        let missile = |state: AnnunciatorState| {
            let lights = VehicleAnnunciator { misl: state.into(), ..Default::default() };
            vehicle(VehicleState { annunciators: Some(lights), ..Default::default() })
                .readouts
                .warnings
        };
        for (sent, shown) in [
            (AnnunciatorState::Nominal, Warning::Nominal),
            (AnnunciatorState::Off, Warning::Off),
            (AnnunciatorState::MinorOn, Warning::Minor),
            (AnnunciatorState::MinorFlashing, Warning::MinorFlashing),
            (AnnunciatorState::MajorOn, Warning::Major),
            (AnnunciatorState::MajorFlashing, Warning::MajorFlashing),
        ] {
            assert_eq!(missile(sent), [(MISSILE, shown)]);
        }
        assert_eq!(missile(AnnunciatorState::Unspecified), []);
    }

    #[test]
    fn a_light_is_an_alert_only_when_it_is_urgent() {
        let alerts = |warnings: &[(&'static str, Warning)]| {
            Readouts { warnings: warnings.to_vec(), ..Default::default() }.alerts()
        };
        assert_eq!(alerts(&[]), []);
        let (minor, major) = (Warning::Minor, Warning::Major);
        let (minor_flashing, major_flashing) = (Warning::MinorFlashing, Warning::MajorFlashing);
        for name in ALERTS.into_iter().filter(|name| *name != FUEL) {
            for warning in [Warning::Nominal, Warning::Off] {
                assert_eq!(alerts(&[(name, warning)]), []);
            }
            for warning in [minor_flashing, major, major_flashing] {
                assert_eq!(alerts(&[(name, warning)]), [(name, warning)]);
            }
            let shown = !alerts(&[(name, minor)]).is_empty();
            assert_eq!(shown, name != SHIELDS, "{name}");
        }
        // Always in the same order, whatever that of the panel.
        assert_eq!(
            alerts(&[(SHIELDS, major), (PROXIMITY, minor), ("RADR", major), (HIT, major), (MISSILE, minor)]),
            [(PROXIMITY, minor), (MISSILE, minor), (HIT, major), (SHIELDS, major)]
        );
    }

    #[test]
    fn the_lower_of_both_fuels_decides_the_alert() {
        let alerts = |hydrogen_fuel, quantum_fuel| {
            let instruments = VehicleFlightInstruments {
                hydrogen_fuel,
                quantum_fuel,
                ..Default::default()
            };
            let flight = VehicleFlight { instruments: Some(instruments), ..Default::default() };
            vehicle(VehicleState { flight: Some(flight), ..Default::default() }).readouts.alerts()
        };
        for full in [1.0, 0.31] {
            assert_eq!(alerts(full, Some(0.31)), [], "{full}");
            assert_eq!(alerts(full, None), [], "{full}, without a quantum tank");
        }
        for low in [0.3, 0.16] {
            for (hydrogen, quantum) in [(low, 1.0), (1.0, low), (low, low)] {
                let shown = alerts(hydrogen, Some(quantum));
                assert_eq!(shown, [(FUEL, Warning::Minor)], "{hydrogen} {quantum}");
            }
        }
        for critical in [0.15, 0.01, 0.0] {
            for (hydrogen, quantum) in [(critical, 1.0), (1.0, critical), (critical, 0.3), (0.3, critical)] {
                let shown = alerts(hydrogen, Some(quantum));
                assert_eq!(shown, [(FUEL, Warning::MajorFlashing)], "{hydrogen} {quantum}");
            }
        }
        // Nothing is said about fuel that the game doesn't report.
        assert_eq!(alerts(f32::NAN, None), []);
        assert_eq!(alerts(f32::NAN, Some(0.2)), [(FUEL, Warning::Minor)]);
        let flight = Some(VehicleFlight::default());
        assert_eq!(vehicle(VehicleState { flight, ..Default::default() }).readouts.alerts(), []);
        // It comes last, next to the lights of the panel.
        let mut readouts = vehicle(VehicleState {
            flight: Some(VehicleFlight {
                instruments: Some(VehicleFlightInstruments { hydrogen_fuel: 0.2, ..Default::default() }),
                ..Default::default()
            }),
            ..Default::default()
        })
        .readouts;
        readouts.warnings = vec![(SHIELDS, Warning::Major)];
        assert_eq!(readouts.alerts(), [(SHIELDS, Warning::Major), (FUEL, Warning::Minor)]);
    }

    #[test]
    fn a_ship_without_shields_has_no_shield_level() {
        let level = |shields| vehicle(VehicleState { shields, ..Default::default() }).readouts.shield_level;
        assert_eq!(level(None), None);
        assert_eq!(level(Some(VehicleShields { level: 0.0, faces: vec![] })), None);
        assert_eq!(level(Some(VehicleShields { level: 0.0, faces: vec![0.0] })), Some(0));
    }

    /// The game leaves this out even for ships whose wings move.
    #[test]
    fn missing_wings_are_unknown_not_unfitted() {
        let flight =
            VehicleFlight { state: Some(VehicleFlightState::default()), ..Default::default() };
        let controls = vehicle(VehicleState { flight: Some(flight), ..Default::default() }).controls;
        assert_eq!((controls.gear, controls.wings), (Reading::NotFitted, Reading::Unknown));
    }

    #[test]
    fn an_idle_drive_is_standby_spooling_or_ready() {
        let phase = |mode: VehicleMasterMode, spool_ratio, calibration_ratio| {
            vehicle(VehicleState {
                master_mode: Some(VehicleMasterModeState { mode: mode.into(), spooled: true }),
                quantum_travel: Some(VehicleQuantumTravel {
                    state: QuantumTravelState::Idle.into(),
                    spool_ratio,
                    calibration_ratio,
                    ..Default::default()
                }),
                ..Default::default()
            })
            .controls
            .quantum
        };
        assert_eq!(phase(VehicleMasterMode::Scm, 1.0, 1.0), Reading::Is(QuantumPhase::Standby));
        assert_eq!(phase(VehicleMasterMode::Stealth, 1.0, 1.0), Reading::Is(QuantumPhase::Standby));
        assert_eq!(phase(VehicleMasterMode::Unspecified, 1.0, 1.0), Reading::Is(QuantumPhase::Standby));
        assert_eq!(phase(VehicleMasterMode::Navigation, 0.4, 0.0), Reading::Is(QuantumPhase::Spooling));
        assert_eq!(phase(VehicleMasterMode::Navigation, 1.0, 0.0), Reading::Is(QuantumPhase::Spooled));
        assert_eq!(phase(VehicleMasterMode::Navigation, 1.0, 0.4), Reading::Is(QuantumPhase::Calibrating));
        assert_eq!(phase(VehicleMasterMode::Navigation, 0.9995, 1.0), Reading::Is(QuantumPhase::Ready));
        assert_eq!(vehicle(VehicleState::default()).controls.quantum, Reading::NotFitted);
    }

    /// Neighbouring fields all have different values, so that reading the wrong
    /// one fails.
    #[test]
    fn each_value_comes_from_its_own_field() {
        let on = Some(Availability { enabled: true, active: true });
        let off = Some(Availability { enabled: false, active: true });
        let state = vehicle(VehicleState {
            lights_enabled: true,
            health: Some(0.5),
            doors: Some(VehicleDoorState {
                open_state: DoorOpenState::Closed.into(),
                lock_state: DoorLockState::Locked.into(),
                ..Default::default()
            }),
            power: Some(VehiclePowerState {
                engines: true,
                shield_generators: false,
                shield_emitters: true,
                weapons: true,
                ..Default::default()
            }),
            shields: Some(VehicleShields { level: 0.9, faces: vec![0.1, 0.2, 0.3, 0.4] }),
            flight: Some(VehicleFlight {
                settings: Some(VehicleFlightSettings {
                    ifcs_coupled: on,
                    ifcs_esp: off,
                    ifcs_gravity_compensation: on,
                    ifcs_g_safe: off,
                    ifcs_proximity_assist: on,
                    ifcs_proximity_assist_landing: off,
                    ifcs_wind_compensation: off,
                    ifcs_command_behaviour: on,
                    ifcs_stability: off,
                    ifcs_speed_limiter: on,
                    ..Default::default()
                }),
                instruments: Some(VehicleFlightInstruments {
                    speed: 210.4,
                    radar_altitude: f32::MAX,
                    heading: 359.7,
                    hydrogen_fuel: 0.7,
                    quantum_fuel: Some(0.3),
                    g_meter: Some(Gauge { current: 1.24, max: 6.4 }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        });
        let Controls { doors_open, doors_locked, engines, shields, weapons, all_power, .. } =
            state.controls;
        let yes = Reading::Is(true);
        let no = Reading::Is(false);
        assert_eq!((state.controls.lights, doors_open, doors_locked), (yes, no, yes));
        assert_eq!((engines, shields, weapons, all_power), (yes, no, yes, no));
        let Controls { coupled, esp, gravity_compensation, g_safe, .. } = state.controls;
        assert_eq!((coupled, esp, gravity_compensation, g_safe), (yes, no, yes, no));
        let Controls { proximity_assist, wind_compensation, command_behaviour, .. } =
            state.controls;
        assert_eq!((proximity_assist, wind_compensation, command_behaviour), (yes, no, yes));
        assert_eq!((state.controls.stability, state.controls.speed_limiter), (no, yes));
        assert_eq!(state.readouts.hull, Some(50));
        assert_eq!(state.readouts.shield_faces, [10, 20, 30, 40]);
        assert_eq!(state.readouts.shield_level, Some(90));
        let flight = state.readouts.flight.unwrap();
        assert_eq!((flight.speed, flight.radar_altitude, flight.heading), (210, None, 0));
        assert_eq!((flight.hydrogen_fuel, flight.quantum_fuel), (Some(70), Some(30)));
        assert_eq!(flight.g, Some((12, 64)));
    }

    #[test]
    fn countermeasures_run_out_or_were_never_there() {
        let stores = ShipState::from_frame(&TelemetryStreamResponse {
            weapons: Some(WeaponsFrame {
                countermeasures: vec![Countermeasures {
                    r#type: CountermeasureType::Decoy.into(),
                    amount: 0,
                }],
                ..Default::default()
            }),
            ..Default::default()
        })
        .readouts
        .stores
        .unwrap();
        assert_eq!((stores.decoys, stores.noise), (Some(0), None));
    }

    #[test]
    fn the_seat_mode_is_unknown_out_of_a_seat() {
        let mode = |locomotion: ActorLocomotionState| {
            ShipState::from_frame(&TelemetryStreamResponse {
                actor: Some(ActorFrame {
                    state: Some(ActorState {
                        locomotion: locomotion.into(),
                        operator_mode: Some(ActorOperatorMode::Mining.into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .controls
            .seat_mode
        };
        assert_eq!(mode(ActorLocomotionState::Seated), Some(SeatMode::Mining));
        assert_eq!(mode(ActorLocomotionState::OnFoot), None);
    }

    #[test]
    fn vitals_without_a_maximum_are_not_shown_as_empty() {
        let player = ShipState::from_frame(&TelemetryStreamResponse {
            actor: Some(ActorFrame {
                vitals: Some(ActorVitals {
                    health: Some(Gauge { current: 50.0, max: 100.0 }),
                    oxygen: Some(Gauge { current: 0.0, max: 0.0 }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        })
        .readouts
        .player
        .unwrap();
        assert_eq!((player.health, player.oxygen, player.food), (Some(50), None, None));
        assert_eq!((player.breathable, player.crime_stat), (None, None));
    }

    #[test]
    fn each_vital_is_read_from_its_own_field() {
        let of_100 = |current| Some(Gauge { current, max: 100.0 });
        let player = ShipState::from_frame(&TelemetryStreamResponse {
            actor: Some(ActorFrame {
                vitals: Some(ActorVitals {
                    health: of_100(80.0),
                    // The game sends this one as 0 to 1.
                    oxygen: Some(Gauge { current: 0.6, max: 1.0 }),
                    hunger: of_100(40.0),
                    thirst: of_100(20.0),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        })
        .readouts
        .player
        .unwrap();
        let vitals = [player.health, player.oxygen, player.food, player.water];
        assert_eq!(vitals, [Some(80), Some(60), Some(40), Some(20)]);
    }

    #[test]
    fn percent_never_rounds_to_full_or_empty() {
        let cases = [(0.0, 0), (0.001, 1), (0.5, 50), (0.996, 99), (1.0, 100), (-1.0, 0), (f32::NAN, 0)];
        for (ratio, expected) in cases {
            assert_eq!(percent(ratio), expected, "{ratio}");
        }
    }

    #[test]
    fn a_trip_knows_how_much_of_it_is_done_whatever_goes_missing_on_the_way() {
        use QuantumPhase::{Cooldown, Ready, Traveling};
        let mut state = ShipState::default();
        let mut next = |quantum, metres: Option<f64>, to: Option<&str>| {
            let mut now = ShipState::default();
            now.controls.quantum = quantum;
            // Without a drive there are no figures of one.
            now.readouts.quantum = (quantum != Reading::NotFitted).then(|| Quantum {
                spool: 100,
                calibration: 100,
                destination: to.map(str::to_string),
                eta_seconds: None,
                metres,
            });
            now.remember_trip(&state);
            state = now;
            state.trip_done()
        };
        let hurston = Some("Hurston");
        let on_the_way = Reading::Is(Traveling);
        assert_eq!(next(Reading::Is(Ready), None, hurston), None);
        assert_eq!(next(on_the_way, Some(100.0), None), Some(0.0));
        assert_eq!(next(on_the_way, Some(50.0), None), Some(0.5));
        assert_eq!(next(on_the_way, Some(50.0), hurston), Some(0.5), "a name turns up");
        assert_eq!(next(on_the_way, None, None), None, "no distance for a moment");
        assert_eq!(next(on_the_way, Some(40.0), hurston), Some(0.6));
        assert_eq!(next(Reading::Unknown, None, None), None);
        assert_eq!(next(Reading::NotFitted, None, None), None, "up from the seat");
        assert_eq!(next(on_the_way, Some(25.0), hurston), Some(0.75));
        assert_eq!(next(on_the_way, Some(200.0), hurston), Some(0.0), "never less than nothing");
        assert_eq!(next(on_the_way, Some(0.0), hurston), Some(1.0));
        assert_eq!(next(Reading::Is(Cooldown), None, hurston), None);
        assert_eq!(next(on_the_way, Some(0.0), hurston), None, "a trip of no length");
        assert_eq!(next(on_the_way, Some(10.0), hurston), Some(0.0), "the next one");
    }

    #[test]
    fn the_last_tool_is_remembered_through_other_modes() {
        let mut state = Controls::default();
        let mut enter = |seat_mode| {
            let before = state;
            state = Controls { seat_mode, ..Default::default() };
            state.remember_tool(&before);
            state.tool()
        };
        assert_eq!(enter(None), Some(Tool::Mining));
        assert_eq!(enter(Some(SeatMode::Salvage)), Some(Tool::Salvage));
        assert_eq!(enter(Some(SeatMode::Flight)), None);
        assert_eq!(enter(None), Some(Tool::Salvage));
        assert_eq!(enter(Some(SeatMode::Turret)), Some(Tool::Salvage));
        assert_eq!(enter(Some(SeatMode::Scan)), Some(Tool::Scan));
        assert_eq!(enter(Some(SeatMode::Turret)), Some(Tool::Salvage), "scanning isn't a turret's tool");
        assert_eq!(enter(Some(SeatMode::Scan)), Some(Tool::Scan));
        assert_eq!(enter(None), Some(Tool::Scan), "not MOD2 where SCAN was");
        assert_eq!(enter(Some(SeatMode::Flight)), None);
        assert_eq!(enter(None), Some(Tool::Salvage));
        assert_eq!(enter(Some(SeatMode::Mining)), Some(Tool::Mining));
    }

    #[test]
    fn a_contract_counts_down_to_nothing() {
        let details = |ends_at_unix_ms| ContractDetails {
            title: " Cargo Haul ".into(),
            ends_at_unix_ms,
            ..Default::default()
        };
        let left = |end, now| Contract::read(&details(end), now).seconds_left;
        assert_eq!(Contract::read(&details(None), 5).title, "Cargo Haul");
        assert_eq!(left(None, 5), None);
        assert_eq!(left(Some(90_500), 1_000), Some(90), "89.5 seconds");
        assert_eq!(left(Some(500), 1_000), Some(0));
        assert_eq!(left(Some(90_000), 0), None, "the game's clock isn't known");
    }

    #[test]
    fn the_place_is_unknown_lawless_or_somebodys() {
        use sc_telemetry_proto::v1::ActorLocation;
        let name = |name: &str| LocationName { display_name: name.into(), ..Default::default() };
        let place = |location| {
            let state = Some(ActorState { location: Some(location), ..Default::default() });
            let actor = Some(ActorFrame { state, ..Default::default() });
            let frame = TelemetryStreamResponse { actor, ..Default::default() };
            ShipState::from_frame(&frame).readouts.player.unwrap().place
        };
        assert_eq!(place(ActorLocation::default()), None);
        let hierarchy = vec![name("Pyro")];
        let lawless = ActorLocation { hierarchy: hierarchy.clone(), ..Default::default() };
        assert_eq!(place(lawless), Some(Place { law: None, armistice: false }));
        let uee = ActorLocation { hierarchy, jurisdiction: Some(name("UEE")), armistice_zone: true };
        assert_eq!(place(uee.clone()), Some(Place { law: Some("UEE".into()), armistice: true }));
        let unnamed = ActorLocation { jurisdiction: Some(name(" ")), ..uee };
        assert_eq!(place(unnamed), Some(Place { law: Some(String::new()), armistice: true }));
    }

    #[test]
    fn altitude_and_boost_are_real_or_absent() {
        use sc_telemetry_proto::v1::VehicleThrusterBoost;
        let read_climbing = |vertical_speed_indicator, altitude, boost| {
            let instruments = Some(VehicleFlightInstruments {
                altitude,
                boost,
                vertical_speed_indicator,
                ..Default::default()
            });
            let flight = Some(VehicleFlight { instruments, ..Default::default() });
            let flight = vehicle(VehicleState { flight, ..Default::default() }).readouts.flight;
            flight.map(|f| (f.altitude, f.climb, f.boost)).unwrap()
        };
        let read = |altitude, boost| read_climbing(-3.6, altitude, boost);
        assert_eq!(read(None, None), (None, Some(-4), None));
        for nonsense in [f32::MAX, f32::NAN, f32::INFINITY] {
            assert_eq!(read(Some(nonsense), None).0, None);
            assert_eq!(read_climbing(nonsense, None, None).1, None);
        }
        let mut boost = VehicleThrusterBoost {
            reserves: 0.2,
            critical: true,
            engaged: true,
            ..Default::default()
        };
        let low = Some(Boost { reserve: 20, low: true });
        assert_eq!(read(Some(1200.4), Some(boost)), (Some(1200), Some(-4), low));
        boost.engaged = false;
        assert_eq!(read(None, Some(boost)).2, Some(Boost { reserve: 20, low: false }));
    }

    #[test]
    fn quantum_figures_are_real_or_absent() {
        let read = |name: &str, eta: f32, metres: f64| {
            let drive = VehicleQuantumTravel {
                state: QuantumTravelState::Traveling.into(),
                spool_ratio: 0.8,
                calibration_ratio: 0.2,
                destination: Some(LocationName {
                    display_name: name.into(),
                    ..Default::default()
                }),
                eta_seconds: Some(eta),
                remaining_distance_m: Some(metres),
                ..Default::default()
            };
            let state = vehicle(VehicleState { quantum_travel: Some(drive), ..Default::default() });
            assert_eq!(state.controls.quantum, Reading::Is(QuantumPhase::Traveling));
            state.readouts.quantum.unwrap()
        };
        let good = read(" Hurston ", 61.2, 42e6);
        assert_eq!((good.spool, good.calibration), (80, 20));
        assert_eq!(good.destination.as_deref(), Some("Hurston"));
        assert_eq!((good.eta_seconds, good.metres), (Some(62), Some(42e6)));
        for (eta, metres) in [(f32::NAN, f64::NAN), (-1.0, -1.0), (f32::INFINITY, f64::INFINITY)] {
            let bad = read("  ", eta, metres);
            assert_eq!((bad.destination, bad.eta_seconds, bad.metres), (None, None, None));
        }
    }
}
