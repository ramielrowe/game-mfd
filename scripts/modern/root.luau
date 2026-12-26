-- The first page of the app, in Modern.

local K = require("common/keys")
local M = require("modern")

local function buttons(seen)
  return M.labels(K.root(seen), { B1 = M.open("GAMES", false), B5 = M.open("SYS", false), R5 = M.hold("EXIT") })
end

local function center(p, seen) M.headline(p, "FIRST PAGE", `MFD{seen.mfd}`, 104, 330) end

return { buttons = buttons, draw = M.page({}), center = M.center(center) }
