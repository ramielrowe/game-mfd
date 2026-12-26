-- What the pages below Trade show in the middle: what is left with all that is set, so that
-- the pilot sees it change.

local F = require("futuristic")
local P = require("prices")
local words = F.words

local X0, X1 = 180, 588
local LEFT, RIGHT = { align = "left" }, { align = "right" }

return function(g, l, trade)
  local count = #trade.goods
  if count == 0 then return P.nothing(g, l, trade) end
  words(g, X0 - 3, 143, tostring(count), F.BIG, l.ink,
    { align = "left", more = { if count == 1 then " kind of goods" else " kinds of goods", F.SAY, l.ink } })
  words(g, X0, 276, if trade.side == "sell" then "Best to sell" else "Dearest to buy", F.SMALL, l.quiet, LEFT)
  words(g, X1, 276, "Price", F.SMALL, l.quiet, RIGHT)
  for i = 1, math.min(count, 6) do
    local offer, y = trade.goods[i], 308 + (i - 1) * 36
    words(g, X0, y, F.fit(g, offer.name, 260, F.ROW), F.ROW, l.ink, LEFT)
    words(g, X1, y, F.price(offer.price), F.strong(F.ROW), l.ink, RIGHT)
  end
  P.foot(g, l, trade, X0, X1, "", "")
end
