-- Futuristic's Ship page: is she whole? Everything that is wrong, in words, and nothing when
-- nothing is.

local F = require("futuristic")
local hull = require("hull")
local words = F.words

local KEY, CX, CY, HALF = 174, F.CX, 290, 116

-- With a word for on and one for off.
local function two(control, name, state, on, off, words)
  local key = F.toggle(control, state, name, on, off)
  if key then key.value = words[state] end
  return key
end

local function keys(seen)
  return F.tabs(seen, {
    L1 = F.toggle("engines", seen.engines, "Engines", "on", "off"),
    L2 = F.toggle("shields", seen.shields, "Shields", "on", "off"),
    L3 = F.toggle("weapons", seen.weapons, "Weapons", "on", "off"),
    L4 = F.toggle("all_power", seen.all_power, "All power", "on", "off"),
    T3 = two("doors", "Doors", seen.doors, "open", "closed", { open = "Open", closed = "Closed" }),
    T4 = two("locks", "Locks", seen.locks, "locked", "unlocked", { locked = "Locked", unlocked = "Unlocked" }),
    -- Out of the seat at once, also in flight.
    T5 = { action = "v_emergency_exit", kind = "hold", name = "Leave\nseat" },
    R4 = { action = "v_eject", kind = "hold", deadly = true, name = "Eject" },
    R5 = { action = "v_self_destruct", kind = "hold", deadly = true, name = "Self\ndestruct" },
  })
end

-- The ship's systems, the worst to lose at the top: the light, its column and row, its name,
-- and the word for a small fault, a small one that flashes, a serious one, and one that
-- flashes.
local SYSTEMS = {
  { "power", 1, 0, "Power", { "Short", "Misfire", "Out", "Hot" } },
  { "thrusters", 1, 1, "Thrusters", { "Weak", "Misfire", "Failed", "Hot" } },
  { "weapons", 1, 2, "Weapons", { "Weak", "Misfire", "Failed", "Hot" } },
  { "drive", 2, 0, "Drive", { "No boost", "No boost", "Out", "Breaking" } },
  { "coolers", 2, 1, "Coolers", { "Weak", "Weak", "Failed", "Failed" } },
  { "shields", 2, 2, "Shields", { "1 out", "Misfire", "Down", "Hot" } },
}
local COLUMNS, WIDE = { 184, 387 }, 197

-- One that is not in order: its name on the left, and what it has on the right. Coloured
-- like an alert, but one that is off is no fault. Each has its own place, whatever the
-- others do, so that a pilot learns where to look.
local function system(g, seen, l, of, light)
  local column, row, name, says = of[2], of[3], of[4], of[5]
  local text, plate, name_on, on
  if light == "nominal" then
    return
  elseif light == "off" then
    text, plate, name_on, on = "Off", l.plate, l.quiet, l.ink
  elseif light == "minor" or light == "minor_flashing" then
    -- Amber never flashes.
    text, plate, name_on, on = says[if light == "minor" then 1 else 2], l.warn, l.on_warn, l.on_warn
  elseif light == "major" then
    text, plate, name_on, on = says[3], l.bad, l.on_bad, l.on_bad
  else
    text, plate, name_on, on = says[4], if seen.lit then l.bad else l.bad_dim, l.on_bad, l.on_bad
  end
  local x, y = COLUMNS[column], 514 + row * 42
  F.block(g, x, y, WIDE, 36, 8, plate)
  words(g, x + 10, y + 6, name, F.SMALL, name_on, { align = "left" })
  words(g, x + WIDE - 10, y + 6, text, F.strong(F.SMALL), on, { align = "right" })
end

-- Good news only when there is no bad news anywhere. Low fuel is no fault and can last for
-- an hour, so the line stays beside it, but not when it is critical.
local function all_well(seen)
  local alerts, limits = seen.alerts, seen.limits
  if alerts.proximity or alerts.missile or alerts.hit or alerts.shields then return false end
  if alerts.fuel and alerts.fuel ~= "minor" then return false end
  if F.level(seen.hull, limits.hull) then return false end
  for _, percent in seen.shield_faces do
    if F.level(percent, limits.shield) then return false end
  end
  return true
end

local function systems(g, seen, l)
  local known, wrong = 0, false
  for _, of in SYSTEMS do
    local light = seen.warnings and seen.warnings[of[1]]
    if light then
      known += 1
      wrong = wrong or light ~= "nominal"
      system(g, seen, l, of, light)
    end
  end
  if wrong or known == 0 or not all_well(seen) then return end
  local count = if known == 6 then "All systems" elseif known == 1 then "1 system" else `{known} systems`
  words(g, CX, 552, count .. " normal", F.SAY, l.ink)
end

-- The figure of one shield, beside its slab. One that is gone is a red solid.
local function face(g, l, x, y, name, percent, limits, align)
  local level, w = F.level(percent, limits), 72
  local kind, name_on, on = if level then F.strong(F.TANK) else F.TANK, l.quiet, l.ink
  if level == "critical" then
    local left = if align == "left" then x - 8 elseif align == "right" then x - w + 8 else x - w / 2
    F.block(g, left, y - 4, w, 60, F.CORNER, l.bad)
    x, align, name_on, on = left + w / 2, "center", l.on_bad, l.on_bad
  end
  words(g, x, y, name, F.SMALL, name_on, { align = align })
  words(g, x, y + 24, tostring(percent), kind, on, { align = align })
end

local function center(g, seen)
  local l, faces, limits = F.colors(seen), seen.shield_faces, seen.limits
  if not seen.hull and #faces == 0 and not seen.warnings then return F.no_data(g, l) end
  hull.shields(g, l, CX, CY, HALF, 12, faces, limits.shield)
  local function figure(x, y, name, percent, align) face(g, l, x, y, name, percent, limits.shield, align) end
  if #faces == 2 or #faces == 4 then
    figure(CX, CY - HALF - 64, "Front", faces[1], "center")
    figure(CX, CY + HALF + 11, "Back", faces[2], "center")
  end
  if #faces == 4 then
    figure(CX - HALF - 14, CY - 27, "Left", faces[3], "right")
    figure(CX + HALF + 14, CY - 27, "Right", faces[4], "left")
  end
  if #faces == 1 then figure(CX, CY + HALF + 11, "Shield", faces[1], "center") end

  if seen.hull then
    local level = F.level(seen.hull, limits.hull)
    -- A ring leaves less room.
    local size, below = 90, 38
    if #faces == 1 then size, below = 82, 32 end
    hull.ship(g, l, CX, CY, size, seen.hull, level)
    local on = if level == "critical" then l.on_bad else l.on_ink
    if level == "low" then F.block(g, CX - 50, CY + below, 100, 28, 7, l.warn) end
    words(g, CX, CY - 26, tostring(seen.hull), F.HULL, on)
    words(g, CX, CY + below + 2, if level then "Hull low" else "Hull", F.strong(F.LABEL),
      if level == "low" then l.on_warn else on)
  end
  systems(g, seen, l)
end

return {
  buttons = keys,
  keys = { KEY, KEY },
  draw = function(g, seen, keys) F.keys(g, seen, keys, KEY, KEY) end,
  center = center,
}
