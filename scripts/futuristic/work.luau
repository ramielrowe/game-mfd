-- Futuristic's Work page: the tools of the seat you are in, and what the ore is worth.

local F = require("futuristic")
local Lists = require("common/lists")
local O = require("ores")
local P = require("prices")
local words = F.words

local LEFT, RIGHT = { align = "left" }, { align = "right" }
-- Where the lines end, and how many there are on a page of the ores.
local X1, LINES = 588, 9
-- The least that is left between the name of an ore and where it sells, and the most that
-- both get.
local GAP, MOST = 4, 176

-- In salvage there are other prices.
local function shows_ores(seen) return seen.tool ~= "salvage" and not seen.trade.ores_hidden end

-- How much of a scan is done, while this page is about scanning.
local function scanning(seen) return if seen.tool == "scan" then seen.scan else nil end

-- How long the keys on the left are.
local function left_keys(seen)
  if not seen.tool then return 148 end
  return if seen.tool == "salvage" then 184 else F.SHORT
end

-- The keys. Those of each tool:

local TOOLS = {
  mining = {
    L3 = { action = "v_toggle_mining_laser_type", kind = "once", name = "Laser\ntype" },
    L4 = { action = "v_mining_use_permanent_modifier", kind = "once", name = "Fixed\nmodule" },
    R1 = { action = "v_mining_use_consumable1", kind = "once", name = "Module 1" },
    R2 = { action = "v_mining_use_consumable2", kind = "once", name = "Module 2" },
    R3 = { action = "v_mining_use_consumable3", kind = "once", name = "Module 3" },
  },
  scan = {
    R1 = { action = "v_scanning_trigger_scan", kind = "once", name = "Scan" },
    R2 = { action = "v_inc_scan_focus_level", kind = "step", up = true, name = "Focus\nup" },
    R3 = { action = "v_dec_scan_focus_level", kind = "step", name = "Focus\ndown" },
  },
  salvage = {
    T2 = { action = "v_salvage_toggle_gimbal_mode", kind = "once", name = "Aim\nmode" },
    T3 = { action = "v_salvage_focus_left", kind = "once", name = "Left\nhead" },
    T4 = { action = "v_salvage_focus_all_heads", kind = "once", name = "All\nheads" },
    T5 = { action = "v_salvage_focus_right", kind = "once", name = "Right\nhead" },
    L1 = { action = "v_salvage_increase_beam_spacing", kind = "step", up = true, name = "Beams\nwider" },
    L2 = { action = "v_salvage_decrease_beam_spacing", kind = "step", name = "Beams\ncloser" },
    L3 = { action = "v_salvage_toggle_beam_spacing_axis", kind = "once", name = "Beam\naxis" },
    L4 = { action = "v_salvage_focus_fracture", kind = "once", name = "Fracture" },
    L5 = { action = "v_salvage_focus_disintegrate", kind = "once", name = "Disintegrate" },
    -- Each press takes the next one.
    R1 = { action = "v_salvage_cycle_modifiers_focused", kind = "once", name = "Head\nmodule" },
    R2 = { action = "v_salvage_cycle_modifiers_left", kind = "once", name = "Left\nmodule" },
    R3 = { action = "v_salvage_cycle_modifiers_right", kind = "once", name = "Right\nmodule" },
    R4 = { action = "v_salvage_cycle_modifiers_structural", kind = "once", name = "Structure\nmodule" },
  },
}
-- Without one, the way to each.
local PICK = {
  L3 = { action = "v_set_mining_mode", rests = true, kind = "once", name = "Mining" },
  L4 = { action = "v_set_scan_mode", rests = true, kind = "once", name = "Scanning" },
  L5 = { action = "v_set_salvage_mode", rests = true, kind = "once", name = "Salvage" },
}

local function keys(seen)
  local trade, at = seen.trade, table.clone(TOOLS[seen.tool] or PICK)
  at.T1 = { action = "v_invoke_ping", kind = "once", name = "Ping" }
  if seen.tool ~= "salvage" then
    at.T2 = F.toggle("lights", seen.lights, "Lights", "on", "off")
    at.T4 = {
      prices = "ores", kind = "toggle", state = if trade.ores_hidden then "off" else "on", name = "Ore\nprices",
    }
  end
  if shows_ores(seen) then
    local ores, line = trade.ores, trade.ore_line
    at.gain_up = { choose = Lists.turn("ores", ores, line, -1, LINES) }
    at.gain_down = { choose = Lists.turn("ores", ores, line, 1, LINES) }
    if #ores > 0 and not scanning(seen) then
      at.L1 = { choose = Lists.step("ores", ores, line, -1), kind = "step", up = true, name = "Up" }
      at.L2 = { choose = Lists.step("ores", ores, line, 1), kind = "step", name = "Down" }
      at.T5 = { page = "ore", kind = "page", name = "Details" }
    end
  end
  -- Another press would start the scan that runs anew.
  if scanning(seen) then at.R1 = { kind = "once", name = "Scan" } end
  -- Offered unless the game certainly says Salvage: a turret keeps the salvage tools on the
  -- page, and may still have a load to drop.
  if seen.seat_mode ~= "salvage" then
    at.R4 = { action = "v_jettison_volatile_cargo", kind = "hold", deadly = true, name = "Drop\nvolatile" }
  end
  at.R5 = F.seat_key(seen, "work_seat")
  return F.tabs(seen, at)
end

-- One press scans for five seconds, and the well fills, as for every wait.
local CORE = 130
local function draw_scan(g, l, scan)
  F.well(g, l, scan.done, CORE, 0)
  F.block(g, F.CX - CORE, F.CY - CORE, 2 * CORE, 2 * CORE, CORE, l.ink)
  words(g, F.CX, F.CY - 42, "Scanning", F.TITLE, l.on_ink)
  local left = math.ceil(scan.seconds)
  words(g, F.CX, F.CY + 14, if left > 0 then `{left} s to go` else "Done", F.SAY, l.on_ink, { steady = true })
end

-- The place and its system. A long place is cut before the system is.
local function at(g, offer, max, kind)
  local system = F.fit(g, ", " .. offer.system, max / 2, kind)
  return F.fit(g, P.place(offer), max - F.wide(g, system, kind), kind) .. system
end

-- What you are collecting, and where it sells best. The game says nothing about the beams,
-- the heads or the modules, so nothing here does.
local function salvage(g, l, trade)
  local x0 = 204
  for i, goods in trade.salvaged do
    local y = 104 + (i - 1) * 268
    words(g, x0, y + 2, F.fit(g, goods.name, X1 - x0, F.SAY), F.SAY, l.ink, LEFT)
    local best = goods.sell[1]
    if not best then
      words(g, x0, y + 46, "Nobody buys it", F.LABEL, l.quiet, LEFT)
      continue
    end
    P.per_scu(g, x0, y + 41, best.price, l.ink)
    words(g, x0, y + 124, at(g, best, X1 - x0, F.LABEL), F.LABEL, l.ink, LEFT)
    for j = 2, math.min(#goods.sell, 4) do
      local offer, y = goods.sell[j], y + 158 + (j - 2) * 30
      local price, strong = F.price(goods.sell[j].price), F.strong(F.ROW)
      local room = X1 - x0 - F.wide(g, price, strong) - 16
      words(g, x0, y, at(g, offer, room, F.LABEL), F.LABEL, l.quiet, LEFT)
      words(g, X1, y, price, strong, l.ink, RIGHT)
    end
  end
  P.foot(g, l, trade, x0, X1, "", "")
end

-- The ore you are on, large, with where to sell and to refine it, and the list below.
local function draw_ores(g, l, seen, on)
  local trade, x0 = seen.trade, left_keys(seen) + 20
  words(g, x0, 104, F.fit(g, on.name, X1 - x0, F.TANK), F.TANK, l.ink, LEFT)
  P.per_scu(g, x0, 135, on.price, l.ink)
  O.sell(g, l, x0, X1, on)
  O.refine(g, l, x0, X1, trade.refining)

  -- Without a tool the keys are longer. The longest name of the whole list sets the column,
  -- so that it doesn't move from page to page.
  local column = if seen.tool then 146 else 138
  for i = 1, math.min(#trade.ores, 100) do
    column = math.max(column, F.wide(g, F.fit(g, trade.ores[i].name, MOST, F.ROW), F.ROW) + GAP)
  end
  column = math.min(column, MOST)
  local places = x0 + column
  words(g, x0, 281, "Refined ore", F.SMALL, l.quiet, LEFT)
  words(g, places, 281, "Sells at", F.SMALL, l.quiet, LEFT)
  words(g, X1, 281, "Price", F.SMALL, l.quiet, RIGHT)
  local page = (trade.ore_line - 1) // LINES
  for i = 1, LINES do
    local offer = trade.ores[page * LINES + i]
    if not offer then break end
    local y, ink, quiet = 307 + (i - 1) * 35, l.ink, l.quiet
    if page * LINES + i == trade.ore_line then
      ink, quiet = l.on_ink, l.on_ink
      F.block(g, x0 - 10, y, X1 - x0 + 20, 35, 8, l.ink)
    end
    local price, strong = F.price(offer.price), F.strong(F.ROW)
    local room = X1 - places - 6 - F.wide(g, price, strong)
    words(g, x0, y + 5, F.fit(g, offer.name, column - GAP, F.ROW), F.ROW, ink, LEFT)
    words(g, places, y + 5, F.fit(g, P.place(offer), room, F.SMALL), F.SMALL, quiet, LEFT)
    words(g, X1, y + 5, price, strong, ink, RIGHT)
  end
  P.foot(g, l, trade, x0, X1, "", `Page {page + 1} of {math.ceil(#trade.ores / LINES)}`)
end

local HIDDEN = "Ore prices are hidden"

local function center(g, seen)
  local l, trade, scan = F.colors(seen), seen.trade, scanning(seen)
  if scan then return draw_scan(g, l, scan) end
  if seen.tool == "salvage" then
    if trade.age then return salvage(g, l, trade) end
    return P.nothing(g, l, trade)
  end
  if trade.ores_hidden then
    if not seen.tool then return F.say(g, l, 296, "No tools", "Pick a seat mode on the left", HIDDEN) end
    return F.say(g, l, 296, if seen.tool == "scan" then "Scanning" else "Mining", HIDDEN)
  end
  local on = trade.ores[trade.ore_line]
  if on then return draw_ores(g, l, seen, on) end
  P.nothing(g, l, trade)
end

return {
  buttons = keys,
  keys = function(seen) return { left_keys(seen), F.SIDE } end,
  draw = function(g, seen, keys) F.keys(g, seen, keys, left_keys(seen)) end,
  center = center,
}
