-- Classic's TRDE page: the best offer for each of the goods, or all about one of them. The
-- line is moved where the F-16 radar has its range scale. GAIN turns pages.

local C = require("classic")
local K = require("common/keys")
local P = require("prices")
local S = require("sheet")

-- Letters on a line, lines on a page, and how many offers the details have for each side.
local WIDTH, LINES, OFFERS = 44, 12, 5

local function buttons(seen)
  local trade = seen.trade
  return C.labels(K.trade(seen, LINES), P.labels(seen, {
    L1 = C.up("LINE"),
    L2 = C.down,
    L3 = { label = "SCU\n" .. (trade.filters.box_size or "ANY") },
    T3 = { label = if trade.expanded then "EXP" else "NORM" },
  }))
end

local function amounts(side) return if side == "sell" then "DMND" else "STOCK" end

-- The filters that are set and have no button here.
local FILTERS = {
  { "mineral", "MINERAL" }, { "refined", "REFINED" }, { "raw", "RAW" }, { "harvested", "HARVEST" },
  { "illegal", "ILLEGAL" }, { "in_shops", "BUYABLE" },
}
local function note(trade)
  local set = {}
  for _, filter in FILTERS do
    local only = trade.filters[filter[1]]
    if filter[1] == "in_shops" and trade.side == "buy" then only = nil end
    if only ~= nil then table.insert(set, (if only then "+" else "-") .. filter[2]) end
  end
  local text = table.concat(set, " ")
  return if #text > WIDTH then `{#set} FILTERS` else text
end

-- The two lowest lines.
local function foot(rows, trade, where)
  table.insert(rows, { top = S.NOTE, cells = { { 0, note(trade) } } })
  local age = S.age(trade)
  local last = { { 0, age } }
  local trouble = if trade.age then S.trouble(trade) else nil
  if trouble then table.insert(last, { #age + 2, trouble, "caution" }) end
  if where then table.insert(last, S.right(0, WIDTH, where)) end
  table.insert(rows, { top = S.LAST, cells = last })
end

local function list(g, trade)
  local rows, on, answer = {}, trade.goods[trade.line], nil
  if on then
    answer = {
      name = S.name(g, on.name), figure = S.grouped(on.price),
      lines = { S.go_to(g, if trade.side == "sell" then "SELL" else "BUY", on, WIDTH) },
    }
    local top = S.below(answer, 22)
    table.insert(rows, { top = top, cells = {
      { 0, "COMMODITY" }, { 14, "TERMINAL" }, S.right(31, 5, amounts(trade.side)), S.right(37, 7, "PRICE"),
    } })
    S.lines(rows, top, trade.goods, trade.line, LINES, function(offer)
      return S.price_cells({
        { 0, S.cut(S.name(g, offer.name), 13) },
        { 14, S.cut(S.place(g, offer), 14) },
        { 29, S.cut(g.upper(offer.system), 1) },
        S.amount(31, 5, offer),
      }, 37, offer.price)
    end, function() return WIDTH end)
  end
  foot(rows, trade, S.page(trade.goods, trade.line, LINES))
  return { answer = answer, rows = rows, empty = if on then nil else S.why_empty(trade) }
end

-- The details.

local KINDS = {
  { "mineral", "MINERAL" }, { "refined", "REFINED" }, { "raw", "RAW" }, { "harvested", "HARVEST" },
  { "illegal", "ILLEGAL" },
}

-- What one earns on the goods. If they can only be sold or only be bought, the best price for
-- that, and where.
local function answer_of(g, market, limits)
  local sell, buy, figure, line = market.sell[1], market.buy[1], nil, nil
  if sell and buy then
    figure = sell.price - buy.price
    local kinds = {}
    for _, kind in KINDS do if market.kinds[kind[1]] then table.insert(kinds, kind[2]) end end
    local right = if figure < 0 then "LOSS PER SCU" else "MARGIN PER SCU"
    line = { text = S.cut(table.concat(kinds, "  "), WIDTH - 2 - #right - 2), right = right }
  elseif sell or buy then
    local offer = sell or buy
    figure = offer.price
    line = S.go_to(g, if sell then "SELL" else "BUY", offer, WIDTH)
  else
    line = { text = "NOT TRADED" .. limits }
  end
  return { name = S.name(g, market.name), figure = figure and S.grouped(figure), lines = { line } }
end

local function details(g, trade)
  local market, size = trade.market, trade.filters.box_size
  -- Names what may be in the way, so that the pilot can tell.
  local limits = (if trade.system then " HERE" else "") .. (if size then ` IN {size} SCU` else "")
  local answer, rows = answer_of(g, market, limits), {}
  local top = S.below(answer, 20)
  for _, side in {
    { top, "SELL AT", "sell", market.sell, "NOBODY BUYS IT" },
    { top + 6 * S.ROW + 20, "BUY AT", "buy", market.buy, "NOT FOR SALE" },
  } do
    local top, title, way, offers, none = table.unpack(side)
    if #offers > OFFERS then title ..= `  {OFFERS} OF {#offers}` end
    table.insert(rows, { top = top, cells = {
      { 0, title }, S.right(30, 6, amounts(way)), S.right(37, 7, "PRICE"),
    } })
    if #offers == 0 then table.insert(rows, { top = top + S.ROW, cells = { { 0, none .. limits } } }) end
    for i = 1, math.min(OFFERS, #offers) do
      local offer = offers[i]
      table.insert(rows, { top = top + i * S.ROW, cells = S.price_cells({
        { 0, S.cut(S.place(g, offer), 21) },
        { 22, S.cut(g.upper(offer.system), 7) },
        S.amount(30, 6, offer),
      }, 37, offer.price) })
    end
  end
  local where, on = nil, trade.goods[trade.line]
  if on then
    local listed = not trade.chosen or trade.chosen == on.id
    where = `{if listed then trade.line else "-"}/{#trade.goods}`
  end
  foot(rows, trade, where)
  return { answer = answer, rows = rows }
end

local function center(g, seen)
  local trade = seen.trade
  local sheet = if trade.expanded and trade.market then details(g, trade) else list(g, trade)
  sheet.left, sheet.width = 86, WIDTH
  S.draw(g, seen, sheet)
end

return { buttons = buttons, draw = C.page, center = center }
