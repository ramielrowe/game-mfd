-- Classic's WPN page: targets and aiming, how the power is shared out, and a list of the guns
-- as the F-16 has one of its stores.

local C = require("classic")
local K = require("common/keys")

local PIPS = {
  lead = { group = "LEAD GRP", each_gun = "LEAD EACH" },
  lag = { group = "LAG GRP", each_gun = "LAG EACH" },
}

local function buttons(seen)
  return C.labels(K.weapons(seen), C.row(seen, {
    L1 = C.up("TGT ALL"),
    L2 = C.down,
    L3 = { label = "TGT\nRST" },
    L4 = C.choice("PIP", seen.aim_marks, PIPS[seen.aim_mark] or {}),
    L5 = C.switch("PREC", seen.precision_lines),
    B5 = { label = "EJECT" },
    R1 = { label = "WPN\nMAX" },
    R2 = { label = "ENG\nMAX" },
    R3 = { label = "SHLD\nMAX" },
    R4 = { label = "PWR\nRST" },
    T1 = C.choice("GMBL", seen.gimbals, { fixed = "FIX", free = "FREE" }),
    T2 = C.switch("STGR", seen.staggered_fire),
    T3 = C.mode(seen),
    T4 = C.master(seen),
    T5 = { label = "HAIL" },
  }))
end

-- Guns that fit. A ship with more lists one less, and how many are left out.
local GUNS = 10

-- How well the ship stands, what is left against missiles and whose radar is on it, and the
-- guns: those in the group inverse, each with its status: RDY, OFF for no power, or blank.
local function center(g, seen)
  local parts, stores = {}, seen.stores
  local function add(it) table.insert(parts, it) end
  local function apart() if #parts > 0 then add(C.gap) end end

  local gauges = {}
  if seen.shield_level then
    table.insert(gauges, { name = "SHLD", percent = seen.shield_level, limits = seen.limits.shield, quiet = true })
  end
  if seen.hull then table.insert(gauges, { name = "HULL", percent = seen.hull, limits = seen.limits.hull }) end
  if #gauges > 0 then add(C.gauges(gauges)) end

  local left = if stores and stores.decoys then "DECOY " .. stores.decoys else ""
  local right = if stores and stores.noise then "NOISE " .. stores.noise else ""
  local radar = if seen.warnings then seen.warnings.radar else nil
  if radar or left ~= "" or right ~= "" then
    apart()
    add(C.flanked(seen, left, if radar then { "RADR", radar } else nil, right))
  end

  if stores and (stores.group ~= "" or #stores.guns > 0) then
    apart()
    if stores.group ~= "" then add(C.text(g.upper(stores.group))) end
    local shown = if #stores.guns <= GUNS then GUNS else GUNS - 1
    for i = 1, math.min(shown, #stores.guns) do
      local gun = stores.guns[i]
      local status = if not gun.powered then "OFF" elseif gun.ready then "RDY" else ""
      add(C.pair(g.upper(gun.name), status, "", gun.selected))
    end
    if #stores.guns > shown then add(C.text(`+{#stores.guns - shown} MORE`)) end
  end
  C.status(g, seen, parts)
end

return { buttons = buttons, draw = C.page, center = center }
