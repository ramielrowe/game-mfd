-- The filters by kind, below Modern's TRDE.

local K = require("common/keys")
local M = require("modern")
local P = require("prices")

local function buttons(seen)
  local set = seen.trade.filters
  return M.labels(K.filters(seen), P.legends(seen, {
    L1 = P.three("MINERAL", set.mineral),
    L2 = P.three("REFINED", set.refined),
    L3 = P.three("RAW", set.raw),
    L4 = P.three("HARVEST", set.harvested),
    L5 = P.three("ILLEGAL", set.illegal),
    R1 = P.three("BUYABLE", set.in_shops),
  }))
end

return { buttons = buttons, draw = M.page({}), center = M.center(P.summary) }
