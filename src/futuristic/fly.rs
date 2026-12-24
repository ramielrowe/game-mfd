//! Fly: where you point, how fast, and the way to somewhere else.

use crate::actions::{self, deployed};
use crate::limits::{self, Level};
use crate::seen::Seen;
use crate::ship::{Deploy, MasterMode, Quantum, QuantumPhase, Reading, SeatMode};

use super::format;
use super::keys::{Bar, Key, Keys, Kind};
use super::look::*;
use super::pages::*;
use super::pen::{Pen, fit, words};
use super::seat;
use super::solids::{self, Well, compass, figure, tank};

pub fn keys(keys: &mut Keys, seen: &Seen) {
    let c = &seen.ship.controls;
    // Along the top a trip, in order.
    keys.put(19, Key::once("Star map").sends(actions::STAR_MAP));
    keys.maybe(18, actions::master_mode(c).map(|action| {
        let set = match c.master_mode {
            Reading::Is(MasterMode::Nav) => (Some(0), Some("Nav")),
            Reading::Is(MasterMode::Scm) => (Some(1), Some("SCM")),
            // Two more that the ship can be in, but that no press leads to.
            Reading::Is(MasterMode::Stealth) => (None, Some("Stealth")),
            Reading::Is(MasterMode::Smp) => (None, Some("SMP")),
            _ => (None, None),
        };
        let key = Key::new(Kind::Choice { n: 2, lit: set.0 }, "Master").sends(action);
        match set.1 {
            Some(word) => key.value(word),
            None => key,
        }
    }));
    let in_quantum = c.seat_mode.map(|mode| mode == SeatMode::Quantum);
    let state = match in_quantum {
        None => Bar::Unknown,
        Some(true) => Bar::On,
        Some(false) => Bar::Off,
    };
    let to = if in_quantum == Some(true) { actions::FLIGHT_MODE } else { actions::QUANTUM_MODE };
    keys.put(17, Key::toggle("Quantum\nmode", state).sends(to).rests());
    keys.maybe(16, drive(seen));
    keys.put(15, Key::once("Jump\npoint").vjoy(actions::VBUTTON_JUMP));

    // What makes the ship ready.
    keys.put(0, Key::once("Flight\nready").sends(actions::FLIGHT_READY));
    keys.maybe(1, lights(seen));
    keys.maybe(2, part("Gear", c.gear, ["Down", "Up"], actions::GEAR));
    keys.maybe(3, part("VTOL", c.vtol, ["On", "Off"], actions::VTOL));
    keys.maybe(4, part("Wings", c.wings, ["Out", "In"], actions::WINGS));

    // What you ask a station for: all of it on the way in.
    keys.put(14, Key::once("Call\ntower").sends(actions::ATC));
    keys.put(13, Key::once("Ask to\ndock").sends(actions::DOCKING));
    keys.put(12, Key::once("Loading\narea").sends(actions::LOADING_AREA));
    keys.put(11, Key::page("Flight\nsettings", FLIGHT_SETTINGS));
    keys.put(10, seat::opens(seen, FLY_SEAT));
}

pub fn lights(seen: &Seen) -> Option<Key> {
    let lights = seen.ship.controls.lights;
    Some(Key::toggle("Lights", Bar::of(lights)?).sends(actions::LIGHTS.press(lights)?))
}

/// A part of the ship that moves. `words` are for out and in.
fn part(
    name: &'static str,
    state: Reading<Deploy>,
    words: [&'static str; 2],
    switch: actions::Switch,
) -> Option<Key> {
    let (bar, word) = match state {
        Reading::NotFitted => return None,
        Reading::Unknown => (Bar::Unknown, None),
        Reading::Is(Deploy::Moving) => (Bar::Moving, Some("Moving")),
        Reading::Is(Deploy::Deployed) => (Bar::On, Some(words[0])),
        Reading::Is(Deploy::Retracted) => (Bar::Off, Some(words[1])),
    };
    let key = Key::toggle(name, bar).sends(switch.press(deployed(state))?);
    Some(match word {
        Some(word) => key.value(word),
        None => key,
    })
}

/// The key of the quantum drive. It always sends the same, and only its words follow the
/// drive. It rests, as the same press starts a trip and ends it.
fn drive(seen: &Seen) -> Option<Key> {
    use QuantumPhase as Phase;
    let trip = seen.ship.readouts.quantum.as_ref();
    let drive = Key::once("Drive");
    let percent = |of: fn(&Quantum) -> u8| match trip {
        Some(trip) => Key { counts: true, ..drive.clone().value(format!("{}%", of(trip))) },
        None => drive.clone(),
    };
    let key = match seen.ship.controls.quantum {
        Reading::NotFitted => return None,
        Reading::Unknown => drive,
        Reading::Is(phase) => match phase {
            Phase::Off => drive.value("Off"),
            Phase::Standby => drive.value("Standby"),
            Phase::Spooling => percent(|trip| trip.spool),
            Phase::Spooled => drive.value("Spooled"),
            Phase::Calibrating => percent(|trip| trip.calibration),
            Phase::Ready => Key { kind: Kind::Go, ..drive.value("Go") },
            Phase::Aligning => Key::new(Kind::Stop, "Cancel\ntrip"),
            Phase::Traveling => Key::new(Kind::Stop, "Stop\ntrip"),
            Phase::Cooldown => drive.value("Cooling"),
        },
    };
    Some(key.sends(actions::QUANTUM_GO).rests())
}

/// What the page says of a trip that is being made ready or is under way. It says how
/// things are, and never what to press. A drive that stands by, as it does all through
/// a fight, says nothing.
fn say(phase: QuantumPhase, trip: &Quantum) -> Option<String> {
    use QuantumPhase as Phase;
    let to = trip.destination.as_deref().filter(|to| !to.trim().is_empty());
    let longer_than = |to: &str, signs| to.chars().count() > signs;
    Some(match (phase, to) {
        (Phase::Off | Phase::Standby, _) => return None,
        (Phase::Spooling, _) => "Quantum drive spooling".into(),
        (Phase::Spooled, None) => "Drive spooled, no destination".into(),
        (Phase::Spooled, Some(to)) if longer_than(to, 18) => {
            "Not pointing at your destination yet".into()
        }
        (Phase::Spooled, Some(to)) => format!("Not pointing at {to} yet"),
        (Phase::Calibrating, _) if trip.spool < 100 => "Spooling and calibrating".into(),
        (Phase::Calibrating, _) => "Quantum drive calibrating".into(),
        (Phase::Ready, _) => "Quantum drive ready".into(),
        (Phase::Aligning, None) => "Lining up".into(),
        (Phase::Aligning, Some(to)) if longer_than(to, 16) => format!("To {to}"),
        (Phase::Aligning, Some(to)) => format!("Lining up with {to}"),
        (Phase::Traveling, to) => to?.into(),
        (Phase::Cooldown, _) => "Quantum drive cooling down".into(),
    })
}

pub fn middle(pen: &mut Pen, seen: &Seen) {
    use QuantumPhase as Phase;
    let l = pen.l;
    let ship = seen.ship;
    let Some(flight) = &ship.readouts.flight else { return solids::no_data(pen) };
    let phase = match ship.controls.quantum {
        Reading::Is(phase) => Some(phase),
        _ => None,
    };
    let none = Quantum { spool: 0, calibration: 0, destination: None, eta_seconds: None, metres: None };
    let trip = ship.readouts.quantum.as_ref().unwrap_or(&none);
    let traveling = phase == Some(Phase::Traveling);
    // More hours or metres than there is room for tell nobody anything.
    let eta = trip.eta_seconds.filter(|eta| *eta < 100 * 3600);
    let left = trip.metres.filter(|metres| *metres < 1e13);

    if let Some(text) = phase.and_then(|phase| say(phase, trip)) {
        let long = text.chars().count() > 24;
        let (y, kind, max) = match traveling {
            true if long => (100.0, SAY, 420.0),
            true => (96.0, PLACE, 420.0),
            false => (99.0, SAY, 440.0),
        };
        pen.put(words(CENTRE, y, fit(&text, max, kind), kind, l.ink).center());
    }

    // The well fills while the drive gets ready, and again on the way. The disc is blue
    // from the moment it can go.
    let part = match phase {
        Some(Phase::Spooling | Phase::Spooled | Phase::Calibrating) => {
            Some((f64::from(trip.spool) + f64::from(trip.calibration)) / 200.0)
        }
        Some(Phase::Ready) => Some(1.0),
        Some(Phase::Traveling) => ship.trip_done().map(f64::from),
        _ => None,
    };
    // Full only once the drive is ready, or at the end of the way.
    let full = part.is_some_and(|part| part >= 1.0);
    Well { part, from: DISC, rim: RIM, danger: false }.draw(pen);
    compass(pen, if full { l.ink } else { l.quiet }, flight.heading);
    let live = matches!(phase, Some(Phase::Ready | Phase::Aligning | Phase::Traveling));
    let (solid, on) = if live { (l.live, l.on_live) } else { (l.ink, l.on_ink) };
    solids::disc(pen, WELL, solid);

    let (cx, cy) = WELL;
    let (value, unit) = match eta {
        Some(eta) if traveling => (format::time(eta), "to go"),
        _ => format::speed(flight.speed),
    };
    let kind = Type::hero(value.chars().count());
    pen.put(words(cx, cy - 80.0, format::heading(flight.heading), LABEL, on).center().steady());
    let y = cy - kind.size * 0.56;
    pen.put(words(cx, y, value, kind, on).center().steady());
    let below = y + (47.0 + kind.size * 0.56).round();
    pen.put(words(cx, below, unit, LABEL, on).center());

    // Below it, in three columns: the heights near a planet, or the rest of the trip.
    let mut put = |column: usize, value, name| figure(pen, COLUMNS[column], 490.0, value, name, FIGURE);
    if traveling {
        if let Some(metres) = left {
            put(0, format::distance(metres), "Left to go");
        }
        // Without a time, the speed is in the disc.
        if eta.is_some() {
            put(1, format::speed(flight.speed), "Speed");
        }
    } else if let Some(altitude) = flight.altitude {
        put(0, format::height(altitude), "Height");
        if let Some(climb) = flight.climb {
            put(1, format::climb(climb), "Climb");
        }
    }
    if let Some(ground) = flight.radar_altitude {
        put(2, format::height(ground), "Ground");
    }

    // And the tanks.
    let fuel = |percent: Option<u8>| percent.map_or(Level::Fine, |p| limits::level(p, &limits::FUEL));
    let (hydrogen, quantum) = (flight.hydrogen_fuel, flight.quantum_fuel);
    tank(pen, COLUMNS[0], 580.0, "Fuel", hydrogen, fuel(hydrogen));
    tank(pen, COLUMNS[1], 580.0, "Quantum fuel", quantum, fuel(quantum));
    if let Some(boost) = flight.boost {
        let level = match (boost.reserve, boost.low) {
            (0, _) => Level::Critical,
            (_, true) => Level::Low,
            _ => Level::Fine,
        };
        tank(pen, COLUMNS[2], 580.0, "Boost", Some(boost.reserve), level);
    }
}
