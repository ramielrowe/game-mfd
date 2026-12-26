-- What the pages about prices share, in Classic: their buttons, and how many goods there are.

local C = require("classic")
local S = require("sheet")

local P = {}

-- Any, only these, or all but these.
function P.three(name, set)
  return { label = name .. "\n" .. (if set == nil then "ANY" elseif set then "ONLY" else "OMIT") }
end

-- Which planets the list covers. A minus means all but. If any is chosen, those that are left
-- out make no difference.
local function planets(trade)
  local only, omitted = {}, {}
  for _, planet in trade.planets do
    if planet.set ~= nil then table.insert(if planet.set then only else omitted, planet.name) end
  end
  local named, sign = if #only > 0 then only else omitted, if #only > 0 then "" else "-"
  if #named == 0 then return "ALL" end
  return sign .. (if #named == 1 then named[1] else #named)
end

-- Adds the ones that all of these pages have.
function P.labels(seen, labels)
  local trade = seen.trade
  labels.B5 = { label = "RST" }
  labels.T1 = { label = if trade.side == "sell" then "BEST\nSELL" else "BEST\nBUY" }
  labels.T2 = { label = "SYS\n" .. string.upper(trade.system or "ALL") }
  labels.T4 = { label = "PLNT\n" .. string.upper(planets(trade)), on = seen.page == "planets" }
  -- The one that goes back is inverse.
  labels.T5 = if seen.page == "filters" then { label = "CNTL", on = true } else { label = "CNTL", outline = false }
  return C.row(seen, labels)
end

-- How many goods the filters select, and the first few of them.
function P.summary(g, seen)
  local trade, parts = seen.trade, {}
  local function add(it) table.insert(parts, it) end
  if #trade.goods == 0 then
    add(C.text(S.why_empty(trade)))
  else
    add(C.pair("COMMODITIES", tostring(#trade.goods)))
    add(C.gap)
    add(C.text(if trade.side == "sell" then "BEST SELL" else "BEST BUY"))
    add(C.gap)
    for i = 1, math.min(6, #trade.goods) do
      add(C.pair(S.name(g, trade.goods[i].name), S.price(trade.goods[i].price)))
    end
    if trade.age then
      add(C.gap)
      add(C.text(S.age(trade)))
    end
    local trouble = S.trouble(trade)
    if trouble then add(C.text(trouble)) end
  end
  C.column(g, parts, seen.colors, false)
end

return P
