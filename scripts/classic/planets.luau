-- The planets of the star system that SYS is set to, below Classic's TRDE.

local C = require("classic")
local K = require("common/keys")
local P = require("prices")

local function buttons(seen)
  local labels = {}
  for i, planet in seen.trade.planets do
    labels[K.PLANETS[i]] = P.three(string.upper(planet.name), planet.set)
  end
  return C.labels(K.planets(seen), P.labels(seen, labels))
end

local function center(g, seen)
  if #seen.trade.planets > 0 then return P.summary(g, seen) end
  C.column(g, { C.text("SELECT A SYSTEM"), C.text("WITH SYS") }, seen.colors, false)
end

return { buttons = buttons, draw = C.page, center = center }
