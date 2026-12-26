-- What each button of the F-16's pages does. Classic and Modern both use it, and only say
-- how a button looks. A button that isn't there now does nothing, and stays blank.

local Lists = require("common/lists")
local vjoy = require("common/vjoy")

local K = {}

-- The bottom row: SWAP and the three pages that the pilot has chosen.
local function with_row(seen, at)
  if seen.can_swap then at.B1 = { app = "swap" } end
  for i in seen.row do at["B" .. i + 1] = { row = i } end
  return at
end

-- One that the ship hasn't got is no button.
local function control(seen, name)
  return if seen[name] == "none" then nil else { control = name }
end

-- The pages of the app itself.

function K.root()
  return { B1 = { page = "games" }, B5 = { page = "sys" }, R5 = { app = "close" } }
end

function K.sys(seen)
  return {
    B1 = { page = "empty" }, B3 = { page = "root" }, B5 = { page = "test" },
    R1 = if seen.can_change_design then { app = "next_design" } else nil,
  }
end

function K.games(seen)
  local at = { B3 = { page = "root" } }
  -- Back to the page that was open last.
  for i, page in seen.row do
    if page.on then at.L1 = { row = i } end
  end
  return at
end

-- The left side and the bottom are switches, with one bit for each that is on.
function K.test_bit(i) return bit32.lshift(1, i) end

function K.test(seen)
  local at, on = {}, seen.memory.test or 0
  for i = 1, 5 do
    at["L" .. i] = { remember = { test = bit32.bxor(on, K.test_bit(i - 1)) } }
    at["B" .. i] = { remember = { test = bit32.bxor(on, K.test_bit(i + 4)) } }
    at["R" .. i], at["T" .. i] = {}, {}
  end
  return at
end

-- The pages of the game.

function K.menu(seen)
  return with_row(seen, {
    L1 = { pick = "nav" }, L2 = { pick = "ship" }, L3 = { pick = "player" }, L5 = { pick = "binds" },
    R1 = { pick = "weapons" }, R2 = { pick = "util" }, R3 = { pick = "trade" }, R5 = { page = "games" },
  })
end

function K.nav(seen)
  return with_row(seen, {
    L1 = control(seen, "gear"),
    L2 = control(seen, "wings"),
    L3 = control(seen, "vtol"),
    L4 = { vjoy = vjoy.jump_point },
    L5 = control(seen, "lights"),
    R1 = { action = "v_flightready" },
    R2 = { action = "v_atc_request" },
    R3 = { action = "v_toggle_docking_request" },
    R4 = { action = "v_atc_loading_area_request" },
    R5 = { action = "v_emergency_exit" },
    T1 = { action = "v_starmap" },
    T2 = control(seen, "quantum"),
    T3 = { page = "seat_mode" },
    T4 = control(seen, "master_mode"),
    T5 = { page = "flight_controls" },
  })
end

function K.flight_controls(seen)
  return with_row(seen, {
    L1 = control(seen, "coupled"),
    L2 = control(seen, "stability"),
    L3 = control(seen, "command_behavior"),
    L4 = control(seen, "esp"),
    L5 = control(seen, "light_amplification"),
    R1 = control(seen, "speed_limiter"),
    R2 = { action = "v_ifcs_speed_limiter_up" },
    R3 = { action = "v_ifcs_speed_limiter_down" },
    R4 = control(seen, "cruise"),
    R5 = control(seen, "proximity_assist"),
    T1 = control(seen, "gravity_compensation"),
    T2 = control(seen, "wind_compensation"),
    T3 = control(seen, "g_safe"),
    T4 = { action = "v_ifcs_reset_gmeter_max" },
    T5 = { page = "nav" },
  })
end

-- The seat modes, below the page `above`. A choice goes back up to it.
function K.seat_modes(seen, above)
  local at = { T3 = { page = above } }
  for button, action in {
    L1 = "v_set_flight_mode", L2 = "v_set_guns_mode", L3 = "v_set_scan_mode",
    L4 = "v_set_mining_mode", L5 = "v_set_salvage_mode",
    R1 = "v_set_quantum_mode", R2 = "v_set_refuel_mode",
    R3 = "v_enter_remote_turret_1", R4 = "v_enter_remote_turret_2", R5 = "v_enter_remote_turret_3",
  } do
    at[button] = { action = action, page = above }
  end
  return with_row(seen, at)
end

function K.weapons(seen)
  -- The four settings of the aiming mark one after the other: leading or lagging, and one
  -- for the group or for every gun. The game sends both together or neither.
  local mark, each = seen.aim_mark, ({ group = false, each_gun = true })[seen.aim_marks]
  local pip = { action = "v_weapon_pip_toggle_lead_lag" }
  if each ~= nil and (mark == "lead" or mark == "lag") then
    pip = { control = if (mark == "lag") == each then "aim_marks" else "aim_mark" }
  end
  return with_row(seen, {
    L1 = { vjoy = vjoy.next_target },
    L2 = { vjoy = vjoy.previous_target },
    L3 = { vjoy = vjoy.first_target },
    L4 = pip,
    L5 = control(seen, "precision_lines"),
    B5 = { action = "v_eject" },
    R1 = { vjoy = vjoy.more_to_weapons },
    R2 = { vjoy = vjoy.more_to_engines },
    R3 = { vjoy = vjoy.more_to_shields },
    R4 = { vjoy = vjoy.split_evenly },
    -- R5 gets the pilot up on the pages that have a seat button, so it is blank here.
    T1 = control(seen, "gimbals"),
    T2 = control(seen, "staggered_fire"),
    T3 = { page = "weapons_seat_mode" },
    T4 = control(seen, "master_mode"),
    T5 = { action = "v_target_hail" },
  })
end

-- The last resorts are in the bottom corners. Each power switch is where the page of the
-- weapons has the button that gives more to the same system.
function K.ship(seen)
  return with_row(seen, {
    L1 = control(seen, "doors"),
    L2 = control(seen, "locks"),
    L5 = { action = "v_self_destruct" },
    B5 = { action = "v_eject" },
    R1 = control(seen, "weapons"),
    R2 = control(seen, "engines"),
    R3 = control(seen, "shields"),
    R4 = control(seen, "all_power"),
  })
end

-- Mining, salvage or scanning, whichever is in use. With salvage heads, what belongs to the
-- left one is on the left and to the right one on the right, each head above its modules.
local TOOLS = {
  mining = {
    L1 = "v_toggle_mining_laser_type", L2 = "v_mining_use_consumable1",
    L3 = "v_mining_use_consumable2", L4 = "v_mining_use_consumable3",
    R5 = "v_mining_use_permanent_modifier",
  },
  salvage = {
    L1 = "v_salvage_focus_left", L2 = "v_salvage_cycle_modifiers_left",
    L3 = "v_salvage_increase_beam_spacing", L4 = "v_salvage_decrease_beam_spacing",
    L5 = "v_salvage_toggle_gimbal_mode",
    R1 = "v_salvage_focus_right", R2 = "v_salvage_cycle_modifiers_right",
    R3 = "v_salvage_focus_fracture", R4 = "v_salvage_focus_disintegrate",
    R5 = "v_salvage_cycle_modifiers_structural",
    T4 = "v_salvage_toggle_beam_spacing_axis", T5 = "v_salvage_cycle_modifiers_focused",
  },
  scan = {
    L1 = "v_inc_scan_focus_level", L2 = "v_dec_scan_focus_level", L3 = "v_scanning_trigger_scan",
  },
}

-- Volatile cargo comes from mining, so salvage has that button, but only for certain: the
-- tools shown can be those of the seat before.
function K.frees_heads(seen) return seen.tool == "salvage" and seen.seat_mode == "salvage" end

-- `lines` is how many ores are on a page of the list, as for the goods below.
function K.util(seen, lines)
  local at, trade = {}, seen.trade
  for button, action in TOOLS[seen.tool or ""] or {} do at[button] = { action = action } end
  at.B5 = { action = if K.frees_heads(seen) then "v_salvage_focus_all_heads" else "v_jettison_volatile_cargo" }
  at.T1 = { action = "v_invoke_ping" }
  at.T2 = control(seen, "lights")
  at.T3 = { page = "util_seat_mode" }
  if seen.tool ~= "salvage" then
    at.T4 = { prices = "ores" }
    if #trade.ores > 0 and not trade.ores_hidden then
      at.R1 = { choose = Lists.step("ores", trade.ores, trade.ore_line, -1) }
      at.R2 = { choose = Lists.step("ores", trade.ores, trade.ore_line, 1) }
      at.T5 = { page = "ore" }
      at.gain_up = { choose = Lists.turn("ores", trade.ores, trade.ore_line, -1, lines) }
      at.gain_down = { choose = Lists.turn("ores", trade.ores, trade.ore_line, 1, lines) }
    end
  end
  return with_row(seen, at)
end

-- One ore. Nothing here goes to the game. Two of its lists have a line to move, each with
-- its buttons beside it, and GAIN goes to the next ore.
function K.ore(seen)
  local trade, ore = seen.trade, seen.trade.ore
  local at = {
    T5 = { page = "util" },
    gain_up = { choose = Lists.step("ores", trade.ores, trade.ore_line, -1) },
    gain_down = { choose = Lists.step("ores", trade.ores, trade.ore_line, 1) },
  }
  -- With a single line there is nowhere to go.
  if #ore.sell > 1 then
    at.L1 = { choose = Lists.step("sell_at", ore.sell, ore.sell_line, -1) }
    at.L2 = { choose = Lists.step("sell_at", ore.sell, ore.sell_line, 1) }
  end
  if #ore.refine > 1 then
    at.L4 = { choose = Lists.step("refine_at", ore.refine, ore.refine_line, -1) }
    at.L5 = { choose = Lists.step("refine_at", ore.refine, ore.refine_line, 1) }
  end
  return with_row(seen, at)
end

function K.player(seen)
  return with_row(seen, {
    L1 = { action = "toggleEquipHelmet" },
    L2 = { action = "visor_wipe" },
    L3 = { vjoy = vjoy.fire_mode },
    L5 = { action = "toggle_flashlight" },
    R1 = { action = "headtrack_enabled" },
    R2 = { action = "headtrack_recenter_device" },
    R4 = { vjoy = vjoy.inner_thoughts },
    R5 = { vjoy = vjoy.get_up },
    T1 = { action = "v_starmap" },
    T2 = { action = "mobiglas" },
    T3 = { action = "pc_pit_inventory" },
    T5 = { vjoy = vjoy.respawn },
  })
end

-- Every button of vJoy in one place, to set them one after another in the game.
function K.binds(seen)
  return with_row(seen, {
    L1 = { vjoy = vjoy.more_to_engines },
    L2 = { vjoy = vjoy.more_to_shields },
    L3 = { vjoy = vjoy.more_to_weapons },
    L4 = { vjoy = vjoy.split_evenly },
    L5 = { vjoy = vjoy.jump_point },
    R1 = { vjoy = vjoy.next_target },
    R2 = { vjoy = vjoy.previous_target },
    R3 = { vjoy = vjoy.first_target },
    R4 = { vjoy = vjoy.fire_mode },
    R5 = { vjoy = vjoy.respawn },
    T3 = { vjoy = vjoy.get_up },
    T5 = { vjoy = vjoy.inner_thoughts },
  })
end

-- What the pages about prices share.
local function prices(seen, at)
  at.B5 = { prices = "reset" }
  at.T1 = { prices = "price" }
  at.T2 = { prices = "system" }
  at.T4 = { page = if seen.page == "planets" then "trade" else "planets" }
  at.T5 = { page = if seen.page == "filters" then "trade" else "filters" }
  return with_row(seen, at)
end

function K.trade(seen, lines)
  local trade, at = seen.trade, { L3 = { prices = "box_size" } }
  local function step(by) return { choose = Lists.step("goods", trade.goods, trade.line, by, trade.chosen) } end
  if #trade.goods > 0 then at.L1, at.L2 = step(-1), step(1) end
  if #trade.goods > 0 or trade.expanded then at.T3 = { prices = "expand" } end
  -- In the details it goes to the next one.
  local function turn(by)
    if trade.expanded then return step(by) end
    return { choose = Lists.turn("goods", trade.goods, trade.line, by, lines) }
  end
  at.gain_up, at.gain_down = turn(-1), turn(1)
  return prices(seen, at)
end

function K.filters(seen)
  return prices(seen, {
    L1 = { prices = "mineral" }, L2 = { prices = "refined" }, L3 = { prices = "raw" },
    L4 = { prices = "harvested" }, L5 = { prices = "illegal" },
    -- Where to buy something is only ever about what can be bought.
    R1 = if seen.trade.side == "sell" then { prices = "in_shops" } else nil,
  })
end

-- The buttons of the planets, in their order.
K.PLANETS = { "L1", "L2", "L3", "L4", "L5", "R1" }

function K.planets(seen)
  local at = {}
  for i, planet in seen.trade.planets do at[K.PLANETS[i]] = { planet = planet.name } end
  return prices(seen, at)
end

return K
