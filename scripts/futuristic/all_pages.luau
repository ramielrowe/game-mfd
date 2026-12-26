-- Futuristic's list of all pages, where the knob leads.

local F = require("futuristic")

local function keys(seen)
  local at = {
    L1 = { page = "trade", rests = true, kind = "page", name = "Trade" },
    L2 = { page = "on_foot", rests = true, kind = "page", name = "On foot" },
    L3 = { page = "set_up", rests = true, kind = "page", name = "Set up" },
    L5 = { app = "close", kind = "hold", name = "Close\napp" },
    T1 = { page = "switch_game", kind = "page", name = "Switch\ngame" },
    T3 = { page = "blank", kind = "page", name = "Blank\nscreen" },
    -- All its switches are off when it opens.
    T4 = { page = "test", remember = { test = 0 }, kind = "page", name = "Test\nbuttons" },
  }
  if seen.can_change_design then
    at.R1 = { app = "next_design", kind = "choice", n = #seen.designs, lit = table.find(seen.designs, seen.design),
      name = "Design", value = seen.design }
  end
  if seen.can_swap then at.R5 = { app = "swap", rests = true, kind = "once", name = "Swap\nscreens" } end
  return F.tabs(seen, at)
end

local function center(g, seen)
  local l = F.colors(seen)
  F.words(g, F.CX, F.CY - 30, "All pages", F.TITLE, l.ink)
  for i, text in {
    "Trade, On foot and Set up share",
    "the last button below. It keeps",
    "the one you opened last.",
  } do
    F.words(g, F.CX, F.CY + 6 + i * 28, text, F.SMALL, l.quiet)
  end
  local say, dot = "Star Citizen is connected", l.ink
  if not seen.connected then say, dot = "No connection to Star Citizen", l.warn end
  local left = F.CX - (F.wide(g, say, F.SMALL) + 20) / 2
  F.block(g, left, 516, 10, 10, 5, dot)
  F.words(g, left + 20, 509, say, F.SMALL, l.ink, { align = "left" })
end

return { buttons = keys, draw = F.keys, center = center }
