-- Futuristic's Fight page: what keeps you alive, and below it the guns you have.

local F = require("futuristic")
local hull = require("hull")
local vjoy = require("common/vjoy")
local words = F.words

-- One of two settings, with the words for them.
local function two(control, name, state, first, second, words)
  if state == "none" then return nil end
  local lit = if state == first then 1 elseif state == second then 2 else nil
  return { control = control, kind = "choice", n = 2, lit = lit, name = name, value = lit and words[lit] }
end

-- The game doesn't say how the power is split, so these keys have plain words and never a
-- setting. Three of them are kept down: none is where another page has a hold.
local function keys(seen)
  local marks = two("aim_marks", "Aim marks", seen.aim_marks, "group", "each_gun", { "Per group", "Per gun" })
  if marks and not marks.lit then marks.name = "Aim\nmarks" end
  return F.tabs(seen, {
    T1 = { vjoy = vjoy.more_to_weapons, kind = "once", name = "More to\nweapons" },
    R1 = { vjoy = vjoy.more_to_engines, kind = "once", name = "More to\nengines" },
    R2 = { vjoy = vjoy.more_to_shields, kind = "once", name = "More to\nshields" },
    R3 = { vjoy = vjoy.split_evenly, kind = "once", name = "Split\nevenly" },

    L1 = { vjoy = vjoy.next_target, kind = "step", up = true, name = "Next\ntarget" },
    L2 = { vjoy = vjoy.previous_target, kind = "step", name = "Previous\ntarget" },
    R4 = { vjoy = vjoy.first_target, kind = "once", name = "First\ntarget" },
    L3 = { action = "v_target_hail", kind = "once", name = "Hail\ntarget" },

    T2 = two("gimbals", "Gimbals", seen.gimbals, "free", "fixed", { "Free", "Fixed" }),
    L4 = two("aim_mark", "Aim by", seen.aim_mark, "lead", "lag", { "Lead", "Lag" }),
    T3 = F.toggle("staggered_fire", seen.staggered_fire, "Stagger", "on", "off"),
    L5 = F.toggle("precision_lines", seen.precision_lines, "Precision\nlines", "on", "off"),
    T4 = marks,
    R5 = F.seat_key(seen, "fight_seat"),
  })
end

local LEFT, RIGHT, CX = 180, 588, F.CX
-- So many guns have a row each. With more, the last row says how many are left.
local ROWS, LINE = 10, 34

-- Who has this ship in their radar. In order, or not reported, it is nobody.
local RADAR = {
  off = "Radar off", minor = "Targeted", minor_flashing = "Targeted", major = "Enemy aiming",
  major_flashing = "Enemy aiming",
}

-- A row that says so. Small: an amber dot. Serious: a red row. Off: a hollow dot.
local function fault(g, seen, l, x, y, w, text, light)
  local bad = light == "major" or light == "major_flashing"
  local row = if not bad then l.plate elseif light == "major" or seen.lit then l.bad else l.bad_dim
  F.block(g, x, y, w, 34, 8, row)
  local on, kind = l.ink, F.ROW
  if light == "off" then
    g.rect(x + 8, y + 12, 10, 10, nil, 2, l.mid, 5)
    on = l.quiet
  else
    F.block(g, x + 8, y + 12, 10, 10, 5, if bad then l.on_bad else l.warn)
    if bad then on, kind = l.on_bad, F.strong(F.ROW) end
  end
  words(g, x + 24, y + 5, text, kind, on, { align = "left" })
end

-- A row, with the bar of a switch: it is lit if the gun is in the group and fires.
local function draw_gun(g, l, gun, y, high)
  local state = if not gun.powered then "Off" elseif gun.ready then "Ready" else "Wait"
  local fill, ink, quiet = l.plate, l.ink, l.quiet
  if gun.selected and gun.powered and gun.ready then fill, ink, quiet = l.tab, l.on_tab, l.on_tab end
  local long, middle = math.min(high - 14, 36), y + high / 2
  F.block(g, LEFT, y, RIGHT - LEFT, high, math.min(F.CORNER, high / 4), fill)
  F.block(g, LEFT + 13, y + (high - long) / 2, 5, long, 2.5, if gun.selected then ink else l.dim)
  local kind = if gun.selected then F.strong(F.ROW) else F.ROW
  words(g, LEFT + 32, middle - 12.5, F.fit(g, gun.name, 280, kind), kind, ink, { align = "left" })
  words(g, RIGHT - 14, middle - 12, state, F.SMALL, quiet, { align = "right" })
end

-- The ship of the Ship page, between the countermeasures.
local function draw_ship(g, seen, l, y, half)
  local cy, faces, limits = y + half, seen.shield_faces, seen.limits
  hull.shields(g, l, CX, cy, half, if half > 80 then 11 else 9, faces, limits.shield)
  if seen.hull then
    local level = F.level(seen.hull, limits.hull)
    local inside = if #faces == 1 then 0.6 else 0.72
    hull.ship(g, l, CX, cy + half * 0.05, half * inside, seen.hull, level)
    -- Only a low one has a figure. Its place is kept free.
    if level then
      local bad, top = level == "critical", y + 2 * half + 8
      F.block(g, CX - 70, top, 140, 30, 8, if bad then l.bad else l.warn)
      words(g, CX, top + 2, `Hull low {seen.hull}`, F.strong(F.LABEL), if bad then l.on_bad else l.on_warn)
    end
  end
  local x = (LEFT + CX - half) / 2 + 2
  local decoys, noise = seen.stores.decoys, seen.stores.noise
  if decoys then F.figure(g, l, x, cy - 32, tostring(decoys), "", "Decoys", F.TITLE) end
  if noise then F.figure(g, l, 2 * CX - x, cy - 32, tostring(noise), "", "Noise", F.TITLE) end
end

-- From top to bottom: what keeps you alive, a line with the weapon group and whoever is
-- aiming at you, the guns. The sizes follow from the number of guns alone, so that nothing
-- moves in a fight.
local function center(g, seen)
  local l, stores = F.colors(seen), seen.stores
  if not stores then return F.no_data(g, l) end
  local count = #stores.guns
  local rows = math.min(count, ROWS)
  -- Few guns leave room for a larger ship.
  local half = if rows >= 9 then 68 elseif rows >= 3 then 88 else 100
  local ship = seen.hull or #seen.shield_faces > 0 or stores.decoys or stores.noise
  local ship_high = if ship then 2 * half + 54 else 0
  local room = 548 - ship_high - LINE - 8
  local step = if rows == 0 then 0 else math.min((room + 6) // rows, 92)
  local y = 108 + math.max(room - rows * step, 0) * (if rows > 0 then 0.4 else 0.45)
  if ship then draw_ship(g, seen, l, y, half) end
  y += ship_high

  -- With nothing at all to show, words in the middle, as on every page with no answer.
  local bare = not ship and count == 0
  if bare then
    words(g, CX, 290, "No guns", F.TITLE, l.ink)
  else
    -- Always as short as it has to be beside the warning, so that it stays the same when
    -- that comes.
    local group = if count > 0 then stores.group else "No guns"
    words(g, LEFT, y + 3, F.fit(g, group, 202, F.SAY), F.SAY, l.ink, { align = "left" })
  end
  local light = seen.warnings and seen.warnings.radar
  local word = light and RADAR[light]
  -- An alert for a missile says it louder.
  if word and not seen.alerts.missile then
    local w = 36 + math.ceil(F.wide(g, word, F.strong(F.LABEL)))
    if bare then
      fault(g, seen, l, CX - w / 2, 356, w, word, light)
    else
      fault(g, seen, l, RIGHT - w, y, w, word, light)
    end
  end
  y += LINE + 8

  local high = step - (if step > 60 then 10 elseif step > 38 then 6 else 3)
  local shown = if count > ROWS then ROWS - 1 else count
  for i = 1, shown do
    draw_gun(g, l, stores.guns[i], y, high)
    y += step
  end
  if count > shown then
    words(g, LEFT + 32, y + high / 2 - 12, `and {count - shown} more`, F.SMALL, l.quiet, { align = "left" })
  end
end

return { buttons = keys, draw = F.keys, center = center }
