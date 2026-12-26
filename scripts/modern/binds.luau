-- Modern's BINDS: every button of vJoy with its number, which is how the game names it.

local K = require("common/keys")
local M = require("modern")

local NAMES = {
  L1 = "ENG MAX", L2 = "SHIELD MAX", L3 = "WPN MAX", L4 = "EVEN SPLIT", L5 = "JUMP",
  R1 = "TARGET +", R2 = "TARGET -", R3 = "TARGET RESET", R4 = "GUN MODE", R5 = "RESPAWN",
  T3 = "PLAY SEAT", T5 = "PIT WHEEL",
}

local function buttons(seen)
  local keys, legends = K.binds(seen), {}
  for button, name in NAMES do legends[button] = M.push(tostring(keys[button].vjoy), { value = name }) end
  return M.labels(keys, M.row(seen, legends))
end

local function center(p)
  M.headline(p, "BUTTONS TO BIND", "VJOY 1", 60, 270)
  M.lines(p, 384, 442, "BIND THEM ONE BY ONE", M.words(24, "dim", "center"), "IN THE GAME", M.words(24, "dim"), 32)
  -- They are real buttons, so the game reacts.
  M.frame(p, 218, 556, 332, 40, 3, "data")
  M.text(p, 384, 576, "PRESSES REACH THE GAME", M.figure(26, "data", "center"))
end

return {
  buttons = buttons,
  draw = M.page({ rails = { { "L1", "L4" }, { "R1", "R3" }, { "R4", "R5" } } }),
  center = M.center(center),
}
