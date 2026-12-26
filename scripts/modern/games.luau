-- The list of games, in Modern.

local K = require("common/keys")
local M = require("modern")

local function buttons(seen)
  return M.labels(K.games(seen), { L1 = M.open("STAR CITIZEN", false), B3 = M.open("ROOT", false) })
end

local function center(p, seen)
  -- It goes on where you were.
  M.text(p, 236, 141, `OPENS {M.PAGES[M.current(seen)]}`, M.words(24, "dim"))
  M.headline(p, "", "GAMES", 60, 340)
end

return { buttons = buttons, draw = M.page({}), center = M.center(center) }
