-- The ship from above with its shields, as Ship and Fight of Futuristic have it.

local F = require("futuristic")

local H = {}

-- The right half, nose up, from its middle in hundredths of its size. The left one is the
-- same.
local HALF = { { 0, -100 }, { 15, -70 }, { 31, -34 }, { 98, 34 }, { 98, 56 }, { 52, 58 }, { 44, 84 }, { 20, 84 }, { 13, 72 } }

local function tenth(v) return math.round(v * 10) / 10 end

-- As full as the hull is whole. `size` is half its length. It empties from the nose. In
-- serious trouble all of it is red, as the figure says the rest.
function H.ship(g, l, cx, cy, size, hull, level)
  local color, full = l.ink, hull / 100
  if level == "critical" then color, full = l.bad, 1 end
  local points = {}
  local function add(x, y) table.insert(points, { tenth(cx + x * size / 100), tenth(cy + y * size / 100) }) end
  for _, p in HALF do add(p[1], p[2]) end
  for i = #HALF, 2, -1 do add(-HALF[i][1], HALF[i][2]) end
  local outline = F.path(points, true)
  -- The line round it rounds its corners.
  local edge = size / 14
  local top, high, broad = cy - size - edge / 2, size * 1.84 + edge, size * 2.1
  local function part(color, from)
    g.path(outline, color, edge, color, { cx - broad / 2, from, broad, top + high - from })
  end
  if full < 1 then part(l.mid, top) end
  if full > 0 then part(color, top + high * (1 - full)) end
end

local function color_of(l, level)
  return if level == "critical" then l.bad elseif level == "low" then l.warn else l.ink
end

-- A single one is a ring.
local function ring(g, l, cx, cy, r, thick, percent, limits)
  local function arc(large, x, y, color)
    g.path({ { "move", cx, cy - r }, { "arc", x, y, r, true, large } }, nil, thick, color, nil, "flat")
  end
  -- All the way round, but for a hair: an arc can't be a whole circle.
  arc(true, cx - 0.1, cy - r, if percent > 0 then l.dim else l.bad)
  if percent == 0 then return end
  local angle = math.min(percent * 3.6, 359.9) * math.pi / 180
  arc(percent > 50, cx + r * math.sin(angle), cy - r * math.cos(angle), color_of(l, F.level(percent, limits)))
end

-- On each side that has a shield a thin line, and on it a slab as long as the shield is
-- strong. `half` is from the middle to the far edge of a slab.
function H.shields(g, l, cx, cy, half, thick, faces, limits)
  if #faces == 1 then return ring(g, l, cx, cy, half - thick / 2, thick, faces[1], limits) end
  if #faces ~= 2 and #faces ~= 4 then return end
  local long = 2 * half - 2 * thick - math.max(half * 0.12, 8)
  for side, percent in faces do
    -- The front and the left one lie before the middle.
    local off = (half - thick / 2) * (if side % 2 == 1 then -1 else 1)
    local function slab(n, t, color)
      local radius = math.min(t / 2, 3)
      if side <= 2 then return F.block(g, cx - n / 2, cy + off - t / 2, n, t, radius, color) end
      F.block(g, cx + off - t / 2, cy - n / 2, t, n, radius, color)
    end
    -- The line turns red when the shield is gone: a shot goes through, also when the pilot
    -- has turned it off.
    slab(long, thick / 3, if percent > 0 then l.dim else l.bad)
    if percent > 0 then
      slab(math.max(long * percent / 100, thick), thick, color_of(l, F.level(percent, limits)))
    end
  end
end

return H
