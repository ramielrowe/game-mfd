-- Futuristic's Fly page: where you point, how fast, and the way to somewhere else.

local F = require("futuristic")
local vjoy = require("common/vjoy")

local function fitted(state, key) return if state == "none" then nil else key end

-- A part of the ship that moves. `words` are for out and in.
local function part(control, name, state, words)
  local bar = ({ deployed = "on", retracted = "off" })[state] or state
  local value = if state == "deployed" then words[1]
    elseif state == "retracted" then words[2]
    elseif state == "moving" then "Moving" else nil
  return fitted(state, { control = control, kind = "toggle", state = bar, name = name, value = value })
end

local MASTER = { nav = { 1, "Nav" }, scm = { 2, "SCM" }, stealth = { nil, "Stealth" }, smp = { nil, "SMP" } }
local DRIVE = { off = "Off", standby = "Standby", spooled = "Spooled", cooldown = "Cooling" }

-- It always sends the same, and only its words follow the drive. It rests after a press,
-- as the same press starts a trip and ends it.
local function drive(seen)
  local q, trip = seen.quantum, seen.trip
  local key = { action = "v_toggle_qdrive_engagement", rests = true, kind = "once", name = "Drive" }
  if q == "none" then return nil end
  key.value = DRIVE[q]
  if trip and (q == "spooling" or q == "calibrating") then
    key.value = (if q == "spooling" then trip.spool else trip.calibration) .. "%"
    key.counts = true
  elseif q == "ready" then
    key.kind, key.value = "go", "Go"
  elseif q == "aligning" then
    key.kind, key.name = "stop", "Cancel\ntrip"
  elseif q == "traveling" then
    key.kind, key.name = "stop", "Stop\ntrip"
  end
  return key
end

local function keys(seen)
  local master = MASTER[seen.master_mode] or {}
  local in_quantum = seen.seat_mode == "quantum"
  local at = {
    -- Along the top a trip, in order.
    T1 = { action = "v_starmap", kind = "once", name = "Star map" },
    T2 = fitted(seen.master_mode, {
      control = "master_mode", kind = "choice", n = 2, lit = master[1], name = "Master", value = master[2],
    }),
    T3 = {
      action = if in_quantum then "v_set_flight_mode" else "v_set_quantum_mode", rests = true,
      kind = "toggle", name = "Quantum\nmode",
      state = if not seen.seat_mode then "unknown" elseif in_quantum then "on" else "off",
    },
    T4 = drive(seen),
    T5 = { vjoy = vjoy.jump_point, kind = "once", name = "Jump\npoint" },
    -- What makes the ship ready.
    L1 = { action = "v_flightready", kind = "once", name = "Flight\nready" },
    L2 = F.toggle("lights", seen.lights, "Lights", "on", "off"),
    L3 = part("gear", "Gear", seen.gear, { "Down", "Up" }),
    L4 = part("vtol", "VTOL", seen.vtol, { "On", "Off" }),
    L5 = part("wings", "Wings", seen.wings, { "Out", "In" }),
    -- What you ask a station for.
    R1 = { action = "v_atc_request", kind = "once", name = "Call\ntower" },
    R2 = { action = "v_toggle_docking_request", kind = "once", name = "Ask to\ndock" },
    R3 = { action = "v_atc_loading_area_request", kind = "once", name = "Loading\narea" },
    R4 = { page = "flight_settings", kind = "page", name = "Flight\nsettings" },
    R5 = F.seat_key(seen, "fly_seat"),
  }
  return F.tabs(seen, at)
end

-- What the page says of a trip. It says how things are, and never what to press.
local function say(q, trip)
  local to = trip.destination
  if to and not string.find(to, "%S") then to = nil end
  local signs = if to then utf8.len(to) else 0
  if q == "spooling" then return "Quantum drive spooling" end
  if q == "spooled" then
    if not to then return "Drive spooled, no destination" end
    return if signs > 18 then "Not pointing at your destination yet" else `Not pointing at {to} yet`
  end
  if q == "calibrating" then
    return if trip.spool < 100 then "Spooling and calibrating" else "Quantum drive calibrating"
  end
  if q == "ready" then return "Quantum drive ready" end
  if q == "aligning" then
    if not to then return "Lining up" end
    return if signs > 16 then `To {to}` else `Lining up with {to}`
  end
  if q == "traveling" then return to end
  return if q == "cooldown" then "Quantum drive cooling down" else nil
end

local function center(g, seen)
  local l, flight, q = F.colors(seen), seen.flight, seen.quantum
  if not flight then return F.no_data(g, l) end
  local trip = seen.trip or { spool = 0, calibration = 0 }
  local traveling = q == "traveling"
  -- More hours or metres than there is room for tell nobody anything.
  local eta = if trip.seconds and trip.seconds < 360000 then trip.seconds else nil
  local left = if trip.metres and trip.metres < 1e13 then trip.metres else nil

  local text = say(q, trip)
  if text then
    local long = utf8.len(text) > 24
    local y, kind, max = 99, F.SAY, 440
    if traveling then y, kind, max = if long then 100 else 96, if long then F.SAY else F.PLACE, 420 end
    F.words(g, F.CX, y, F.fit(g, text, max, kind), kind, l.ink)
  end

  -- The well fills while the drive gets ready, and again on the way.
  local done
  if q == "spooling" or q == "spooled" or q == "calibrating" then
    done = (trip.spool + trip.calibration) / 200
  elseif q == "ready" then
    done = 1
  elseif traveling then
    done = seen.trip_done
  end
  F.well(g, l, done)
  F.compass(g, l, if done and done >= 1 then l.ink else l.quiet, flight.heading)
  -- The disc is blue from the moment the drive can go.
  local live = q == "ready" or q == "aligning" or traveling
  local on = if live then l.on_live else l.on_ink
  F.disc(g, if live then l.live else l.ink)

  local value, unit = F.speed(flight.speed)
  if traveling and eta then value, unit = F.time(eta), "to go" end
  local kind = F.hero(utf8.len(value))
  local half = kind.size * 0.56
  F.words(g, F.CX, F.CY - 80, string.format("%03d°", flight.heading), F.LABEL, on, { steady = true })
  F.words(g, F.CX, F.CY - half, value, kind, on, { steady = true })
  F.words(g, F.CX, F.CY - half + math.round(47 + half), unit, F.LABEL, on)

  -- Below it: the heights near a planet, or the rest of the trip.
  local function put(column, name, value, unit)
    F.figure(g, l, F.COLUMNS[column], 490, value, unit, name)
  end
  if traveling then
    if left then put(1, "Left to go", F.distance(left)) end
    if eta then put(2, "Speed", F.speed(flight.speed)) end
  elseif flight.altitude then
    put(1, "Height", F.height(flight.altitude))
    if flight.climb then put(2, "Climb", F.climb(flight.climb)) end
  end
  if flight.radar_altitude then put(3, "Ground", F.height(flight.radar_altitude)) end

  -- And the tanks.
  F.tank(g, l, F.COLUMNS[1], 580, "Fuel", flight.hydrogen, F.level(flight.hydrogen, seen.limits.fuel))
  F.tank(g, l, F.COLUMNS[2], 580, "Quantum fuel", flight.quantum_fuel,
    F.level(flight.quantum_fuel, seen.limits.fuel))
  if flight.boost then
    F.tank(g, l, F.COLUMNS[3], 580, "Boost", flight.boost,
      if flight.boost == 0 then "critical" elseif flight.boost_low then "low" else nil)
  end
end

return {
  buttons = keys,
  draw = function(g, seen, keys) F.keys(g, seen, keys) end,
  center = center,
}
