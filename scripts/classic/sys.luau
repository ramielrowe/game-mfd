-- The page of the app about itself, in Classic.

local C = require("classic")
local K = require("common/keys")

return {
  buttons = function(seen)
    return C.labels(K.sys(seen), {
      B1 = { label = "BLK", outline = false }, B3 = { label = "ROOT", outline = false },
      B5 = { label = "TEST", outline = false }, R1 = { label = "DESIGN\n" .. string.upper(seen.design) },
    })
  end,
  draw = C.page,
}
