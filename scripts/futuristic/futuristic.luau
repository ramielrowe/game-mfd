-- How Futuristic looks: its colours, type, keys, and what stands in the middle.
-- Any page can use it. Only what Fly and Trade need is here.

local F = {}

local LOOKS = {
  night = {
    field = 0x0f1114, plate = 0x2b3038, tide = 0x2c30a0, tab = 0x69707c, on_tab = 0xffffff,
    dim = 0x4c525c, mid = 0x8b929d, ink = 0xf2f4f6, on_ink = 0x141619, quiet = 0xb1b7c0,
    live = 0x5458ff, on_live = 0xffffff, warn = 0xffb020, bad = 0xe0302a, on_bad = 0xffffff,
    bad_dim = 0x6d1a18, on_warn = 0x1c1402,
  },
  day = {
    field = 0xf8f9fb, plate = 0xe9ecf1, tide = 0xb4b8ff, tab = 0x4d5461, on_tab = 0xffffff,
    dim = 0xa4abb7, mid = 0x626975, ink = 0x101215, on_ink = 0xf7f8fa, quiet = 0x434954,
    live = 0x3338f0, on_live = 0xffffff, warn = 0xffab0f, bad = 0xcc1f1a, on_bad = 0xffffff,
    bad_dim = 0x8f2320, on_warn = 0x1c1402,
  },
}

function F.colors(seen) return LOOKS[seen.look] end

-- Type: a size and a weight. The larger, the lighter.

local function of(size, weight) return { size = size, font = "geist " .. weight } end
local function strong(kind) return of(kind.size, "semibold") end

local FIGURE, TANK = of(34, "regular"), of(28, "medium")
local VALUE, LABEL, SMALL = of(24, "semibold"), of(22, "medium"), of(21, "medium")
F.PLACE, F.SAY, F.LABEL = of(32, "medium"), of(26, "medium"), LABEL
F.BIG, F.TITLE, F.TANK = of(64, "light"), of(42, "regular"), TANK
F.ROW, F.SMALL, F.strong = of(22, "medium"), SMALL, strong

-- The type that lets a figure of so many signs fit into the disc.
function F.hero(signs)
  if signs <= 3 then return of(104, "light") end
  if signs == 4 then return of(86, "light") end
  if signs == 5 then return of(70, "light") end
  return if signs <= 7 then of(46, "regular") else of(40, "regular")
end

local function line_of(kind) return math.round(kind.size * 1.12) end

-- The width of a letter in thousandths of its size. Each is looked up only once.
local known = {}
local function thousandths(g, letter, kind)
  local font = if kind.font == "geist semibold" then kind.font else "geist medium"
  local letters = known[font] or {}
  known[font] = letters
  local w = letters[letter]
  if not w then
    w = math.round(g.width(letter, 1000, font))
    letters[letter] = w
  end
  return w
end

local function wide(g, text, kind)
  local sum = 0
  for _, code in utf8.codes(text) do sum += thousandths(g, utf8.char(code), kind) end
  return sum * kind.size / 1000
end
F.wide = wide

-- The text, cut to `max` with an ellipsis if it is wider.
function F.fit(g, text, max, kind)
  local most, dots = max * 1000 / kind.size, thousandths(g, "…", kind)
  local so_far, cut, i = 0, 0, 0
  for at, code in utf8.codes(text) do
    local letter = utf8.char(code)
    so_far += thousandths(g, letter, kind)
    if so_far > most or i >= 200 then
      return string.gsub(string.sub(text, 1, cut), "[ ,.]+$", "") .. "…"
    end
    if so_far + dots <= most then cut = at + #letter - 1 end
    i += 1
  end
  return text
end

-- One line of words. `y` is the top of its box. `with` may have `align`, `steady` for a
-- figure that keeps changing, and `more`: another text, its type and its colour.
function F.words(g, x, y, text, kind, color, with)
  with = with or {}
  local closer = 0
  if with.steady and kind.size > 100 then
    closer = -0.06 * kind.size
    x += closer / 2
  elseif kind.size > 60 then
    closer = -0.035 * kind.size
  end
  local runs = { {
    text = text, font = kind.font, size = kind.size, color = color,
    spacing = closer, steady = with.steady,
  } }
  if with.more then
    local text, kind, color = table.unpack(with.more)
    runs[2] = { text = text, font = kind.font, size = kind.size, color = color, steady = with.steady }
  end
  g.text(x, g.baseline(kind.font, kind.size, y, line_of(kind)), with.align or "center", runs)
end

local function block(g, x, y, w, h, radius, fill) g.rect(x, y, w, h, fill, nil, nil, radius) end
F.block = block

local function path(points, close)
  local steps = {}
  for i, p in points do steps[i] = { if i == 1 then "move" else "line", p[1], p[2] } end
  if close then table.insert(steps, { "close" }) end
  return steps
end

-- 6 px round x, y. It points along dx, dy.
local function chevron(g, x, y, dx, dy, color)
  local points = {}
  for i, p in { { -1, -1 }, { 0, 1 }, { 1, -1 } } do
    points[i] = {
      x + p[1] * 6 * math.abs(dy) + p[2] * 3 * dx,
      y + p[1] * 6 * math.abs(dx) + p[2] * 3 * dy,
    }
  end
  g.path(path(points), nil, 2.4, color, { x - 10, y - 10, 20, 20 })
end

-- The keys. Each runs in from the edge.

local SIZE, DEEP_SIDE, DEEP_TOP, PAGES, CORNER = 768, 160, 96, 712, 10
F.SHORT, F.SIDE, F.CORNER = 136, DEEP_SIDE, CORNER
local TOP_WIDE, WORDS_IN, MARK_IN = 117, 44, 28

local SIDES = { L = "left", B = "bottom", R = "right", T = "top" }

-- The side that a button is on, and how far along it.
local function place(button)
  return SIDES[string.sub(button, 1, 1)], 20 + 121 * tonumber(string.sub(button, 2))
end

-- A box from `from` to `to` deep into the screen, with round corners there.
local function area(side, c, from, to)
  local deep, r = to - from, CORNER
  if side == "left" then return from, c - 40, deep, 80, { 0, r, r, 0 } end
  if side == "right" then return SIZE - to, c - 40, deep, 80, { r, 0, 0, r } end
  if side == "top" then return c - 58.5, from, 117, deep, { 0, 0, r, r } end
  return c - 58.5, SIZE - to, 117, deep, { r, r, 0, 0 }
end

local INWARD = { left = { 1, 0 }, right = { -1, 0 }, top = { 0, 1 }, bottom = { 0, -1 } }

-- One colour at the start of each turn, and the other half way through it.
local function between(a, b, turns)
  local share, mixed = (1 + math.cos(turns * (2 * math.pi))) / 2, 0
  for shift = 0, 16, 8 do
    local x, y = bit32.extract(a, shift, 8), bit32.extract(b, shift, 8)
    mixed += bit32.lshift(math.round(x * share + y * (1 - share)), shift)
  end
  return mixed
end

-- What a key is shows in the gutter between the edge and the words.
local function mark(g, l, side, c, key, ink, seconds)
  local upright = side == "left" or side == "right"
  local x = if side == "left" then MARK_IN elseif side == "right" then SIZE - MARK_IN else c
  local y = if upright then c else MARK_IN
  local full = if upright then 40 else 56
  local function bar(along, long, thick)
    if upright then return x - thick / 2, y + along - long / 2, thick, long end
    return x + along - long / 2, y - thick / 2, long, thick
  end
  if key.kind == "toggle" then
    if key.state == "unknown" then
      local bx, by, w, h = bar(0, full, 8)
      return g.rect(bx, by, w, h, nil, 2, l.mid, 4)
    end
    local color = if key.state == "on" then l.on_tab
      elseif key.state == "moving" then between(l.ink, l.dim, seconds / 2) else l.dim
    local bx, by, w, h = bar(0, full, 5)
    block(g, bx, by, w, h, 2.5, color)
  elseif key.kind == "choice" then
    local gap = if key.n > 4 then 2 else 4
    local long = (full - gap * (key.n - 1)) / key.n
    for i = 1, key.n do
      local bx, by, w, h = bar((i - 1 - (key.n - 1) / 2) * (long + gap), long, 5)
      block(g, bx, by, w, h, 2.5, if key.lit == i then l.ink else l.dim)
    end
  elseif key.kind == "step" then
    local way = if key.up then -1 else 1
    local base = y - 5 * way
    local points = { { x - 6.5, base }, { x + 6.5, base }, { x, y + 5 * way } }
    g.path(path(points, true), l.ink, nil, nil, { x - 9, y - 9, 18, 18 })
  elseif key.kind == "page" then
    -- The one of the page that is open points back.
    local way = if key.open then -1 else 1
    chevron(g, x, y, INWARD[side][1] * way, INWARD[side][2] * way, ink)
  elseif key.kind == "stop" then
    block(g, x - 6, y - 6, 12, 12, 1, ink)
  end
end

local function key_lines(g, side, key, deep)
  local upright = side == "left" or side == "right"
  local most = if upright then deep - WORDS_IN - 4 else TOP_WIDE - 4
  local bold = key.kind == "stop" or key.kind == "go" or key.open
    or (key.kind == "toggle" and key.state == "on")
  local lines = {}
  for _, text in string.split(key.name, "\n") do
    local kind, high = if key.value then SMALL elseif bold then strong(LABEL) else LABEL, 25
    if key.value then high = 24 end
    table.insert(lines, { text = F.fit(g, text, most, kind), kind = kind, quiet = key.value ~= nil, high = high })
  end
  if key.value then
    local kind
    if upright then
      kind = if wide(g, key.value, VALUE) < deep - WORDS_IN - 8 then VALUE else strong(LABEL)
    else
      kind = if wide(g, key.value, strong(LABEL)) < TOP_WIDE - 9 then strong(LABEL) else strong(SMALL)
    end
    table.insert(lines, { text = F.fit(g, key.value, most, kind), kind = kind, high = 26 })
  end
  if #lines > 2 then
    for _, line in lines do line.high = 23 end
  end
  return lines
end

local function draw_key(g, l, button, key, seconds, left)
  local side, c = place(button)
  local deep = if side == "top" then DEEP_TOP elseif side == "left" then left else DEEP_SIDE
  local fill, ink, quiet = l.plate, l.ink, l.quiet
  if key.open or (key.kind == "toggle" and key.state == "on") then
    fill, ink, quiet = l.tab, l.on_tab, l.on_tab
  end
  if key.kind == "go" then fill, ink, quiet = l.live, l.on_live, l.on_live end
  if key.kind == "stop" then fill, ink, quiet = l.ink, l.on_ink, l.on_ink end

  local x, y, w, h, radii = area(side, c, 0, deep)
  g.rect(x, y, w, h, fill, nil, nil, radii)
  if key.down then
    -- Its line at the edge of the screen lies outside.
    x, y, w, h, radii = area(side, c, -6, deep)
    g.rect(x, y, w, h, nil, 2, if key.kind == "stop" then l.mid else l.ink, radii)
  end
  mark(g, l, side, c, key, ink, seconds)

  local lines, high = key_lines(g, side, key, deep), 0
  for _, line in lines do high += line.high end
  local top = if side ~= "top" then c - high / 2
    elseif high > 56 then 92 - high else 37 + (54 - high) / 2
  local at = if side == "left" then WORDS_IN elseif side == "right" then SIZE - WORDS_IN else c
  local align = if side == "top" then "center" else side
  for _, line in lines do
    F.words(g, at, top + (line.high - line_of(line.kind)) / 2, line.text, line.kind,
      if line.quiet then quiet else ink, { align = align, steady = key.counts })
    top += line.high
  end
end

-- One of the pages in the row at the bottom. A chevron says that a press on the open one
-- goes up.
local function draw_tab(g, l, button, key)
  local side, c = place(button)
  local deep = SIZE - PAGES
  local x, y, w, h, radii = area(side, c, 0, deep)
  g.rect(x, y, w, h, if key.on then l.tab else l.plate, nil, nil, radii)
  if key.down then
    x, y, w, h, radii = area(side, c, -6, deep)
    g.rect(x, y, w, h, nil, 2, l.ink, radii)
  end
  if not key.on then return F.words(g, c, PAGES + 6, key.name, SMALL, l.ink) end
  local long = wide(g, key.name, SMALL)
  local left = c - (long + 20) / 2
  F.words(g, left, PAGES + 6, key.name, SMALL, l.on_tab, { align = "left" })
  chevron(g, left + long + 14, PAGES + 19, 0, -1, l.on_tab)
end

-- All keys, the row of pages last. `left` is how long those on the left are, if not as long
-- as those on the right.
function F.keys(g, seen, keys, left)
  local l = F.colors(seen)
  for _, side in { "L", "B", "R", "T" } do
    for i = 1, 5 do
      local key = keys[side .. i]
      if key and key.kind ~= "tab" then draw_key(g, l, side .. i, key, seen.seconds, left or DEEP_SIDE) end
    end
  end
  for i = 1, 5 do
    local key = keys["B" .. i]
    if key and key.kind == "tab" then draw_tab(g, l, "B" .. i, key) end
  end
end

-- The pages, always on the same five buttons.

local PAGE = {
  fly = "Fly", fight = "Fight", ship = "Ship", work = "Work", trade = "Trade", on_foot = "On foot",
  set_up = "Set up",
}
-- These share the last button.
local FIFTHS = { trade = true, on_foot = true, set_up = true }
local ABOVE = {
  flight_settings = "fly", fly_seat = "fly", fight_seat = "fight", ore = "work", work_seat = "work",
  filters = "trade", planets = "trade",
}

-- Until the pilot picks one, two MFDs share out the first two of them, but not under the
-- finger while one is open.
local function fifth(seen, main)
  if seen.last.fifth then return seen.last.fifth end
  if FIFTHS[main] then return main end
  return if seen.mfd == 1 and seen.mfds == 2 then "on_foot" else "trade"
end

-- Adds them to the keys of a page. A press on the one that is open goes up.
function F.tabs(seen, keys)
  local main = ABOVE[seen.page] or seen.page
  for i, page in { "fly", "fight", "ship", "work", fifth(seen, main) } do
    local key = { kind = "tab", name = PAGE[page], on = page == main }
    if page ~= seen.page then
      key.page = page
    elseif page == "trade" and seen.trade.expanded then
      -- The details aren't a page of their own.
      key.prices = "expand"
    else
      key.page = "all_pages"
    end
    keys["B" .. i] = key
  end
  return keys
end

-- What stands in the middle.

local CX, CY, WELL_R, DISC, RIM = 384, 306, 164, 98, 30
F.CX, F.CY = CX, CY

function F.disc(g, color) block(g, CX - DISC, CY - DISC, 2 * DISC, 2 * DISC, DISC, color) end

-- A circle that fills from the middle out. When it is full, the wait is over.
function F.well(g, l, part)
  block(g, CX - WELL_R, CY - WELL_R, 2 * WELL_R, 2 * WELL_R, WELL_R, l.field)
  if not part or part <= 0 then return end
  local start = DISC + 3
  local r = if part >= 1 then WELL_R else start + (WELL_R - RIM - start) * part
  g.rect(CX - r, CY - r, 2 * r, 2 * r, l.tide, 3, l.live, r)
end

-- Four letters and a dot every 30 degrees between them, in the rim of the well.
function F.compass(g, l, color, heading)
  for i = 0, 11 do
    local angle = (i * 30 - heading) * math.pi / 180
    local x, y = CX + 149 * math.sin(angle), CY - 149 * math.cos(angle)
    if i % 3 == 0 then
      F.words(g, x, y - 12, ({ "N", "E", "S", "W" })[i // 3 + 1], SMALL, color)
    else
      block(g, x - 2.5, y - 2.5, 5, 5, 2.5, color)
    end
  end
  local mark = path({ { CX - 13, CY - 106 }, { CX + 13, CY - 106 }, { CX, CY - 124 } }, true)
  g.path(mark, l.ink, 3, l.ink, { CX - 18, CY - 128, 36, 26 })
end

-- A figure with its unit, and its name below.
function F.figure(g, l, x, y, value, unit, name)
  local widest = string.gsub(value, "%d", "0")
  local long = wide(g, widest, FIGURE) + wide(g, unit, SMALL) > 128
  F.words(g, x, y + (if long then 5 else 0), value, if long then of(28, "regular") else FIGURE, l.ink,
    { steady = true, more = { " " .. unit, SMALL, l.quiet } })
  F.words(g, x, y + math.round(FIGURE.size * 1.12), name, SMALL, l.quiet)
end

-- The percentage, a bar and the name. Low, the bar turns amber. Critical, it is all red.
function F.tank(g, l, x, y, name, percent, level)
  if not percent then return end
  local w, bad, low = 112, level == "critical", level ~= nil
  local on = if bad then l.on_bad else l.ink
  if bad then
    local plate = math.max(w + 20, wide(g, name, SMALL) + 20)
    block(g, x - plate / 2, y - 4, plate, 74, CORNER, l.bad)
  end
  if low then
    F.words(g, x, y, tostring(percent), strong(TANK), on, { more = { " low", strong(LABEL), on } })
  else
    F.words(g, x, y, tostring(percent), TANK, on)
  end
  block(g, x - w / 2, y + 34, w, 5, 2.5, if bad then l.bad_dim else l.dim)
  if percent > 0 or level == "low" then
    local color = if bad then l.on_bad elseif low then l.warn else l.ink
    block(g, x - w / 2, y + 34, math.max(w * percent / 100, 5), 5, 2.5, color)
  end
  F.words(g, x, y + 43, name, SMALL, if low then on else l.quiet)
end

-- Something to say in the middle of the page, with a smaller line below it.
function F.say(g, l, y, title, line)
  F.words(g, CX, y, title, F.TITLE, l.ink)
  if line then F.words(g, CX, y + 62, line, SMALL, l.quiet) end
end

function F.no_data(g, l) F.say(g, l, 290, "No data", "The game is not sending any") end

-- Figures.

-- With a comma between the thousands.
function F.grouped(n)
  local digits = string.format("%d", math.abs(n))
  local text = string.gsub(string.reverse(string.gsub(string.reverse(digits), "(%d%d%d)", "%1,")), "^,", "")
  return (if n < 0 then "−" else "") .. text
end

-- No space before the M: it stands for a million, and isn't a unit.
function F.price(n)
  if n < 1000000 then return F.grouped(n) end
  return string.format(if n < 99995000 then "%.2fM" else "%.1fM", n / 1e6)
end

-- How much there is, for a narrow column, rounded down.
function F.amount(scu)
  if scu < 10000 then return F.grouped(scu) end
  if scu < 1000000 then return string.format("%dK", scu // 1000) end
  return string.format("%d.%dM", scu // 1000000, scu // 100000 % 10)
end

return F
