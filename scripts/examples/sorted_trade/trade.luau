-- Futuristic's Trade page with one button more: Sort. The app knows nothing about it. It keeps
-- the order that was picked, because the button asks it to remember that.

local page = require("futuristic/trade")
local Lists = require("common/lists")

-- The first one is the order that the app has.
local SORTS = {
  { "price", "Price" },
  { "amount", "Amount", function(a, b)
    if a.amount ~= b.amount then return (a.amount or 0) > (b.amount or 0) end
    return a.name < b.name
  end },
  { "name", "Name", function(a, b) return a.name < b.name end },
}

local function picked(seen)
  for i, sort in SORTS do
    if sort[1] == seen.memory.sort then return i end
  end
  return 1
end

-- What the page gets to see: the same, but with the goods in our order. What the app hands
-- over can't be changed, so these are copies.
local function sorted(seen)
  local by = picked(seen)
  if by == 1 then return seen end
  local trade = table.clone(seen.trade)
  trade.goods = table.clone(trade.goods)
  table.sort(trade.goods, SORTS[by][3])
  -- The chosen one is in another place now. Until one is chosen, it is the first.
  local on = trade.chosen and seen.trade.goods[trade.line]
  trade.line = if on then table.find(trade.goods, on) else 1
  local ours = table.clone(seen)
  ours.trade = trade
  return ours
end

return {
  buttons = function(seen)
    local ours, by = sorted(seen), picked(seen)
    local at = page.buttons(ours)
    at.L4 = {
      kind = "choice", n = #SORTS, lit = by, name = "Sort", value = SORTS[by][2],
      -- A new order begins at its top.
      remember = { sort = SORTS[by % #SORTS + 1][1] }, choose = { list = "goods" },
    }
    -- The app would open the details of its own first one.
    if at.L3 and not seen.trade.chosen then at.L3.choose = Lists.at("goods", ours.trade.goods, 1) end
    return at
  end,
  draw = function(g, seen, buttons) page.draw(g, sorted(seen), buttons) end,
  center = function(g, seen, buttons) page.center(g, sorted(seen), buttons) end,
  keys = page.keys,
}
