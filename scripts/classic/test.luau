-- Classic's page to try the buttons on. The left side and the bottom are switches. The others
-- only show that they are down.

local C = require("classic")
local K = require("common/keys")

local function buttons(seen)
  local labels, on = {}, seen.memory.test or 0
  local function switch(button, i)
    labels[button] = { label = "TGL" .. i, outline = bit32.btest(on, K.test_bit(i)) }
  end
  for i = 1, 5 do
    switch("L" .. i, i - 1)
    switch("B" .. i, i + 4)
    labels["R" .. i], labels["T" .. i] = { label = "MMT" .. 15 - i }, { label = "MMT" .. 20 - i }
  end
  return C.labels(K.test(seen), labels)
end

return { buttons = buttons, draw = C.page }
