-- Figures that have a shape, in Modern.

local M = require("modern")
local F = require("figures")

local I = {}

local words, figure, text, lines = M.words, M.figure, M.text, M.lines
local along, closed, stroke, shape, tenth = M.along, M.closed, M.stroke, M.shape, M.tenth

-- Levels.

local LEVELS = { low = "caution", critical = "warning" }
-- The colour of a level. nil is for one that is fine.
function I.ink_of(level) return LEVELS[level or ""] or "data" end

function I.level(percent, limits)
  for _, limit in limits do
    if percent <= limit[1] then return limit[2] end
  end
  return nil
end

-- Circles. Places on them are in degrees clockwise from the top.

local function polar(x, y, r, degrees)
  local a = degrees * math.pi / 180
  return tenth(x + r * math.sin(a)), tenth(y - r * math.cos(a))
end

local function arc(steps, x, y, r, from, to)
  local function go(degrees, large)
    local px, py = polar(x, y, r, degrees)
    table.insert(steps, { "arc", px, py, r, true, large })
  end
  local px, py = polar(x, y, r, if to - from >= 359.9 then 0 else from)
  table.insert(steps, { "move", px, py })
  if to - from >= 359.9 then
    go(180, true)
    go(0, true)
  else
    go(to, to - from > 180)
  end
  return steps
end

-- The heading.

local CARDINALS = { [0] = "N", [90] = "E", [180] = "S", [270] = "W" }
-- The middle of its box, and where the pointer of that touches the scale below.
local X, Y = 384, 184

-- The box never moves: the scale runs below it.
local function heading_box(p, heading)
  M.panel(p, X - 58, Y - 82, 116, 58, "black", 3, "data")
  text(p, X, Y - 53, string.format("%03d", heading), figure(50, "data", "center"))
  shape(p, closed({}, { { X - 12, Y - 24 }, { X, Y - 4 }, { X + 12, Y - 24 } }), "data")
end

-- On a scale that moves below it, as on top of the head-up display.
function I.heading_tape(p, heading)
  local half, per_degree = 216, 5.2
  local near = math.round(heading / 90) * 90
  local off = near - heading
  local way = if off < 0 then -1 else 1
  local beyond = math.abs(off * per_degree) >= half - 8

  local ticks = {}
  local first = math.ceil((heading - half / per_degree) / 5) * 5
  -- One mark for every 5 degrees that the scale is long.
  for mark = 0, 2 * half / per_degree // 5 do
    local degrees = first + 5 * mark
    if (degrees - heading) * per_degree > half then break end
    local x = X + (degrees - heading) * per_degree
    local ten = degrees % 10 == 0
    local at = tenth(x)
    along(ticks, { { at, Y }, { at, Y - if ten then 16 else 9 } })
    local away = math.abs(x - X)
    local taken = beyond and way * (x - X) > half - 58
    if ten and away > 76 and away < half - 8 and not taken then
      local named = degrees % 360
      if CARDINALS[named] then
        text(p, x, Y - 34, CARDINALS[named], words(26, "data", "center"))
      else
        text(p, x, Y - 34, string.format("%02d", named / 10), words(22, "dim", "center"))
      end
    end
  end
  stroke(p, ticks, 3, "dim")
  -- The nearest cardinal, at the end where it lies, when the scale doesn't reach it.
  if beyond then
    local x = X + way * (half - 6)
    text(p, x - way * 14, Y - 34, CARDINALS[near % 360], figure(26, "data", if way < 0 then "left" else "right"))
    local base = x - way * 9
    shape(p, closed({}, { { x, Y - 34 }, { base, Y - 42 }, { base, Y - 26 } }), "data")
  end
  heading_box(p, heading)
end

-- The scale opened into a full card, as on the horizontal situation display. The card turns,
-- and the ship in the middle points up.
function I.compass_rose(p, heading)
  local r = 108
  local y, ticks = Y + r, {}
  for degrees = 0, 350, 10 do
    local at, big = degrees - heading, degrees % 30 == 0
    local x1, y1 = polar(X, y, r, at)
    local x2, y2 = polar(X, y, r - if big then 16 else 9, at)
    along(ticks, { { x1, y1 }, { x2, y2 } })
    if big then
      local tx, ty = polar(X, y, r - 32, at)
      if CARDINALS[degrees] then
        text(p, tx, ty, CARDINALS[degrees], figure(26, "data", "center"))
      else
        text(p, tx, ty, tostring(degrees // 10), words(22, "dim", "center"))
      end
    end
  end
  stroke(p, ticks, 3, "dim")
  -- The ship, seen from above.
  local ship = {}
  along(ship, { { X, y - 26 }, { X, y + 24 } })
  along(ship, { { X - 24, y }, { X + 24, y } })
  along(ship, { { X - 11, y + 20 }, { X + 11, y + 20 } })
  stroke(p, ship, 4, "data")
  heading_box(p, heading)
end

-- Where the pointed box of a side tape is.
function I.side_box(left) return { if left then 136 else 500, 303, 132, 58 } end

-- Speed on the left or height on the right: a pointed box on a scale that moves behind it, as
-- on the head-up display. Without a scale, for a speed that none can follow, it is the box
-- alone.
--
-- `scale` has the steps between two ticks and between two figures (`minor`, `major`), how many
-- pixels two ticks are `apart`, what the figures are divided by (`unit`), and perhaps where it
-- ends (`least`).
function I.side_tape(p, left, name, value, shown, scale)
  local y, high = 332, 212
  local x, out, outward = 500, 1, "left"
  if left then x, out, outward = 268, -1, "right" end
  local top, foot = y - high / 2, y + high / 2
  text(p, x, top - 27, name, words(M.NAME, "dim", outward))
  if scale then
    local minor, ticks = scale.minor, {}
    local first = math.ceil((value - high / 2 / scale.apart * minor) / minor)
    for step = first, first + high // scale.apart do
      local at = y - (step * minor - value) / minor * scale.apart
      if at < top then break end
      local shows = step * minor
      if scale.least and shows < scale.least then continue end
      local big = shows % scale.major == 0
      local level = tenth(at)
      along(ticks, { { x, level }, { x + out * if big then 16 else 9, level } })
      if big and math.abs(at - y) > 46 and at > top and at < foot then
        text(p, x + out * 24, at, F.thousands(shows / scale.unit), words(22, "dim", outward))
      end
    end
    stroke(p, ticks, 3, "dim")
  end
  local wide = 124
  local near, far = x + out * 20, x + out * (wide + 8)
  M.edged(p, closed({}, {
    { far, y - 29 }, { near, y - 29 }, { x, y }, { near, y + 29 }, { far, y + 29 },
  }), "black", 3, "data")
  -- A long figure gets smaller, so that it stays in its box.
  local style = M.fitting(p, shown, figure(44, "data", "right"), wide - 22)
  text(p, if left then near - 2 else far - 7, y, shown, style)
end

-- Bars.

-- An empty one with `percent` of it filled.
function I.gauge(p, x, y, w, h, percent, ink)
  M.frame(p, x, y, w, h, 2, "rule")
  if percent > 0 then M.fill(p, x, y, math.max(w * math.min(percent, 100) / 100, 3), h, ink) end
end

-- Notches below a bar where it changes colour. They stay grey, so that a colour on the screen
-- always means something.
local function notches(p, x, y, w, limits)
  local steps = {}
  for i = #limits, 1, -1 do
    local percent = limits[i][1]
    if percent > 0 then
      local at = tenth(x + w * percent / 100)
      along(steps, { { at, y }, { at, y + 8 } })
    end
  end
  stroke(p, steps, 3, "dim")
end

-- A percentage as a bar below its name and its figure. `it` has a name, the `percent`, its
-- `level`, perhaps the `limits` where it changes colour, and the word for the `worst` level.
function I.bar(p, x, y, w, it)
  local ink, level = I.ink_of(it.level), it.level
  -- The name of a figure that is low is framed, and at the worst filled.
  local style = words(M.NAME, if level == "critical" then "black" elseif level then ink else "dim")
  local wide = M.width(p, it.name, style) + 12
  if level == "low" then
    M.frame(p, x - 2, y - 15, wide, 30, 2, ink)
  elseif level then
    M.fill(p, x - 2, y - 15, wide, 30, ink)
  end
  text(p, if level then x + 4 else x, y, it.name, style)
  text(p, x + w, y, tostring(it.percent), figure(36, ink, "right"))
  I.gauge(p, x, y + 24, w, 14, it.percent, ink)
  -- In a word too, below the bar: the name keeps its place.
  if level then text(p, x + w, y + 55, if level == "low" then "LOW" else it.worst, figure(22, ink, "right")) end
  if it.limits then notches(p, x, y + 41, w, it.limits) end
end

-- A figure over a thick bar with its name beside it: what can kill you. `y` is the middle of
-- the figure. `size` is that of the `figure` and of the `bar`, and perhaps the `top` of the
-- bar, for a smaller figure that stands on one line with a larger.
function I.vital(p, x, y, w, name, percent, limits, size)
  if not percent then return end
  local level = I.level(percent, limits)
  local ink = I.ink_of(level)
  local top = size.top or y + size.figure * 0.36 + 14
  local middle = top - 23
  local style = words(24, if level == "critical" then "black" elseif level then ink else "dim")
  local wide = math.ceil(M.width(p, name, style)) + 14
  if level == "low" then
    M.frame(p, x, middle - 16, wide, 32, 3, ink)
  elseif level then
    M.fill(p, x, middle - 16, wide, 32, ink)
  end
  text(p, if level then x + 7 else x, middle, name, style)
  if level then
    text(p, x, middle - 34, if percent == 0 and name == "SHIELDS" then "DOWN" else "LOW", figure(24, ink))
  end
  text(p, x + w, top - 14 - size.figure * 0.36, tostring(percent), figure(size.figure, ink, "right"))
  I.gauge(p, x, top, w, size.bar, percent, ink)
  notches(p, x, top + size.bar + 3, w, limits)
end

-- The shields round the hull, seen from above with the nose up: the middles of their sides, in
-- the order of the game. nil for a number of them that the game doesn't have.
local SIDES = { { 0 }, { 0, 180 }, nil, { 0, 180, 270, 90 } }
function I.has_sides(count) return SIDES[count] ~= nil end

-- Each arc shrinks towards the middle of its side, so that a hole in the ring is a hole in the
-- protection.
function I.shield_ring(p, faces, limits, x, y, r, wide)
  local span = if #faces == 4 then 80 elseif #faces == 2 then 168 else 360
  local inner, outer = r - wide / 2, r + wide / 2
  for i, percent in faces do
    local at, level = SIDES[#faces][i], I.level(percent, limits)
    local track = if level == "critical" then "warning" else "rule"
    local from, to = at - span / 2, at + span / 2
    -- The track that the arc runs on is always there.
    for _, r in { outer - 1.5, inner + 1.5 } do stroke(p, arc({}, x, y, r, from, to), 3, track) end
    if span < 360 then
      for _, last in { from, to } do
        local x1, y1 = polar(x, y, inner, last)
        local x2, y2 = polar(x, y, outer, last)
        stroke(p, along({}, { { x1, y1 }, { x2, y2 } }), 3, track)
      end
    end
    if percent > 0 then
      local half = span * math.min(percent, 100) / 200
      stroke(p, arc({}, x, y, r, at - half, at + half), wide, I.ink_of(level))
    end
  end
end

-- Warning lights.

local LAMP_W, LAMP_H = 254, 56
I.LAMP_W = LAMP_W

-- What a light means, in a word or two. Those that are also alerts say the same here as there.
local BROKEN = { minor = "DEGRADED", major = "FAILED" }
local MISFIRE = { minor_flashing = "MISFIRE", major_flashing = "TOO HOT" }
local MEANING = {
  PWR = { minor = "TOO LOW", major = "NO POWER", minor_flashing = "MISFIRE", major_flashing = "TOO HOT" },
  THR = table.clone(BROKEN),
  WPN = table.clone(BROKEN),
  COOL = BROKEN,
  QDRV = { minor = "BOOST FAIL", major = "FAILED", major_flashing = "BREAKING" },
  SHLD = { minor = "ONE DOWN", major = "DOWN", minor_flashing = "MISFIRE", major_flashing = "TOO HOT" },
  RADR = { minor = "TARGETED", major = "HOSTILE" },
}
for _, light in { MEANING.THR, MEANING.WPN } do
  for state, word in MISFIRE do light[state] = word end
end

-- While all is well it is a grey name in a grey frame. The name never moves, and the cause
-- comes beside it.
function I.lamp(p, x, y, name, state)
  local left, right, middle = x + 14, x + LAMP_W - 14, y + LAMP_H / 2
  if state == "nominal" or state == "off" then
    text(p, left, middle, name, words(28, "dim"))
    if state == "off" then
      text(p, right, middle, "OFF", figure(24, "data", "right"))
    else
      M.frame(p, x, y, LAMP_W, LAMP_H, 2, "rule")
    end
    return
  end
  local major = state == "major" or state == "major_flashing"
  local dark = (state == "minor_flashing" or state == "major_flashing") and not p.seen.lit
  local ink = "caution"
  if major then
    M.panel(p, x, y, LAMP_W, LAMP_H, if dark then "black" else "warning", 3, "warning")
    ink = if dark then "warning" else "black"
  elseif not dark then
    M.frame(p, x, y, LAMP_W, LAMP_H, 4, "caution")
  end
  text(p, left, middle, name, figure(28, ink))
  -- If the cause isn't known, the light is still as true as the others.
  local cause = MEANING[name][state] or if major then "WARNING" else "CAUTION"
  text(p, right, middle, cause, figure(23, ink, "right"))
end

return I
