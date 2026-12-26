-- Modern's WPN page: the whole fight. On top what keeps you alive, below it whose radar is on
-- you and what throws missiles off, and then the guns: what fires when the trigger is pulled.

local I = require("instruments")
local K = require("common/keys")
local M = require("modern")

local words, figure, text, lines = M.words, M.figure, M.text, M.lines
local LEFT, RIGHT = 160, 608

-- Two settings on one button: the mark leads the target or lags behind it, and there is one for
-- the group or one for each gun. The cells are in the order in which a press goes round.
local function pipper(seen)
  local mark, each = seen.aim_mark, seen.aim_marks
  local at = ({
    lead = { group = 1, each_gun = 2 }, lag = { each_gun = 3, group = 4 },
  })[mark]
  local first = ({ lead = "LEAD", lag = "LAG" })[mark] or M.UNKNOWN
  local second = ({ group = "GROUP", each_gun = "EACH GUN" })[each] or M.UNKNOWN
  return M.choice("PIPPER", 4, at and at[each] or "unknown", first .. "\n" .. second)
end

local function buttons(seen)
  local legends = {
    L3 = M.push("RESET"),
    L4 = pipper(seen),
    L5 = M.switch("PREC\nLINE", seen.precision_lines),
    B5 = M.hold("EJECT"),
    -- Where SHIP has the power switch of the same system.
    R1 = M.push("WPN\nMAX"),
    R2 = M.push("ENG\nMAX"),
    R3 = M.push("SHIELD\nMAX"),
    R4 = M.push("EVEN\nSPLIT"),
    T1 = M.setting("GIMBAL", seen.gimbals, { { "free", "FREE" }, { "fixed", "FIXED" } }),
    T2 = M.switch("STAGGER", seen.staggered_fire),
    T3 = M.mode(seen),
    T4 = M.master(seen),
    T5 = M.push("HAIL"),
  }
  M.steps(legends, "L1", "L2", "TARGET")
  return M.labels(K.weapons(seen), M.row(seen, legends))
end

-- Guns that fit. A ship with more lists one less, and how many are left out.
local GUNS_SHOWN = 10

-- The guns share the same room, however many there are, so the height of a line depends on the
-- ship and not on the moment.
local function list(p, guns, top, foot)
  local w = RIGHT - LEFT
  local shown = if #guns > GUNS_SHOWN then GUNS_SHOWN - 1 else #guns
  local more = #guns - shown
  local pitch = math.min(math.floor((foot - top + 4) / (shown + if more > 0 then 1 else 0)), 98)
  local h = pitch - if pitch > 50 then 8 else 4
  local tall = h >= 60
  local status_w, line_size = if tall then 88 else 66, math.clamp(math.floor(h * 0.6), 22, 28)
  local x, room = LEFT + 13, w - status_w - 32
  for i = 1, shown do
    local gun, y = guns[i], top + (i - 1) * pitch
    local middle, ink = y + h / 2, "dim"
    if gun.selected then
      M.fill(p, LEFT, y, w - status_w - 6, h, "data")
      ink = "black"
    else
      M.frame(p, LEFT, y, w - status_w - 6, h, 2, "rule")
    end
    local name = p.g.upper(gun.name)
    local maker, model = string.match(name, "^([^ ]*) (.*)$")
    if tall and maker then
      local largest, apart = 30, 29
      if h > 70 then largest, apart = 34, 34 end
      local size = math.clamp(M.fitting(p, model, figure(34), room).size, 26, largest)
      local above, style = words(24, ink), figure(size, ink)
      lines(p, x, middle - apart / 2, M.cut(p, maker, above, room), above, M.cut(p, model, style, room), style, apart)
    else
      local style = words(line_size, ink)
      text(p, x, middle, M.cut(p, name, style, room), style)
    end

    local status = if not gun.powered then "OFF" elseif gun.ready then "RDY" else ""
    if gun.selected and status == "RDY" then
      M.fill(p, RIGHT - status_w, y, status_w, h, "go")
      ink = "black"
    else
      ink = if gun.selected then "data" else "dim"
      M.frame(p, RIGHT - status_w, y, status_w, h, 2, if gun.selected then "data" else "rule")
    end
    text(p, RIGHT - status_w / 2, middle, status, figure(if tall then 34 else line_size, ink, "center"))
  end
  if more > 0 then text(p, x, top + shown * pitch + h / 2, `+{more} MORE`, figure(M.NAME, "dim")) end
end

-- Which group fires, how much of it can, and the guns.
local function fired(p, stores)
  local guns = stores.guns
  if #guns == 0 then return text(p, 384, 460, "NO GUNS", words(28, "dim", "center")) end
  local selected, ready, room = 0, 0, RIGHT - LEFT
  for _, gun in guns do
    if gun.selected then
      selected += 1
      if gun.powered and gun.ready then ready += 1 end
    end
  end
  if selected > 0 then
    local tally = `{ready} OF {selected} READY`
    local style = figure(26, if ready == selected then "go" else "data", "right")
    text(p, RIGHT, 317, tally, style)
    room -= M.width(p, tally, style) + 20
  end
  local name = p.g.upper(stores.group)
  local style = figure(math.max(M.fitting(p, name, figure(32), room).size, 24))
  text(p, LEFT, 317, M.cut(p, name, style, room), style)
  list(p, guns, 341, 632)
end

local LARGE, SMALL = { figure = 80, bar = 24, top = 182 }, { figure = 56, bar = 24, top = 182 }

local function center(p, seen)
  local stores, shields, hull = seen.stores, seen.shield_level, seen.hull
  local radar = seen.warnings and seen.warnings.radar
  if not (stores or shields or hull or radar) then return M.no_data(p) end

  -- The shields go first, so they are the biggest thing here. Without any, the hull is all
  -- there is, and has the whole width.
  if shields then
    I.vital(p, LEFT, 136, 256, "SHIELDS", shields, seen.limits.shield, LARGE)
    I.vital(p, 444, 136, RIGHT - 444, "HULL", hull, seen.limits.hull, SMALL)
  else
    I.vital(p, LEFT, 136, RIGHT - LEFT, "HULL", hull, seen.limits.hull, LARGE)
  end

  -- Whose radar is on you, between the two things that throw a missile off. Not carried is not
  -- the same as none left: then there is no figure.
  local y = 230
  if radar then I.lamp(p, (LEFT + RIGHT - I.LAMP_W) / 2, y, "RADR", radar) end
  if not stores then return end
  if stores.decoys then
    lines(p, LEFT, y + 9, "DECOY", words(M.NAME, "dim"), tostring(stores.decoys), figure(36), 31)
  end
  if stores.noise then
    lines(p, RIGHT, y + 9, "NOISE", words(M.NAME, "dim", "right"), tostring(stores.noise), figure(36), 31)
  end
  fired(p, stores)
end

return {
  buttons = buttons,
  draw = M.page({
    rails = { { "L2", "L3", steps = true }, { "R1", "R4" } },
    names = { { "R1", "POWER", 54 } },
    keep_off = function() return { { LEFT, 100, RIGHT - LEFT, 540 } } end,
  }),
  center = M.center(center),
}
