-- Modern's UTIL page: the tools of the mode that the ship is in, with nothing between the hand
-- and the button. The prices of the ores are there to glance at.

local F = require("figures")
local K = require("common/keys")
local M = require("modern")
local S = require("sheet")

local words = M.words

-- Lines on a page.
local LINES = 10

-- What each tool has, and how its buttons belong together.
local TOOLS = {
  mining = {
    rails = { { "L2", "L4" } },
    names = { { "L2", "MODULES", 43 } },
    legends = function(legends)
      legends.L1 = M.push("LASER\nTYPE")
      legends.L2, legends.L3, legends.L4 = M.push("MOD 1"), M.push("MOD 2"), M.push("MOD 3")
      legends.R5 = M.push("PERM\nMOD")
    end,
  },
  scan = {
    legends = function(legends, seen)
      M.steps(legends, "L1", "L2", "FOCUS")
      -- One press holds the scan for some seconds, and another does nothing until then.
      local left = if seen.scan then math.ceil(seen.scan.seconds) else 0
      legends.L3 = M.push("SCAN", { value = if left > 0 then `{left} SEC` else nil })
    end,
  },
  -- The left head is on the left and the right one on the right, each above its module. Below
  -- them is how the beams stand and what the heads do together.
  salvage = {
    rails = { { "L1", "L2" }, { "R1", "R2" }, { "R3", "R5" } },
    legends = function(legends)
      legends.L1, legends.L2 = M.push("LEFT\nHEAD"), M.push("LEFT\nMOD")
      M.steps(legends, "L3", "L4", "SPACING")
      legends.L5 = M.push("HEAD\nAIM")
      legends.R1, legends.R2 = M.push("RIGHT\nHEAD"), M.push("RIGHT\nMOD")
      legends.R3, legends.R4 = M.push("FRACTURE"), M.push("DISINTEGRATE")
      legends.R5 = M.push("STRUCT\nMOD")
      legends.T4, legends.T5 = M.push("SPACING\nAXIS"), M.push("HEAD\nMOD")
    end,
  },
}
local function tool(seen) return TOOLS[seen.tool or ""] end

local function buttons(seen)
  local legends = {
    B5 = if K.frees_heads(seen) then M.push("ALL HEADS") else M.hold("S-J"),
    T1 = M.push("PING"),
    T2 = M.switch("LIGHTS", seen.lights),
    T3 = M.mode(seen),
    T4 = M.switch("ORES", if seen.trade.ores_hidden then "off" else "on"),
    T5 = M.open("DETAIL", false),
  }
  M.steps(legends, "R1", "R2", "LINE")
  if tool(seen) then tool(seen).legends(legends, seen) end
  return M.labels(K.util(seen, LINES), M.row(seen, legends))
end

-- The prices of the ores, clear of the buttons on both sides.
local function ores(p, trade)
  local x, w = 148, 500
  local left, right, on = x + 8, x + w - 8, trade.ores[trade.ore_line]
  if not on then return S.no_ores(p, left, right, trade) end
  S.best(p, S.ANSWER_NAME, left, right, on, false)
  S.way(p, left, right, 199, S.sell_way(p, on))
  S.way(p, left, right, 229, S.refine_way(p, trade.refining))

  local small, price, rows = words(21, "dim"), words(23, "data", "right"), {}
  local shown, first = S.shown(trade.ores, trade.ore_line, LINES)
  for i, offer in shown do
    -- No ore costs that much today. If one does, its price is made shorter, never cut.
    local full = F.money(offer.price)
    if M.width(p, full, price) > 88 then full = F.short(offer.price) end
    rows[i] = {
      cells = { p.g.upper(offer.name), S.terminal(p, offer), S.initial(p, offer.system), full },
      selected = first + i - 1 == trade.ore_line,
    }
  end
  S.table(p, x, 280, w, 30, {
    S.column("REFINED ORE", x + 8, 160, words(23)),
    S.column("SELL AT", x + 178, 200, small),
    S.column("", x + 382, 18, small),
    S.column("PRICE", x + 392, 100, price),
  }, rows)
  S.footer(p, left, right, trade, "", S.page(trade.ores, trade.ore_line, LINES))
end

local function center(p, seen)
  if seen.tool ~= "salvage" and not seen.trade.ores_hidden then return ores(p, seen.trade) end
  -- Without the list the middle stays dark, but for which tools these are.
  if not seen.tool then
    return M.headline(p, "UTILITY", "NO TOOLS", 60, 340, { "PRESS MODE TO PICK", "MINE, SCAN OR SALV" })
  end
  local help = nil
  if not seen.seat_mode then
    help = { "MODE NOT REPORTED" }
  elseif seen.seat_mode == "turret" then
    help = { "KEPT WHILE IN A TURRET" }
  end
  local word = ({ mining = "MINING", scan = "SCANNING", salvage = "SALVAGE" })[seen.tool]
  M.headline(p, "TOOLS", word, 60, if seen.tool == "salvage" then 300 else 340, help)
end

local function of_tool(field) return function(seen) return if tool(seen) then tool(seen)[field] or {} else {} end end

return {
  buttons = buttons,
  draw = M.page({ rails = of_tool("rails"), names = of_tool("names") }),
  center = M.center(center),
}
