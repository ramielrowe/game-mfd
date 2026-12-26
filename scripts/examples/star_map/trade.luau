-- Futuristic's Trade page, and a button for the star map at the bottom left.

local page = require("futuristic/trade")

return {
  buttons = function(seen)
    local at = page.buttons(seen)
    at.L5 = { kind = "once", name = "Star\nmap", action = "v_starmap" }
    return at
  end,
  draw = page.draw,
  center = page.center,
  keys = page.keys,
}
