-- Modern's PLYR page: the pilot on foot. What kills in seconds is large and on top, what takes
-- hours is below it, and then where you are and what you are doing.

local F = require("figures")
local I = require("instruments")
local K = require("common/keys")
local M = require("modern")

local words, figure, text = M.words, M.figure, M.text

-- Two columns.
local LEFT, MIDDLE, W, RIGHT = 152, 398, 218, 616

local function buttons(seen)
  -- Left: what you wear and carry. Right: what helps you see and sit.
  return M.labels(K.player(seen), M.row(seen, {
    L1 = M.push("HELMET"), L2 = M.push("VISOR\nWIPE"), L3 = M.push("GUN\nMODE"), L5 = M.push("LIGHT"),
    R1 = M.push("HEAD\nTRACK"), R2 = M.push("HEAD\nRESET"), R4 = M.push("PIT\nWHEEL"), R5 = M.push("PLAY\nSEAT"),
    T1 = M.push("MAP"), T2 = M.push("MOBI\nGLAS"), T3 = M.push("INVENTORY"), T5 = M.push("RESPAWN"),
  }))
end

-- A text on at most two lines.
local function wrapped(p, it, style, room)
  local all = string.split(string.match(string.gsub(it, "%s+", " "), "^ ?(.-) ?$"), " ")
  local first, next = all[1], 2
  while all[next] and M.width(p, `{first} {all[next]}`, style) <= room do
    first ..= " " .. all[next]
    next += 1
  end
  local second = table.concat(all, " ", next)
  return M.cut(p, first, style, room), if second == "" then nil else M.cut(p, second, style, room)
end

local function rule(p, y) M.stroke(p, M.along({}, { { LEFT, y }, { RIGHT, y } }), 2, "rule") end

-- A name and a word, from `x` on and `w` wide, in a frame if it is a danger.
local function fact(p, x, y, w, name, value, danger)
  local title, style = words(M.NAME, "dim"), figure(28, if danger then "caution" else "data", "right")
  text(p, x, y, name, title)
  value = M.cut(p, value, style, w - M.width(p, name, title) - 12)
  if danger then
    local wide = math.ceil(M.width(p, value, style)) + 16
    M.frame(p, x + w - wide, y - 19, wide, 38, 3, "caution")
  end
  text(p, if danger then x + w - 8 else x + w, y, value, style)
end

local LARGE, SMALL = { figure = 76, bar = 26 }, { figure = 44, bar = 14 }

local function body(p, player, limits, vitals, facts)
  I.vital(p, LEFT, 162, W, "HEALTH", player.health, limits.vital, LARGE)
  I.vital(p, MIDDLE, 162, W, "O2", player.oxygen, limits.vital, LARGE)
  I.vital(p, LEFT, 294, W, "FOOD", player.food, limits.supply, SMALL)
  I.vital(p, MIDDLE, 294, W, "WATER", player.water, limits.supply, SMALL)
  -- A line between two halves, so only if there is something in both.
  if vitals and facts then rule(p, 372) end
  -- What the game leaves out leaves its place dark.
  if player.breathable ~= nil then
    fact(p, LEFT, 402, W, "AIR", if player.breathable then "SAFE" else "UNSAFE", not player.breathable)
  end
  if player.crime_stat then fact(p, LEFT, 444, 98, "CRIME", tostring(player.crime_stat)) end
  local place = player.place
  if place then
    fact(p, MIDDLE, 402, W, "ARMISTICE", if place.armistice then "YES" else "NO")
    local law = if not place.law then "NONE" elseif place.law == "" then "UNKNOWN" else p.g.upper(place.law)
    fact(p, 278, 444, RIGHT - 278, "LAW", law)
  end
end

local function contract(p, it)
  local title, style, room = words(M.NAME, "dim"), figure(28), RIGHT - LEFT
  text(p, LEFT, 504, "CONTRACT", title)
  if it.seconds then
    M.lines(p, RIGHT, 504, "TIME LEFT", words(M.NAME, "dim", "right"), F.clock(it.seconds), figure(40), 42)
    room -= 150
  end
  local first, second = wrapped(p, p.g.upper(it.title), style, room)
  if first == "" then first = "UNNAMED" end
  if second then
    M.lines(p, LEFT, 542, first, style, second, style, 34)
  else
    text(p, LEFT, 542, first, style)
  end
end

local function center(p, seen)
  local player = seen.player or {}
  local vitals = player.health or player.oxygen or player.food or player.water
  local facts = player.breathable ~= nil or player.crime_stat or player.place
  if not (vitals or facts or seen.contract) then return M.no_data(p) end
  if vitals or facts then body(p, player, seen.limits, vitals, facts) end
  if seen.contract then
    if vitals or facts then rule(p, 474) end
    contract(p, seen.contract)
  end
end

return {
  buttons = buttons,
  draw = M.page({
    rails = { { "L1", "L2" }, { "R1", "R2" } },
    keep_off = function() return { { LEFT, 100, RIGHT - LEFT, 540 } } end,
  }),
  center = M.center(center),
}
