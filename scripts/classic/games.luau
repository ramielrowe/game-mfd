-- Classic's list of games.

local C = require("classic")
local K = require("common/keys")

return {
  buttons = function(seen)
    return C.labels(K.games(seen), { L1 = { label = "STAR CITIZEN" }, B3 = { label = "ROOT", outline = false } })
  end,
  draw = C.page,
}
