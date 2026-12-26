-- Modern's menu behind the bottom row. The page that is picked goes to the place in the row
-- that is lit.

local K = require("common/keys")
local M = require("modern")

-- The pages, and what is behind each.
local PAGES = {
  L1 = { "nav", "FLY AND TRAVEL" }, L2 = { "ship", "DAMAGE, POWER" }, L3 = { "player", "ON FOOT" },
  L5 = { "binds", "VJOY KEYS" },
  R1 = { "weapons", "FIGHT" }, R2 = { "util", "MINE, SCAN, SALVAGE" }, R3 = { "trade", "PRICES" },
}

local function buttons(seen)
  local legends, now = { R5 = M.open("GAMES", false) }, M.current(seen)
  for button, it in PAGES do legends[button] = M.open(M.PAGES[it[1]], it[1] == now) end
  return M.labels(K.menu(seen), M.row(seen, legends))
end

local function center(p, seen)
  local function about(button, it)
    local y = M.CENTRES[tonumber(string.sub(button, 2))]
    if string.sub(button, 1, 1) == "L" then
      M.text(p, 150, y, it, M.words(24, "dim"))
    else
      M.text(p, 618, y, it, M.words(24, "dim", "right"))
    end
  end
  for button, it in PAGES do about(button, it[2]) end
  about("R5", "LIST OF GAMES")
  local title = `PICK A PAGE TO REPLACE {M.PAGES[M.current(seen)]}`
  M.text(p, 384, 62, title, M.figure(30, "data", "center"))
end

return { buttons = buttons, draw = M.page({}), center = M.center(center) }
