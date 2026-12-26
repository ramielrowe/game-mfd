-- Futuristic's blank screen. It is as dark as it gets, by day too, and its only key hardly
-- shows.

local F = require("futuristic")
local NIGHT = F.colors({ look = "night" })

local dark = table.clone(NIGHT)
dark.tab, dark.on_tab = 0x1b1e23, NIGHT.quiet

return {
  ground = NIGHT.field,
  buttons = function()
    return { T3 = { page = "all_pages", kind = "page", open = true, name = "Blank\nscreen" } }
  end,
  draw = function(g, seen, keys) F.keys(g, seen, keys, nil, nil, dark) end,
}
