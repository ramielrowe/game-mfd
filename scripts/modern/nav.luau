-- Modern's NAV page: flying, quantum travel and landing. It is laid out like the head-up
-- display: the heading on top, the speed on the left, the height on the right, and in the
-- middle the one thing that counts now.

local F = require("figures")
local I = require("instruments")
local K = require("common/keys")
local M = require("modern")

local words, figure, text, lines = M.words, M.figure, M.text, M.lines
local UNKNOWN = M.UNKNOWN

-- What the drive does, and what a press does to it.
local DRIVE = {
  ready = { value = "GO", go = true }, aligning = { tag = "ABORT" }, traveling = { tag = "ABORT" },
  off = { value = "OFF" }, standby = { value = "STBY" }, spooling = { value = "SPOOL" },
  spooled = { value = "WARM" }, calibrating = { value = "CAL" }, cooldown = { value = "COOL" },
}

local function buttons(seen)
  return M.labels(K.nav(seen), M.row(seen, {
    -- Left: the parts of the ship that move.
    L1 = M.part("GEAR", seen.gear, "UP", "DOWN"),
    -- The game doesn't report the wings today, so they are a plain press until it does.
    L2 = if seen.wings == "unknown" then M.push("WINGS") else M.part("WINGS", seen.wings, "IN", "OUT"),
    L3 = M.part("VTOL", seen.vtol, "OFF", "ON"),
    L4 = M.push("JUMP"),
    L5 = M.switch("LIGHTS", seen.lights),
    -- Right: what is asked of the station.
    R1 = M.push("FLIGHT\nREADY"),
    R2 = M.push("ATC"),
    R3 = M.push("DOCK\nREQUEST"),
    R4 = M.push("LOAD\nAREA"),
    R5 = M.hold("SHIP\nSEAT"),
    T1 = M.push("MAP"),
    T2 = M.push("QD", DRIVE[seen.quantum] or { value = UNKNOWN }),
    T3 = M.mode(seen),
    T4 = M.master(seen),
    T5 = M.open("CNTL", false),
  }))
end

-- The middle, between the two scales.
local CX, X, W = 384, 284, 200

-- A name and below it the one thing to look at, never wider than the room between the scales.
local function hero(p, name, it, largest)
  local size = math.min(M.fitting(p, it, figure(104), 206).size, largest)
  lines(p, CX, 228, name, words(26, "dim", "center"), it, figure(size), 68)
end

-- Two lines about the next press.
local function say(p, first, second)
  local style = words(28, "data", "center")
  lines(p, CX, 385, first, style, second, style, M.PITCH)
end

local function ask_mode(p)
  local style = words(24, "data", "center")
  lines(p, CX, 397, "PRESS QD FOR", style, "QUANTUM MODE", style, 26)
end

-- How far the drive has come.
local function share(percent) return if percent then tostring(percent) else UNKNOWN end

-- The figure that is being waited for, with a bar, and the other half of getting ready small
-- below it.
local function filling(p, name, percent)
  hero(p, name, share(percent), 104)
  I.gauge(p, X, 360, W, 18, percent or 0, "data")
end
local function other_half(p, name, percent)
  text(p, X, 406, name, words(M.NAME, "dim"))
  text(p, X + W, 406, share(percent), figure(30, "data", "right"))
  I.gauge(p, X, 425, W, 8, percent or 0, "data")
end

-- What the drive is doing, if it is about a trip.
local QUIET = { off = true, standby = true, unknown = true, none = true }
local function phase_of(seen) return if QUIET[seen.quantum] then nil else seen.quantum end

-- The step of a trip that is going on.
local function step(p, seen, phase)
  local trip, seat = seen.trip or {}, seen.seat_mode
  -- What the next press of QD does, as the app picks it. In a turret it leaves the mode alone.
  local asks = seat and seat ~= "turret" and seat ~= "quantum"
  if phase == "spooling" then
    filling(p, "SPOOLING", trip.spool)
    if asks then ask_mode(p) else other_half(p, "CAL", trip.calibration) end
  elseif phase == "spooled" and asks then
    hero(p, "QUANTUM DRIVE", "WARM", 80)
    ask_mode(p)
  elseif phase == "spooled" then
    -- It waits for a place to go to, or for the ship to point there. The game names the place
    -- only once the ship lines up, so which of the two isn't known.
    hero(p, "DRIVE WARM", "MAP", 80)
    say(p, "PICK A PLACE", "THEN FACE IT")
  elseif phase == "calibrating" then
    filling(p, "CALIBRATING", trip.calibration)
    other_half(p, "SPOOL", trip.spool)
  elseif phase == "ready" then
    text(p, CX, 228, "QUANTUM", words(26, "dim", "center"))
    M.fill(p, X - 6, 256, W + 12, 88, "go")
    text(p, CX, 300, "READY", figure(64, "black", "center"))
    say(p, "PRESS QD", "TO GO")
  elseif phase == "aligning" then
    hero(p, "QUANTUM", "ALIGN", 76)
    say(p, "PRESS QD", "TO ABORT")
  elseif phase == "traveling" then
    hero(p, "ARRIVE IN", if trip.seconds then F.clock(trip.seconds) else UNKNOWN, 92)
    say(p, "PRESS QD", "TO ABORT")
  else
    hero(p, "QUANTUM", "COOLING", 50)
    -- Quantum mode is still on until a press ends it.
    if seat == "quantum" then
      say(p, "PRESS QD FOR", "FLIGHT MODE")
    else
      text(p, CX, 394, "PLEASE WAIT", words(28, "dim", "center"))
    end
  end
end

-- One or two names with their figures, the first always in the upper place and the second in
-- the lower. The figures have one size.
local function facts(p, left, right, upper, lower)
  local size, style = 28, words(M.NAME, "dim")
  for _, it in { upper or false, lower or false } do
    if it then
      local room = right - left - M.width(p, it[1], style) - 10
      size = math.min(size, M.fitting(p, it[2], figure(28), room).size)
    end
  end
  for y, it in { [495] = upper, [525] = lower } do
    text(p, left, y, it[1], style)
    text(p, right, y, it[2], figure(size, "data", "right"))
  end
end

local function center(p, seen)
  local flight, trip, phase = seen.flight, seen.trip or {}, phase_of(seen)
  -- No trip is a million gigametres long, so that is no distance.
  local far = trip.metres
  if far and (far < 0 or far >= 1e15) then far = nil end
  if not flight and not phase and not far and not trip.destination then return M.no_data(p) end

  if flight then
    -- With the middle free, the scale of the heading opens into the whole card.
    if flight.radar_altitude or phase then
      I.heading_tape(p, flight.heading)
    else
      I.compass_rose(p, flight.heading)
    end
    local speed, unit = F.speed(flight.speed)
    I.side_tape(p, true, `SPD {unit}`, flight.speed, speed,
      if unit == "M/S" then { minor = 10, major = 50, apart = 11.6, least = 0, unit = 1 } else nil)
    if flight.altitude then
      local height, unit = F.height(flight.altitude)
      I.side_tape(p, false, `ALT {unit}`, flight.altitude, height,
        if unit == "KM" then { minor = 1000, major = 5000, apart = 14, unit = 1000 }
          else { minor = 100, major = 500, apart = 13, unit = 1 })
    end
  end
  if phase then
    step(p, seen, phase)
  elseif flight and flight.radar_altitude then
    local ground, unit = F.height(flight.radar_altitude)
    hero(p, `GROUND {unit}`, ground, 104)
  end

  -- Below the scales, each always in its own place: where to on a line of its own, because names
  -- are long, how far below it, and on the right the climb and the ground.
  if trip.destination then
    local to, room = p.g.upper(trip.destination), 412
    local style = figure(if M.width(p, to, figure(32)) > room then 28 else 32)
    text(p, 160, 455, "TO", words(M.NAME, "dim"))
    text(p, 196, 455, M.cut(p, to, style, room), style)
  end
  facts(p, 160, 370, if far then { "DISTANCE", F.distance(far) } else nil)
  if not flight then return end
  local function with_unit(it, unit) return `{it} {unit}` end
  -- Climbing means something only where there is an up.
  local climb = nil
  if flight.climb and flight.altitude then
    climb = { "CLIMB", (if flight.climb < 0 then "" else "+") .. with_unit(F.speed(flight.climb)) }
  end
  facts(p, 398, 608, climb,
    if phase and flight.radar_altitude then { "GROUND", with_unit(F.height(flight.radar_altitude)) } else nil)

  local limits = seen.limits.fuel
  for i, name in { "H2", "QF" } do
    local percent = if i == 1 then flight.hydrogen else flight.quantum_fuel
    if percent then
      -- Fuel has an alert, and the two say the same word.
      I.bar(p, 160 + (i - 1) * 156, 570, 136, {
        name = name, percent = percent, level = I.level(percent, limits), limits = limits, worst = "CRITICAL",
      })
    end
  end
  if flight.boost then
    I.bar(p, 472, 570, 136, { name = "BOOST", percent = flight.boost, level = if flight.boost_low then "low" else nil })
  end
end

-- The boxes of the two scales.
local function keep_off(seen)
  local flight, boxes = seen.flight, {}
  if flight then table.insert(boxes, I.side_box(true)) end
  if flight and flight.altitude then table.insert(boxes, I.side_box(false)) end
  return boxes
end

return {
  buttons = buttons,
  draw = M.page({ rails = { { "L1", "L3" }, { "R2", "R4" } }, names = { { "R2", "LANDING", 43 } }, keep_off = keep_off }),
  center = M.center(center),
}
