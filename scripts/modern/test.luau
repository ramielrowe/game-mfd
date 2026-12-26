-- Modern's page to try the buttons on: every one shows that it works. The left side and the
-- bottom are switches.

local K = require("common/keys")
local M = require("modern")

-- The number of each button, as they go round the screen.
local function numbers(each)
  for i = 1, 5 do
    each("L" .. i, i - 1)
    each("B" .. i, i + 4)
    each("R" .. i, 15 - i)
    each("T" .. i, 20 - i)
  end
end

local function buttons(seen)
  local legends, on = {}, seen.memory.test or 0
  numbers(function(button, i)
    legends[button] = if i < 10 then M.switch("TGL" .. i, if bit32.btest(on, K.test_bit(i)) then "on" else "off")
      else M.push("MMT" .. i)
  end)
  return M.labels(K.test(seen), legends)
end

local function center(p, _, buttons)
  local down = {}
  numbers(function(button, i) if buttons[button].down then table.insert(down, i) end end)
  table.sort(down)
  local name, word, size, y = "BUTTONS", table.concat(down, "  "), 104, 330
  if #down == 0 then
    name, word, size, y = "BUTTON TEST", "PRESS ANY", 60, 352
  elseif #down == 1 then
    name = "BUTTON"
  else
    size = M.fitting(p, word, M.figure(104), 440).size
    -- Their frames show which, and there is no room for the numbers of them all.
    if size < 36 then word, size = `{#down} DOWN`, 72 end
  end
  M.headline(p, name, word, size, y, { "PRESS THE KNOB TO LEAVE" })
end

return { buttons = buttons, draw = M.page({}), center = M.center(center) }
