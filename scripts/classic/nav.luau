-- Classic's NAV page: flying, quantum travel, taking off and landing.

local C = require("classic")

local PART = { deployed = 1, retracted = 2 }
local MASTER = { nav = "NAV", scm = "SCM", stealth = "STLTH", smp = "SMP" }
local QUANTUM = {
  off = "OFF", standby = "STBY", spooling = "SPOOL", spooled = "SPLD", calibrating = "CAL",
  ready = "RDY", aligning = "ALGN", traveling = "TRVL", cooldown = "COOL",
}
local SEAT = {
  inactive = "NONE", flight = "FLT", guns = "GUNS", turret = "TRRT", missile = "MSL",
  scan = "SCAN", mining = "MINE", quantum = "QT", refuel = "RFUEL", salvage = "SALV",
}

local function two_lines(name, word)
  return if word then name .. "\n" .. word else name
end

-- A moving part. There is no button for one that the ship hasn't got.
local function part(control, name, state, words)
  if state == "none" then return nil end
  local word = if state == "moving" then "MOVE" else words[PART[state]]
  return { control = control, label = two_lines(name, word) }
end

local function fitted(state, button)
  return if state == "none" then nil else button
end

local function buttons(seen)
  local at = {
    -- Left: the parts of the ship that move.
    [0] = part("gear", "GEAR", seen.gear, { "DN", "UP" }),
    [1] = part("wings", "WING", seen.wings, { "OUT", "IN" }),
    [2] = part("vtol", "VTOL", seen.vtol, { "ON", "OFF" }),
    [3] = { vjoy = 96, label = "JUMP" },
    [4] = fitted(seen.lights, { control = "lights", label = "LIGHTS", on = seen.lights == "on" }),
    -- Right: what is asked of the station.
    [10] = { action = "v_emergency_exit", label = "SHIP\nSEAT" },
    [11] = { action = "v_atc_loading_area_request", label = "LOAD\nAREA" },
    [12] = { action = "v_toggle_docking_request", label = "DOCK\nREQ" },
    [13] = { action = "v_atc_request", label = "ATC" },
    [14] = { action = "v_flightready", label = "RDY" },
    -- Top.
    -- `plain` has no outline while it is held, as today.
    [15] = { goes_to = "flight_controls", label = "CNTL", plain = true },
    [16] = fitted(seen.master_mode, {
      control = "master_mode", label = two_lines("MSTR", MASTER[seen.master_mode]),
    }),
    [17] = { goes_to = "seat_mode", label = two_lines("MODE", SEAT[seen.seat_mode or ""]) },
    [18] = fitted(seen.quantum, {
      control = "quantum", label = two_lines("QD", QUANTUM[seen.quantum]),
    }),
    [19] = { action = "v_starmap", label = "MAP" },
  }
  -- Bottom: SWAP and the row of three.
  at[5] = if seen.can_swap then { row = "swap", label = "SWAP" } else nil
  for i, page in seen.row do at[5 + i] = { row = i, label = page.name, on = page.on } end
  return at
end

-- Figures.

local function whole(x) return (math.modf(x)) end

local function height(m)
  if math.abs(m) < 10000 then return string.format("%d M", m) end
  if m <= -100000 or m >= 1000000 then return string.format("%d KM", whole(m / 1000)) end
  return string.format("%.1f KM", m / 1000)
end

local function speed(m)
  if math.abs(m) < 10000 then return string.format("%d M/S", m) end
  if math.abs(m) < 1000000 then return string.format("%d KM/S", whole(m / 1000)) end
  return string.format("%d MM/S", whole(m / 1000000))
end

local function countdown(s)
  if s < 3600 then return string.format("%d:%02d", s // 60, s % 60) end
  return string.format("%d:%02d:%02d", s // 3600, s // 60 % 60, s % 60)
end

local function distance(m)
  if m >= 1e9 then return string.format("%.1f GM", m / 1e9) end
  if m >= 1e6 then return string.format("%.0f MM", m / 1e6) end
  return string.format("%.0f KM", m / 1e3)
end

local FILLING = { spooling = true, spooled = true, calibrating = true, ready = true }

local function filling(name, percent)
  return { name = name, percent = percent, level = if percent < 100 then "low" else nil, quiet = true }
end

local function middle(g, seen)
  local parts = {}
  local function add(it) table.insert(parts, it) end

  local flight = seen.flight
  if flight then
    local gauges = {}
    if flight.hydrogen then
      table.insert(gauges, { name = "H2", percent = flight.hydrogen, limits = seen.fuel_limits })
    end
    if flight.quantum_fuel then
      table.insert(gauges, { name = "QF", percent = flight.quantum_fuel, limits = seen.fuel_limits })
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
      [1] = { "SPD", speed(flight.speed) },
      [2] = if flight.altitude then { "ALT", height(flight.altitude) } else nil,
      [3] = if climb then { "VS", (if climb < 0 then "" else "+") .. speed(climb) } else nil,
      [4] = if flight.radar_altitude then { "RALT", height(flight.radar_altitude) } else nil,
    }))
    add(C.gap)
  end

  local trip = seen.trip
  if trip then
    if trip.destination then add(C.text("TO " .. g.upper(trip.destination))) end
    if trip.seconds then add(C.pair("ETA", countdown(trip.seconds))) end
    if trip.metres then add(C.pair("DIST", distance(trip.metres))) end
    if FILLING[seen.quantum] then
      add(C.gauges({ filling("SPOOL", trip.spool), filling("CAL", trip.calibration) }))
    end
  end

  if #parts == 0 then
    C.column(g, { C.text("NO DATA") }, seen.colors, false)
  else
    C.column(g, parts, seen.colors, true)
  end
end

return {
  buttons = buttons,
  draw = function(g, seen) C.page(g, seen, buttons(seen)) end,
  middle = middle,
}
