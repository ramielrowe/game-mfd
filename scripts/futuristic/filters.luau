-- Futuristic's Filters, below Trade.

local F = require("futuristic")
local P = require("prices")
local remaining = require("remaining")

local function keys(seen)
  local trade, at = seen.trade, P.top(seen)
  local set, sizes = trade.filters, trade.box_sizes
  at.L1 = P.three("Mineral", set.mineral, { prices = "mineral" })
  at.L2 = P.three("Refined", set.refined, { prices = "refined" })
  at.R1 = P.three("Raw", set.raw, { prices = "raw" })
  at.R2 = P.three("Harvested", set.harvested, { prices = "harvested" })
  at.R3 = P.three("Illegal", set.illegal, { prices = "illegal" })
  -- What you can buy is always sold by a shop.
  if trade.side == "sell" then at.R4 = P.three("In shops", set.in_shops, { prices = "in_shops" }) end
  at.R5 = {
    prices = "box_size", kind = "choice", n = #sizes + 1, lit = (table.find(sizes, set.box_size) or 0) + 1,
    name = "Box size", value = if set.box_size then `{set.box_size} SCU` else "Any",
  }
  return F.tabs(seen, at)
end

return {
  buttons = keys,
  draw = F.keys,
  center = function(g, seen) remaining(g, F.colors(seen), seen.trade) end,
}
