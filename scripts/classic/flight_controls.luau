-- Classic's flight settings, below NAV. Inverse means switched on, even while the ship holds
-- the setting back.

local C = require("classic")
local K = require("common/keys")

local function buttons(seen)
  return C.labels(K.flight_controls(seen), C.row(seen, {
    -- Left: how the ship answers to the stick.
    L1 = C.switch("CPLD", seen.coupled),
    L2 = C.switch("STAB", seen.stability),
    L3 = C.switch("CMD", seen.command_behavior),
    L4 = C.switch("ESP", seen.esp),
    L5 = C.switch("LT\nAMP", seen.light_amplification),
    -- Right: how fast it goes. Arrowheads, unlike the triangles of a step, are for holding
    -- down. The font has no wedge that points down.
    R1 = C.switch("SPD\nLIM", seen.speed_limiter),
    R2 = { label = "Λ" },
    R3 = { label = "V" },
    R4 = C.switch("CRUIS", seen.cruise),
    R5 = C.switch("PROX", seen.proximity_assist),
    -- Top: what pulls at the ship.
    T1 = C.switch("G\nCOMP", seen.gravity_compensation),
    T2 = C.switch("WIND", seen.wind_compensation),
    T3 = C.switch("G\nSAFE", seen.g_safe),
    T4 = { label = "G\nRST" },
    T5 = { label = "CNTL", on = true },
  }))
end

local function center(g, seen)
  local flight, parts = seen.flight, {}
  if flight then
    if flight.force then
      table.insert(parts, C.pair("G", string.format("%.1f", flight.force)))
      table.insert(parts, C.pair("G PEAK", string.format("%.1f", flight.peak_force)))
    end
    table.insert(parts, C.pair("SPD", string.format("%d M/S", flight.speed)))
  else
    parts[1] = C.text("NO DATA")
  end
  C.column(g, parts, seen.colors, false)
end

return { buttons = buttons, draw = C.page, center = center }
