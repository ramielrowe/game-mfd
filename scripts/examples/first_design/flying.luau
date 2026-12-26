-- The first page: how fast and how high you fly.

local D = require("drawing")

return {
  buttons = function(seen)
    return {
      L1 = { label = "Gear", on = seen.gear == "deployed", control = "gear" },
      L2 = { label = "Lights", on = seen.lights == "on", control = "lights" },
      R1 = { label = "Fuel", page = "fuel" },
      B1 = { label = "Land", action = "v_atc_request" },
      B5 = { label = "Design", app = "next_design" },
    }
  end,

  draw = D.buttons,

  center = function(g, seen)
    local flight = seen.flight
    -- The game sends nothing while you aren't in a ship.
    if not flight then return D.write(g, 384, 384, "center", "No ship", 40, D.DIM) end
    D.write(g, 384, 360, "center", string.format("%.0f", flight.speed), 120, D.INK)
    D.write(g, 384, 400, "center", "meters per second", 24, D.DIM)
    if flight.altitude then
      D.write(g, 384, 480, "center", string.format("%.1f km high", flight.altitude / 1000), 32, D.INK)
    end
  end,
}
