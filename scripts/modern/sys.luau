-- Modern's page about the app itself.

local K = require("common/keys")
local M = require("modern")

local function buttons(seen)
  return M.labels(K.sys(seen), {
    B1 = M.open("BLK", false),
    B3 = M.open("ROOT", false),
    B5 = M.open("TEST", false),
    -- One cell for each design, in the order in which the button goes through them.
    R1 = M.choice("DESIGN", #seen.designs, table.find(seen.designs, seen.design) or "unknown", string.upper(seen.design)),
  })
end

local function center(p, seen)
  M.headline(p, "", "SYSTEM", 60, 230)
  for y, it in { [330] = { "BLK", "BLACK SCREEN, ALERTS STAY" }, [374] = { "TEST", "TRY ALL 20 BUTTONS" } } do
    M.text(p, 192, y, it[1], M.figure(28))
    M.text(p, 276, y, it[2], M.words(26, "dim"))
  end
  M.text(p, 384, 460, "TO LEAVE THEM, PRESS THE KNOB", M.figure(28, "data", "center"))
  if seen.can_change_design then
    local style = M.words(26, "dim", "center")
    M.text(p, 384, 530, "DESIGN CHANGES THE LOOK", style)
    M.text(p, 384, 564, "OF ALL MFDS AT ONCE", style)
  end
end

return { buttons = buttons, draw = M.page({}), center = M.center(center) }
