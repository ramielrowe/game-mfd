-- Futuristic's Trade page: the best deal, large, and the rest below it. Or all about one
-- of them.

local F = require("futuristic")
local Lists = require("common/lists")
local P = require("prices")
local words = F.words

-- Where the list begins and ends, and where its amounts end. Lines of it on a page.
local X0, X1, AMOUNT, LINES = 156, 736, 466, 11
local COLUMNS = { X0, X0 + 222, X0 + AMOUNT, X1 }
local LEFT, RIGHT = { align = "left" }, { align = "right" }

-- The keys.

local function step(trade, by) return Lists.step("goods", trade.goods, trade.line, by, trade.chosen) end

-- A page on, or in the details to the next one.
local function turn(trade, by)
  if trade.expanded then return step(trade, by) end
  return Lists.turn("goods", trade.goods, trade.line, by, LINES)
end

local function keys(seen)
  local trade, at = seen.trade, P.top(seen)
  at.gain_up = { choose = turn(trade, -1) }
  at.gain_down = { choose = turn(trade, 1) }
  if #trade.goods > 0 then
    at.L1 = { choose = step(trade, -1), kind = "step", up = true, name = "Up" }
    at.L2 = { choose = step(trade, 1), kind = "step", name = "Down" }
  end
  if #trade.goods > 0 or trade.expanded then
    at.L3 = { prices = "expand", kind = "page", open = trade.expanded, name = "Details" }
  end
  return F.tabs(seen, at)
end

local function room_beside(g, price) return X1 - X0 - F.wide(g, F.price(price), F.BIG) - F.wide(g, " per SCU", F.SAY) end

-- The list.

local function list(g, l, trade)
  local on, sells = trade.goods[trade.line], trade.side == "sell"
  local wants = if sells then "Wants" else "Has"

  -- The one you are on. A long place takes two lines.
  words(g, X0, 104, F.fit(g, on.name, 576, F.TANK), F.TANK, l.ink, LEFT)
  P.per_scu(g, X0, 143, on.price, l.ink)
  local room = room_beside(g, on.price) - 16
  local at = F.fit(g, if trade.system then P.place(on) else `{P.place(on)}, {on.system}`, 2 * room, F.SMALL)
  if F.wide(g, at, F.LABEL) * 24 / 22 <= room then
    words(g, X1, 160, at, F.LABEL, l.ink, RIGHT)
  else
    local first = at
    while F.wide(g, first, F.SMALL) > room do
      local shorter = string.match(first, "^(.*) ")
      if not shorter then break end
      first = shorter
    end
    local rest = string.gsub(string.sub(at, #first + 1), "^%s+", "")
    words(g, X1, 136, F.fit(g, first, room, F.SMALL), F.SMALL, l.ink, RIGHT)
    words(g, X1, 161, F.fit(g, rest, room, F.SMALL), F.SMALL, l.ink, RIGHT)
  end
  local there = if on.amount then `{wants} {F.grouped(on.amount)} SCU`
    elseif sells then "Demand not known" else "Stock not known"
  words(g, X1, 188, there, F.SMALL, l.quiet, RIGHT)

  -- The rows never move: the line does.
  for i, head in { "Goods", if sells then "Sell at" else "Buy at", wants, "Price" } do
    words(g, COLUMNS[i], 232, head, F.SMALL, l.quiet, if i > 2 then RIGHT else LEFT)
  end
  local page = (trade.line - 1) // LINES
  for i = 1, LINES do
    local offer = trade.goods[page * LINES + i]
    if not offer then break end
    local y = 258 + (i - 1) * 34
    local top, ink, quiet, kind = y + 5, l.ink, l.quiet, F.ROW
    if page * LINES + i == trade.line then
      ink, quiet, kind = l.on_ink, l.on_ink, F.strong(F.ROW)
      F.block(g, X0 - 10, y, X1 - X0 + 20, 34, 8, l.ink)
    end
    words(g, X0, top, F.fit(g, offer.name, 216, kind), kind, ink, LEFT)
    -- The first letter of the system is enough. It takes room too.
    local system, beside = "", 18
    if not trade.system then
      beside = 38
      local letter = string.match(offer.system, "^" .. utf8.charpattern)
      if letter then system = ", " .. letter end
    end
    local room = COLUMNS[3] - COLUMNS[2] - F.wide(g, P.amount(offer), F.ROW) - beside
    words(g, COLUMNS[2], top, F.fit(g, P.place(offer), room, F.SMALL) .. system, F.SMALL, quiet, LEFT)
    P.put_amount(g, l, COLUMNS[3], top, offer, quiet)
    words(g, X1, top, F.price(offer.price), F.strong(F.ROW), ink, RIGHT)
  end

  local set = P.set(trade)
  local said = P.sentence(set)
  if utf8.len(said) > 26 then said = `{#set} filters set` end
  P.foot(g, l, trade, X0, X1, said, `Page {page + 1} of {math.ceil(#trade.goods / LINES)}`)
end

-- The details.

-- What may be in the way of an offer, so that the pilot can tell.
local function limits(trade)
  local size = trade.filters.box_size
  return (if trade.system then " here" else "") .. (if size then ` in {size} SCU` else "")
end

-- In lines of whole words, each no wider than `room` unless it is one word.
local function wrapped(g, text, room)
  local lines = {}
  for _, word in string.split(text, " ") do
    local longer = if #lines > 0 then `{lines[#lines]} {word}` else nil
    if longer and F.wide(g, longer, F.SMALL) <= room then
      lines[#lines] = longer
    else
      table.insert(lines, word)
    end
  end
  return lines
end

-- If it can only be sold or only be bought: the best price for that, and where.
local function only(g, l, trade, to, offer)
  P.per_scu(g, X0 + 6, 146, offer.price, l.on_ink)
  local room = room_beside(g, offer.price) - 12 - 16
  local at = `{to} {P.place(offer)}`
  local lines = wrapped(g, if trade.system then at else `{at}, {offer.system}`, room)
  if #lines > 3 then lines = wrapped(g, at, room) end
  -- One or two stand at the foot of the price. Three need all the room below the kinds.
  local last, pitch = 185, 25
  if #lines > 2 then last, pitch = 192, 23 end
  local count = math.min(#lines, 3)
  for i = 1, count do
    local text = F.fit(g, lines[i], room, F.SMALL)
    words(g, X1 - 6, last - pitch * (count - i), text, F.SMALL, l.on_ink, RIGHT)
  end
end

-- The five best places on one side of the market.
local function offers(g, l, trade, y, at, much, none, all)
  words(g, X0, y, if #all > 5 then `{at}, 5 of {#all}` else at, F.SMALL, l.quiet, LEFT)
  if #all == 0 then return words(g, X0, y + 34, none .. limits(trade), F.SAY, l.ink, LEFT) end
  words(g, COLUMNS[3], y, much, F.SMALL, l.quiet, RIGHT)
  words(g, X1, y, "Price", F.SMALL, l.quiet, RIGHT)
  for i = 1, math.min(#all, 5) do
    local offer, y = all[i], y + 29 + (i - 1) * 32
    local kind = if i == 1 then F.strong(F.ROW) else F.ROW
    -- The system stands behind the place, or else the amount.
    local max = if trade.system then AMOUNT - F.wide(g, P.amount(offer), F.ROW) - 18 else 215
    words(g, X0, y, F.fit(g, P.place(offer), max, kind), kind, l.ink, LEFT)
    if not trade.system then
      words(g, COLUMNS[2], y, F.fit(g, offer.system, 100, F.ROW), F.ROW, l.quiet, LEFT)
    end
    P.put_amount(g, l, COLUMNS[3], y, offer, l.quiet)
    words(g, X1, y, F.price(offer.price), F.strong(F.ROW), l.ink, RIGHT)
  end
end

local function details(g, l, trade)
  local market, kinds = trade.market, {}
  for _, kind in P.KINDS do
    if market.kinds[kind[1]] then table.insert(kinds, kind[4]) end
  end
  kinds = P.sentence(kinds)

  -- The chosen line of the list, grown.
  F.block(g, X0 - 10, 104, X1 - X0 + 20, 118, F.CORNER, l.ink)
  local tank = F.strong(F.TANK)
  words(g, X0 + 6, 112, F.fit(g, market.name, 530 - F.wide(g, kinds, F.SMALL), tank), tank, l.on_ink, LEFT)
  words(g, X1 - 6, 117, kinds, F.SMALL, l.on_ink, RIGHT)
  local sell, buy = market.sell[1], market.buy[1]
  if sell and buy then
    local margin = sell.price - buy.price
    local word = if margin < 0 then " loss per SCU" else " margin per SCU"
    words(g, X0 + 3, 146, F.price(math.abs(margin)), F.BIG, l.on_ink,
      { align = "left", more = { word, F.SAY, l.on_ink } })
  elseif sell then
    only(g, l, trade, "Sell at", sell)
  elseif buy then
    only(g, l, trade, "Buy at", buy)
  else
    words(g, X0 + 6, 160, "Not traded" .. limits(trade), F.TITLE, l.on_ink, LEFT)
  end

  offers(g, l, trade, 238, "Sell at", "Wants", "Nobody buys it", market.sell)
  offers(g, l, trade, 440, "Buy at", "Has", "Not for sale", market.buy)
  local on = trade.goods[trade.line]
  local listed = on and (not trade.chosen or trade.chosen == on.name)
  P.foot(g, l, trade, X0, X1, "", if listed then `{trade.line} of {#trade.goods}` else "Not in the list")
end

local function center(g, seen)
  local l, trade = F.colors(seen), seen.trade
  if trade.age and trade.market then return details(g, l, trade) end
  if trade.goods[trade.line] then return list(g, l, trade) end
  P.nothing(g, l, trade)
end

return {
  buttons = keys,
  keys = { F.SHORT, F.SIDE },
  draw = function(g, seen, keys) F.keys(g, seen, keys, F.SHORT) end,
  center = center,
}
