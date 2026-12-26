-- The second page: a bar for each tank.

local D = require("drawing")

-- A bar with its name and its figure. It turns yellow where the app calls it low.
local function tank(g, seen, y, name, level)
  D.write(g, 200, y, "left", name, 28, D.INK)
  g.rect(200, y + 16, 368, 24, nil, 2, D.DIM)
  -- `nil` means that the game hasn't said how full it is.
  if not level then return D.write(g, 568, y, "right", "?", 28, D.DIM) end
  -- The first limit is for what is critical, and the second for what is low.
  local color = if level <= seen.limits.fuel[2][1] then D.LOW else D.INK
  D.write(g, 568, y, "right", string.format("%.0f%%", level), 28, color)
  g.rect(200, y + 16, 368 * math.clamp(level / 100, 0, 1), 24, color)
end

return {
  buttons = function(seen) return { R1 = { label = "Flying", page = "flying" } } end,

  draw = D.buttons,

  center = function(g, seen)
    local flight = seen.flight
    if not flight then return D.write(g, 384, 384, "center", "No ship", 40, D.DIM) end
    tank(g, seen, 300, "Hydrogen", flight.hydrogen)
    tank(g, seen, 420, "Quantum", flight.quantum_fuel)
  end,
}
