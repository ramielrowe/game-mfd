-- Seat mode, in Futuristic: what the seat you are in is set to. Fly, Fight and Work each
-- have a page of it, and a pick goes back to the page you came from.

local F = require("futuristic")

-- The one that a pick leads to, if the game would say so. It says no more of a turret than
-- that you are in one.
local SEATS = {
  L1 = { "Flight", "flight", "v_set_flight_mode" },
  L2 = { "Guns", "guns", "v_set_guns_mode" },
  L3 = { "Scanning", "scan", "v_set_scan_mode" },
  L4 = { "Mining", "mining", "v_set_mining_mode" },
  L5 = { "Salvage", "salvage", "v_set_salvage_mode" },
  R1 = { "Quantum", "quantum", "v_set_quantum_mode" },
  R2 = { "Refuel", "refuel", "v_set_refuel_mode" },
  T1 = { "Turret 1", "turret", "v_enter_remote_turret_1" },
  T2 = { "Turret 2", "turret", "v_enter_remote_turret_2" },
  T3 = { "Turret 3", "turret", "v_enter_remote_turret_3" },
}

local function keys(seen, above)
  local at = { R5 = { page = above, kind = "page", open = true, name = "Seat\nmode" } }
  for button, seat in SEATS do
    local name, mode, action = table.unpack(seat)
    local state = if seen.seat_mode == mode then "on" else "off"
    -- Which turret it is isn't known.
    if not seen.seat_mode or (mode == "turret" and state == "on") then state = "unknown" end
    at[button] = { action = action, page = above, rests = true, kind = "toggle", state = state, name = name }
  end
  return F.tabs(seen, at)
end

local function center(g, seen)
  local l, mode = F.colors(seen), seen.seat_mode
  if not mode then
    if seen.connected then return F.say(g, l, 290, "No data", "The seat mode is not known") end
    return F.no_data(g, l)
  end
  if mode == "inactive" then return F.say(g, l, 296, "No seat mode", "Pick one") end
  F.disc(g, l.ink)
  F.words(g, F.CX, F.CY - 38, F.SEAT[mode], F.TITLE, l.on_ink)
  F.words(g, F.CX, F.CY + 18, "Seat mode", F.LABEL, l.on_ink)
end

-- The page below `above`.
return function(above)
  return { buttons = function(seen) return keys(seen, above) end, draw = F.keys, center = center }
end
