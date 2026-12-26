-- Futuristic's Set up: the twelve controls that go through vJoy, with their button numbers.
-- A press is real.

local F = require("futuristic")
local vjoy = require("common/vjoy")

local DEEP = 226

-- Where a control has its place on Fight, Fly or On foot, it has the same one here, as far
-- as they leave room for each other.
local BINDS = {
  L1 = { vjoy.next_target, "Next target" },
  L2 = { vjoy.previous_target, "Previous target" },
  L3 = { vjoy.inner_thoughts, "Inner thoughts" },
  L4 = { vjoy.jump_point, "Jump point" },
  L5 = { vjoy.get_up, "Get up" },
  R1 = { vjoy.more_to_engines, "More to engines" },
  R2 = { vjoy.more_to_shields, "More to shields" },
  R3 = { vjoy.split_evenly, "Split evenly" },
  R4 = { vjoy.first_target, "First target" },
  R5 = { vjoy.fire_mode, "Fire mode" },
  T1 = { vjoy.more_to_weapons, "More to\nweapons" },
  T3 = { vjoy.respawn, "Respawn" },
}
-- Of several under the fingers the first of these counts.
local ORDER = { "T1", "T3", "L1", "L2", "L3", "L4", "L5", "R1", "R2", "R3", "R4", "R5" }

local function keys(seen)
  local at = {}
  for button, bind in BINDS do
    local number, name = table.unpack(bind)
    at[button] = { vjoy = number, kind = "once", name = tostring(number), value = name }
  end
  return F.tabs(seen, at)
end

local STEPS = {
  { "Open the game’s", "key settings" },
  { "Pick the command", "to set" },
  { "Press its button", "here" },
}

local function center(g, seen, keys)
  local l = F.colors(seen)
  for _, button in ORDER do
    if keys[button].down then
      local number, name = table.unpack(BINDS[button])
      F.disc(g, l.ink)
      F.in_disc(g, F.CY, tostring(number), "vJoy", l.on_ink)
      F.words(g, F.CX, 436, (string.gsub(name, "\n", " ")), F.PLACE, l.ink)
      return F.words(g, F.CX, 494, "Pressed on vJoy", F.SAY, l.ink)
    end
  end
  F.words(g, F.CX, 176, "vJoy buttons", F.TITLE, l.ink)
  for i, lines in STEPS do
    local y = 174 + i * 92
    F.block(g, 248, y, 44, 44, 22, l.plate)
    F.words(g, 270, y + 8, tostring(i), F.VALUE, l.ink)
    for j, line in lines do F.words(g, 310, y - 31 + j * 27, line, F.LABEL, l.ink, { align = "left" }) end
  end
end

return {
  buttons = keys,
  draw = function(g, seen, keys) F.keys(g, seen, keys, DEEP, DEEP) end,
  center = center,
  keys = { DEEP, DEEP },
}
