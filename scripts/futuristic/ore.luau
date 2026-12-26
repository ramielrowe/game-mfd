-- One ore of Futuristic's Work: everywhere to sell it and to refine it, in two lists that
-- each have their own line. The answer above says where these two are. Nothing here goes to
-- the game.

local F = require("futuristic")
local Lists = require("common/lists")
local O = require("ores")
local P = require("prices")
local words = F.words

local LEFT, RIGHT = { align = "left" }, { align = "right" }
-- Where the lines begin and end, where the star systems begin, and where the amounts end.
local X0, X1, SYSTEM, AMOUNT = 156, 736, 412, 622
-- Lines of each of the two lists, and of the places to sell if there are no refineries.
local LINES, ONLY_SELLING = 4, 8
-- The head of the first list, a head, a line, and the gap between the lists.
local TOP, HEAD, STEP, APART = 286, 28, 32, 16

local function keys(seen)
  local trade, ore = seen.trade, seen.trade.ore
  local at = {
    T5 = { page = "work", kind = "page", open = true, name = "Details" },
    gain_up = { choose = Lists.step("ores", trade.ores, trade.ore_line, -1) },
    gain_down = { choose = Lists.step("ores", trade.ores, trade.ore_line, 1) },
  }
  local function pair(up, down, list, items, line)
    -- With a single line there is nowhere to go.
    if #items < 2 then return end
    at[up] = { choose = Lists.step(list, items, line, -1), kind = "step", up = true, name = "Up" }
    at[down] = { choose = Lists.step(list, items, line, 1), kind = "step", name = "Down" }
  end
  pair("L1", "L2", "sell_at", ore.sell, ore.sell_line)
  pair("L4", "L5", "refine_at", ore.refine, ore.refine_line)
  return F.tabs(seen, at)
end

-- How much of it the place wants, on the line of the name. On amber if that is almost
-- nothing. Gives where that begins.
local function wanted(g, l, offer)
  local text = if offer.amount then F.grouped(offer.amount) .. " SCU" else "–"
  local y, left = 108, X1 - F.wide(g, text, F.LABEL)
  local ink, gap = l.ink, 8
  if offer.scarce then
    ink, gap = l.on_warn, 16
    F.block(g, left - 7, y - 1, X1 - left + 14, 28, 8, l.warn)
  end
  words(g, X1, y, text, F.LABEL, ink, RIGHT)
  words(g, left - gap, y, "Wants", F.LABEL, l.quiet, RIGHT)
  return left - gap - F.wide(g, "Wants", F.LABEL)
end

-- The title of a list, with which line of how many it is. A single one has no number.
local function title(name, items, line) return if #items < 2 then name else `{name}, {line} of {#items}` end

-- Goes over the page of the list that the line is on. `draw` gets the item, where its words
-- are, and their two inks.
local function lines(g, l, y, items, line, count, draw)
  local first = (line - 1) // count * count
  for i = 1, math.min(count, #items - first) do
    local top, ink, quiet = y + HEAD + (i - 1) * STEP, l.ink, l.quiet
    if first + i == line then
      ink, quiet = l.on_ink, l.on_ink
      F.block(g, X0 - 10, top, X1 - X0 + 20, STEP, 8, l.ink)
    end
    draw(items[first + i], top + 4, ink, quiet, i)
  end
  return math.min(count, #items - first)
end

local ROOM = SYSTEM - X0 - 14

local function selling(g, l, ore, count)
  words(g, X0, TOP, title("Sell at", ore.sell, ore.sell_line), F.SMALL, l.quiet, LEFT)
  words(g, AMOUNT, TOP, "Wants", F.SMALL, l.quiet, RIGHT)
  words(g, X1, TOP, "Price", F.SMALL, l.quiet, RIGHT)
  return lines(g, l, TOP, ore.sell, ore.sell_line, count, function(offer, y, ink, quiet)
    words(g, X0, y, F.fit(g, P.place(offer), ROOM, F.ROW), F.ROW, ink, LEFT)
    words(g, SYSTEM, y, offer.system, F.SMALL, quiet, LEFT)
    P.put_amount(g, l, AMOUNT, y, offer, quiet)
    words(g, X1, y, F.price(offer.price), F.strong(F.ROW), ink, RIGHT)
  end)
end

-- From the best to the worst, and then those that nothing is known about. Only those that
-- give more than usual are bright. A bar stands beside the ones that give less, so that
-- their figures stay easy to read.
local function refineries(g, l, y, ore)
  words(g, X0, y, title("Refine at", ore.refine, ore.refine_line), F.SMALL, l.quiet, LEFT)
  words(g, X1, y, "Yield", F.SMALL, l.quiet, RIGHT)
  local first, poor = nil, 0
  lines(g, l, y, ore.refine, ore.refine_line, LINES, function(it, y, ink, quiet, i)
    local good = it.bonus and it.bonus > 0
    words(g, X0, y, F.fit(g, it.place, ROOM, F.ROW), F.ROW, if good then ink else quiet, LEFT)
    words(g, SYSTEM, y, it.system, F.SMALL, quiet, LEFT)
    words(g, X1, y, O.bonus(it), if good then F.strong(F.ROW) else F.ROW, if it.bonus then ink else quiet, RIGHT)
    if it.bonus and it.bonus < 0 then
      first, poor = first or i, poor + 1
    end
  end)
  if first then
    F.block(g, X1 - 52, y + HEAD + (first - 1) * STEP + 3, 4, poor * STEP - 6, 2, l.warn)
  end
end

local function center(g, seen, keys)
  local l, trade, ore = F.colors(seen), seen.trade, seen.trade.ore
  -- What the two keys around it move.
  if keys.L1 then words(g, 44, 189, "Sell", F.LABEL, l.ink, LEFT) end
  if keys.L4 then words(g, 44, 552, "Refine", F.LABEL, l.ink, LEFT) end
  local on = ore.sell[ore.sell_line]
  if not on then return P.nothing(g, l, trade) end

  -- The answer stands where that of Work does, with the demand at the right.
  local there = wanted(g, l, on)
  words(g, X0, 104, F.fit(g, ore.name, there - 24 - X0, F.TANK), F.TANK, l.ink, LEFT)
  P.per_scu(g, X0, 135, on.price, l.ink)
  O.sell(g, l, X0, X1, on)
  O.refine(g, l, X0, X1, ore.refining)

  local function second(count) return TOP + HEAD + count * STEP + APART end
  local why = O.WITHOUT[ore.refining.state]
  if why then
    -- The places to sell have the room, and one line says why there is nothing else.
    local y = second(math.max(selling(g, l, ore, ONLY_SELLING), LINES))
    words(g, X0, y, "Refine at", F.SMALL, l.quiet, LEFT)
    words(g, X1, y, why, F.SMALL, l.ink, RIGHT)
  else
    selling(g, l, ore, LINES)
    refineries(g, l, second(LINES), ore)
  end
  P.foot(g, l, trade, X0, X1, "", "")
end

return {
  buttons = keys,
  keys = { F.SHORT, F.SIDE },
  draw = function(g, seen, keys) F.keys(g, seen, keys, F.SHORT) end,
  center = center,
  rest_after = true,
}
