-- Futuristic's Flight settings: what the ship does for you, and the force you feel.

local F = require("futuristic")

-- How long the keys are. Their words are long.
local DEEP = 212

-- The names are the game's own, so that a pilot finds them in its key settings.
local SETTINGS = {
  L1 = { "light_amplification", "Light\namplification" },
  L2 = { "wind_compensation", "Wind\ncompensation" },
  L3 = { "gravity_compensation", "Gravity\ncompensation" },
  L4 = { "proximity_assist", "Proximity\nassist" },
  L5 = { "command_behavior", "Command\nbehavior" },
  T1 = { "esp", "ESP" },
  T2 = { "g_safe", "G-force\nsafety" },
  T3 = { "cruise", "Cruise\nmode" },
  T4 = { "coupled", "Coupled" },
  T5 = { "stability", "Stability\nassist" },
  R3 = { "speed_limiter", "Speed\nlimiter" },
}

local function keys(seen)
  local at = {
    R1 = { action = "v_ifcs_speed_limiter_up", kind = "step", up = true, name = "Limit\nup" },
    R2 = { action = "v_ifcs_speed_limiter_down", kind = "step", name = "Limit\ndown" },
    R4 = { page = "fly", kind = "page", open = true, name = "Flight\nsettings" },
    R5 = { action = "v_ifcs_reset_gmeter_max", kind = "once", name = "Reset\npeak" },
  }
  for button, setting in SETTINGS do
    at[button] = F.toggle(setting[1], seen[setting[1]], setting[2], "on", "off")
  end
  if at.T1 then at.T1.hint = "Aim help" end
  return F.tabs(seen, at)
end

local function force(x) return F.signed(string.format("%.1f", x)) end

local function center(g, seen)
  local l, flight = F.colors(seen), seen.flight
  if not flight then return F.no_data(g, l) end
  local at = F.CX
  if flight.force then
    F.disc(g, l.ink)
    -- It keeps one size, whatever it is, and its digits stand still.
    local figure = force(flight.force)
    local kind = F.hero(math.max(utf8.len(figure), 4))
    local half = kind.size * 0.56
    F.words(g, F.CX, F.CY - 11 - half, figure, kind, l.on_ink, { steady = true })
    F.words(g, F.CX, F.CY - 11 - half + math.round(56 + half), "g now", F.LABEL, l.on_ink)
    F.figure(g, l, 312, 450, force(flight.peak_force), "g", "Peak")
    at = 456
  else
    F.words(g, F.CX, F.CY - 14, "No g reading", F.SAY, l.quiet)
  end
  local value, unit = F.speed(flight.speed)
  F.figure(g, l, at, 450, value, unit, "Speed")
end

return {
  buttons = keys,
  draw = function(g, seen, keys) F.keys(g, seen, keys, DEEP, DEEP) end,
  center = center,
  keys = { DEEP, DEEP },
}
