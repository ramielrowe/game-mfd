-- The seat modes in Classic, laid out like the F-16's master menu, and the remote turrets of
-- the ship. NAV, WPN and UTIL each have one of these pages, and a choice goes back up.

local C = require("classic")
local K = require("common/keys")

return function(above)
  local function buttons(seen)
    local function mode(name, mode) return { label = name, on = seen.seat_mode == mode } end
    return C.labels(K.seat_modes(seen, above), C.row(seen, {
      L1 = mode("FLT", "flight"),
      L2 = mode("GUNS", "guns"),
      L3 = mode("SCAN", "scan"),
      L4 = mode("MINE", "mining"),
      L5 = mode("SALV", "salvage"),
      R1 = mode("QT", "quantum"),
      R2 = mode("RFUEL", "refuel"),
      -- The game doesn't say which turret the pilot is in.
      R3 = { label = "TRRT 1" },
      R4 = { label = "TRRT 2" },
      R5 = { label = "TRRT 3" },
      T3 = C.mode(seen, true),
    }))
  end
  return { buttons = buttons, draw = C.page }
end
