-- Modern's TRDE page: the best price of each of the goods, or everything about one. GAIN turns
-- pages.

local F = require("figures")
local K = require("common/keys")
local M = require("modern")
local P = require("prices")
local S = require("sheet")

local words, figure, text = M.words, M.figure, M.text

-- A list on the whole width, and its texts from LEFT to RIGHT.
local X, W, LEFT, RIGHT = 102, 646, 110, 740
-- Lines on a page, and how many offers the details have room for on each side.
local LINES, OFFERS = 10, 5

local function buttons(seen)
  local trade = seen.trade
  local size = trade.filters.box_size
  local legends = {
    L3 = M.choice("SCU", #trade.box_sizes + 1, if size then table.find(trade.box_sizes, size) + 1 else 1,
      if size then tostring(size) else "ANY"),
    T3 = M.open("DETAIL", trade.expanded),
  }
  M.steps(legends, "L1", "L2", "LINE")
  return M.labels(K.trade(seen, LINES), P.legends(seen, legends))
end

-- The terminal and its star system, which SYSTEM says already if one is set.
local function place(p, trade, offer)
  local terminal = S.terminal(p, offer)
  return if trade.system then terminal else S.whereabouts(p, terminal, offer.system)
end

local function list(p, trade)
  local on, buy = trade.goods[trade.line], P.buys(trade)
  if not on then
    P.no_goods(p, trade)
    return S.footer(p, LEFT, RIGHT, trade, "", "")
  end
  S.best(p, S.ANSWER_NAME, LEFT, RIGHT, on, buy)
  S.answer_place(p, LEFT, place(p, trade, on), RIGHT - LEFT)

  local shown, first = S.shown(trade.goods, trade.line, LINES)
  local small, widest, rows = words(21, "dim"), 46, {}
  for i, offer in shown do
    widest = math.max(widest, M.width(p, S.amount(offer), small) + 12)
    rows[i] = {
      cells = {
        S.commodity(p, offer.name), S.terminal(p, offer),
        -- Unless SYSTEM already says it for every line.
        if trade.system then "" else S.initial(p, offer.system),
        S.amount(offer), F.money(offer.price),
      },
      marked = if offer.scarce then { [4] = "caution" } else nil,
      selected = first + i - 1 == trade.line,
    }
  end
  -- Without the letters the terminals have the room that the amounts leave.
  local room = if trade.system then math.min(608 - widest - 10 - 392, 186) else 143
  S.table(p, X, 253, W, 33, {
    S.column("COMMODITY", LEFT, 274, words(24)),
    S.column(if buy then "BUY AT" else "SELL AT", 392, room, small),
    S.column("", 540, 18, small),
    S.column(S.amount_name(buy), 558, 50, words(21, "dim", "right")),
    S.column("PRICE", 610, 130, figure(24, "data", "right")),
  }, rows)
  S.footer(p, LEFT, RIGHT, trade, P.note(p, trade), S.page(trade.goods, trade.line, LINES))
end

-- The details.

local KINDS = {
  { "mineral", "MINERAL" }, { "refined", "REFINED" }, { "raw", "RAW" }, { "harvested", "HARVEST" },
  { "illegal", "ILLEGAL" },
}

-- What may be in the way of an offer, so that the pilot can tell.
local function limits(trade)
  local size = trade.filters.box_size
  return (if trade.system then " HERE" else "") .. (if size then ` IN {size} SCU` else "")
end

-- What one earns on the goods. If they can only be sold or only be bought, the best price for
-- that.
local function earned(p, trade, market)
  local kinds, name = {}, S.commodity(p, market.name)
  for _, kind in KINDS do if market.kinds[kind[1]] then table.insert(kinds, kind[2]) end end
  local room = S.answer_kinds(p, LEFT, RIGHT, name, table.concat(kinds, ", "))
  S.answer_name(p, S.ANSWER_NAME, LEFT, name, room)

  local sell, buy, y = market.sell[1], market.buy[1], S.ANSWER_FIGURE
  if sell and buy then
    local margin = sell.price - buy.price
    local beside = S.answer_figure(p, y, LEFT, F.money(margin))
    return S.answer_unit(p, y, beside, if margin < 0 then "LOSS PER SCU" else "MARGIN PER SCU")
  end
  local offer = sell or buy
  if not offer then
    local none = "NOT TRADED" .. limits(trade)
    return text(p, LEFT, y, none, M.fitting(p, none, figure(44), RIGHT - LEFT))
  end
  local beside = S.answer_figure(p, y, LEFT, F.money(offer.price))
  -- The star system also stands in the first line of the table.
  S.answer_beside(p, beside, if sell then "SELL PRICE PER SCU" else "BUY PRICE PER SCU",
    place(p, trade, offer), S.terminal(p, offer), RIGHT - beside)
end

-- Where the goods are bought and sold, best first.
local function details(p, trade, market)
  earned(p, trade, market)
  for _, side in {
    { y = 228, title = "SELL AT", offers = market.sell, buy = false, none = "NOBODY BUYS IT" },
    { y = 424, title = "BUY AT", offers = market.buy, buy = true, none = "NOT FOR SALE" },
  } do
    local offers, rows = side.offers, {}
    for i = 1, math.min(#offers, OFFERS) do
      local offer = offers[i]
      rows[i] = {
        cells = { S.terminal(p, offer), p.g.upper(offer.system), S.amount(offer), F.money(offer.price) },
        marked = if offer.scarce then { [3] = "caution" } else nil,
      }
    end
    S.table(p, X, side.y, W, 29, {
      S.column(side.title, LEFT, 280, words(24)),
      S.column(if #offers > OFFERS then `BEST {OFFERS} OF {#offers}` else "", 400, 110, words(21, "dim")),
      S.column(S.amount_name(side.buy), 530, 70, words(21, "dim", "right")),
      S.column("PRICE", 610, 130, figure(24, "data", "right")),
    }, rows)
    if #offers == 0 then text(p, LEFT, side.y + 50, side.none .. limits(trade), figure(28)) end
  end
  local on, where = trade.goods[trade.line], ""
  if on then
    local listed = not trade.chosen or trade.chosen == on.id
    where = `{if listed then trade.line else "-"}/{#trade.goods}`
  end
  S.footer(p, LEFT, RIGHT, trade, P.note(p, trade), where)
end

local function center(p, seen)
  local trade = seen.trade
  if trade.expanded and trade.market then details(p, trade, trade.market) else list(p, trade) end
end

return { buttons = buttons, draw = M.page({}), center = M.center(center) }
