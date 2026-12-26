-- How Classic looks: text, labels, gauges, the compass and the column in the middle.
-- Any page can use it.

local BLACK = 0x000000
local FRAME, INSIDE = 20, 21
local SIZE, CHAR, LINE, BASE = 24, 14.0625, 28.8, 22.72

-- The column that the middle is in, and one row of it.
local ROW, MAX_CHARS = 30, 28
local WIDTH = MAX_CHARS * CHAR
local LEFT = math.round(INSIDE + (728 - WIDTH) / 2)
local TOP, HEIGHT = INSIDE + 100, 540

local THICK = 4

local C = { MAX_CHARS = MAX_CHARS, WIDTH = WIDTH, CHAR = CHAR, INSIDE = INSIDE, BLACK = BLACK }

-- Text.

-- How wide the box of a text is.
local function width(g, text) return math.ceil(g.width(text, SIZE)) end
C.width = width

local function put(g, x, base, text, color)
  g.text(x, base, "left", { { text = text, size = SIZE, color = color } })
end

local function write(g, x, top, text, color) put(g, x, top + math.round(BASE), text, color) end
C.write = write

-- A larger one that ends at `right`. Its letters stand on the same line as those of a normal
-- one with this `top`.
function C.big_width(g, text) return g.width(text, 40) end
function C.big(g, right, top, text, color)
  g.text(right - C.big_width(g, text), top + math.round(BASE), "left", { { text = text, size = 40, color = color } })
end

local function cut(text, max)
  local after = utf8.offset(text, max + 1)
  if after and after <= #text then text = string.gsub(string.sub(text, 1, after - 1), "%s+$", "") end
  return text
end

-- Shapes. Places around a dial are in degrees clockwise from the top.

local function polar(x, y, degrees, along, aside)
  local a = math.rad(degrees)
  local sin, cos = math.sin(a), math.cos(a)
  return x + along * sin + aside * cos, y - along * cos + aside * sin
end

local function closed(steps, corners)
  for i, p in corners do table.insert(steps, { if i == 1 then "move" else "line", p[1], p[2] }) end
  table.insert(steps, { "close" })
  return steps
end

local function spoke(steps, x, y, degrees, from, to)
  local half, corners = THICK / 2, {}
  for i, p in { { from, -half }, { to, -half }, { to, half }, { from, half } } do
    corners[i] = { polar(x, y, degrees, p[1], p[2]) }
  end
  return closed(steps, corners)
end

local function ring(x, y, outer, stop)
  local inner, half = outer - THICK, stop / 2
  local function at(kind, degrees, r, ...)
    local px, py = polar(x, y, degrees, r, 0)
    return { kind, px, py, ... }
  end
  local steps = {
    at("move", 0, outer), at("arc", half, outer, outer, true), at("arc", stop, outer, outer, true),
  }
  if stop < 360 then
    table.insert(steps, at("line", stop, inner))
  else
    table.insert(steps, { "close" })
    table.insert(steps, at("move", stop, inner))
  end
  table.insert(steps, at("arc", half, inner, inner, false))
  table.insert(steps, at("arc", 0, inner, inner, false))
  table.insert(steps, { "close" })
  return steps
end

local function triangle(x, y, w, h, up)
  local point, base = y, y + h
  if not up then point, base = base, point end
  return closed({}, { { x + w / 2, point }, { x + w, base }, { x, base } })
end

-- A box with a thin line inside its edge. Without the line there is still room for it.
local function framed(g, x, y, w, h, fill, line)
  if line then
    g.rect(x, y, w, h, fill, 1, line)
  elseif fill then
    g.rect(x + 1, y + 1, w - 2, h - 2, fill)
  end
end

-- The labels at the buttons.

local function place(button)
  local side, i = string.sub(button, 1, 1), tonumber(string.sub(button, 2))
  if side == "L" then return "left", 10, 20 + 121 * i end
  if side == "B" then return "bottom", 121 * i, 718 end
  if side == "R" then return "right", 718, 20 + 121 * i end
  return "top", 121 * i, 10
end

-- What a button says is `label`, in lines, or an arrow: `up` or `down`. `on` turns it
-- inverse. It has an outline while it is down, or as `outline` says. `caption` is what it
-- changes together with the next one down, between the two.
local ARROW_WIDTH, ARROW_HEIGHT = 24, 21

local function label(g, name, button, colors)
  local lines = if button.arrow then {} else string.split(button.label, "\n")
  local count, room = math.max(#lines, 1), if button.arrow then ARROW_WIDTH else 0
  for _, line in lines do room = math.max(room, width(g, line)) end
  local high = if button.arrow then LINE else math.ceil(count * LINE)
  local w, h = room + 16, high + 10

  local side, x, y = place(name)
  if side == "top" or side == "bottom" then x = x - 50 + math.round(50 - w / 2) end
  if side == "right" then x = x - w - 2 end
  if side ~= "top" then
    -- Beside the screen, a longer one grows both ways.
    local grows = if side == "bottom" then 0 else (count - 1) * LINE / 2
    y = math.round(y + grows - 2 - h)
  end
  x, y = x + INSIDE, y + INSIDE

  local color = if button.on then BLACK else colors.primary
  local outline = button.outline
  if outline == nil then outline = button.down end
  -- An outline would vanish against a fill of the same colour.
  framed(g, x, y, w, math.round(h), if button.on then colors.primary else nil,
    if not outline then nil elseif button.on then colors.caution else colors.primary)
  if button.arrow then
    local top = y + math.round(5 + (LINE - ARROW_HEIGHT) / 2)
    g.symbol(triangle(x + 8, top, ARROW_WIDTH, ARROW_HEIGHT, button.arrow == "up"), color)
  end
  for i, line in lines do
    local left = room - g.width(line, SIZE)
    if side == "left" then left = 0 elseif side ~= "right" then left = left / 2 end
    put(g, x + 8 + left, y + 5 + math.round(BASE + LINE * (i - 1)), line, color)
  end
end

local function caption(g, name, text, colors)
  local side, x, y = place(name)
  x = if side == "left" then FRAME + 1 + x + 8 else FRAME - 1 + x - 8 - width(g, text)
  -- Half way to the next one down.
  write(g, x, INSIDE + math.round(y + 60.5 - 7 - 29), text, colors.primary)
end

-- Puts what the buttons say to what they do. What does nothing now stays blank.
function C.labels(keys, labels)
  for name, key in keys do
    if string.sub(name, 1, 5) == "gain_" then continue end
    local label = labels[name]
    if not label then error(`{name} does something, but says nothing`) end
    for field, value in label do key[field] = value end
  end
  return keys
end

-- The frame and all buttons.
function C.page(g, seen, buttons)
  g.rect(FRAME, FRAME, 728, 728, nil, 1, seen.colors.primary)
  for _, side in { "L", "B", "R", "T" } do
    for i = 1, 5 do
      local name = side .. i
      local button = buttons[name]
      if button then
        if button.caption then caption(g, name, button.caption, seen.colors) end
        label(g, name, button, seen.colors)
      end
    end
  end
end

-- What many buttons say.

local function two_lines(name, word) return if word then name .. "\n" .. word else name end

-- Something that is on or off.
function C.switch(name, state) return { label = name, on = state == "on" } end

-- One of two settings, with a word for each state. `words` is by the state.
function C.choice(name, state, words) return { label = two_lines(name, words[state]) } end

-- A part that moves.
function C.part(name, state, deployed, retracted)
  return C.choice(name, state, { deployed = deployed, retracted = retracted, moving = "MOVE" })
end

function C.up(caption) return { arrow = "up", caption = caption } end
C.down = { arrow = "down" }

local MASTER = { nav = "NAV", scm = "SCM", stealth = "STLTH", smp = "SMP" }
function C.master(seen) return C.choice("MSTR", seen.master_mode, MASTER) end

local SEAT = {
  inactive = "NONE", flight = "FLT", guns = "GUNS", turret = "TRRT", missile = "MSL",
  scan = "SCAN", mining = "MINE", quantum = "QT", refuel = "RFUEL", salvage = "SALV",
}
function C.mode(seen, open) return { label = two_lines("MODE", SEAT[seen.seat_mode or ""]), on = open } end

local PAGES = {
  nav = "NAV", weapons = "WPN", ship = "SHIP", util = "UTIL", player = "PLYR", trade = "TRDE", binds = "BINDS",
}

-- A button that puts a page in the row.
function C.pick(seen, page)
  local on = false
  for _, shown in seen.row do on = on or (shown.on and shown.page == page) end
  return { label = PAGES[page], on = on }
end

-- Adds the bottom row to what the buttons say.
function C.row(seen, labels)
  labels.B1 = { label = "SWAP" }
  for i, page in seen.row do labels["B" .. i + 1] = { label = PAGES[page.page], on = page.on } end
  return labels
end

-- What can stand in the middle. Each has a height, the least that it can do with, and
-- a function that draws it.

C.gap = { height = ROW / 2, least = 0, draw = function() end }

-- A text in a row of this height. Inverse, it is black on a box of its colour.
local function in_row(g, x, y, height, text, inverse, color)
  if inverse then g.rect(x, y, width(g, text), height, color) end
  write(g, x, y, text, if inverse then BLACK else color)
end

function C.text(text, inverse)
  text = cut(text, MAX_CHARS)
  return { height = ROW, least = 29, draw = function(g, y, colors, height)
    in_row(g, LEFT + math.round((WIDTH - width(g, text)) / 2), y, height, text, inverse, colors.primary)
  end }
end

-- A name at the left and its value at the right, with a unit that stands out, if any. A name
-- that is too long is cut, and the value never is.
function C.pair(name, value, unit, inverse)
  unit = unit or ""
  name = cut(name, MAX_CHARS - utf8.len(value) - utf8.len(unit) - 1)
  return { height = ROW, least = 29, draw = function(g, y, colors, height)
    in_row(g, LEFT, y, height, name, inverse, colors.primary)
    local x = LEFT + math.round(WIDTH - width(g, value) - width(g, unit))
    write(g, x, y, value, colors.primary)
    if unit ~= "" then write(g, x + width(g, value), y, unit, colors.secondary) end
  end }
end

-- The same for a value of any length, which is cut too.
function C.pair_of_words(name, value) return C.pair(name, cut(value, MAX_CHARS - utf8.len(name) - 1)) end

-- A text over as many as `most` lines, broken between words, or within one that is longer
-- than a line. What is left over is cut.
function C.wrapped(text, most)
  local lines = {}
  for word in string.gmatch(text, "%S+") do
    while word ~= "" do
      local after = utf8.offset(word, MAX_CHARS + 1) or #word + 1
      local piece, last = string.sub(word, 1, after - 1), lines[#lines]
      word = string.sub(word, after)
      if last and (#lines == most or utf8.len(last) + 1 + utf8.len(piece) <= MAX_CHARS) then
        lines[#lines] = last .. " " .. piece
      else
        table.insert(lines, piece)
      end
    end
  end
  for i, line in lines do lines[i] = C.text(line) end
  return lines
end

-- A warning light: outlined when all is well, in the colour of how bad it is, and filled when
-- that is very bad. With OFF after its name, it has no power. The outline of a small problem
-- flashes, and the fill of a serious one.
local LIGHT, LIGHT_HEIGHT, LIGHT_GAP = 120, ROW + 2, 10

local function light(g, x, y, name, state, seen)
  local colors, lit = seen.colors, seen.lit
  local fill, line, color = nil, nil, colors.primary
  if state == "nominal" then
    line = colors.primary
  elseif state == "off" then
    name ..= " OFF"
  elseif state == "minor" or state == "minor_flashing" then
    color = colors.caution
    if state == "minor" or lit then line = color end
  else
    line = colors.warning
    if state == "major" or lit then fill, color = line, BLACK else color = line end
  end
  framed(g, x, y, LIGHT, LIGHT_HEIGHT, fill, line)
  write(g, x + 1 + math.round((LIGHT - 2 - width(g, name)) / 2), y + 1, name, color)
end

-- Three lights next to each other, or fewer: `{ name, state }` for each.
function C.lights(seen, list)
  local height = LIGHT_HEIGHT + 8
  return { height = height, least = height, draw = function(g, y)
    local left = (WIDTH - #list * LIGHT - (#list - 1) * LIGHT_GAP) / 2
    for i, it in list do
      light(g, LEFT + math.round(left + (i - 1) * (LIGHT + LIGHT_GAP)), y + 4, it[1], it[2], seen)
    end
  end }
end

-- One in the middle, if there is one, with a word or two on either side of it.
function C.flanked(seen, left, it, right)
  local height = LIGHT_HEIGHT + 8
  return { height = height, least = height, draw = function(g, y, colors)
    write(g, LEFT, y + 4, left, colors.primary)
    write(g, LEFT + math.round(WIDTH - width(g, right)), y + 4, right, colors.primary)
    if it then light(g, LEFT + math.round((WIDTH - LIGHT) / 2), y + 4, it[1], it[2], seen) end
  end }
end

local GAUGE, RADIUS, MARK, SWEEP = 96, 42, 5, 270

-- `it` has a name and the percent, and may have a level (`low` or `critical`), the limits
-- of its scale, and `quiet` if its name says nothing about the level.
local function gauge(g, x, y, it, colors)
  local function color_of(level)
    return if level == "critical" then colors.warning
      elseif level == "low" then colors.caution else colors.primary
  end
  local level, limits, color = it.level, it.limits or {}, nil
  for _, limit in limits do
    if it.percent <= limit[1] then level = limit[2] break end
  end
  color = color_of(level)
  local mx, my = x + GAUGE / 2, y + GAUGE / 2
  local function turned(percent) return math.min(percent, 100) / 100 * SWEEP end

  local dial = ring(mx, my, RADIUS, SWEEP)
  for i = if #limits == 0 then 1 else 2, 4 do
    spoke(dial, mx, my, turned(i * 25), RADIUS - THICK, RADIUS + MARK)
  end
  g.symbol(dial, color)
  for _, limit in limits do
    g.symbol(spoke({}, mx, my, turned(limit[1]), RADIUS - THICK - MARK, RADIUS + MARK), color_of(limit[2]))
  end
  g.symbol(spoke({}, mx, my, turned(it.percent), -THICK / 2, RADIUS - THICK / 2), color)

  local figure = tostring(it.percent)
  write(g, mx - 5 - width(g, figure), y, figure, color)
  local name = if level and not it.quiet then it.name .. " LOW" else it.name
  local w = width(g, name)
  local left = x + math.round((GAUGE - w) / 2)
  if level == "critical" then g.rect(left, y + GAUGE, w, ROW, color) end
  write(g, left, y + GAUGE, name, if level == "critical" then BLACK else color)
end

function C.gauges(list)
  local height = if #list == 0 then 0 else GAUGE + ROW
  return { height = height, least = height, draw = function(g, y, colors)
    local gap = (WIDTH - #list * GAUGE) / (#list + 1)
    for i, it in list do
      gauge(g, LEFT + math.round(gap + (i - 1) * (GAUGE + gap)), y, it, colors)
    end
  end }
end

local DIAL, DIAL_RADIUS = 156, 78

-- The heading in a ring that turns. In the corners are a name and a value each: the upper
-- two, then the lower two. Any of them can be missing.
function C.compass(heading, corners)
  return { height = 210, least = 210, draw = function(g, y, colors)
    local color = colors.primary
    g.symbol(triangle(LEFT + math.round((WIDTH - 20) / 2), y + ROW - 20, 20, 17, false), color)
    local left, top = LEFT + math.round((WIDTH - DIAL) / 2), y + ROW
    local mx, my = left + DIAL_RADIUS, top + DIAL_RADIUS
    local dial = ring(mx, my, DIAL_RADIUS, 360)
    for i = 0, 11 do
      if i % 3 ~= 0 then
        spoke(dial, mx, my, i * 30 - heading, DIAL_RADIUS - THICK - 8, DIAL_RADIUS - THICK)
      end
    end
    g.symbol(dial, color)

    local function put(text, dx, dy)
      local x = left + math.round((DIAL - #text * CHAR) / 2 + dx)
      write(g, x, top + math.round((DIAL - LINE) / 2 + dy), text, color)
    end
    for i, letter in { "N", "E", "S", "W" } do put(letter, polar(0, 0, (i - 1) * 90 - heading, 58, 0)) end
    put(string.format("%03d", heading), 0, 0)

    local middle = ROW + DIAL_RADIUS
    for i = 1, 4 do
      local corner = corners[i]
      if corner then
        local from = y + (if i <= 2 then middle - 10 - 2 * ROW else middle + 10)
        local widest = math.max(width(g, corner[1]), width(g, corner[2]))
        for n, text in corner do
          local x = if i % 2 == 1 then 0
            else math.round(WIDTH - widest) + widest - width(g, text)
          write(g, LEFT + x, from + ROW * (n - 1), text, color)
        end
      end
    end
  end }
end

-- How high each part is made. If they are too high together, each that can gives up as
-- large a share as the others, down to its least.
local function heights(parts)
  local high, gives = {}, {}
  for i, part in parts do high[i], gives[i] = part.height, part.height > part.least end
  while true do
    local kept, given = 0, 0
    for i, h in high do
      if gives[i] then given += h else kept += h end
    end
    if given == 0 or kept + given <= HEIGHT then return high end
    local share, low = math.max((HEIGHT - kept) / given, 0), false
    for i, part in parts do
      if gives[i] and part.height * share < part.least then high[i], low = part.least, true end
    end
    if not low then
      for i, h in high do if gives[i] then high[i] = h * share end end
      return high
    end
    for i, part in parts do gives[i] = gives[i] and high[i] > part.least end
  end
end

-- The parts below each other: in the middle, or from the top so that nothing moves when
-- another is added.
function C.column(g, parts, colors, from_top)
  local high, left = heights(parts), HEIGHT
  for _, h in high do left -= h end
  local y = if from_top and left > 0 then 0 else left / 2
  for i, part in parts do
    local top, foot = math.round(y), math.round(y + high[i])
    part.draw(g, TOP + top, colors, foot - top)
    y += high[i]
  end
end

-- What the ship says, from the top. Without any there is nothing to say.
function C.status(g, seen, parts)
  if #parts == 0 then
    C.column(g, { C.text("NO DATA") }, seen.colors, false)
  else
    C.column(g, parts, seen.colors, true)
  end
end

-- Figures.

local function whole(x) return (math.modf(x)) end

function C.height(m)
  if math.abs(m) < 10000 then return string.format("%d M", m) end
  if m <= -100000 or m >= 1000000 then return string.format("%d KM", whole(m / 1000)) end
  return string.format("%.1f KM", m / 1000)
end

function C.speed(m)
  if math.abs(m) < 10000 then return string.format("%d M/S", m) end
  if math.abs(m) < 1000000 then return string.format("%d KM/S", whole(m / 1000)) end
  return string.format("%d MM/S", whole(m / 1000000))
end

function C.countdown(s)
  if s < 3600 then return string.format("%d:%02d", s // 60, s % 60) end
  return string.format("%d:%02d:%02d", s // 3600, s // 60 % 60, s % 60)
end

return C
