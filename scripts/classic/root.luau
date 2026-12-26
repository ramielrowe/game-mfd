-- The first page of the app, in Classic. EXIT has to be held.

local C = require("classic")
local K = require("common/keys")

return {
  buttons = function()
    return C.labels(K.root(), {
      B1 = { label = "GAMES", outline = false }, B5 = { label = "SYS", outline = false }, R5 = { label = "EXIT" },
    })
  end,
  draw = C.page,
}
