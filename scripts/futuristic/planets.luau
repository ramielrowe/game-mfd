-- Futuristic's Planets, below Trade: those of the chosen star system.

local F = require("futuristic")
local P = require("prices")
local remaining = require("remaining")

local PLACES = { "L1", "L2", "R1", "R2", "R3", "R4" }

local function keys(seen)
  local at = P.top(seen)
  for i, planet in seen.trade.planets do
    if PLACES[i] then at[PLACES[i]] = P.three(planet.name, planet.set, { planet = planet.name }) end
  end
  return F.tabs(seen, at)
end

local function center(g, seen)
  local l, trade = F.colors(seen), seen.trade
  if #trade.planets == 0 then return F.say(g, l, 296, "Pick a system first", "With System, at the top") end
  remaining(g, l, trade)
end

return { buttons = keys, draw = F.keys, center = center }
