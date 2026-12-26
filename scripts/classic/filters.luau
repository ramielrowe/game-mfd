-- The filters by kind, below Classic's TRDE. CNTL goes back, as it does from NAV's.

local C = require("classic")
local K = require("common/keys")
local P = require("prices")

local function buttons(seen)
  local set = seen.trade.filters
  return C.labels(K.filters(seen), P.labels(seen, {
    L1 = P.three("MINERAL", set.mineral),
    L2 = P.three("REFINED", set.refined),
    L3 = P.three("RAW", set.raw),
    L4 = P.three("HARVEST", set.harvested),
    L5 = P.three("ILLEGAL", set.illegal),
    R1 = P.three("BUYABLE", set.in_shops),
  }))
end

return { buttons = buttons, draw = C.page, center = P.summary }
