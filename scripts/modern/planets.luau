-- The planets of the star system that SYSTEM is set to, below Modern's TRDE.

local K = require("common/keys")
local M = require("modern")
local P = require("prices")
local S = require("sheet")

local function buttons(seen)
  local legends = {}
  for i, planet in seen.trade.planets do
    legends[K.PLANETS[i]] = P.three(string.upper(planet.name), planet.set)
  end
  return M.labels(K.planets(seen), P.legends(seen, legends))
end

local function center(p, seen)
  if #seen.trade.planets > 0 then P.summary(p, seen) else S.message(p, 384, "no_system", "") end
end

return { buttons = buttons, draw = M.page({}), center = M.center(center) }
