-- Classic's BINDS: every button of vJoy on one page. Each says its number, which is how the
-- game names it.

local C = require("classic")
local K = require("common/keys")

local NAMES = {
  L1 = "ENG MAX", L2 = "SHLD MAX", L3 = "WPN MAX", L4 = "PWR RST", L5 = "JUMP",
  R1 = "TGT +", R2 = "TGT -", R3 = "TGT RST", R4 = "GUN MODE", R5 = "RESPAWN",
  T3 = "PLAY SEAT", T5 = "PIT",
}

local function buttons(seen)
  local keys, labels = K.binds(seen), {}
  for button, name in NAMES do labels[button] = { label = `{keys[button].vjoy} {name}` } end
  return C.labels(keys, C.row(seen, labels))
end

return { buttons = buttons, draw = C.page }
