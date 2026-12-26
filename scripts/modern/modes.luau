-- What the seat is for, in Modern, and the remote turrets of the ship. NAV, WPN and UTIL each
-- have one of these pages, and a choice goes back up.

local K = require("common/keys")
local M = require("modern")

local MODES = {
  L1 = { "FLT", "flight" }, L2 = { "GUNS", "guns" }, L3 = { "SCAN", "scan" }, L4 = { "MINE", "mining" },
  L5 = { "SALV", "salvage" }, R1 = { "QT", "quantum" }, R2 = { "RFUEL", "refuel" },
}
local WORDS = {
  inactive = "NO MODE", flight = "FLIGHT", guns = "GUNS", turret = "TURRET", missile = "MISSILES",
  scan = "SCANNING", mining = "MINING", quantum = "QUANTUM", refuel = "REFUELING", salvage = "SALVAGE",
}

return function(above)
  local function buttons(seen)
    local legends = {
      -- The game doesn't say which turret you are in, so none of them lights up.
      R3 = M.open("TURRET 1", false), R4 = M.open("TURRET 2", false), R5 = M.open("TURRET 3", false),
      T3 = M.mode(seen, true),
    }
    for button, it in MODES do legends[button] = M.open(it[1], seen.seat_mode == it[2]) end
    return M.labels(K.seat_modes(seen, above), M.row(seen, legends))
  end
  local function center(p, seen)
    local mode = seen.seat_mode
    if mode then
      M.headline(p, "SEAT MODE NOW", WORDS[mode], 64, 330, {
        "A PRESS SETS THE MODE", `AND GOES BACK TO {M.PAGES[M.current(seen)]}`,
      })
    else
      M.headline(p, "SEAT MODE", M.UNKNOWN, 72, 330, { "NOT REPORTED", "YOU CAN STILL PICK ONE" })
    end
  end
  return { buttons = buttons, draw = M.page({ rails = { { "R3", "R5" } } }), center = M.center(center) }
end
