-- Classic's UTIL page: the tools for mining, salvage or scanning, whichever is in use, and
-- what the ores sell for.

local C = require("classic")
local K = require("common/keys")
local S = require("sheet")

-- Letters on a line, which has buttons on both sides, and lines on a page.
local WIDTH, LINES = 37, 12

local TOOLS = {
  mining = {
    L1 = { label = "HEAD" }, L2 = { label = "MOD1" }, L3 = { label = "MOD2" }, L4 = { label = "MOD3" },
    R5 = { label = "PERM\nMOD" },
  },
  salvage = {
    L1 = { label = "LEFT" }, L2 = { label = "L\nMOD" }, L3 = C.up("SPACE"), L4 = C.down, L5 = { label = "AIM" },
    R1 = { label = "RIGHT" }, R2 = { label = "R\nMOD" }, R3 = { label = "FRACT" }, R4 = { label = "DSNTG" },
    R5 = { label = "STRUC\nMOD" },
    T4 = { label = "AXIS" }, T5 = { label = "HEAD\nMOD" },
  },
  scan = { L1 = C.up("FOCUS"), L2 = C.down, L3 = { label = "SCAN" } },
}

local function buttons(seen)
  local labels = {
    B5 = { label = if K.frees_heads(seen) then "ALL\nHEADS" else "S-J" },
    R1 = C.up("LINE"),
    R2 = C.down,
    T1 = { label = "PING" },
    T2 = C.switch("LIGHTS", seen.lights),
    T3 = C.mode(seen),
    T4 = { label = "ORES", on = not seen.trade.ores_hidden },
    T5 = { label = "NORM" },
  }
  for button, label in TOOLS[seen.tool or ""] or {} do labels[button] = label end
  return C.labels(K.util(seen, LINES), C.row(seen, labels))
end

local function center(g, seen)
  local trade = seen.trade
  if seen.tool == "salvage" or trade.ores_hidden then return end
  local rows, on, answer = {}, trade.ores[trade.ore_line], nil
  if on then
    answer = {
      name = S.name(g, on.name), figure = S.grouped(on.price),
      lines = { S.go_to(g, "SELL", on, WIDTH), S.refine_at(g, trade.refining, WIDTH) },
    }
    local top = S.below(answer, 18)
    table.insert(rows, { top = top, cells = { { 0, "REFINED ORE" }, { 14, "SELL AT" }, S.right(30, 7, "PRICE") } })
    S.lines(rows, top, trade.ores, trade.ore_line, LINES, function(offer)
      return S.price_cells({
        { 0, S.cut(S.name(g, offer.name), 13) },
        { 14, S.cut(S.place(g, offer), 13) },
        { 28, S.cut(g.upper(offer.system), 1) },
      }, 30, offer.price)
    end, function() return WIDTH end)
  end
  local last = S.ore_age(trade)
  local page = S.page(trade.ores, trade.ore_line, LINES)
  if page then table.insert(last, S.right(0, WIDTH, page)) end
  table.insert(rows, { top = S.LAST, cells = last })
  -- Clear of the buttons on the left and what is between them.
  S.draw(g, seen, {
    left = 112, width = WIDTH, answer = answer, rows = rows, empty = if on then nil else S.why_empty(trade),
  })
end

return { buttons = buttons, draw = C.page, center = center }
