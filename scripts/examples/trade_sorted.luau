-- Futuristic's Trade page with one key more: Sort. The app knows nothing about it.
-- To try it, put this file in the place of `futuristic/trade.luau`.

local F = require("futuristic")
local words = F.words

-- Where the list begins and ends, and where its amounts end. Lines of it on a page.
local X0, X1, AMOUNT, LINES = 156, 736, 466, 11
local COLUMNS = { X0, X0 + 222, X0 + AMOUNT, X1 }
local LEFT, RIGHT = { align = "left" }, { align = "right" }

-- What is set.

local KINDS = {
  { "mineral", "Only minerals", "No minerals", "Mineral" },
  { "refined", "Only refined", "No refined", "Refined" },
  { "raw", "Only raw", "No raw", "Raw" },
  { "harvested", "Only harvested", "No harvested", "Harvested" },
  { "illegal", "Only illegal", "No illegal", "Illegal" },
}

local function filter_words(trade)
  local set, all = trade.filters, {}
  local function add(is, only, hide)
    if is ~= nil then table.insert(all, if is then only else hide) end
  end
  for _, kind in KINDS do add(set[kind[1]], kind[2], kind[3]) end
  if trade.side == "sell" then add(set.in_shops, "Only what shops sell", "Not what shops sell") end
  if set.box_size then table.insert(all, set.box_size .. " SCU boxes") end
  return all
end

-- The words with commas between them. Only the first begins with a capital.
local function sentence(all)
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

-- The order of the list. The app keeps what was picked, for each screen.

local SORTS = {
  { "price", "Price" },
  { "amount", "Amount", function(a, b)
    if (a.amount or 0) ~= (b.amount or 0) then return (a.amount or 0) > (b.amount or 0) end
    return a.name < b.name
  end },
  { "name", "Name", function(a, b) return a.name < b.name end },
}

-- What the app shows, with the goods in our order. So the line is another one too.
local function sorted(seen)
  local trade, by = table.clone(seen.trade), 1
  for i, sort in SORTS do
    if sort[1] == seen.memory.sort then by = i end
  end
  if by > 1 then
    trade.goods = table.clone(trade.goods)
    table.sort(trade.goods, SORTS[by][3])
    -- Until one is picked, it is the first.
    local was = trade.chosen and seen.trade.goods[trade.line]
    trade.line = if was then table.find(trade.goods, was) else 1
  end
  return trade, by
end

-- The keys.

local function keys(seen)
  local trade, by = sorted(seen)
  -- Picks the goods that many lines on, but none past an end.
  local function choose(line) return trade.goods[math.clamp(line, 1, #trade.goods)].name end
  local system = table.find(trade.systems, trade.system)
  local set = #filter_words(trade)
  local at = {
    [19] = { trade = "system", kind = "choice", n = #trade.systems + 1, lit = (system or 0) + 1,
      name = "System", value = trade.system or "All" },
    [18] = { trade = "price", kind = "choice", n = 2, lit = if trade.side == "sell" then 1 else 2,
      name = "Where to", value = if trade.side == "sell" then "Sell" else "Buy" },
    -- Without a system there are none to choose.
    [17] = if system then { goes_to = "planets", kind = "page", name = "Planets", value = chosen_planets(trade) }
      else nil,
    [16] = { goes_to = "filters", kind = "page", name = "Filters", value = if set == 0 then "None" else `{set} set` },
    [15] = { trade = "reset", kind = "once", name = "Clear\nall" },
    -- Another order begins at its top.
    [3] = { remember = { sort = SORTS[by % #SORTS + 1][1] }, choose = "", kind = "choice", n = #SORTS, lit = by,
      name = "Sort", value = SORTS[by][2] },
  }
  if #trade.goods > 0 then
    at[0] = { choose = choose(trade.line - 1), kind = "step", up = true, name = "Up" }
    at[1] = { choose = choose(trade.line + 1), kind = "step", name = "Down" }
    -- In the details to the next one, and in the list to the top of a page.
    local page, by_one = (trade.line - 1) // LINES, trade.expanded
    if by_one or page > 0 then
      at.gain_up = { choose = choose(if by_one then trade.line - 1 else (page - 1) * LINES + 1) }
    end
    if by_one or (page + 1) * LINES < #trade.goods then
      at.gain_down = { choose = choose(if by_one then trade.line + 1 else (page + 1) * LINES + 1) }
    end
  end
  if #trade.goods > 0 or trade.expanded then
    -- The app opens the one that is picked. If none is, it doesn't know which we show.
    local pick = if #trade.goods > 0 and not trade.chosen then choose(1) else nil
    at[2] = { choose = pick, trade = "expand", kind = "page", open = trade.expanded, name = "Details" }
  end
  for i, page in seen.row do at[4 + i] = { row = i, kind = "tab", name = page.name, on = page.on } end
  return at
end

-- Words that the list and the details share.

local BY_ITSELF = "The app tries again by itself"
local TROUBLE = {
  no_key = { "No UEX key", "Put your key in uexkeys.txt" },
  no_connection = { "No connection to UEX", "Check your internet connection" },
  key_rejected = { "Key rejected", "Check the key in uexkeys.txt" },
  blocked = { "UEX blocked us", BY_ITSELF },
  rate_limited = { "UEX asked us to wait", BY_ITSELF },
  uex_error = { "UEX has a problem", BY_ITSELF },
}

local function nothing(g, l, trade)
  local wrong = TROUBLE[trade.status]
  if trade.age then return F.say(g, l, 296, "No matches", "Clear all brings everything back") end
  if wrong then return F.say(g, l, 296, wrong[1], wrong[2]) end
  F.say(g, l, 296, "Loading prices")
end

-- At the bottom: what is wrong, or how old the prices are, and where you are.
local function foot(g, l, trade, left, right)
  local text, x, color = "Age not known", X0, l.quiet
  if trade.age == "minutes" then text = trade.age_count .. " min old" end
  if trade.age == "hours" then text = trade.age_count .. " h old" end
  local wrong = TROUBLE[trade.status]
  if wrong then
    F.block(g, X0, 646, 10, 10, 5, l.warn)
    text, x, color = wrong[1], X0 + 18, l.ink
  end
  if left ~= "" then text = `{text}. {left}` end
  words(g, x, 638, text, F.SMALL, color, LEFT)
  words(g, X1, 638, right, F.SMALL, l.quiet, RIGHT)
end

local function per_scu(g, x, y, price, color)
  words(g, x - 3, y, F.price(price), F.BIG, color, { align = "left", more = { " per SCU", F.SAY, color } })
end

local function room_beside(g, price) return X1 - X0 - F.wide(g, F.price(price), F.BIG) - F.wide(g, " per SCU", F.SAY) end

-- The place, without the system that a gateway has in its name.
local function place(offer)
  local tail = ` ({offer.system})`
  return table.concat(string.split(offer.terminal, tail))
end

local function amount(offer) return if offer.amount then F.amount(offer.amount) else "–" end

-- Almost nothing stands on amber. No word says so: the room is for the place.
local function put_amount(g, l, y, offer, color)
  local text = amount(offer)
  if offer.scarce then
    local w = F.wide(g, text, F.ROW)
    F.block(g, COLUMNS[3] - w - 7, y - 1, w + 14, 28, 8, l.warn)
    color = l.on_warn
  end
  words(g, COLUMNS[3], y, text, F.ROW, color, RIGHT)
end

-- The list.

local function list(g, l, trade)
  local on, sells = trade.goods[trade.line], trade.side == "sell"
  local wants = if sells then "Wants" else "Has"

  -- The one you are on. A long place takes two lines.
  words(g, X0, 104, F.fit(g, on.name, 576, F.TANK), F.TANK, l.ink, LEFT)
  per_scu(g, X0, 143, on.price, l.ink)
  local room = room_beside(g, on.price) - 16
  local at = F.fit(g, if trade.system then place(on) else `{place(on)}, {on.system}`, 2 * room, F.SMALL)
  if F.wide(g, at, F.LABEL) * 24 / 22 <= room then
    words(g, X1, 160, at, F.LABEL, l.ink, RIGHT)
  else
    local first = at
    while F.wide(g, first, F.SMALL) > room do
      local shorter = string.match(first, "^(.*) ")
      if not shorter then break end
      first = shorter
    end
    local rest = string.gsub(string.sub(at, #first + 1), "^%s+", "")
    words(g, X1, 136, F.fit(g, first, room, F.SMALL), F.SMALL, l.ink, RIGHT)
    words(g, X1, 161, F.fit(g, rest, room, F.SMALL), F.SMALL, l.ink, RIGHT)
  end
  local there = if on.amount then `{wants} {F.grouped(on.amount)} SCU`
    elseif sells then "Demand not known" else "Stock not known"
  words(g, X1, 188, there, F.SMALL, l.quiet, RIGHT)

  -- The rows never move: the line does.
  for i, head in { "Goods", if sells then "Sell at" else "Buy at", wants, "Price" } do
    words(g, COLUMNS[i], 232, head, F.SMALL, l.quiet, if i > 2 then RIGHT else LEFT)
  end
  local page = (trade.line - 1) // LINES
  for i = 1, LINES do
    local offer = trade.goods[page * LINES + i]
    if not offer then break end
    local y = 258 + (i - 1) * 34
    local top, ink, quiet, kind = y + 5, l.ink, l.quiet, F.ROW
    if page * LINES + i == trade.line then
      ink, quiet, kind = l.on_ink, l.on_ink, F.strong(F.ROW)
      F.block(g, X0 - 10, y, X1 - X0 + 20, 34, 8, l.ink)
    end
    words(g, X0, top, F.fit(g, offer.name, 216, kind), kind, ink, LEFT)
    -- The first letter of the system is enough. It takes room too.
    local system, beside = "", 18
    if not trade.system then
      beside = 38
      local letter = string.match(offer.system, "^" .. utf8.charpattern)
      if letter then system = ", " .. letter end
    end
    local room = COLUMNS[3] - COLUMNS[2] - F.wide(g, amount(offer), F.ROW) - beside
    words(g, COLUMNS[2], top, F.fit(g, place(offer), room, F.SMALL) .. system, F.SMALL, quiet, LEFT)
    put_amount(g, l, top, offer, quiet)
    words(g, X1, top, F.price(offer.price), F.strong(F.ROW), ink, RIGHT)
  end

  local set = filter_words(trade)
  local said = sentence(set)
  if utf8.len(said) > 26 then said = `{#set} filters set` end
  foot(g, l, trade, said, `Page {page + 1} of {math.ceil(#trade.goods / LINES)}`)
end

-- The details.

-- What may be in the way of an offer, so that the pilot can tell.
local function limits(trade)
  local size = trade.filters.box_size
  return (if trade.system then " here" else "") .. (if size then ` in {size} SCU` else "")
end

-- In lines of whole words, each no wider than `room` unless it is one word.
local function wrapped(g, text, room)
  local lines = {}
  for _, word in string.split(text, " ") do
    local longer = if #lines > 0 then `{lines[#lines]} {word}` else nil
    if longer and F.wide(g, longer, F.SMALL) <= room then
      lines[#lines] = longer
    else
      table.insert(lines, word)
    end
  end
  return lines
end

-- If it can only be sold or only be bought: the best price for that, and where.
local function only(g, l, trade, to, offer)
  per_scu(g, X0 + 6, 146, offer.price, l.on_ink)
  local room = room_beside(g, offer.price) - 12 - 16
  local at = `{to} {place(offer)}`
  local lines = wrapped(g, if trade.system then at else `{at}, {offer.system}`, room)
  if #lines > 3 then lines = wrapped(g, at, room) end
  -- One or two stand at the foot of the price. Three need all the room below the kinds.
  local last, pitch = 185, 25
  if #lines > 2 then last, pitch = 192, 23 end
  local count = math.min(#lines, 3)
  for i = 1, count do
    local text = F.fit(g, lines[i], room, F.SMALL)
    words(g, X1 - 6, last - pitch * (count - i), text, F.SMALL, l.on_ink, RIGHT)
  end
end

-- The five best places on one side of the market.
local function offers(g, l, trade, y, at, much, none, all)
  words(g, X0, y, if #all > 5 then `{at}, 5 of {#all}` else at, F.SMALL, l.quiet, LEFT)
  if #all == 0 then return words(g, X0, y + 34, none .. limits(trade), F.SAY, l.ink, LEFT) end
  words(g, COLUMNS[3], y, much, F.SMALL, l.quiet, RIGHT)
  words(g, X1, y, "Price", F.SMALL, l.quiet, RIGHT)
  for i = 1, math.min(#all, 5) do
    local offer, y = all[i], y + 29 + (i - 1) * 32
    local kind = if i == 1 then F.strong(F.ROW) else F.ROW
    -- The system stands behind the place, or else the amount.
    local max = if trade.system then AMOUNT - F.wide(g, amount(offer), F.ROW) - 18 else 215
    words(g, X0, y, F.fit(g, place(offer), max, kind), kind, l.ink, LEFT)
    if not trade.system then
      words(g, COLUMNS[2], y, F.fit(g, offer.system, 100, F.ROW), F.ROW, l.quiet, LEFT)
    end
    put_amount(g, l, y, offer, l.quiet)
    words(g, X1, y, F.price(offer.price), F.strong(F.ROW), l.ink, RIGHT)
  end
end

local function details(g, l, trade)
  local market, kinds = trade.market, {}
  for _, kind in KINDS do
    if market.kinds[kind[1]] then table.insert(kinds, kind[4]) end
  end
  kinds = sentence(kinds)

  -- The chosen line of the list, grown.
  F.block(g, X0 - 10, 104, X1 - X0 + 20, 118, F.CORNER, l.ink)
  local tank = F.strong(F.TANK)
  words(g, X0 + 6, 112, F.fit(g, market.name, 530 - F.wide(g, kinds, F.SMALL), tank), tank, l.on_ink, LEFT)
  words(g, X1 - 6, 117, kinds, F.SMALL, l.on_ink, RIGHT)
  local sell, buy = market.sell[1], market.buy[1]
  if sell and buy then
    local margin = sell.price - buy.price
    local word = if margin < 0 then " loss per SCU" else " margin per SCU"
    words(g, X0 + 3, 146, F.price(math.abs(margin)), F.BIG, l.on_ink,
      { align = "left", more = { word, F.SAY, l.on_ink } })
  elseif sell then
    only(g, l, trade, "Sell at", sell)
  elseif buy then
    only(g, l, trade, "Buy at", buy)
  else
    words(g, X0 + 6, 160, "Not traded" .. limits(trade), F.TITLE, l.on_ink, LEFT)
  end

  offers(g, l, trade, 238, "Sell at", "Wants", "Nobody buys it", market.sell)
  offers(g, l, trade, 440, "Buy at", "Has", "Not for sale", market.buy)
  local on = trade.goods[trade.line]
  local listed = on and (not trade.chosen or trade.chosen == on.name)
  foot(g, l, trade, "", if listed then `{trade.line} of {#trade.goods}` else "Not in the list")
end

local function middle(g, seen)
  local l, trade = F.colors(seen), sorted(seen)
  if trade.age and trade.market then return details(g, l, trade) end
  if trade.goods[trade.line] then return list(g, l, trade) end
  nothing(g, l, trade)
end

return {
  buttons = keys,
  draw = function(g, seen) F.keys(g, seen, keys(seen), F.SHORT) end,
  middle = middle,
}
