-- Prices in Modern: their words, lists with columns, the line below them, what stands in their
-- place when there is nothing to list, and the answer above.
--
-- The answer is what a page of prices is asked for: a name, the one figure that counts, and
-- where that is.

local M = require("modern")
local F = require("figures")

local S = {}

local words, figure, text, lines, width = M.words, M.figure, M.text, M.lines, M.width
local NAME = M.NAME

-- The line below a list.
local LIST_FOOT = 625

-- Words.

-- The lists cut what doesn't fit, and what is left has to tell these apart.
function S.commodity(p, name)
  return p.g.upper(table.concat(string.split(name, "Ammunition - Size "), "Ammo S"))
end

-- The name of a terminal. That of a gateway has its star system in it, which stands beside it.
function S.terminal(p, offer)
  return p.g.upper(table.concat(string.split(offer.terminal, ` ({offer.system})`)))
end

-- The first letter of a star system.
function S.initial(p, system)
  local after = utf8.offset(system, 2)
  return p.g.upper(if after then string.sub(system, 1, after - 1) else system)
end

-- A place and its star system, as far as that is known.
function S.whereabouts(p, place, system)
  return if system == "" then place else `{place}, {p.g.upper(system)}`
end

-- What a shop wants or has. It doesn't always say.
function S.amount(offer) return if offer.amount then F.short(offer.amount) else "-" end
-- The name of that column.
function S.amount_name(buy) return if buy then "STOCK" else "DMND" end

-- The bonus of a refinery with its sign. 0 is neither more nor less than usual.
function S.bonus(bonus)
  if not bonus then return "-" end
  return (if bonus > 0 then "+" else "") .. string.format("%d", bonus)
end

-- Lists.

-- The items on the page of `count` that the line is on, and the place of the first.
function S.shown(items, line, count)
  local first = (line - 1) // count * count + 1
  return table.move(items, first, math.min(first + count - 1, #items), 1, {}), first
end

function S.page(items, line, count)
  return `PAGE {(line - 1) // count + 1}/{math.max(math.ceil(#items / count), 1)}`
end

-- A column: its name, where it begins, how wide it is, and its type.
function S.column(name, x, w, style) return { name = name, x = x, w = w, style = style } end

-- Half of the edge of the selected line stands left of the list. Further left it would meet
-- the frame of a button, further right the text.
local EDGE = 6

-- The names of the columns at `y`, a line, and the rows. Each has its `cells`, perhaps what is
-- `marked` with a colour of its own, by the number of the column, and whether it is `selected`:
-- that one stands on a dark ground with a bright edge.
function S.table(p, x, y, w, pitch, columns, rows)
  local function at(column) return if column.style.align == "right" then column.x + column.w else column.x end
  for _, column in columns do
    text(p, at(column), y, column.name, words(NAME, "dim", column.style.align))
  end
  M.stroke(p, M.along({}, { { x, y + 19 }, { x + w, y + 19 } }), 2, "rule")
  for i, row in rows do
    local middle = y + 24 + pitch * (i - 0.5)
    if row.selected then
      M.fill(p, x, middle - pitch / 2, w, pitch, "chosen")
      M.fill(p, x - EDGE / 2, middle - pitch / 2, EDGE, pitch, "key")
    end
    for k, column in columns do
      local cell = row.cells[k]
      if cell == "" then continue end
      local own = if row.marked then row.marked[k] else nil
      local ink = own or column.style.ink
      if row.selected and own ~= "caution" then ink = "data" end
      text(p, at(column), middle, M.cut(p, cell, column.style, column.w), M.with(column.style, { ink = ink }))
    end
  end
end

-- Why there are no prices, or nothing to list: the word for it, and what to do about it.

local FAULTS = {
  no_key = { "NO UEX KEY", "ADD YOUR KEY IN SETTINGS", "FROM THE TRAY ICON" },
  key_rejected = { "KEY REJECTED", "UEX DID NOT ACCEPT THE KEY", "CHECK IT IN SETTINGS" },
  no_connection = { "NO CONNECTION", "UEX CANNOT BE REACHED", "CHECK YOUR INTERNET" },
  rate_limited = { "RATE LIMITED", "UEX ASKED FOR A PAUSE", "THE APP TRIES AGAIN" },
  blocked = { "UEX BLOCKED", "THE SITE TURNED US AWAY", "THE APP TRIES AGAIN" },
  uex_error = { "UEX ERROR", "SOMETHING IS WRONG AT UEX", "THE APP TRIES AGAIN" },
}
local MISSING = {
  loading = { "LOADING", "THE FIRST PRICES", "ARE ON THEIR WAY" },
  no_matches = { "NO MATCHES", "NOTHING FITS YOUR CHOICES", "RESET CLEARS THEM" },
  nothing = { "NO PRICES", "UEX HAS NOTHING TO LIST", "" },
  no_ore = { "NO ORE PRICES", "UEX HAS NONE TO LIST", "" },
  no_system = { "SELECT A SYSTEM", "PRESS SYSTEM TO PICK ONE", "THEN CHOOSE ITS PLANETS" },
}

-- Why a list is empty, which can be because of what the pilot has `chosen`.
function S.why_empty(trade, chosen)
  if trade.age then return if chosen then "no_matches" else "nothing" end
  return if FAULTS[trade.status] then trade.status else "loading"
end

-- Says it in the middle, at `x`. `choices` are the filters in words.
function S.message(p, x, why, choices)
  local fault = FAULTS[why]
  local it = fault or MISSING[why]
  local y, style = 320, figure(50, if fault then "caution" else "data", "center")
  if fault then
    local w = width(p, it[1], style) + 44
    M.frame(p, x - w / 2, y - 38, w, 76, 4, "caution")
  end
  text(p, x, y, it[1], style)
  local help = { it[2] }
  if why == "no_matches" and choices ~= "" then table.insert(help, choices) end
  table.insert(help, it[3])
  for i, line in help do text(p, x, y + 76 + (i - 1) * 36, line, words(26, "data", "center")) end
end

local function age(trade)
  if trade.age == "minutes" then return `FETCHED {trade.age_count} MIN AGO` end
  if trade.age == "hours" then return `FETCHED {trade.age_count} H AGO` end
  return "AGE UNKNOWN"
end

-- The line below a list, from `left` to `right`: how old the prices are, a note, and the place
-- in the list. What is wrong with the updates goes first, in a frame, and has the room of the
-- note.
function S.footer(p, left, right, trade, note, place)
  -- Without prices, what is wrong has the middle of the page.
  if not trade.age then return end
  local y, fault, x = LIST_FOOT, FAULTS[trade.status], left
  text(p, right, y, place, words(NAME, "dim", "right"))
  if fault then
    local style = figure(NAME, "caution", "center")
    local w = math.ceil(width(p, fault[1], style)) + 20
    M.frame(p, x, y - 15, w, 30, 3, "caution")
    text(p, x + w / 2, y, fault[1], style)
    x += w + 14
  end
  text(p, x, y, age(trade), words(NAME, if fault then "data" else "dim"))
  if not fault then text(p, 450, y, note, words(NAME, "data", "center")) end
end

-- The answer.

-- Where its name, its figure and its place are, unless a page says otherwise.
S.ANSWER_NAME, S.ANSWER_FIGURE, S.ANSWER_PLACE = 115, 155, 195
-- Between two texts on a line, and the smallest that a name is written.
local GAP, NAME_LEAST = 20, 24

-- As large as fits in `room`, but no smaller than `least`.
local function fitting(p, size, least, it, room)
  local style = M.fitting(p, it, words(size), room)
  return if style.size < least then words(least) else style
end

-- The name. It is cut when it would be too small.
function S.answer_name(p, y, x, name, room)
  local style = fitting(p, 28, NAME_LEAST, name, room)
  text(p, x, y, M.cut(p, name, style, room), style)
end

-- The figure. Gives the place where what stands beside it begins.
function S.answer_figure(p, y, x, it)
  local style = figure(50)
  text(p, x - 2, y, it, style)
  return x - 2 + width(p, it, style) + 13
end

-- What the figure at `y` is, at its foot.
function S.answer_unit(p, y, x, it) text(p, x, y + 10, it, words(NAME, "dim")) end

-- The kinds of cargo, at the right end of the line of `name`. They are cut before that is: the
-- page is about it. Gives the room that is left for the name.
function S.answer_kinds(p, left, right, name, kinds)
  local all = right - left
  if kinds == "" then return all end
  local style = words(NAME, "dim", "right")
  local least = width(p, name, words(NAME_LEAST))
  local cut = M.cut(p, kinds, style, math.max(all - GAP - least, width(p, "MINERAL.", style)))
  text(p, right, S.ANSWER_NAME, cut, style)
  return all - GAP - width(p, cut, style)
end

-- The place, on a line of its own below the figure.
function S.answer_place(p, x, place, room)
  local style = fitting(p, 24, 20, place, room)
  text(p, x, S.ANSWER_PLACE, M.cut(p, place, style, room), style)
end

-- What the figure is, and the place, both beside it. Of the two places, the first one if it
-- fits.
function S.answer_beside(p, x, unit, whole, short, room)
  local place = if width(p, whole, words(20)) <= room then whole else short
  local style = fitting(p, NAME, 20, place, room)
  lines(p, x, S.ANSWER_FIGURE - 11, unit, words(NAME, "dim"), M.cut(p, place, style, room), style, 24)
end

-- An offer opened up, but for the place: all of what the list has to cut. Its name is at `y`.
function S.best(p, y, left, right, on, buy)
  local wanted = if on.amount then F.money(on.amount) .. " SCU" else S.amount(on)
  -- How much of it there is, at the end of the line of the name.
  local style = words(NAME, if on.scarce then "caution" else "data", "right")
  local dim, title = words(NAME, "dim", "right"), S.amount_name(buy)
  local x = right - width(p, wanted, style) - 8
  text(p, right, y, wanted, style)
  text(p, x, y, title, dim)
  S.answer_name(p, y, left, S.commodity(p, on.name), x - width(p, title, dim) - GAP - left)
  local middle = y + S.ANSWER_FIGURE - S.ANSWER_NAME
  S.answer_unit(p, middle, S.answer_figure(p, middle, left, F.money(on.price)), "PER SCU")
end

-- Where to go with an ore. `way` says what for, the place, and its star system. That is only a
-- letter where there is no room for all of it, and then the place is cut. `way.right` stands at
-- the end of the line, in the colour `way.ink`.
function S.way(p, left, right, y, way)
  text(p, left, y, way.what, words(NAME, "dim"))
  local x = left + 82
  local room = right - x
  if way.right then
    local style = figure(24, way.ink, "right")
    text(p, right, y, way.right, style)
    room -= width(p, way.right, style) + GAP
  end
  local whole = S.whereabouts(p, way.place, way.system)
  local style = M.fitting(p, whole, words(24), room)
  if style.size >= 20 then return text(p, x, y, whole, style) end
  style = words(20)
  local letter = S.initial(p, way.system)
  local place = M.cut(p, way.place, style, room - width(p, letter, style) - 8)
  text(p, x, y, place, style)
  text(p, x + width(p, place, style) + 8, y, letter, style)
end

function S.sell_way(p, on) return { what = "SELL", place = S.terminal(p, on), system = on.system } end

-- A refinery for an ore. If several are as good as the best, how many.
function S.refine_way(p, it)
  if it.state == "not_loaded" then return { what = "REFINE", place = "NO DATA", system = "" } end
  if it.state == "not_known" then return { what = "REFINE", place = "NOT KNOWN", system = "" } end
  local bonus = S.bonus(it.bonus)
  return {
    what = "REFINE", place = p.g.upper(it.place), system = it.system,
    right = if it.equal > 1 then `{it.equal} AT {bonus}` else bonus,
    -- Less than usual is worth a second look.
    ink = if it.bonus and it.bonus < 0 then "caution" else "data",
  }
end

-- Says why there are no ores, in the middle between `left` and `right`.
function S.no_ores(p, left, right, trade)
  -- The choices on TRDE change nothing here.
  local why = S.why_empty(trade, false)
  S.message(p, (left + right) / 2, if why == "nothing" then "no_ore" else why, "")
  S.footer(p, left, right, trade, "", "")
end

return S
