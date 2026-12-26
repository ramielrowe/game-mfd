-- Where to go with an ore, as Work and the page of one ore say it, in Futuristic.

local F = require("futuristic")
local P = require("prices")
local words = F.words

local O = { SELL_AT = 211, REFINE_AT = 239 }

-- What for, and the place with its system. If there isn't room for both, the first letter
-- of the system is enough. `right` stands at the end of the line.
local function way(g, l, y, x0, x1, what, place, system, right)
  local x, strong = x0 + 106, F.strong(F.LABEL)
  local room = x1 - x - (if right == "" then 0 else F.wide(g, right, strong) + 24)
  local tail = ""
  if system ~= "" then
    tail = ", " .. system
    if F.wide(g, place .. tail, F.LABEL) > room then
      tail = ", " .. string.match(system, "^" .. utf8.charpattern)
    end
  end
  words(g, x0, y, what, F.LABEL, l.quiet, { align = "left" })
  words(g, x, y, F.fit(g, place, room - F.wide(g, tail, F.LABEL), F.LABEL) .. tail, F.LABEL, l.ink, { align = "left" })
  words(g, x1, y, right, strong, l.ink, { align = "right" })
end

function O.sell(g, l, x0, x1, offer) way(g, l, O.SELL_AT, x0, x1, "Sell at", P.place(offer), offer.system, "") end

-- What a refinery makes of the ore.
function O.bonus(it)
  if not it.bonus then return "–" end
  return F.signed((if it.bonus > 0 then "+" else "") .. it.bonus)
end

-- Why there is no refinery to name. nil if there is one.
O.WITHOUT = { not_loaded = "Not loaded", not_known = "Not known" }

-- A refinery, and how much more than usual comes out there. If several are as good as the
-- best, how many. An amber bar stands before what is less than usual.
function O.refine(g, l, x0, x1, on)
  local y, why = O.REFINE_AT, O.WITHOUT[on.state]
  if why then return way(g, l, y, x0, x1, "Refine at", why, "", "") end
  local bonus = O.bonus(on)
  if on.equal > 1 then bonus = `{on.equal} at {bonus}` end
  if on.bonus and on.bonus < 0 then
    F.block(g, x1 - F.wide(g, bonus, F.strong(F.LABEL)) - 12, y + 2, 4, 22, 2, l.warn)
  end
  way(g, l, y, x0, x1, "Refine at", on.place, on.system, bonus)
end

return O
