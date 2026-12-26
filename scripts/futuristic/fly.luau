-- Futuristic's Fly page: where you point, how fast, and the way to somewhere else.

local F = require("futuristic")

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

local SEAT = {
  inactive = "No mode", flight = "Flight", guns = "Guns", turret = "Turret", missile = "Missiles",
  scan = "Scanning", mining = "Mining", quantum = "Quantum", refuel = "Refuel", salvage = "Salvage",
}

local function keys(seen)
  local master = MASTER[seen.master_mode] or {}
  local in_quantum = seen.seat_mode == "quantum"
  local at = {
    -- Along the top a trip, in order.
    [19] = { action = "v_starmap", kind = "once", name = "Star map" },
    [18] = fitted(seen.master_mode, {
      control = "master_mode", kind = "choice", n = 2, lit = master[1], name = "Master", value = master[2],
    }),
    [17] = {
      action = if in_quantum then "v_set_flight_mode" else "v_set_quantum_mode", rests = true,
      kind = "toggle", name = "Quantum\nmode",
      state = if not seen.seat_mode then "unknown" elseif in_quantum then "on" else "off",
    },
    [16] = drive(seen),
    [15] = { vjoy = 96, kind = "once", name = "Jump\npoint" },
    -- What makes the ship ready.
    [0] = { action = "v_flightready", kind = "once", name = "Flight\nready" },
    [1] = fitted(seen.lights, { control = "lights", kind = "toggle", state = seen.lights, name = "Lights" }),
    [2] = part("gear", "Gear", seen.gear, { "Down", "Up" }),
    [3] = part("vtol", "VTOL", seen.vtol, { "On", "Off" }),
    [4] = part("wings", "Wings", seen.wings, { "Out", "In" }),
    -- What you ask a station for.
    [14] = { action = "v_atc_request", kind = "once", name = "Call\ntower" },
    [13] = { action = "v_toggle_docking_request", kind = "once", name = "Ask to\ndock" },
    [12] = { action = "v_atc_loading_area_request", kind = "once", name = "Loading\narea" },
    [11] = { goes_to = "flight_settings", kind = "page", name = "Flight\nsettings" },
    [10] = { goes_to = "seat_mode", kind = "page", name = if seen.seat_mode then "Seat mode" else "Seat\nmode",
      value = SEAT[seen.seat_mode or ""] },
  }
  for i, page in seen.row do at[4 + i] = { row = i, kind = "tab", name = page.name, on = page.on } end
  return at
end

-- Figures, each with its unit.

local function whole(x) return (math.modf(x)) end
local function signed(text) return (string.gsub(text, "-", "−")) end

-- With a comma between the thousands.
local function grouped(n)
  local digits = string.format("%d", math.abs(n))
  local text = string.gsub(string.reverse(string.gsub(string.reverse(digits), "(%d%d%d)", "%1,")), "^,", "")
  return (if n < 0 then "−" else "") .. text
end

local function speed(m)
  if math.abs(m) < 10000 then return grouped(m), "m/s" end
  if math.abs(m) < 1000000 then return signed(string.format("%d", whole(m / 1000))), "km/s" end
  return signed(string.format("%d", whole(m / 1000000))), "Mm/s"
end

local function height(m)
  if math.abs(m) < 10000 then return grouped(m), "m" end
  if math.abs(m) < 99950 then return signed(string.format("%.1f", m / 1000)), "km" end
  return grouped(math.round(m / 1000)), "km"
end

local function climb(m)
  local figure, unit = speed(math.abs(m))
  return (if m > 0 then "+" elseif m < 0 then "−" else "") .. figure, unit
end

local function distance(m)
  if m >= 1e9 then return string.format("%.1f", m / 1e9), "Gm" end
  if m >= 1e6 then return string.format("%.0f", m / 1e6), "Mm" end
  return grouped(math.round(m / 1e3)), "km"
end

local function time(s)
  if s < 3600 then return string.format("%d:%02d", s // 60, s % 60) end
  return string.format("%d:%02d:%02d", s // 3600, s // 60 % 60, s % 60)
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

local function level(percent, limits)
  for _, limit in limits do
    if percent and percent <= limit[1] then return limit[2] end
  end
  return nil
end

local COLUMNS = { 240, 384, 528 }

local function middle(g, seen)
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

  local value, unit = speed(flight.speed)
  if traveling and eta then value, unit = time(eta), "to go" end
  local kind = F.hero(utf8.len(value))
  local half = kind.size * 0.56
  F.words(g, F.CX, F.CY - 80, string.format("%03d°", flight.heading), F.LABEL, on, { steady = true })
  F.words(g, F.CX, F.CY - half, value, kind, on, { steady = true })
  F.words(g, F.CX, F.CY - half + math.round(47 + half), unit, F.LABEL, on)

  -- Below it: the heights near a planet, or the rest of the trip.
  local function put(column, name, value, unit)
    F.figure(g, l, COLUMNS[column], 490, value, unit, name)
  end
  if traveling then
    if left then put(1, "Left to go", distance(left)) end
    if eta then put(2, "Speed", speed(flight.speed)) end
  elseif flight.altitude then
    put(1, "Height", height(flight.altitude))
    if flight.climb then put(2, "Climb", climb(flight.climb)) end
  end
  if flight.radar_altitude then put(3, "Ground", height(flight.radar_altitude)) end

  -- And the tanks.
  F.tank(g, l, COLUMNS[1], 580, "Fuel", flight.hydrogen, level(flight.hydrogen, seen.fuel_limits))
  F.tank(g, l, COLUMNS[2], 580, "Quantum fuel", flight.quantum_fuel,
    level(flight.quantum_fuel, seen.fuel_limits))
  if flight.boost then
    F.tank(g, l, COLUMNS[3], 580, "Boost", flight.boost,
      if flight.boost == 0 then "critical" elseif flight.boost_low then "low" else nil)
  end
end

return {
  buttons = keys,
  draw = function(g, seen) F.keys(g, seen, keys(seen)) end,
  middle = middle,
}
