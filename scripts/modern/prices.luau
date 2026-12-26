-- What the three pages about prices share, in Modern: their buttons, the choices in words, and
-- how many goods they leave.

local M = require("modern")
local F = require("figures")
local S = require("sheet")

local P = {}

local words, figure, text = M.words, M.figure, M.text

function P.buys(trade) return trade.side == "buy" end

local function in_words(only, name) return (if only then "ONLY " else "NO ") .. name end

-- The filters by kind of cargo that are set, in words.
local KINDS = {
  { "mineral", "MINERAL" }, { "refined", "REFINED" }, { "raw", "RAW" }, { "harvested", "HARVEST" },
  { "illegal", "ILLEGAL" }, { "in_shops", "BUYABLE" },
}
local function kinds(trade)
  local set = {}
  for _, kind in KINDS do
    local only = trade.filters[kind[1]]
    -- Where to buy something is only ever about what can be bought.
    if kind[1] == "in_shops" and P.buys(trade) then only = nil end
    if only ~= nil then table.insert(set, in_words(only, kind[2])) end
  end
  return set
end

-- How many planets the choices leave, and those that are named, in words.
local function planets(trade)
  local only, omitted = {}, {}
  for _, planet in trade.planets do
    local name = string.upper(planet.name)
    if planet.set ~= nil then table.insert(if planet.set then only else omitted, in_words(planet.set, name)) end
  end
  -- If any planet is included, the excluded ones make no difference.
  local named = if #only > 0 then only else omitted
  if #named == 0 then return "ALL", named end
  local left = if #only > 0 then #named else #trade.planets - #named
  return `{left} OF {#trade.planets}`, named
end

-- Everything that the choices leave out, in words if they are no wider than `room`, or else
-- how much there is of it, as the buttons say it.
local function choices(p, trade, size, room)
  local all, set = kinds(trade), #kinds(trade)
  local left, places = planets(trade)
  local counts = {}
  if set > 0 then table.insert(counts, if set == 1 then "1 FILTER" else `{set} FILTERS`) end
  if #places > 0 then table.insert(counts, `{left} PLANETS`) end
  for _, place in places do table.insert(all, place) end
  for _, it in { table.concat(all, ", "), table.concat(counts, ", ") } do
    if M.width(p, it, words(size)) <= room then return it end
  end
  return `{#all} CHOICES`
end

-- The same for the line below a list.
function P.note(p, trade) return choices(p, trade, M.NAME, 250) end

-- Says in the middle why there are no goods.
function P.no_goods(p, trade)
  local _, places = planets(trade)
  local leaves_out = trade.system or trade.filters.box_size or #places > 0 or #kinds(trade) > 0
  S.message(p, 384, S.why_empty(trade, leaves_out), choices(p, trade, 26, 440))
end

-- A filter: any, only these, or all but these.
function P.three(name, set)
  return M.choice(name, 3, if set == nil then 1 elseif set then 2 else 3, if set == nil then "ANY" elseif set then "ONLY" else "OMIT")
end

-- Adds what all of these pages have. The page that is open is filled.
function P.legends(seen, legends)
  local trade = seen.trade
  legends.B5 = M.push("RESET")
  legends.T1 = M.choice("BEST", 2, if P.buys(trade) then 2 else 1, if P.buys(trade) then "BUY" else "SELL")
  local at = if trade.system then table.find(trade.systems, trade.system) + 1 else 1
  legends.T2 = M.choice("SYSTEM", #trade.systems + 1, at, string.upper(trade.system or "ALL"))
  legends.T4 = M.open("PLANETS", seen.page == "planets", (planets(trade)))
  local set = #kinds(trade)
  legends.T5 = M.open("FILTERS", seen.page == "filters", if set == 0 then "NONE" else tostring(set))
  return M.row(seen, legends)
end

-- What the choices leave: how many, and the first six.
function P.summary(p, seen)
  local trade, x, w = seen.trade, 180, 420
  local count = #trade.goods
  if count == 0 then
    P.no_goods(p, trade)
  else
    local style = figure(80)
    text(p, x, 178, tostring(count), style)
    local beside = words(24, "dim")
    M.lines(p, x + M.width(p, tostring(count), style) + 18, 162,
      if count == 1 then "COMMODITY" else "COMMODITIES", beside,
      if count == 1 then "FITS YOUR CHOICES" else "FIT YOUR CHOICES", beside, 30)
    local rows = {}
    for i = 1, math.min(count, 6) do
      local on = trade.goods[i]
      table.insert(rows, { cells = { S.commodity(p, on.name), F.money(on.price) } })
    end
    S.table(p, x, 262, w, 42, {
      S.column(if P.buys(trade) then "BEST TO BUY" else "BEST TO SELL", x + 8, 264, words(24)),
      S.column("PRICE", x + 282, 130, figure(24, "data", "right")),
    }, rows)
  end
  S.footer(p, x + 8, x + w - 8, trade, "", "")
end

return P
