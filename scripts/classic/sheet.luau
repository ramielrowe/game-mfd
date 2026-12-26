-- Prices in columns, in Classic. Above every list is its answer, which is what a pilot looks
-- at the page for: in a box, as the F-16 has one around the threats that HARM detects. A
-- filled line is the selected one.
--
-- Columns are counted in letters, as all of them are as wide as each other.

local C = require("classic")

local S = {}

-- From one line to the next, and the top of the two below a list: a note, and the age of the
-- prices with the page. All from the top of the frame.
S.ROW = 29
S.NOTE = 581
S.LAST = S.NOTE + S.ROW

-- How far the fill of a line and the box reach past the columns. From the edge of the box to
-- its texts, and the least between two of them.
local MARGIN, BOX, GAP = 4, 14, 20
-- The box: its top, the line of its name with the edges, and each line below that. The places
-- begin behind the words.
local TOP, NAME, LINE, PLACES = 82, 60, 31, 7

-- Words.

-- The first letters. Unlike in the middle of a page, spaces at the end stay.
local function cut(text, letters)
  local after = utf8.offset(text, letters + 1)
  return if after then string.sub(text, 1, after - 1) else text
end
S.cut = cut

-- With commas between the thousands.
function S.grouped(n)
  local digits = string.format("%d", math.abs(n))
  local text = string.gsub(string.reverse(string.gsub(string.reverse(digits), "(%d%d%d)", "%1,")), "^,", "")
  return (if n < 0 then "-" else "") .. text
end

-- The lists cut off what doesn't fit. This makes sure that they still differ.
function S.name(g, goods)
  return g.upper(table.concat(string.split(goods, "Ammunition - Size "), "Ammo S"))
end

-- A gateway carries its own system in the name, which has its own column.
function S.place(g, offer) return g.upper(table.concat(string.split(offer.terminal, ` ({offer.system})`))) end

-- Where something is, with the star system in full, or only its first letter if there isn't
-- room. Only then is the place cut.
local function whereabouts(place, system, room)
  if system == "" then return cut(place, room) end
  local whole = `{place}, {system}`
  if utf8.len(whole) <= room then return whole end
  return string.gsub(cut(place, room - 2), "%s+$", "") .. " " .. cut(system, 1)
end

-- Cells: a column, a text, and its colour, if not the usual one.

function S.right(column, room, text, color)
  return { column + math.max(room - utf8.len(text), 0), text, color }
end

-- A price in 7 letters, with its unit. Millions must not be mistaken for a small price, so
-- their unit stands out.
function S.price(n)
  if n < 1e6 then return S.grouped(n), "" end
  return if n < 1e8 then string.format("%.2f", n / 1e6) else tostring(n // 1000000), "M"
end

function S.price_cells(cells, column, n)
  local figure, unit = S.price(n)
  table.insert(cells, S.right(column, 7 - #unit, figure))
  if unit ~= "" then table.insert(cells, { column + 6, unit, "secondary" }) end
  return cells
end

-- At most 5 letters. UEX doesn't always know the amount.
function S.amount(column, room, offer)
  local n = offer.amount or 0
  local text = if n <= 0 then "-" elseif n < 100000 then tostring(n)
    elseif n < 10000000 then n // 1000 .. "K" else n // 1000000 .. "M"
  return S.right(column, room, text, if offer.scarce then "caution" else nil)
end

-- The answer.

-- What it says of an offer: what to do there, and where that is. `width` is that of the sheet.
function S.go_to(g, word, offer, width)
  return { word = word, text = whereabouts(S.place(g, offer), g.upper(offer.system), width - 2 - PLACES) }
end

-- Why there is no refinery to name.
S.NO_REFINERY = { not_loaded = "NO DATA", not_known = "NOT KNOWN" }

function S.bonus(it)
  if not it.bonus then return "-" end
  return (if it.bonus > 0 then "+" else "") .. it.bonus
end

-- A refinery for an ore. If several are as good as the best, how many.
function S.refine_at(g, it, width)
  local why = S.NO_REFINERY[it.state]
  if why then return { word = "REFINE", text = why } end
  local right = S.bonus(it)
  if it.equal > 1 then right = `{it.equal} AT {right}` end
  local place = table.concat(string.split(g.upper(it.place), "GATEWAY"), "GTWY")
  return {
    word = "REFINE", right = right, color = if it.bonus and it.bonus < 0 then "caution" else nil,
    text = whereabouts(place, g.upper(it.system), width - 2 - PLACES - #right - 1),
  }
end

local function high(answer) return NAME + #answer.lines * LINE end

-- What is `gap` below the box of the answer.
function S.below(answer, gap) return TOP + high(answer) + gap end

local function draw_answer(g, x, width, answer, colors)
  local color, top = colors.primary, C.INSIDE + TOP
  g.rect(x, top, width, high(answer), nil, 2, color)
  local left, right = x + BOX, x + width - BOX

  -- The name and the figure stand on one line. Beside a long name the figure is only as large
  -- as that. If that isn't enough, the name is cut.
  local line, room, figure = top + 19, right - left, answer.figure
  if figure then
    if C.width(g, answer.name) + GAP + C.big_width(g, figure) <= room then
      C.big(g, right, line, figure, color)
    else
      room -= GAP + C.width(g, figure)
      C.write(g, math.round(right - C.width(g, figure)), line, figure, color)
    end
  end
  local name = string.gsub(cut(answer.name, math.max(room // C.CHAR, 0)), "%s+$", "")
  C.write(g, left, line, name, color)

  for i, it in answer.lines do
    local y = top + 54 + (i - 1) * LINE
    if it.word then C.write(g, left, y, it.word, color) end
    C.write(g, math.round(left + (if it.word then PLACES else 0) * C.CHAR), y, it.text, color)
    if it.right then
      C.write(g, math.round(right - C.width(g, it.right)), y, it.right, colors[it.color or "primary"])
    end
  end
end

-- The sheet: `left` of its columns from the frame, its `width` in letters, the `answer`, and
-- the `rows`, each with its `top`, its `cells`, and how many letters of it are `filled`.
function S.draw(g, seen, sheet)
  local colors = seen.colors
  local left = C.INSIDE + math.round(sheet.left - MARGIN)
  if sheet.answer then
    draw_answer(g, left, math.round(sheet.width * C.CHAR + 2 * MARGIN), sheet.answer, colors)
  end
  for _, row in sheet.rows do
    local top = C.INSIDE + row.top
    if row.filled then g.rect(left, top, math.round(row.filled * C.CHAR + 2 * MARGIN), S.ROW, colors.primary) end
    for _, cell in row.cells do
      local column, text, color = cell[1], cell[2], cell[3]
      local x = left + math.round(MARGIN + column * C.CHAR)
      -- What needs attention keeps its colour, cut out of the fill.
      if row.filled and color then g.rect(x, top, C.width(g, text), S.ROW, C.BLACK) end
      C.write(g, x, top, text, if row.filled and not color then C.BLACK else colors[color or "primary"])
    end
  end
  if sheet.empty then C.column(g, { C.text(sheet.empty) }, colors, false) end
end

-- The updates.

local TROUBLE = {
  no_key = "NO UEX KEY", no_connection = "NO CONNECTION", key_rejected = "KEY REJECTED",
  blocked = "UEX BLOCKED", rate_limited = "RATE LIMITED", uex_error = "UEX ERROR",
}
function S.trouble(trade) return TROUBLE[trade.status] end

-- Why there is nothing to list.
function S.why_empty(trade)
  return if trade.age then "NO MATCHES" else S.trouble(trade) or "LOADING"
end

function S.age(trade)
  if trade.age == "minutes" then return `FETCHED {trade.age_count} MIN AGO` end
  if trade.age == "hours" then return `FETCHED {trade.age_count} H AGO` end
  return if trade.age then "AGE UNKNOWN" else ""
end

-- The lowest line of the ores: how old the prices are. There is one line for that and for what
-- is wrong with the updates, which makes it shorter.
function S.ore_age(trade)
  local age, trouble = S.age(trade), S.trouble(trade)
  if not trouble or not trade.age then return { { 0, age } } end
  return { { 0, trouble, "caution" }, { #trouble + 2, (string.gsub(age, "^FETCHED ", "")) } }
end

-- Lists.

function S.page(items, line, lines)
  return if #items == 0 then nil else `PG {(line - 1) // lines + 1}/{math.ceil(#items / lines)}`
end

-- Which line of how many it is, behind the title of a list. Nothing for a single one.
function S.line_of(items, line) return if #items < 2 then "" else `  {line}/{#items}` end

-- Goes over the page of the list that the line is on, from `top` down. `cells` makes those of
-- one item, and `filled` how much of its line is filled when it is selected.
function S.lines(rows, top, items, line, lines, cells, filled)
  local first = (line - 1) // lines * lines
  for i = 1, math.min(lines, #items - first) do
    local it = items[first + i]
    table.insert(rows, {
      top = top + i * S.ROW, cells = cells(it), filled = if first + i == line then filled(it) else nil,
    })
  end
end

return S
