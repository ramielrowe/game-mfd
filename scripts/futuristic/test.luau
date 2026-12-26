-- Futuristic's page to try the buttons on. The left side and the bottom are switches. The
-- others only show that they are pressed.

local F = require("futuristic")

local function keys(seen)
  -- One bit for each switch that is on.
  local at, on = {}, seen.memory.test or 0
  for i = 1, 5 do
    for s, side in { "Left", "Bottom" } do
      local bit = bit32.lshift(1, (s - 1) * 5 + i - 1)
      at[string.sub(side, 1, 1) .. i] = {
        remember = { test = bit32.bxor(on, bit) },
        kind = "toggle", state = if bit32.btest(on, bit) then "on" else "off", name = `{side} {i}`,
      }
    end
    at["R" .. i] = { kind = "once", name = `Right {i}` }
    at["T" .. i] = { kind = "once", name = `Top {i}` }
  end
  at.T4 = { page = "all_pages", kind = "page", open = true, name = "Test\nbuttons" }
  return at
end

return {
  buttons = keys,
  draw = F.keys,
  center = function(g, seen)
    F.say(g, F.colors(seen), 296, "Test buttons", "Left and bottom switch on and off",
      "Top and right react while you press", "Top 4 takes you back, as the knob does")
  end,
}
