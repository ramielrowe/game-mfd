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

local C = { MAX_CHARS = MAX_CHARS, WIDTH = WIDTH }

-- Text.

local function width(g, text) return math.ceil(g.width(text, SIZE)) end

local function put(g, x, base, text, color)
  g.text(x, base, "left", { { text = text, size = SIZE, color = color } })
end

local function write(g, x, top, text, color) put(g, x, top + math.round(BASE), text, color) end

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

-- The labels at the buttons.

local function place(button)
  local side, i = string.sub(button, 1, 1), tonumber(string.sub(button, 2))
  if side == "L" then return "left", 10, 20 + 121 * i end
  if side == "B" then return "bottom", 121 * i, 718 end
  if side == "R" then return "right", 718, 20 + 121 * i end
  return "top", 121 * i, 10
end

local function label(g, name, button, colors)
  local lines = string.split(button.label, "\n")
  local room = 0
  for _, line in lines do room = math.max(room, width(g, line)) end
  local w, h = room + 16, math.ceil(#lines * LINE) + 10

  local side, x, y = place(name)
  if side == "top" or side == "bottom" then x = x - 50 + math.round(50 - w / 2) end
  if side == "right" then x = x - w - 2 end
  if side ~= "top" then
    local grows = if side == "bottom" then 0 else (#lines - 1) * LINE / 2
    y = math.round(y + grows - 2 - h)
  end
  x, y = x + INSIDE, y + INSIDE

  local color = if button.on then BLACK else colors.primary
  if button.down and not button.plain then
    g.rect(x, y, w, h, if button.on then colors.primary else nil, 1,
      if button.on then colors.caution else colors.primary)
  elseif button.on then
    g.rect(x + 1, y + 1, w - 2, h - 2, colors.primary)
  end
  for i, line in lines do
    local left = room - g.width(line, SIZE)
    if side == "left" then left = 0 elseif side ~= "right" then left = left / 2 end
    put(g, x + 8 + left, y + 5 + math.round(BASE + LINE * (i - 1)), line, color)
  end
end

-- The frame and all buttons.
function C.page(g, seen, buttons)
  g.rect(FRAME, FRAME, 728, 728, nil, 1, seen.colors.primary)
  for _, side in { "L", "B", "R", "T" } do
    for i = 1, 5 do
      local button = buttons[side .. i]
      if button then label(g, side .. i, button, seen.colors) end
    end
  end
end

-- What can stand in the middle. Each has a height, the least that it can do with, and
-- a function that draws it.

C.gap = { height = ROW / 2, least = 0, draw = function() end }

function C.text(text)
  text = cut(text, MAX_CHARS)
  return { height = ROW, least = 29, draw = function(g, y, colors)
    write(g, LEFT + math.round((WIDTH - width(g, text)) / 2), y, text, colors.primary)
  end }
end

function C.pair(name, value)
  name = cut(name, MAX_CHARS - utf8.len(value) - 1)
  return { height = ROW, least = 29, draw = function(g, y, colors)
    write(g, LEFT, y, name, colors.primary)
    write(g, LEFT + math.round(WIDTH - width(g, value)), y, value, colors.primary)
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
    part.draw(g, TOP + math.round(y), colors)
    y += high[i]
  end
end

return C
