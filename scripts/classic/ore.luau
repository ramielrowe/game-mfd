-- One ore, below Classic's UTIL: everywhere to sell it and to refine it, in two lists that
-- each have their own line. The answer says where these two are.

local C = require("classic")
local K = require("common/keys")
local S = require("sheet")

-- Letters on a line, lines of each list, and those of the first if there is no second.
local WIDTH, LINES, ONLY_SELLING = 41, 5, 11

local function buttons(seen)
  return C.labels(K.ore(seen), C.row(seen, {
    L1 = C.up("SELL"), L2 = C.down, L4 = C.up("REFINE"), L5 = C.down, T5 = { label = "EXP" },
  }))
end

local function center(g, seen)
  local trade, ore = seen.trade, seen.trade.ore
  local on, answer, rows = ore.sell[ore.sell_line], nil, {}
  if on then
    answer = {
      name = S.name(g, on.name), figure = S.grouped(on.price),
      lines = { S.go_to(g, "SELL", on, WIDTH), S.refine_at(g, ore.refining, WIDTH) },
    }
    local top = S.below(answer, 14)
    local below = top + (LINES + 1) * S.ROW + 22
    table.insert(rows, { top = top, cells = {
      { 0, "SELL AT" .. S.line_of(ore.sell, ore.sell_line) }, S.right(28, 5, "DMND"), S.right(34, 7, "PRICE"),
    } })
    local lines = if #ore.refine == 0 then ONLY_SELLING else LINES
    S.lines(rows, top, ore.sell, ore.sell_line, lines, function(offer)
      return S.price_cells({
        { 0, S.cut(S.place(g, offer), 19) },
        { 20, S.cut(g.upper(offer.system), 7) },
        S.amount(28, 5, offer),
      }, 34, offer.price)
    end, function() return WIDTH end)

    local why = S.NO_REFINERY[ore.refining.state]
    if why then
      -- Below the places to sell, which have the room of the refineries.
      local top = math.max(rows[#rows].top + S.ROW + 12, below)
      table.insert(rows, { top = top, cells = { { 0, "REFINE AT" }, S.right(0, WIDTH, why) } })
    else
      local title = "REFINE AT" .. S.line_of(ore.refine, ore.refine_line)
      table.insert(rows, { top = below, cells = { { 0, title }, S.right(34, 7, "YIELD") } })
      local function poor(it) return it.bonus and it.bonus < 0 end
      S.lines(rows, below, ore.refine, ore.refine_line, LINES, function(it)
        return {
          { 0, S.cut(g.upper(it.place), 19) },
          { 20, S.cut(g.upper(it.system), 7) },
          S.right(34, 7, S.bonus(it), if poor(it) then "caution" else nil),
        }
        -- What is less than usual keeps its colour, so the fill ends before it.
      end, function(it) return if poor(it) then WIDTH - 3 else WIDTH end)
    end
  end
  table.insert(rows, { top = S.LAST, cells = S.ore_age(trade) })
  -- Clear of what is between the buttons on the left. There is nothing on the right.
  S.draw(g, seen, {
    left = 126, width = WIDTH, answer = answer, rows = rows, empty = if on then nil else S.why_empty(trade),
  })
end

return { buttons = buttons, draw = C.page, center = center, rest_after = true }
