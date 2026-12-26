-- Futuristic's On foot: am I all right? You are the disc, without a ship round you.

local F = require("futuristic")
local vjoy = require("common/vjoy")

local function keys(seen)
  return F.tabs(seen, {
    T1 = { action = "mobiglas", kind = "once", name = "mobiGlas" },
    T2 = { action = "pc_pit_inventory", kind = "once", name = "Inventory" },
    T3 = { action = "v_starmap", kind = "once", name = "Star map" },
    T5 = { vjoy = vjoy.respawn, kind = "once", name = "Respawn" },
    L1 = { action = "toggle_flashlight", kind = "once", name = "Flashlight" },
    L2 = { action = "visor_wipe", kind = "once", name = "Wipe\nvisor" },
    L3 = { vjoy = vjoy.inner_thoughts, kind = "once", name = "Inner\nthoughts" },
    L4 = { action = "toggleEquipHelmet", kind = "once", name = "Helmet" },
    L5 = { vjoy = vjoy.get_up, kind = "once", name = "Get up" },
    R1 = { action = "headtrack_enabled", kind = "once", name = "Head\ntracking" },
    R2 = { action = "headtrack_recenter_device", kind = "once", name = "Center\nhead" },
    R3 = { vjoy = vjoy.fire_mode, kind = "once", name = "Fire\nmode" },
  })
end

-- The disc as you: it empties from the top. In serious trouble all of it is red.
local TOP, RADIUS = 206, 98

local function health(g, l, percent, level)
  local y, color = TOP, if level == "critical" then l.bad else l.ink
  if level ~= "critical" and percent < 100 then
    F.disc(g, l.mid, y)
    if percent == 0 then return end
    local x, r = F.CX, RADIUS
    local round = { { "move", x - r, y }, { "arc", x + r, y, r, true, true }, { "arc", x - r, y, r, true, true }, { "close" } }
    local from = y - r + 2 * r * (1 - percent / 100)
    return g.path(round, color, nil, nil, { x - r, from, 2 * r, y + r - from })
  end
  F.disc(g, color, y)
end

local function me(g, l, seen)
  local p, limits = seen.player, seen.limits
  if p.health then
    local level = F.level(p.health, limits.vital)
    health(g, l, p.health, level)
    local on = if level == "critical" then l.on_bad else l.on_ink
    if level == "low" then F.block(g, F.CX - 62, TOP + 44, 124, 29, 7, l.warn) end
    F.in_disc(g, TOP, tostring(p.health), if level then "Health low" else "Health", on,
      if level then F.strong(F.LABEL) else F.LABEL, if level == "low" then l.on_warn else on)
  end
  for i, tank in {
    { "Oxygen", p.oxygen, limits.vital }, { "Food", p.food, limits.supply }, { "Water", p.water, limits.supply },
  } do
    local name, percent = tank[1], tank[2]
    F.tank(g, l, F.COLUMNS[i], 330, name, percent, F.level(percent, tank[3]))
  end

  -- Where you are: three facts. What the game doesn't say leaves its place empty.
  local function fact(i, name, says)
    F.words(g, F.COLUMNS[i], 424, says, F.SAY, l.ink)
    F.words(g, F.COLUMNS[i], 455, name, F.SMALL, l.quiet)
  end
  if p.breathable ~= nil then fact(1, "Air", if p.breathable then "Safe" else "Not safe") end
  if p.place then fact(2, "Weapons", if p.place.armistice then "Banned" else "Allowed") end
  if p.crime_stat then fact(3, "Crime", tostring(p.crime_stat)) end
end

local function center(g, seen)
  local l, p, contract = F.colors(seen), seen.player, seen.contract
  local known = p and (p.health or p.oxygen or p.food or p.water or p.breathable ~= nil or p.crime_stat or p.place)
  if not known and not contract then return F.no_data(g, l) end
  if p then me(g, l, seen) end

  local function line(y, text, name)
    F.words(g, F.CX, y, F.fit(g, text, 408, F.SAY), F.SAY, l.ink)
    F.words(g, F.CX, y + 31, name, F.SMALL, l.quiet, { steady = true })
  end
  if p and p.place then
    local law = p.place.law
    line(506, if not law then "None" elseif law == "" then "Not known" else law, "Law")
  end
  if contract then
    local left = if contract.seconds then `, {F.time(contract.seconds)} left` else ""
    line(588, contract.title, "Contract" .. left)
  end
end

return { buttons = keys, draw = F.keys, center = center }
