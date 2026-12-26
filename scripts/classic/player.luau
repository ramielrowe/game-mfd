-- Classic's PLYR page: the pilot on foot. The game doesn't report the state of any of these
-- controls, so the buttons are plain.

local C = require("classic")
local K = require("common/keys")

local function buttons(seen)
  return C.labels(K.player(seen), C.row(seen, {
    L1 = { label = "HELMET" },
    L2 = { label = "VISOR\nWIPE" },
    L3 = { label = "GUN\nMODE" },
    L5 = { label = "LIGHT" },
    R1 = { label = "HEAD\nTRACK" },
    R2 = { label = "HEAD\nRST" },
    R4 = { label = "PIT" },
    R5 = { label = "PLAY\nSEAT" },
    T1 = { label = "MAP" },
    T2 = { label = "MOBI\nGLAS" },
    T3 = { label = "INV" },
    T5 = { label = "RESPAWN" },
  }))
end

local function center(g, seen)
  local player, parts = seen.player, {}
  if not player then return C.status(g, seen, parts) end
  local function add(it) table.insert(parts, it) end

  -- What can kill in seconds is above what takes hours.
  for _, row in {
    { { "HEALTH", player.health, "vital" }, { "O2", player.oxygen, "vital" } },
    { { "FOOD", player.food, "supply" }, { "WATER", player.water, "supply" } },
  } do
    local gauges = {}
    for _, it in row do
      local name, percent, limits = it[1], it[2], it[3]
      if percent then table.insert(gauges, { name = name, percent = percent, limits = seen.limits[limits] }) end
    end
    if #gauges > 0 then
      add(C.gauges(gauges))
      add(C.gap)
    end
  end
  if player.breathable ~= nil then add(C.pair("AIR", if player.breathable then "SAFE" else "UNSAFE")) end
  if player.crime_stat then add(C.pair("CRIME", tostring(player.crime_stat))) end
  local place = player.place
  if place then
    local law = if not place.law then "NONE" elseif place.law == "" then "UNKNOWN" else g.upper(place.law)
    add(C.pair_of_words("LAW", law))
    add(C.pair("ARMISTICE", if place.armistice then "YES" else "NO"))
  end
  local contract = seen.contract
  if contract then
    add(C.gap)
    for _, line in C.wrapped(g.upper(contract.title), 2) do add(line) end
    if contract.seconds then add(C.pair("TIME", C.countdown(contract.seconds))) end
  end
  C.status(g, seen, parts)
end

return { buttons = buttons, draw = C.page, center = center }
