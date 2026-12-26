-- Nothing, in Classic: for a dark screen. The frame stays, and so do the alerts.

local C = require("classic")

return { draw = function(g, seen) C.page(g, seen, {}) end }
