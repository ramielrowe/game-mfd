# What a script can see and do

This is the full list for the guide [Make it your own](make-it-your-own.md). The app writes it itself, so it is always right.

A `?` after a type means that the value can be missing. It is `nil` then.

## A page

A file gives back a table with these.

| Field | |
|---|---|
| `draw` | Draws the page. Only this one has to be there |
| `center` | Draws the part that makes room for the hold screen |
| `buttons` | Says what each button is |
| `keys` | Two numbers: how far the labels come in from the left and the right, in pixels. The hold screen leaves room for them |
| `ground` *number?* | The color of the empty screen |
| `rest_after` *boolean?* | Buttons that send something rest for a moment after the page is left |

## The buttons

`L1` to `L5` and `R1` to `R5` go down the sides. `T1` to `T5` and `B1` to `B5` go from left to right. `gain_up` and `gain_down` are the GAIN rocker, which can only `choose`, `remember`, change the lists, or open a page.

A button is a table with any of these. Anything else in it is for you, such as its label.

| Field | |
|---|---|
| `control` *string?* | Sends what this control needs now. The names are below |
| `action` *string?* | Sends this action to the game. The names are below |
| `vjoy` *number?* | Presses this button of vJoy, for as long as it is down. The numbers are below |
| `choose` *{ list: string, id: string? }?* | Puts the line of a list on this item: `goods`, `ores`, `sell_at` or `refine_at`. Without an `id`, on the first one |
| `prices` *string?* | Changes the lists: `system`, `price`, `reset`, `mineral`, `refined`, `raw`, `harvested`, `illegal`, `in_shops`, `box_size`, `expand` for the details, or `ores` to put the ores away |
| `planet` *string?* | Goes on to the next setting of this planet: any, only this one, or not this one |
| `remember` *Memory?* | Keeps these values. They are in `seen.memory` from then on |
| `page` *string?* | Opens this page |
| `row` *number?* | Opens page 1, 2 or 3 of the bottom row, in Classic and Modern. If it is open, it leads to the menu |
| `pick` *string?* | Opens this page and puts it in the bottom row, in Classic and Modern |
| `app` *string?* | `swap` trades the pages with the next MFD, and `next_design` changes the design. `close` closes the app after a hold |
| `rests` *boolean?* | The button does nothing for a moment after a press, so that a second one by mistake is harmless |

A press can send only one of `control`, `action` and `vjoy`. All others happen when you let go.

When a page is drawn, each button has these too.

| Field | |
|---|---|
| `down` *boolean* | Whether it is pressed |
| `hold` *boolean* | Whether it has to be held |
| `run` *number?* | How far the hold is, from 0 to 1. nil if none runs |

## Drawing

The screen is 768 pixels wide and high. `0, 0` is the top left corner. A color is a number such as `0xffb020`.

**`g.rect(x, y, w, h, fill, line, line_color, round)`**

A box, filled, with a line, or both. `line` is how wide that is. `round` is the radius of the corners, or four of them from the top left on.

**`g.path(steps, fill, line, line_color, clip, ends)`**

Any other shape. Only what is inside of `clip` shows, which is x, y, w and h. `ends` of the line are `round`, `flat`, or `sharp` with sharp corners.

**`g.text(x, y, align, pieces)`**

One line of text. `x` is its left end, its center or its right end, as `align` says: `left`, `center` or `right`. `y` is where the letters stand.

**`g.symbol(steps, fill)`**

A small filled shape beside letters of Cascadia Mono, with an edge as soft as theirs.

**`g.width(text, size, font)`** gives back a number

How wide a text is.

**`g.baseline(font, size, top, height)`** gives back a number

Where letters stand in a line of this height, for `text`.

**`g.upper(text)`** gives back a string

The text in capitals, in any language.

**`g.lower(text)`** gives back a string

The text in small letters, in any language.

The steps of a path are `{ "move", x, y }`, `{ "line", x, y }`, `{ "close" }` and `{ "arc", x, y, radius, clockwise, long }`. An arc ends at `x, y`. `clockwise` and `long` are true or false. `long` takes the long way round.

A text is made of pieces. Each is a table with these.

| Field | |
|---|---|
| `text` *string* | The words |
| `size` *number* | In pixels |
| `color` *number* | Such as 0xffb020 |
| `font` *string?* | `cascadia mono` if it isn't there. The others are in the list of fonts in the reference |
| `spacing` *number?* | More room between the letters, or less if negative |
| `steady` *boolean?* | All digits are as wide as each other, for a number that keeps changing |

The fonts are `cascadia mono`, `titillium semibold`, `titillium bold`, `geist light`, `geist regular`, `geist medium`, `geist semibold`.

## What a script sees

These are in `seen`. A name that isn't in the list is an error, so you notice a typing mistake at once.

| Field | |
|---|---|
| `page` *string* | The page that is open |
| `seconds` *number* | The clock, for what moves. A page that reads it is asked about 30 times a second |
| `mfd` *number* | The number of this MFD, from 1 |
| `mfds` *number* | How many MFDs are in use |
| `can_swap` *boolean* | Whether there is another MFD to swap with |
| `can_change_design` *boolean* | Whether there is more than one design |
| `design` *string* | The name of the design that is on |
| `designs` *{string}* | The names of all of them, in the order of the button |
| `connected` *boolean* | Whether the game is connected |
| `look` *string* | What the DAY and NIGHT buttons have set: night, day or standard |
| `colors` *Colors?* | The colors that are chosen, in Classic |
| `row` *{Row}?* | The pages at the bottom, in Classic and Modern |
| `last` *Last?* | The pages that were open last, in Futuristic |
| `memory` *Memory* | What the buttons have asked to remember |
| `seat_mode` *string?* | inactive, flight, guns, turret, missile, scan, mining, quantum, refuel or salvage. nil outside a seat |
| `flight` *Flight?* | How the ship flies. nil while the game sends nothing |
| `trip` *Trip?* | The quantum drive and its destination |
| `trip_done` *number?* | How much of the trip is over, from 0 to 1 |
| `player` *Player?* | The pilot |
| `contract` *Contract?* | The one that the pilot tracks |
| `hull` *number?* | Percent |
| `shield_level` *number?* | Percent, all shields together. nil if the ship has none |
| `shield_faces` *{number}* | Percent. None, one, two or four: front, back, left and right |
| `warnings` *Warnings?* | The warning lights. nil if the ship has no panel for them |
| `alerts` *Alerts* | What needs an answer at once, whatever page is open |
| `lit` *boolean* | Whether what flashes is bright now, in step with the alerts. Read it only for what flashes |
| `stores` *Stores?* | The weapons |
| `tool` *string?* | mining, salvage or scan: whose controls are of use now |
| `scan` *Scan?* | The scan that the app has started, while it runs |
| `limits` *Limits* | From which percentage on something is low or critical |
| `trade` *Trade?* | The prices. Only on the pages that show them, and on your own pages |

### Controls

These are in `seen` too, as words. A button with `control` and the same name works it. Each can also be `unknown`, or `none` if your ship hasn't got it.

| Control | |
|---|---|
| `gear` | retracted, moving or deployed |
| `wings` | retracted, moving or deployed |
| `vtol` | retracted, moving or deployed |
| `lights` | on or off |
| `doors` | open or closed |
| `locks` | locked or unlocked |
| `engines` | on or off. A press turns it on, and a hold turns it off |
| `shields` | on or off. A press turns it on, and a hold turns it off |
| `weapons` | on or off. A press turns it on, and a hold turns it off |
| `all_power` | on or off. A press turns it on, and a hold turns it off |
| `master_mode` | nav, scm, stealth or smp |
| `quantum` | off, standby, spooling, spooled, calibrating, ready, aligning, traveling or cooldown |
| `coupled` | on or off |
| `esp` | on or off |
| `gravity_compensation` | on or off |
| `g_safe` | on or off |
| `cruise` | on or off |
| `speed_limiter` | on or off |
| `proximity_assist` | on or off |
| `stability` | on or off |
| `wind_compensation` | on or off |
| `command_behavior` | on or off |
| `light_amplification` | on or off |
| `gimbals` | fixed or free |
| `aim_mark` | lag or lead |
| `precision_lines` | on or off |
| `staggered_fire` | on or off |
| `aim_marks` | group or each_gun |

### Colors

| Field | |
|---|---|
| `primary` *number* | For nearly everything |
| `secondary` *number* | For what is less important |
| `caution` *number* | For a caution |
| `warning` *number* | For a warning |

### Row

| Field | |
|---|---|
| `page` *string* | The page |
| `on` *boolean* | Whether it is the one that is open, or a page below it is |

### Last

| Field | |
|---|---|
| `game` *string* | The page of the game |
| `fifth` *string?* | The one of trade, on_foot and set_up, if the pilot has picked one |

### Flight

| Field | |
|---|---|
| `speed` *number* | Meters in a second |
| `heading` *number* | Degrees |
| `altitude` *number?* | Meters. nil far from a planet |
| `radar_altitude` *number?* | Meters above the ground |
| `climb` *number?* | Meters in a second |
| `hydrogen` *number?* | Percent |
| `quantum_fuel` *number?* | Percent |
| `boost` *number?* | Percent |
| `boost_low` *boolean* | Whether the game says that the boost is low |
| `force` *number?* | The one that the pilot feels, in g |
| `peak_force` *number?* | The most so far |

### Warnings

| Field | |
|---|---|
| `power` *string?* | nominal, off, minor, minor_flashing, major or major_flashing. nil if the ship has no such light. All the others are the same |
| `thrusters` *string?* | The engines |
| `weapons` *string?* | The guns |
| `shields` *string?* | The shield generators |
| `coolers` *string?* | The coolers |
| `drive` *string?* | The quantum drive |
| `radar` *string?* | Who has this ship in their radar |
| `proximity` *string?* | Something is in the way |
| `missile` *string?* | One is on its way |
| `hit` *string?* | Something has hit the ship |

### Alerts

| Field | |
|---|---|
| `proximity` *string?* | Something is in the way. The words are those of Warnings, and nil if all is well |
| `missile` *string?* | One is on its way |
| `hit` *string?* | Something has hit the ship |
| `shields` *string?* | They are down |
| `fuel` *string?* | The lower of the two tanks. The game has no light for it |

### Stores

| Field | |
|---|---|
| `group` *string* | The name of the weapon group |
| `guns` *{Gun}* | All of them |
| `decoys` *number?* | How many are left. nil if the ship has no launcher for them |
| `noise` *number?* | The same |

### Gun

| Field | |
|---|---|
| `name` *string* | Its name |
| `selected` *boolean* | Whether it is in the weapon group |
| `powered` *boolean* | Whether it has power |
| `ready` *boolean* | Whether it can fire |

### Scan

| Field | |
|---|---|
| `done` *number* | How much of it, from 0 to 1 |
| `seconds` *number* | What is left of them |

### Limits

| Field | |
|---|---|
| `fuel` *{Limit}* | Hydrogen and quantum fuel. Each limit is a figure and a word: { 15, "critical" }, and then { 30, "low" } |
| `hull` *{Limit}* | The hull |
| `shield` *{Limit}* | One shield |
| `vital` *{Limit}* | Health and oxygen |
| `supply` *{Limit}* | Food and water |

### Player

| Field | |
|---|---|
| `health` *number?* | Percent |
| `oxygen` *number?* | Percent, in the blood |
| `food` *number?* | Percent |
| `water` *number?* | Percent |
| `breathable` *boolean?* | Whether the air is safe |
| `crime_stat` *number?* | The level of the crime stat |
| `place` *Place?* | nil while the game doesn't know where the pilot is |

### Place

| Field | |
|---|---|
| `law` *string?* | Whose law applies. nil outside of any, and empty if the game doesn't name it |
| `armistice` *boolean* | Whether weapons are banned |

### Contract

| Field | |
|---|---|
| `title` *string* | Its title |
| `seconds` *number?* | What is left of them. nil if there is no limit |

### Trip

| Field | |
|---|---|
| `destination` *string?* | Its name |
| `seconds` *number?* | To the destination |
| `meters` *number?* | To the destination |
| `spool` *number* | Percent |
| `calibration` *number* | Percent |

### Trade

| Field | |
|---|---|
| `age` *string?* | minutes, hours or unknown. nil while there are no prices |
| `age_count` *number?* | How many of them |
| `status` *string* | loading, ready, no_key, no_connection, key_rejected, blocked, rate_limited or uex_error |
| `systems` *{string}* | The star systems to choose from |
| `system` *string?* | The one that is chosen |
| `side` *string* | sell or buy |
| `filters` *Filters* | What else is chosen |
| `box_sizes` *{number}* | The sizes of a box to choose from, in SCU |
| `planets` *{Planet}* | Those of the chosen system |
| `goods` *{Offer}* | The best offer for each |
| `line` *number* | The place of the chosen one in goods, from 1 |
| `chosen` *string?* | Its id, once the pilot has moved the line. It can be gone from the list |
| `expanded` *boolean* | Whether the details are open |
| `market` *Market?* | The details |
| `ores` *{Offer}* | The best place to sell each refined ore, whatever is chosen above |
| `ore_line` *number* | The place of the chosen one in ores, from 1 |
| `ores_hidden` *boolean* | Whether the pilot has put the ores away |
| `refining` *Refining* | The best refinery for the chosen ore |
| `ore` *Ore* | More about the chosen ore |
| `salvaged` *{Salvaged}* | What the beams of a salvage ship bring in |

### Filters

| Field | |
|---|---|
| `mineral` *boolean?* | true for only these, false for all but these, nil for any |
| `refined` *boolean?* | The same |
| `raw` *boolean?* | The same |
| `harvested` *boolean?* | The same |
| `illegal` *boolean?* | The same |
| `in_shops` *boolean?* | The same |
| `box_size` *number?* | SCU |

### Planet

| Field | |
|---|---|
| `name` *string* | Its name |
| `set` *boolean?* | true for only this one, false for all but this one |

### Ore

| Field | |
|---|---|
| `name` *string* | What it is refined into. Empty if there is none |
| `sell` *{Offer}* | Everywhere to sell it, the best first |
| `sell_line` *number* | The place of the chosen one, from 1 |
| `refine` *{Refinery}* | Everywhere to refine it: the best first, and last those that nothing is known about |
| `refine_line` *number* | The place of the chosen one, from 1 |
| `refining` *Refining* | The chosen refinery |

### Refinery

| Field | |
|---|---|
| `id` *string* | For `choose` |
| `place` *string* | Its name |
| `system` *string* | Its star system |
| `bonus` *number?* | How much more than usual comes out, or less if negative. nil if it isn't known |

### Refining

| Field | |
|---|---|
| `state` *string* | known, or not_known for this ore, or not_loaded for all |
| `place` *string?* | The name of the refinery |
| `system` *string?* | Its star system |
| `bonus` *number?* | As in Refinery |
| `equal` *number?* | How many are as good, with this one, if it is one of the best. Else 1 |

### Salvaged

| Field | |
|---|---|
| `name` *string* | What it is |
| `sell` *{Offer}* | Everywhere to sell it, the best first |

### Offer

| Field | |
|---|---|
| `id` *string* | For `choose`, in a list that has a line |
| `name` *string* | The goods |
| `terminal` *string* | The place |
| `system` *string* | Its star system |
| `amount` *number?* | SCU in stock, or wanted |
| `scarce` *boolean* | Whether that is nearly nothing |
| `price` *number* | For one SCU |

### Market

| Field | |
|---|---|
| `name` *string* | The goods |
| `kinds` *Kinds* | What they are |
| `sell` *{Offer}* | Where to sell them, the best first |
| `buy` *{Offer}* | Where to buy them, the best first |

### Kinds

| Field | |
|---|---|
| `mineral` *boolean?* | nil if it isn't known |
| `refined` *boolean?* | The same |
| `raw` *boolean?* | The same |
| `harvested` *boolean?* | The same |
| `illegal` *boolean?* | The same |

## Pages of the app

A file with one of these names is that page. A design on top of another one has all of its pages.

**Classic and Modern:** `root`, `sys`, `test`, `empty`, `games`, `menu`, `nav`, `flight_controls`, `seat_mode`, `weapons`, `weapons_seat_mode`, `ship`, `util`, `util_seat_mode`, `ore`, `player`, `trade`, `filters`, `planets`, `binds`.

**Futuristic:** `all_pages`, `fly`, `flight_settings`, `fly_seat`, `fight`, `fight_seat`, `ship`, `work`, `ore`, `work_seat`, `trade`, `filters`, `planets`, `on_foot`, `set_up`, `switch_game`, `blank`, `test`.

These files are for all designs. A script gets one with `require`, such as `require("common/vjoy")`.

| File | |
|---|---|
| `common/keys` | What each button does on the pages of Classic and Modern |
| `common/lists` | Moves the line of a list up and down, or by a page |
| `common/vjoy` | The numbers of the vJoy buttons by name, such as `get_up` |

## Actions

The app decides how each action is pressed, and a script can't change that. If something has a control, use that instead. It knows what state your ship is in.

**You have to hold the button:** `v_eject`, `v_emergency_exit`, `v_jettison_volatile_cargo`, `v_self_destruct`.

**It repeats while the button is down:** `v_ifcs_speed_limiter_down`, `v_ifcs_speed_limiter_up`.

**One press:** `headtrack_enabled`, `headtrack_recenter_device`, `mobiglas`, `pc_pit_inventory`, `toggleEquipHelmet`, `toggle_flashlight`, `v_atc_loading_area_request`, `v_atc_request`, `v_dec_scan_focus_level`, `v_enter_remote_turret_1`, `v_enter_remote_turret_2`, `v_enter_remote_turret_3`, `v_flightready`, `v_ifcs_reset_gmeter_max`, `v_inc_scan_focus_level`, `v_invoke_ping`, `v_master_mode_cycle`, `v_master_mode_set_nav`, `v_master_mode_set_scm`, `v_mining_use_consumable1`, `v_mining_use_consumable2`, `v_mining_use_consumable3`, `v_mining_use_permanent_modifier`, `v_salvage_cycle_modifiers_focused`, `v_salvage_cycle_modifiers_left`, `v_salvage_cycle_modifiers_right`, `v_salvage_cycle_modifiers_structural`, `v_salvage_decrease_beam_spacing`, `v_salvage_focus_all_heads`, `v_salvage_focus_disintegrate`, `v_salvage_focus_fracture`, `v_salvage_focus_left`, `v_salvage_focus_right`, `v_salvage_increase_beam_spacing`, `v_salvage_toggle_beam_spacing_axis`, `v_salvage_toggle_gimbal_mode`, `v_scanning_trigger_scan`, `v_set_flight_mode`, `v_set_guns_mode`, `v_set_mining_mode`, `v_set_quantum_mode`, `v_set_refuel_mode`, `v_set_salvage_mode`, `v_set_scan_mode`, `v_starmap`, `v_target_hail`, `v_toggle_docking_request`, `v_toggle_mining_laser_type`, `v_toggle_qdrive_engagement`, `v_weapon_pip_combination_type_set_combined_weapon_group`, `v_weapon_pip_combination_type_set_single`, `visor_wipe`.

**One press, for something that has a control:** `v_close_all_doors`, `v_deploy_landing_system`, `v_ifcs_command_off`, `v_ifcs_command_on`, `v_ifcs_command_toggle`, `v_ifcs_gravity_compensation_toggle`, `v_ifcs_proximity_assist_toggle`, `v_ifcs_speed_limiter_toggle`, `v_ifcs_stability_toggle`, `v_ifcs_throttle_swap_mode`, `v_ifcs_toggle_esp`, `v_ifcs_toggle_gforce_safety`, `v_ifcs_vector_decoupling_toggle`, `v_ifcs_wind_compensation_toggle`, `v_light_amplification_off`, `v_light_amplification_on`, `v_light_amplification_toggle`, `v_lights`, `v_lights_off`, `v_lights_on`, `v_lock_all_doors`, `v_open_all_doors`, `v_retract_landing_system`, `v_toggle_all_doorlocks`, `v_toggle_all_doors`, `v_toggle_landing_system`, `v_transform_cycle`, `v_transform_deploy`, `v_transform_retract`, `v_unlock_all_doors`, `v_vtol_off`, `v_vtol_on`, `v_vtol_toggle`, `v_weapon_gimbals_state_set_locked`, `v_weapon_gimbals_state_set_unlocked`, `v_weapon_gimbals_state_toggle`, `v_weapon_pip_prec_line_off`, `v_weapon_pip_prec_line_on`, `v_weapon_pip_prec_line_toggle`, `v_weapon_pip_set_lag`, `v_weapon_pip_set_lead`, `v_weapon_pip_toggle_lead_lag`, `v_weapon_staggered_fire_off`, `v_weapon_staggered_fire_on`, `v_weapon_staggered_fire_toggle`.

## vJoy buttons

The game takes these only from a joystick, so the app presses a button of vJoy. You set each one once in the game: see [the vJoy page](advanced-guide.md#binds-the-vjoy-page). There are no other numbers.

| Number | |
|---|---|
| 49 | More power to the engines |
| 52 | More power to the shields |
| 55 | More power to the weapons |
| 57 | The same power for all three |
| 75 | Respawn |
| 76 | Get up from your seat |
| 82 | The menu of your inner thoughts |
| 86 | The next target |
| 87 | The target before it |
| 88 | Back to the first target |
| 95 | The next fire mode of the guns |
| 96 | Asks to go through a jump point |
