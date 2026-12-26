-- How Modern looks: its colours and type, what is said at a button, and what several pages
-- have in common. Any page can use it.
--
-- The functions that draw take a pen `p`, see `M.pen`. A place is in pixels, and that of a
-- text is the middle of its capitals.

local M = {}

-- Colours. Each has the same job at all three levels of light.
--
-- black:   the ground, and letters on a filled box
-- data:    what the ship reports
-- key:     what the buttons do
-- lit:     the block of a switch that is on
-- dim:     names of figures and other words that only help
-- rule:    lines, frames and cells that aren't filled
-- chosen:  the ground of the selected line of a list
-- go:      ready: a press goes, or a gun fires
-- caution, warning
local INKS = {
  standard = {
    black = 0x000000, data = 0xf4f6f2, key = 0x86c8e8, lit = 0x5c9bbb, dim = 0xa3adb3, rule = 0x59666f,
    chosen = 0x1d4a61, go = 0x5be37d, caution = 0xffc42e, warning = 0xff4a3d,
  },
  day = {
    black = 0x000000, data = 0xffffff, key = 0xafe2fb, lit = 0x7fbedd, dim = 0xcdd6db, rule = 0x83929c,
    chosen = 0x28607f, go = 0x7dff9b, caution = 0xffd24a, warning = 0xff6052,
  },
  night = {
    black = 0x000000, data = 0xb4b1a4, key = 0x5a8da6, lit = 0x477286, dim = 0x7f878a, rule = 0x505c64,
    chosen = 0x153545, go = 0x3c9e56, caution = 0xc98e18, warning = 0xe0392e,
  },
}

-- Names of figures, and of a button with a setting below it. Then a button's name that stands
-- alone, and its setting.
local NAME, LEGEND = 22, 28
-- The bezel covers what is outside. The mark of a button is this deep.
local EDGE, FAR, MARK = 20, 748, 8
-- The buttons along a side.
local CENTRES = { 141, 262, 383, 504, 625 }
-- Where the legends of the two sides start, the middle of the outer line of those at the top
-- and the bottom, and from one line of a legend to the next.
local LEFT, RIGHT, TOP, BOTTOM, PITCH = 40, 728, 48, 717, 29
-- The row of the alerts, which nothing else may enter.
local ALERT_X, ALERT_Y, ALERT_END, ALERT_FOOT = 126, 649, 642, 697

M.NAME, M.CENTRES, M.PITCH = NAME, CENTRES, PITCH

-- What a setting says that isn't reported.
M.UNKNOWN = "- -"

-- Type.

-- `ink` is one of the colours above, and `align` is left, center or right.
function M.words(size, ink, align)
  return { size = size, font = "titillium semibold", ink = ink or "data", align = align or "left" }
end

-- What the ship reports.
function M.figure(size, ink, align)
  return { size = size, font = "titillium bold", ink = ink or "data", align = align or "left" }
end

local words, figure = M.words, M.figure

-- The same type with something else about it: `M.with(style, { ink = "dim" })`.
local function with(style, other)
  local all = table.clone(style)
  for field, value in other do all[field] = value end
  return all
end
M.with = with

function M.width(p, text, style)
  -- Letters are a whole number of thousandths wide. What is below that is noise, and must not
  -- make a box a pixel wider.
  return math.round(p.g.width(text, 1, style.font) * 1000) / 1000 * style.size
end
local width = M.width

-- The largest whole size up to this one at which the text is no wider than `room`.
function M.fitting(p, text, style, room)
  local w = width(p, text, style)
  return if w > room then with(style, { size = math.floor(style.size * room / w) }) else style
end
local fitting = M.fitting

local function start_of(text, letters)
  local after = utf8.offset(text, letters + 1)
  return if after then string.sub(text, 1, after - 1) else text
end

-- The text, or the start of it with a full stop if it is wider than `room`.
function M.cut(p, text, style, room)
  if width(p, text, style) <= room then return text end
  -- The game can send a name of any length, and no line has room for this many.
  local letters, short = math.min(utf8.len(text), 200), nil
  repeat
    letters -= 1
    short = start_of(text, letters)
  until letters == 0 or width(p, short .. ".", style) <= room
  return string.gsub(string.gsub(short, "%.+$", ""), "%s+$", "") .. "."
end

-- Drawing.

-- What a page is drawn with. `keep_off` are boxes in the middle that the frame of a button
-- that is down stays clear of.
function M.pen(g, seen, keep_off)
  return { g = g, ink = INKS[seen.look], lit = seen.lit, keep_off = keep_off or {} }
end

-- To a tenth of a pixel, as the drawings of this design have it.
local function tenth(value)
  local tenths = value * 10
  if math.abs(math.modf(tenths) - tenths) == 0.5 then
    -- Half way between two, what the multiplication has rounded away decides.
    local high = 134217729 * value
    high -= high - value
    local lost = (high * 10 - tenths) + (value - high) * 10
    if lost ~= 0 and (lost < 0) == (tenths > 0) then return math.modf(tenths) / 10 end
  end
  return math.round(tenths) / 10
end
M.tenth = tenth

-- From the top of a line of text to the middle of its capitals, in parts of its size.
local MIDDLE = 0.5 + (1.133 - 0.388) / 2 - 0.688 / 2

local function put(p, x, top, text, style)
  if text == "" then return end
  p.g.text(tenth(x), p.g.baseline(style.font, style.size, top, style.size), style.align, {
    { text = text, font = style.font, size = style.size, color = p.ink[style.ink] },
  })
end

function M.text(p, x, y, text, style) put(p, x, tenth(y - MIDDLE * style.size), text, style) end
local text = M.text

-- A text with a second line `pitch` below the first. They stand below each other as the
-- first one does.
function M.lines(p, x, y, first, style, second, below, pitch)
  local top = tenth(y - MIDDLE * style.size)
  put(p, x, top, first, style)
  local gap = tenth(pitch - style.size + MIDDLE * (style.size - below.size))
  put(p, x, top + style.size + gap, second, with(below, { align = style.align }))
end
local lines = M.lines

local function box(p, x, y, w, h, fill, wide, line)
  p.g.rect(tenth(x), tenth(y), tenth(w), tenth(h), p.ink[fill or ""], wide, p.ink[line or ""])
end

function M.fill(p, x, y, w, h, ink) box(p, x, y, w, h, ink) end
-- An empty box. Its line is inside.
function M.frame(p, x, y, w, h, wide, ink) box(p, x, y, w, h, nil, wide, ink) end
-- One that hides what is behind it.
function M.panel(p, x, y, w, h, ground, wide, ink) box(p, x, y, w, h, ground, wide, ink) end
local fill, frame = M.fill, M.frame

-- Paths. Each of these adds steps to those that are there.

function M.along(steps, places)
  for i, place in places do table.insert(steps, { if i == 1 then "move" else "line", place[1], place[2] }) end
  return steps
end

function M.closed(steps, places)
  M.along(steps, places)
  table.insert(steps, { "close" })
  return steps
end
local along, closed = M.along, M.closed

function M.stroke(p, steps, wide, ink)
  if #steps > 0 then p.g.path(steps, nil, wide, p.ink[ink], nil, "sharp") end
end

function M.shape(p, steps, ink)
  if #steps > 0 then p.g.path(steps, p.ink[ink]) end
end

-- A filled shape with a line on its edge.
function M.edged(p, steps, ground, wide, ink)
  p.g.path(steps, p.ink[ground], wide, p.ink[ink], nil, "sharp")
end
local stroke, shape = M.stroke, M.shape

-- What is said at a button. The mark at the bezel says what kind of press it takes, before
-- the word is read. Any name can have two lines.

-- Does it once. `value` is a setting, in its own line. `tag` is what a press does right now,
-- in a frame. `go` is for one that acts at once: it is filled.
function M.push(name, more)
  local legend = { kind = "push", name = name }
  for field, value in more or {} do legend[field] = value end
  return legend
end

-- Is on or off, or not known.
function M.switch(name, state)
  return { kind = "switch", name = name, on = if state == "unknown" then nil else state == "on" }
end

-- One of so many settings: `at` is which, or `unknown`, or `moving` for between two.
function M.choice(name, of, at, value)
  return { kind = "choice", name = name, of = of, at = at, value = value }
end

-- One of two settings. `states` has them in their order, each with its word.
function M.setting(name, state, states)
  for at, it in states do
    if it[1] == state then return M.choice(name, 2, at, it[2]) end
  end
  return M.choice(name, 2, "unknown", M.UNKNOWN)
end

-- A part of the ship that moves.
function M.part(name, state, retracted, deployed)
  if state == "moving" then return M.choice(name, 2, "moving", "MOVING") end
  return M.setting(name, state, { { "retracted", retracted }, { "deployed", deployed } })
end

-- Opens a page. `open` is for the one that is showing.
function M.open(name, open, value) return { kind = "page", name = name, open = open, value = value } end

-- Has to be held.
function M.hold(name) return { kind = "hold", name = name } end

-- Turned on with a tap, and off only with a hold. So it has the block of a switch and the
-- stripes of a button that has to be held.
function M.power(name, state)
  return { kind = "power", name = name, on = if state == "unknown" then nil else state == "on" }
end

-- Two buttons that step something up and down, joined by a rail with the name of what they
-- change: `M.steps(legends, "L1", "L2", "LINE")`. `held` is for a pair that goes on while it
-- is held.
function M.steps(legends, up, down, name, held)
  legends[up] = { kind = "steps", name = name, down = down, held = held }
  legends[down] = { kind = "second" }
end

-- Puts what is said at the buttons to what they do. What does nothing now stays blank.
function M.labels(keys, legends)
  for name, key in keys do
    if string.sub(name, 1, 5) == "gain_" then continue end
    if not legends[name] then error(`{name} does something, but says nothing`) end
    key.legend = legends[name]
  end
  return keys
end

local SIDES = { L = "left", R = "right", T = "top", B = "bottom" }

-- The side of a button, and its middle along that side.
local function place(name)
  return SIDES[string.sub(name, 1, 1)], CENTRES[tonumber(string.sub(name, 2))]
end

-- A bar against the bezel, from `at` along the side, `long` and `deep`.
local function edge_bar(side, at, long, deep)
  if side == "left" then return EDGE, at, deep, long end
  if side == "right" then return FAR - deep, at, deep, long end
  if side == "top" then return at, EDGE, long, deep end
  return at, FAR - deep, long, deep
end

local function bar(p, side, at, long, deep, ink)
  local x, y, w, h = edge_bar(side, at, long, deep)
  fill(p, x, y, w, h, ink)
end

local function empty_bar(p, side, at, long, deep)
  local x, y, w, h = edge_bar(side, at, long, deep)
  frame(p, x, y, w, h, 2, "rule")
end

-- One cell for each setting, with the current one filled.
local function choice_mark(p, side, c, of, at)
  local long, gap = math.max(of * 15, 60), 5
  local cell = (long - gap * (of - 1)) / of
  for k = 1, of do
    local from = c - long / 2 + (k - 1) * (cell + gap)
    if at == k then bar(p, side, from, cell, MARK, "key") else empty_bar(p, side, from, cell, MARK) end
  end
  if at == "moving" then bar(p, side, c - cell / 2, cell, MARK, "key") end
end

-- A chevron.
local function page_mark(p, side, c)
  local e, f, a, b = EDGE + 2, FAR - 2, 11, 9
  local chevron = {
    left = { { e + b, c - a }, { e, c }, { e + b, c + a } },
    right = { { f - b, c - a }, { f, c }, { f - b, c + a } },
    top = { { c - a, e + b }, { c, e }, { c + a, e + b } },
    bottom = { { c - a, f - b }, { c, f }, { c + a, f - b } },
  }
  stroke(p, along({}, chevron[side]), 4, "key")
end

-- The stripes of a guard, which fill while the button is held. `run` is how far that is.
local function hold_mark(p, side, c, run)
  local long, stripes = 72, {}
  local start = c - long / 2
  for k = 0, 4 do
    local s = start + 3 + k * 14
    closed(stripes, ({
      left = { { 20, s + 8 }, { 32, s }, { 32, s + 8 }, { 20, s + 16 } },
      right = { { 748, s }, { 736, s + 8 }, { 736, s + 16 }, { 748, s + 8 } },
      top = { { s, 32 }, { s + 8, 20 }, { s + 16, 20 }, { s + 8, 32 } },
      bottom = { { s, 748 }, { s + 8, 736 }, { s + 16, 736 }, { s + 8, 748 } },
    })[side])
  end
  shape(p, stripes, "key")
  if run and run > 0.001 then bar(p, side, start, long * run, 12, "key") end
end

-- Whether something from `left` to `right` stands above or below the alerts.
local function at_alerts(left, right) return left < ALERT_END + 4 and right > ALERT_X - 4 end

-- The frame of a button that is down, outside the word and inside the glass, and clear of the
-- alerts and of what is in the middle.
local function pressed(p, x, y, w, h)
  local left, right = math.max(x - 5, EDGE), math.min(x + w + 5, FAR)
  local top, foot = math.max(y - 5, EDGE), math.min(y + h + 5, FAR)
  if at_alerts(left, right) then
    if top < ALERT_Y then foot = math.min(foot, ALERT_Y - 4) else top = math.max(top, ALERT_FOOT + 4) end
  end
  -- Which corner a box takes away: how far the frame is cut in, and down to where.
  local corner = nil
  for _, it in p.keep_off do
    local from, to, under = it[1] - 4, it[1] + it[3] + 4, it[2] + it[4] + 4
    if right <= from or left >= to or foot <= it[2] - 4 or top >= under then continue end
    local is_left = left < from
    -- An open corner shows less room than a whole side, so it gets more.
    if under < foot then
      corner = { is_left = is_left, x = if is_left then from - 3 else to + 3, y = under + 3 }
    elseif is_left then
      right = from
    else
      left = to
    end
  end
  if not corner then return frame(p, left, top, right - left, foot - top, 3, "data") end
  -- The line of a frame is inside it, and that of a path on its edge.
  local half = 1.5
  left, right, top, foot = left + half, right - half, top + half, foot - half
  local y = corner.y + half
  local around
  if corner.is_left then
    local x = corner.x - half
    around = { { left, top }, { x, top }, { x, y }, { right, y }, { right, foot }, { left, foot } }
  else
    local x = corner.x + half
    around = { { x, top }, { right, top }, { right, foot }, { left, foot }, { left, y }, { x, y } }
  end
  stroke(p, closed({}, around), 3, "data")
end

-- Where the text of a legend starts, and how it stands there.
local function start(side, c)
  if side == "left" then return LEFT, "left" end
  if side == "right" then return RIGHT, "right" end
  return c, "center"
end

-- The two lines of a name. The second is nil if there is only one.
local function halves(name)
  local lines = string.split(name, "\n")
  return lines[1], lines[2]
end

local function one_line(name) return (string.gsub(name, "\n", " ")) end

-- A name of one or two lines, or a name with a setting below it.
local function plain(p, name, legend, button)
  local side, c = place(name)
  local across = side == "left" or side == "right"
  local go, tag = legend.go, legend.tag
  local filled = go or (legend.kind == "page" and legend.open)
  local value = legend.value or tag
  -- The one or two lines and how they look.
  local first, second = halves(legend.name)
  local style, below = words(LEGEND, "key"), nil
  if value then
    first, second = one_line(legend.name), value
    style, below = words(NAME, "key"), figure(LEGEND)
  elseif second then
    style = words(26, "key")
    below = style
  end
  -- The frame round a word, with the room that keeps another frame off it.
  local tag_wide = if tag then math.ceil(width(p, tag, figure(24))) + 18 else 0
  local wide = width(p, first, style)
  if tag then
    wide = math.max(wide, tag_wide + 6)
  elseif second then
    wide = math.max(wide, width(p, second, below))
  end
  local high = if second then 74 else 46

  -- The lowest pair on a side stands a little higher, clear of the alerts, and more so if it
  -- is long enough to reach over them.
  local lift = 0
  if across and second and c == CENTRES[5] then
    local over = if side == "left" then at_alerts(0, LEFT + wide + 7) else at_alerts(RIGHT - wide - 7, FAR)
    lift = if over then 10 else 4
  end

  -- The block of the page that is open touches the bezel, in place of the mark.
  local bw = math.ceil(if across then wide + LEFT - EDGE + 10 else wide + 24)
  local bx = if side == "left" then EDGE elseif side == "right" then FAR - bw else c - bw / 2
  local by = if across then c - high / 2 - lift elseif side == "top" then EDGE else FAR - high
  if filled then
    fill(p, bx, by, bw, high, if go then "go" else "key")
  elseif legend.kind == "push" then
    bar(p, side, c - 15, 30, MARK, "key")
  elseif legend.kind == "choice" then
    choice_mark(p, side, c, legend.of, legend.at)
  elseif legend.kind == "page" then
    page_mark(p, side, c)
  else
    hold_mark(p, side, c, button.run)
  end

  local half = if second then PITCH / 2 else 0
  local x, align = start(side, c)
  local y
  if across then
    y = c - lift - half
  elseif filled then
    y = by + high / 2 - half
  elseif side == "top" then
    -- The chevron is deeper than the other marks.
    y = if legend.kind == "page" and not second then TOP + 4 else TOP
  else
    y = BOTTOM - if second then PITCH else 0
  end
  local function look(style) return with(style, { ink = if filled then "black" else style.ink, align = align }) end
  if second and not tag then
    lines(p, x, y, first, look(style), second, look(below), PITCH)
  else
    text(p, x, y, first, look(style))
  end
  if tag then
    local left = if side == "left" then x elseif side == "right" then x - tag_wide else c - tag_wide / 2
    frame(p, left, y + 15, tag_wide, 34, 3, "data")
    text(p, left + tag_wide / 2, y + 32, tag, figure(24, "data", "center"))
  end

  if not button.down then return end
  -- It stops short of the mark, which goes on showing what kind of button this is.
  if filled then
    pressed(p, bx + 2, by + 2, bw - 4, high - 4)
  elseif across then
    local left = if side == "left" then LEFT - 2 else RIGHT - wide - 2
    pressed(p, left, c - lift - (if second then 27 else 17), wide + 4, if second then 54 else 34)
  elseif side == "top" then
    pressed(p, c - wide / 2 - 3, 37, wide + 6, if tag then 63 elseif second then 54 else 30)
  else
    pressed(p, c - wide / 2 - 3, if second then 672 else 701, wide + 6, if second then 57 else 28)
  end
end

-- A switch whose state isn't reported claims neither: it has two empty cells, and dashes
-- below its name.
local function unknown_switch(p, name, legend, button)
  local side, c = place(name)
  local top, guard = side == "top", legend.kind == "power"
  local first, second = halves(legend.name)
  if not second or not (guard or top) then
    return plain(p, name, {
      kind = if guard then "hold" else "choice", of = 2, at = "unknown", name = legend.name, value = M.UNKNOWN,
    }, button)
  end
  -- At a power switch and along the top there is no room for the whole name in one line, so it
  -- keeps its two, with the dashes as a third.
  local x, align = start(side, c)
  local style = words(if top then NAME + 2 else NAME, "key", align)
  local y, step = if top then TOP - 3 else c - 28, if top then 24 else 31
  local wide = math.max(width(p, first, style), width(p, second, style))
  if guard then hold_mark(p, side, c, button.run) else choice_mark(p, side, c, 2, "unknown") end
  text(p, x, y, first, style)
  lines(p, x, y + step, second, style, M.UNKNOWN, figure(LEGEND), if top then 25 else 28)
  if button.down then
    local left, more = x - wide / 2 - 3, 6
    if side == "left" then left, more = x - 2, 4 elseif side == "right" then left, more = x - wide - 2, 4 end
    pressed(p, left, y - 9, wide + more, step + 45)
  end
end

-- A switch: a cell at the bezel and a block round the word, both lit while it is on. It is
-- darker than a page that is open, so that it never outranks what the page is about.
local function switch(p, name, legend, button)
  local on, guard = legend.on, legend.kind == "power"
  if on == nil then return unknown_switch(p, name, legend, button) end
  local side, c = place(name)
  local first, second = halves(legend.name)
  local style = words(if second then 24 else 26, if on then "black" else "key", "center")
  local high = if second then 60 else 34
  local wide = math.ceil(math.max(width(p, first, style), if second then width(p, second, style) else 0)) + 16
  -- Stripes are deeper than the cell of a switch, so the block stands off from them.
  local out = if guard then 1 else 6
  local x = if side == "left" then LEFT - out elseif side == "right" then RIGHT + out - wide else c - wide / 2
  local y
  if side == "top" then
    y = EDGE + MARK + 5
  elseif side == "bottom" then
    y = FAR - MARK - 5 - high
  else
    -- The lowest one stands a little higher, clear of the alerts.
    y = c - high / 2 - if second and c == CENTRES[5] then 10 else 0
  end
  if guard then
    hold_mark(p, side, c, button.run)
  elseif on then
    bar(p, side, c - 15, 30, MARK, "key")
  else
    empty_bar(p, side, c - 15, 30, MARK)
  end
  if on then fill(p, x, y, wide, high, "lit") else frame(p, x, y, wide, high, 2, "rule") end
  local middle = y + high / 2
  if second then
    lines(p, x + wide / 2, middle - 13.5, first, style, second, style, 27)
  else
    text(p, x + wide / 2, middle, first, style)
  end
  if button.down then pressed(p, x, y, wide, high) end
end

-- Two settings on one button at the side, each on a line of its own.
local function double(p, name, legend, button)
  local side, c = place(name)
  local x, align = start(side, c)
  local first, second = halves(legend.value)
  local title, style = words(NAME, "key", align), figure(24, "data", align)
  choice_mark(p, side, c, legend.of, legend.at)
  text(p, x, c - 32, legend.name, title)
  lines(p, x, c + 1, first, style, second, style, 28)
  if button.down then
    local wide = math.max(width(p, legend.name, title), width(p, first, style), width(p, second, style)) + 11
    pressed(p, if side == "left" then x - 2 else x - wide + 2, c - 43, wide, 84)
  end
end

local function step_pair(p, name, legend, buttons)
  local side, top = place(name)
  local _, foot = place(legend.down)
  local left, held = side == "left", legend.held
  local cx, middle = if left then 38 else 730, (top + foot) / 2
  stroke(p, along(along({}, { { cx, top + 24 }, { cx, middle - 20 } }), { { cx, middle + 20 }, { cx, foot - 24 } }), 3, "rule")
  for _, it in { { name, top, 1 }, { legend.down, foot, -1 } } do
    local y, way, arrows = it[2], it[3], {}
    for _, at in if held then { y - 9, y + 11 } else { y } do
      closed(arrows, { { cx - 15, at + way * 10 }, { cx, at - way * 12 }, { cx + 15, at + way * 10 } })
    end
    shape(p, arrows, "key")
  end
  local high = if held then 56 else 44
  for _, it in { { name, top }, { legend.down, foot } } do
    if buttons[it[1]].down then pressed(p, cx - 18, it[2] - high / 2, 36, high) end
  end
  text(p, if left then EDGE + 4 else FAR - 4, middle, legend.name, words(24, "key", if left then "left" else "right"))
end

local function legend(p, name, buttons)
  local button = buttons[name]
  local it = button.legend
  if it.kind == "steps" then
    step_pair(p, name, it, buttons)
  elseif it.kind == "switch" or it.kind == "power" then
    switch(p, name, it, button)
  elseif it.kind == "choice" and string.find(it.value, "\n") then
    double(p, name, it, button)
  elseif it.kind ~= "second" then
    plain(p, name, it, button)
  end
end

-- A line along the bezel that makes one group of the buttons from the first to the last. What
-- isn't there isn't joined to anything. If the first has steps, it runs in line with them.
local function rail(p, first, last, steps, buttons)
  local letter = string.sub(first, 1, 1)
  local x = if letter == "L" then (if steps then 38 else 24) else (if steps then 730 else 744)
  local line = {}
  for i = tonumber(string.sub(first, 2)), tonumber(string.sub(last, 2)) - 1 do
    if buttons[letter .. i] and buttons[letter .. i + 1] then
      along(line, { { x, CENTRES[i] + 42 }, { x, CENTRES[i] + 79 } })
    end
  end
  stroke(p, line, 3, "rule")
end

-- What draws the buttons of a page:
--
-- - `rails`: groups of buttons, `{ "L1", "L3" }`. With `steps`, it begins below a pair of them.
-- - `names`: names of groups, `{ "R2", "LANDING", 43 }`: the first button, and how far above it.
-- - `keep_off(seen)`: boxes in the middle that a frame must not touch.
--
-- Any of them can be missing. `rails` and `names` can be functions too.
function M.page(about)
  local function of(field, seen)
    local it = about[field]
    return if type(it) == "function" then it(seen) else it or {}
  end
  return function(g, seen, buttons)
    local p = M.pen(g, seen, of("keep_off", seen))
    for _, side in { "L", "B", "R", "T" } do
      for i = 1, 5 do
        if buttons[side .. i] then legend(p, side .. i, buttons) end
      end
    end
    for _, it in of("rails", seen) do rail(p, it[1], it[2], it.steps, buttons) end
    for _, it in of("names", seen) do
      local side, c = place(it[1])
      local x, align = start(side, c)
      text(p, x, c - it[3], it[2], words(NAME, "dim", align))
    end
  end
end

-- What draws the middle, with a pen in place of `g`.
function M.center(draw)
  return function(g, seen, buttons) draw(M.pen(g, seen), seen, buttons) end
end

-- What many buttons say.

local PAGES = {
  nav = "NAV", weapons = "WPN", ship = "SHIP", util = "UTIL", player = "PLYR", trade = "TRDE", binds = "BINDS",
}
M.PAGES = PAGES

-- The page in the bottom row that is lit.
function M.current(seen)
  for _, shown in seen.row do
    if shown.on then return shown.page end
  end
  error("no page of the row is lit")
end

-- Adds the bottom row.
function M.row(seen, legends)
  legends.B1 = M.push("SWAP")
  for i, page in seen.row do legends["B" .. i + 1] = M.open(PAGES[page.page], page.on) end
  return legends
end

function M.master(seen)
  local at = ({ scm = 1, nav = 2 })[seen.master_mode] or "unknown"
  local word = ({ scm = "SCM", nav = "NAV", stealth = "STEALTH", smp = "SMP" })[seen.master_mode]
  return M.choice("MASTER", 2, at, word or M.UNKNOWN)
end

local SEAT = {
  inactive = "NONE", flight = "FLT", guns = "GUNS", turret = "TRRT", missile = "MSL",
  scan = "SCAN", mining = "MINE", quantum = "QT", refuel = "RFUEL", salvage = "SALV",
}
-- The menu of the seat modes, or the way back from there.
function M.mode(seen, open) return M.open("MODE", open, SEAT[seen.seat_mode or ""] or M.UNKNOWN) end

-- What can stand in the middle of any page.

-- One big word with its name above and lines of help below. `y` is the middle of the word.
function M.headline(p, name, word, size, y, help)
  local style, gap = figure(size, "data", "center"), size * 0.4 + 32
  if name == "" then
    text(p, 384, y, word, style)
  else
    lines(p, 384, y - gap, name, words(24, "dim", "center"), word, style, gap)
  end
  for i, line in help or {} do
    text(p, 384, y + size * 0.6 + 32 + (i - 1) * 34, line, words(26, "dim", "center"))
  end
end

-- The game reports nothing for this page.
function M.no_data(p) text(p, 384, 350, "NO DATA", figure(56, "data", "center")) end

return M
