-- What the pages about prices share, in Futuristic: the keys at the top, and how places,
-- amounts and prices are written.

local F = require("futuristic")
local words = F.words
local LEFT, RIGHT = { align = "left" }, { align = "right" }

local P = {}

-- What is set.

P.KINDS = {
  { "mineral", "Only minerals", "No minerals", "Mineral" },
  { "refined", "Only refined", "No refined", "Refined" },
  { "raw", "Only raw", "No raw", "Raw" },
  { "harvested", "Only harvested", "No harvested", "Harvested" },
  { "illegal", "Only illegal", "No illegal", "Illegal" },
}

function P.set(trade)
  local set, all = trade.filters, {}
  local function add(is, only, hide)
    if is ~= nil then table.insert(all, if is then only else hide) end
  end
  for _, kind in P.KINDS do add(set[kind[1]], kind[2], kind[3]) end
  if trade.side == "sell" then add(set.in_shops, "Only what shops sell", "Not what shops sell") end
  if set.box_size then table.insert(all, set.box_size .. " SCU boxes") end
  return all
end

-- The words with commas between them. Only the first begins with a capital.
function P.sentence(all)
  local text = ""
  for i, word in all do
    text ..= if i == 1 then word else ", " .. string.lower(string.sub(word, 1, 1)) .. string.sub(word, 2)
  end
  return text
end

local function chosen_planets(trade)
  local only, hidden, first = 0, 0, nil
  for _, planet in trade.planets do
    if planet.set == true then
      only += 1
      first = first or planet.name
    elseif planet.set == false then
      hidden += 1
    end
  end
  if only == 1 then return first end
  if only > 1 then return `{only} of {#trade.planets}` end
  return if hidden > 0 then `All but {hidden}` else "All"
end

-- The keys at the top of Trade and of the pages below it. The one of the page that is open
-- is lit, and goes back.
function P.top(seen)
  local trade = seen.trade
  local system = table.find(trade.systems, trade.system)
  local set = #P.set(trade)
  local function page(name, page, value)
    local open = page == seen.page
    return { page = if open then "trade" else page, kind = "page", open = open, name = name, value = value }
  end
  return {
    T1 = { prices = "system", kind = "choice", n = #trade.systems + 1, lit = (system or 0) + 1,
      name = "System", value = trade.system or "All" },
    T2 = { prices = "price", kind = "choice", n = 2, lit = if trade.side == "sell" then 1 else 2,
      name = "Where to", value = if trade.side == "sell" then "Sell" else "Buy" },
    -- Without a system there are none to choose.
    T3 = if system or seen.page == "planets" then page("Planets", "planets", chosen_planets(trade)) else nil,
    T4 = page("Filters", "filters", if set == 0 then "None" else `{set} set`),
    T5 = { prices = "reset", kind = "once", name = "Clear\nall" },
  }
end

-- A key for any, only these, or all but these. `does` is what a press does.
function P.three(name, set, does)
  does.kind, does.n, does.name = "choice", 3, name
  does.lit = if set == nil then 1 elseif set then 2 else 3
  does.value = ({ "Any", "Only", "Hide" })[does.lit]
  return does
end

local BY_ITSELF = "The app tries again by itself"
local TROUBLE = {
  no_key = { "No UEX key", "Open Settings from the tray icon" },
  no_connection = { "No connection to UEX", "Check your internet connection" },
  key_rejected = { "Key rejected", "Open Settings from the tray icon" },
  blocked = { "UEX blocked us", BY_ITSELF },
  rate_limited = { "UEX asked us to wait", BY_ITSELF },
  uex_error = { "UEX has a problem", BY_ITSELF },
}

-- Why there is nothing to list, in the middle of the page.
function P.nothing(g, l, trade)
  local wrong = TROUBLE[trade.status]
  if trade.age then return F.say(g, l, 296, "No matches", "Clear all brings everything back") end
  if wrong then return F.say(g, l, 296, wrong[1], wrong[2]) end
  F.say(g, l, 296, "Loading prices")
end

-- At the bottom: what is wrong, or how old the prices are, and where you are.
function P.foot(g, l, trade, x0, x1, left, right)
  local text, x, color = "Age not known", x0, l.quiet
  if trade.age == "minutes" then text = trade.age_count .. " min old" end
  if trade.age == "hours" then text = trade.age_count .. " h old" end
  local wrong = TROUBLE[trade.status]
  if wrong then
    F.block(g, x0, 646, 10, 10, 5, l.warn)
    text, x, color = wrong[1], x0 + 18, l.ink
  end
  if left ~= "" then text = `{text}. {left}` end
  words(g, x, 638, text, F.SMALL, color, LEFT)
  words(g, x1, 638, right, F.SMALL, l.quiet, RIGHT)
end

function P.per_scu(g, x, y, price, color)
  words(g, x - 3, y, F.price(price), F.BIG, color, { align = "left", more = { " per SCU", F.SAY, color } })
end

-- The place, without the system that a gateway has in its name.
function P.place(offer)
  local tail = ` ({offer.system})`
  return table.concat(string.split(offer.terminal, tail))
end

function P.amount(offer) return if offer.amount then F.amount(offer.amount) else "–" end

-- Almost nothing stands on amber. No word says so: the room is for the place.
function P.put_amount(g, l, x, y, offer, color)
  local text = P.amount(offer)
  if offer.scarce then
    local w = F.wide(g, text, F.ROW)
    F.block(g, x - w - 7, y - 1, w + 14, 28, 8, l.warn)
    color = l.on_warn
  end
  words(g, x, y, text, F.ROW, color, RIGHT)
end

return P
