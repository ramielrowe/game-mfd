-- Modern's flight settings, below NAV: how the ship flies.

local F = require("figures")
local K = require("common/keys")
local M = require("modern")

local words, figure, text = M.words, M.figure, M.text

local function buttons(seen)
  local legends = {
    -- Left: how the ship answers to the stick.
    L1 = M.switch("COUPLED", seen.coupled),
    L2 = M.switch("STABILITY", seen.stability),
    L3 = M.switch("COMMAND", seen.command_behavior),
    L4 = M.switch("ESP", seen.esp),
    L5 = M.switch("LIGHT\nAMP", seen.light_amplification),
    -- Right: how fast it goes.
    R1 = M.switch("SPEED\nLIMIT", seen.speed_limiter),
    R4 = M.switch("CRUISE", seen.cruise),
    R5 = M.switch("PROX\nASSIST", seen.proximity_assist),
    -- Top: what pulls at the ship.
    T1 = M.switch("GRAVITY\nCOMP", seen.gravity_compensation),
    T2 = M.switch("WIND\nCOMP", seen.wind_compensation),
    T3 = M.switch("G\nSAFE", seen.g_safe),
    T4 = M.push("G\nRESET"),
    T5 = M.open("CNTL", true),
  }
  M.steps(legends, "R2", "R3", "LIMIT", true)
  return M.labels(K.flight_controls(seen), M.row(seen, legends))
end

local function center(p, seen)
  local flight = seen.flight
  if not flight then return M.no_data(p) end
  -- Not every ship reports it.
  local now, peak = M.UNKNOWN, M.UNKNOWN
  if flight.force then now, peak = string.format("%.1f", flight.force), string.format("%.1f", flight.peak_force) end
  M.lines(p, 384, 246, "G NOW", words(26, "dim", "center"), now, M.fitting(p, now, figure(104), 240), 74)
  M.stroke(p, M.along({}, { { 264, 392 }, { 504, 392 } }), 2, "rule")
  local speed, unit = F.speed(flight.speed)
  for y, it in { [426] = { "G PEAK", peak }, [478] = { "SPEED", `{speed} {unit}` } } do
    local style = words(24, "dim")
    text(p, 264, y, it[1], style)
    text(p, 504, y, it[2], M.fitting(p, it[2], figure(36, "data", "right"), 228 - M.width(p, it[1], style)))
  end
end

return {
  buttons = buttons,
  draw = M.page({ rails = { { "R1", "R2", steps = true } } }),
  center = M.center(center),
}
