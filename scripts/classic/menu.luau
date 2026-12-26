-- Classic's master menu: every page that can go in the bottom row, and the way out.

local C = require("classic")
local K = require("common/keys")

return {
  buttons = function(seen)
    return C.labels(K.menu(seen), C.row(seen, {
      L1 = C.pick(seen, "nav"), L2 = C.pick(seen, "ship"), L3 = C.pick(seen, "player"),
      L5 = C.pick(seen, "binds"),
      R1 = C.pick(seen, "weapons"), R2 = C.pick(seen, "util"), R3 = C.pick(seen, "trade"),
      R5 = { label = "GAMES", outline = false },
    }))
  end,
  draw = C.page,
}
