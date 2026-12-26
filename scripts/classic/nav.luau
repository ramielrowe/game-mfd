-- Classic's NAV page: flying, quantum travel, taking off and landing. The parts of the ship
-- that move are on the left, and what is asked of the station on the right.

local C = require("classic")
local K = require("common/keys")

local QUANTUM = {
  off = "OFF", standby = "STBY", spooling = "SPOOL", spooled = "SPLD", calibrating = "CAL",
  ready = "RDY", aligning = "ALGN", traveling = "TRVL", cooldown = "COOL",
}

local function buttons(seen)
  return C.labels(K.nav(seen), C.row(seen, {
    L1 = C.part("GEAR", seen.gear, "DN", "UP"),
    L2 = C.part("WING", seen.wings, "OUT", "IN"),
    L3 = C.part("VTOL", seen.vtol, "ON", "OFF"),
    L4 = { label = "JUMP" },
    L5 = C.switch("LIGHTS", seen.lights),
    R1 = { label = "RDY" },
    R2 = { label = "ATC" },
    R3 = { label = "DOCK\nREQ" },
    R4 = { label = "LOAD\nAREA" },
    R5 = { label = "SHIP\nSEAT" },
    T1 = { label = "MAP" },
    T2 = C.choice("QD", seen.quantum, QUANTUM),
    T3 = C.mode(seen),
    T4 = C.master(seen),
    T5 = { label = "CNTL", outline = false },
  }))
end

local function distance(m)
  if m >= 1e9 then return string.format("%.1f GM", m / 1e9) end
  if m >= 1e6 then return string.format("%.0f MM", m / 1e6) end
  return string.format("%.0f KM", m / 1e3)
end

local FILLING = { spooling = true, spooled = true, calibrating = true, ready = true }

-- One that fills up while something gets ready, and isn't fine until it is full.
local function filling(name, percent)
  return { name = name, percent = percent, level = if percent < 100 then "low" else nil, quiet = true }
end

local function center(g, seen)
  local parts = {}
  local function add(it) table.insert(parts, it) end

  local flight = seen.flight
  if flight then
    local gauges = {}
    if flight.hydrogen then
      table.insert(gauges, { name = "H2", percent = flight.hydrogen, limits = seen.limits.fuel })
    end
    if flight.quantum_fuel then
      table.insert(gauges, { name = "QF", percent = flight.quantum_fuel, limits = seen.limits.fuel })
    end
    if flight.boost then
      table.insert(gauges, {
        name = "BOOST", percent = flight.boost, level = if flight.boost_low then "low" else nil,
      })
    end
    add(C.gauges(gauges))
    add(C.gap)
    -- Climbing means something only where there is an up.
    local climb = if flight.altitude then flight.climb else nil
    add(C.compass(flight.heading, {
      [1] = { "SPD", C.speed(flight.speed) },
      [2] = if flight.altitude then { "ALT", C.height(flight.altitude) } else nil,
      [3] = if climb then { "VS", (if climb < 0 then "" else "+") .. C.speed(climb) } else nil,
      [4] = if flight.radar_altitude then { "RALT", C.height(flight.radar_altitude) } else nil,
    }))
    add(C.gap)
  end

  local trip = seen.trip
  if trip then
    if trip.destination then add(C.text("TO " .. g.upper(trip.destination))) end
    if trip.seconds then add(C.pair("ETA", C.countdown(trip.seconds))) end
    if trip.metres then add(C.pair("DIST", distance(trip.metres))) end
    if FILLING[seen.quantum] then
      add(C.gauges({ filling("SPOOL", trip.spool), filling("CAL", trip.calibration) }))
    end
  end
  C.status(g, seen, parts)
end

return { buttons = buttons, draw = C.page, center = center }
