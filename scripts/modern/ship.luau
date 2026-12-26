-- Modern's SHIP page: what still protects the ship, seen from above, what is broken, and the
-- switches and last resorts.

local I = require("instruments")
local K = require("common/keys")
local M = require("modern")

local words, figure, text = M.words, M.figure, M.text

local function buttons(seen)
  return M.labels(K.ship(seen), M.row(seen, {
    L1 = M.setting("DOORS", seen.doors, { { "closed", "CLOSED" }, { "open", "OPEN" } }),
    L2 = M.setting("LOCKS", seen.locks, { { "unlocked", "UNLOCKED" }, { "locked", "LOCKED" } }),
    L5 = M.hold("SELF\nDEST"),
    B5 = M.hold("EJECT"),
    -- In the order of the MAX buttons on WPN, each where the other page has its own.
    R1 = M.power("WPN\nPWR", seen.weapons),
    R2 = M.power("ENG\nPWR", seen.engines),
    R3 = M.power("SHIELD\nPWR", seen.shields),
    R4 = M.power("ALL\nPWR", seen.all_power),
  }))
end

-- A percentage in the colour of its level, filled at the worst one, `gap` below its name if it
-- has one. If the name says that it is low, that is enough.
local function percentage(p, x, y, percent, limits, size, name, gap)
  local level = I.level(percent, limits)
  local shown, ink = tostring(percent), I.ink_of(level)
  local says_low = name ~= nil and string.sub(name, -3) == "LOW"
  local w = M.width(p, shown, figure(size)) + 18
  if level == "critical" then
    M.fill(p, x - w / 2, y - size * 0.53, w, size, "warning")
  elseif level and not says_low then
    M.frame(p, x - w / 2, y - size * 0.5, w, size, 3, "caution")
  end
  local style = figure(size, if level == "critical" then "black" else ink, "center")
  if name then
    M.lines(p, x, y - gap, name, words(24, if says_low then ink else "dim", "center"), shown, style, gap)
  else
    text(p, x, y, shown, style)
  end
end

local LIGHTS = {
  { "PWR", "power" }, { "THR", "thrusters" }, { "WPN", "weapons" },
  { "SHLD", "shields" }, { "COOL", "coolers" }, { "QDRV", "drive" },
}

local function center(p, seen)
  local warnings, hull, limits = seen.warnings or {}, seen.hull, seen.limits
  local faces = if I.has_sides(#seen.shield_faces) then seen.shield_faces else {}
  local lit = false
  for _, light in LIGHTS do lit = lit or warnings[light[2]] ~= nil end
  if not hull and #faces == 0 and not lit then return M.no_data(p) end

  local x, y, r = 384, 234, 106
  I.shield_ring(p, faces, limits.shield, x, y, r, 22)
  -- In the order of the game: front, back, left and right.
  local sides = { { x, y - r - 45 }, { x, y + r + 46 }, { x - r - 58, y }, { x + r + 58, y } }
  for i, percent in faces do
    percentage(p, sides[i][1], sides[i][2], percent, limits.shield, 44,
      if i > 1 then nil elseif #faces == 1 then "SHIELD" else "SHIELDS", 39)
  end
  if hull then
    -- A plain dart that stands for any ship, nose up.
    M.shape(p, M.closed({}, { { x, y - 82 }, { x + 20, y - 51 }, { x - 20, y - 51 } }), "dim")
    percentage(p, x, y + 28, hull, limits.hull, 78, if I.level(hull, limits.hull) then "HULL LOW" else "HULL", 57)
  end
  -- A light that the game doesn't report leaves its place dark.
  for i, light in LIGHTS do
    local state = warnings[light[2]]
    if state then I.lamp(p, if i % 2 == 1 then x - 4 - I.LAMP_W else x + 4, 448 + (i - 1) // 2 * 64, light[1], state) end
  end
end

return {
  buttons = buttons,
  draw = M.page({ rails = { { "L1", "L2" }, { "R1", "R4" } } }),
  center = M.center(center),
}
