-- One ore, below Modern's UTIL: everywhere to sell it and to refine it, in two lists that each
-- have their own line. The answer above says where these two are.

local F = require("figures")
local K = require("common/keys")
local M = require("modern")
local S = require("sheet")

local words, text = M.words, M.text

-- The lists are clear of the buttons on the left. There are none on the right.
local X, W = 136, 592
local LEFT, RIGHT = X + 8, X + W - 8
-- The answer stands higher than on UTIL, as only one button at the top says something. So there
-- is as much air around it as there, with two lists below.
local NAME, SELL, REFINE = 103, 186, 215
-- The names of the columns of the first list, a line of either, and the gap between them.
local TOP, PITCH, APART = 262, 27, 24
-- Lines of each list, and those of the first if there are no refineries.
local LINES, ONLY_SELLING = 5, 10

local function buttons(seen)
  local legends = { T5 = M.open("DETAIL", true) }
  M.steps(legends, "L1", "L2", "SELL")
  M.steps(legends, "L4", "L5", "REFINE")
  return M.labels(K.ore(seen), M.row(seen, legends))
end

-- The title of a list, with which line of how many it is. A single one has no number.
local function title(name, items, line) return if #items <= 1 then name else `{name}  {line}/{#items}` end

-- The columns of both lists, so that they stand one above the other.
local function columns(title, amount, last)
  return {
    S.column(title, LEFT, 232, words(23)),
    S.column("", LEFT + 248, 96, words(21, "dim")),
    S.column(amount, LEFT + 370, 74, words(21, "dim", "right")),
    S.column(last, RIGHT - 120, 120, words(23, "data", "right")),
  }
end

-- The places to sell, `count` at once. Gives where the list ends.
local function selling(p, ore, count)
  local shown, first = S.shown(ore.sell, ore.sell_line, count)
  local rows = {}
  for i, offer in shown do
    rows[i] = {
      cells = { S.terminal(p, offer), p.g.upper(offer.system), S.amount(offer), F.money(offer.price) },
      marked = if offer.scarce then { [3] = "caution" } else nil,
      selected = first + i - 1 == ore.sell_line,
    }
  end
  S.table(p, X, TOP, W, PITCH, columns(title("SELL AT", ore.sell, ore.sell_line), S.amount_name(false), "PRICE"), rows)
  return TOP + 24 + PITCH * #rows
end

-- The refineries, from the best to the worst, and then those that nothing is known about. Only
-- the names of those that give more than usual are bright.
local function refining(p, y, ore)
  local shown, first = S.shown(ore.refine, ore.refine_line, LINES)
  local rows = {}
  for i, it in shown do
    local bonus = it.bonus
    rows[i] = {
      cells = { p.g.upper(it.place), p.g.upper(it.system), "", S.bonus(bonus) },
      marked = {
        [1] = if bonus and bonus > 0 then "data" else "dim",
        [4] = if not bonus then "dim" elseif bonus < 0 then "caution" else "data",
      },
      selected = first + i - 1 == ore.refine_line,
    }
  end
  S.table(p, X, y, W, PITCH, columns(title("REFINE AT", ore.refine, ore.refine_line), "", "YIELD"), rows)
end

local function center(p, seen)
  local trade, ore = seen.trade, seen.trade.ore
  local on = ore.sell[ore.sell_line]
  if not on then return S.no_ores(p, LEFT, RIGHT, trade) end
  S.best(p, NAME, LEFT, RIGHT, on, false)
  S.way(p, LEFT, RIGHT, SELL, S.sell_way(p, on))
  local way = S.refine_way(p, ore.refining)
  S.way(p, LEFT, RIGHT, REFINE, way)
  local foot = TOP + 24 + PITCH * LINES
  if ore.refining.state == "known" then
    selling(p, ore, LINES)
    refining(p, foot + APART, ore)
  else
    -- The places to sell have the room, and one line says why there is nothing else.
    local y = math.max(selling(p, ore, ONLY_SELLING), foot) + APART
    text(p, LEFT, y, "REFINE AT", words(M.NAME, "dim"))
    text(p, RIGHT, y, way.place, words(M.NAME, "data", "right"))
  end
  S.footer(p, LEFT, RIGHT, trade, "", "")
end

return { buttons = buttons, draw = M.page({}), center = M.center(center), rest_after = true }
