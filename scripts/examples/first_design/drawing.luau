-- What both pages use to draw.

local D = {}

D.INK, D.DIM, D.LOW = 0xf2f4f6, 0x8b929d, 0xffb020

function D.write(g, x, y, align, text, size, color)
  g.text(x, y, align, { { text = text, size = size, color = color, font = "geist medium", steady = true } })
end

-- Where the words of a button are: `L1` to `L5` and `R1` to `R5` go down the sides, and `B1` to
-- `B5` along the bottom.
local function place(name)
  local side, along = string.sub(name, 1, 1), 20 + 121 * tonumber(string.sub(name, 2))
  if side == "L" then return 30, along + 8, "left" end
  if side == "R" then return 738, along + 8, "right" end
  return along, 740, "center"
end

-- Each button with its label. One that is on is bright. One that is pressed has a line below.
function D.buttons(g, seen, buttons)
  for name, button in buttons do
    if button.label then
      local x, y, align = place(name)
      local color = if button.on == false then D.DIM else D.INK
      D.write(g, x, y, align, button.label, 24, color)
      if button.down then
        local wide = g.width(button.label, 24, "geist medium")
        local left = if align == "left" then x elseif align == "right" then x - wide else x - wide / 2
        g.rect(left, y + 8, wide, 3, D.INK)
      end
    end
  end
end

return D
