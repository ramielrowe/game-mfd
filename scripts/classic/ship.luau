-- Classic's SHIP page: doors and power, the hull with the shields around it, and the lights of
-- the ship's systems. The last resorts are in the bottom corners.

local C = require("classic")
local K = require("common/keys")

local function buttons(seen)
  return C.labels(K.ship(seen), C.row(seen, {
    L1 = C.choice("DOOR", seen.doors, { open = "OPEN", closed = "CLSD" }),
    L2 = C.choice("LOCKS", seen.locks, { locked = "LKD", unlocked = "UNLK" }),
    L5 = { label = "SELF\nDEST" },
    B5 = { label = "EJECT" },
    R1 = C.switch("WPN\nPWR", seen.weapons),
    R2 = C.switch("ENG\nPWR", seen.engines),
    R3 = C.switch("SHLD\nPWR", seen.shields),
    R4 = C.switch("ALL\nPWR", seen.all_power),
  }))
end

-- Of the other lights, RADR is on WPN, and the rest come up on every page when they are lit.
local LIGHTS = {
  { "PWR", "power" }, { "THR", "thrusters" }, { "WPN", "weapons" },
  { "SHLD", "shields" }, { "COOL", "coolers" }, { "QDRV", "drive" },
}

local function center(g, seen)
  local parts, faces = {}, seen.shield_faces
  local function side(name, i)
    return { name = name, percent = faces[i], limits = seen.limits.shield, quiet = true }
  end
  local hull = if seen.hull then { name = "HULL", percent = seen.hull, limits = seen.limits.hull } else nil
  local function row(...)
    local gauges = {}
    for i = 1, select("#", ...) do
      local it = select(i, ...)
      if it then table.insert(gauges, it) end
    end
    if #gauges > 0 then table.insert(parts, C.gauges(gauges)) end
  end

  -- Each shield on its own side of the hull.
  if #faces == 4 then
    table.insert(parts, C.text("SHIELDS"))
    row(side("FRONT", 1))
    row(side("LEFT", 3), hull, side("RIGHT", 4))
    row(side("BACK", 2))
  elseif #faces == 2 then
    table.insert(parts, C.text("SHIELDS"))
    row(side("FRONT", 1))
    row(hull)
    row(side("BACK", 2))
  elseif #faces == 1 then
    row(side("SHIELD", 1), hull)
  else
    row(hull)
  end

  local lights = {}
  for _, light in if seen.warnings then LIGHTS else {} do
    local state = seen.warnings[light[2]]
    if state then table.insert(lights, { light[1], state }) end
  end
  if #lights > 0 and #parts > 0 then table.insert(parts, C.gap) end
  for i = 1, #lights, 3 do table.insert(parts, C.lights(seen, table.move(lights, i, math.min(i + 2, #lights), 1, {}))) end
  C.status(g, seen, parts)
end

return { buttons = buttons, draw = C.page, center = center }
