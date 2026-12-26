-- What a script gets to see. The app writes this file: see `src/scripts/seen.rs`.

export type Limit = { number | string }
export type Memory = { [string]: boolean | number | string }

export type Seen = {
  page: string, -- The page that is open
  seconds: number, -- The clock, for what moves
  mfd: number, -- The number of this MFD, from 1
  mfds: number, -- How many MFDs are in use
  can_swap: boolean, -- Whether there is another MFD to swap with
  can_change_design: boolean, -- Whether there is more than one design
  design: string, -- The name of the design that is on
  designs: {string}, -- The names of all of them, in the order of the button
  connected: boolean, -- Whether the game is connected
  look: string, -- What the DAY and NIGHT buttons have set: night, day or standard
  colors: Colors?, -- The colours that are chosen, in Classic
  row: {Row}?, -- The pages at the bottom, in Classic and Modern
  last: Last?, -- The pages that were open last, in Futuristic
  memory: Memory, -- What the buttons have asked to remember
  seat_mode: string?, -- inactive, flight, guns, turret, missile, scan, mining, quantum, refuel or salvage. nil outside a seat
  flight: Flight?, -- How the ship flies. nil while the game sends nothing
  trip: Trip?, -- The quantum drive and its destination
  trip_done: number?, -- How much of the trip is over, from 0 to 1
  player: Player?, -- The pilot
  contract: Contract?, -- The one that the pilot tracks
  hull: number?, -- Percent
  shield_level: number?, -- Percent, all shields together. nil if the ship has none
  shield_faces: {number}, -- Percent. None, one, two or four: front, back, left and right
  warnings: Warnings?, -- The warning lights. nil if the ship has no panel for them
  alerts: Alerts, -- What needs an answer at once, whatever page is open
  lit: boolean, -- Whether what flashes is bright now, in step with the alerts
  stores: Stores?, -- The weapons
  tool: string?, -- mining, salvage or scan: whose controls are of use now
  scan: Scan?, -- The scan that the app has started, while it runs
  limits: Limits, -- From which percentage on something is low or critical
  trade: Trade?, -- The prices, on the pages about them

  -- What has a button too: `control` with the same name. Each can also be unknown, or
  -- none if the ship hasn't got it.
  gear: string, -- retracted, moving or deployed
  wings: string, -- retracted, moving or deployed
  vtol: string, -- retracted, moving or deployed
  lights: string, -- on or off
  doors: string, -- open or closed
  locks: string, -- locked or unlocked
  engines: string, -- on or off. A press turns it on, and a hold turns it off
  shields: string, -- on or off. A press turns it on, and a hold turns it off
  weapons: string, -- on or off. A press turns it on, and a hold turns it off
  all_power: string, -- on or off. A press turns it on, and a hold turns it off
  master_mode: string, -- nav, scm, stealth or smp
  quantum: string, -- off, standby, spooling, spooled, calibrating, ready, aligning, traveling or cooldown
  coupled: string, -- on or off
  esp: string, -- on or off
  gravity_compensation: string, -- on or off
  g_safe: string, -- on or off
  cruise: string, -- on or off
  speed_limiter: string, -- on or off
  proximity_assist: string, -- on or off
  stability: string, -- on or off
  wind_compensation: string, -- on or off
  command_behavior: string, -- on or off
  light_amplification: string, -- on or off
  gimbals: string, -- fixed or free
  aim_mark: string, -- lag or lead
  precision_lines: string, -- on or off
  staggered_fire: string, -- on or off
  aim_marks: string, -- group or each_gun
}

export type Colors = {
  primary: number, -- For nearly everything
  secondary: number, -- For what is less important
  caution: number, -- For a caution
  warning: number, -- For a warning
}

export type Row = {
  page: string, -- The page
  on: boolean, -- Whether it is the one that is open, or a page below it is
}

export type Last = {
  game: string, -- The page of the game
  fifth: string?, -- The one of trade, on_foot and set_up, if the pilot has picked one
}

export type Flight = {
  speed: number, -- Metres in a second
  heading: number, -- Degrees
  altitude: number?, -- Metres. nil far from a planet
  radar_altitude: number?, -- Metres above the ground
  climb: number?, -- Metres in a second
  hydrogen: number?, -- Percent
  quantum_fuel: number?, -- Percent
  boost: number?, -- Percent
  boost_low: boolean, -- Whether the game says that the boost is low
  force: number?, -- The one that the pilot feels, in g
  peak_force: number?, -- The most so far
}

export type Warnings = {
  power: string?, -- nil if the ship has no such light, as with all of them
  thrusters: string?, -- 
  weapons: string?, -- 
  shields: string?, -- 
  coolers: string?, -- 
  drive: string?, -- The quantum drive
  radar: string?, -- Who has this ship in their radar
  proximity: string?, -- Something is in the way
  missile: string?, -- 
  hit: string?, -- 
}

export type Alerts = {
  proximity: string?, -- nil if all is well, as with all of them. Else as in Warnings
  missile: string?, -- 
  hit: string?, -- 
  shields: string?, -- 
  fuel: string?, -- The lower of the two tanks. The game has no light for it
}

export type Stores = {
  group: string, -- The name of the weapon group
  guns: {Gun}, -- All of them
  decoys: number?, -- How many are left. nil if the ship has no launcher for them
  noise: number?, -- The same
}

export type Gun = {
  name: string, -- Its name
  selected: boolean, -- Whether it is in the weapon group
  powered: boolean, -- Whether it has power
  ready: boolean, -- Whether it can fire
}

export type Scan = {
  done: number, -- How much of it, from 0 to 1
  seconds: number, -- What is left of them
}

export type Limits = {
  fuel: {Limit}, -- Hydrogen and quantum fuel
  hull: {Limit}, -- The hull
  shield: {Limit}, -- One shield
  vital: {Limit}, -- Health and oxygen
  supply: {Limit}, -- Food and water
}

export type Player = {
  health: number?, -- Percent, as the next three
  oxygen: number?, -- 
  food: number?, -- 
  water: number?, -- 
  breathable: boolean?, -- Whether the air is safe
  crime_stat: number?, -- The level of the crime stat
  place: Place?, -- nil while the game doesn't know where the pilot is
}

export type Place = {
  law: string?, -- Whose law applies. nil outside of any, and empty if the game doesn't name it
  armistice: boolean, -- Whether weapons are banned
}

export type Contract = {
  title: string, -- Its title
  seconds: number?, -- What is left of them. nil if there is no limit
}

export type Trip = {
  destination: string?, -- Its name
  seconds: number?, -- To the destination
  metres: number?, -- To the destination
  spool: number, -- Percent
  calibration: number, -- Percent
}

export type Trade = {
  age: string?, -- minutes, hours or unknown. nil while there are no prices
  age_count: number?, -- How many of them
  status: string, -- loading, ready, no_key, no_connection, key_rejected, blocked, rate_limited or uex_error
  systems: {string}, -- The star systems to choose from
  system: string?, -- The one that is chosen
  side: string, -- sell or buy
  filters: Filters, -- What else is chosen
  box_sizes: {number}, -- The sizes of a box to choose from, in SCU
  planets: {Planet}, -- Those of the chosen system
  goods: {Offer}, -- The best offer for each
  line: number, -- The place of the chosen one in goods, from 1
  chosen: string?, -- Its id, once the pilot has moved the line. It can be gone from the list
  expanded: boolean, -- Whether the details are open
  market: Market?, -- The details
  ores: {Offer}, -- The best place to sell each refined ore, whatever is chosen above
  ore_line: number, -- The place of the chosen one in ores, from 1
  ores_hidden: boolean, -- Whether the pilot has put the ores away
  refining: Refining, -- The best refinery for the chosen ore
  ore: Ore, -- More about the chosen ore
  salvaged: {Salvaged}, -- What the beams of a salvage ship bring in
}

export type Filters = {
  mineral: boolean?, -- true for only these, false for all but these, nil for any
  refined: boolean?, -- The same
  raw: boolean?, -- The same
  harvested: boolean?, -- The same
  illegal: boolean?, -- The same
  in_shops: boolean?, -- The same
  box_size: number?, -- SCU
}

export type Planet = {
  name: string, -- Its name
  set: boolean?, -- true for only this one, false for all but this one
}

export type Ore = {
  name: string, -- What it is refined into. Empty if there is none
  sell: {Offer}, -- Everywhere to sell it, the best first
  sell_line: number, -- The place of the chosen one, from 1
  refine: {Refinery}, -- Everywhere to refine it: the best first, and last those that nothing is known about
  refine_line: number, -- The place of the chosen one, from 1
  refining: Refining, -- The chosen refinery
}

export type Refinery = {
  id: string, -- For `choose`
  place: string, -- Its name
  system: string, -- Its star system
  bonus: number?, -- How much more than usual comes out, or less if negative. nil if it isn't known
}

export type Refining = {
  state: string, -- known, or not_known for this ore, or not_loaded for all
  place: string?, -- The name of the refinery
  system: string?, -- Its star system
  bonus: number?, -- As in Refinery
  equal: number?, -- How many are as good, with this one, if it is one of the best. Else 1
}

export type Salvaged = {
  name: string, -- What it is
  sell: {Offer}, -- Everywhere to sell it, the best first
}

export type Offer = {
  id: string, -- For `choose`, in a list that has a line
  name: string, -- The goods
  terminal: string, -- The place
  system: string, -- Its star system
  amount: number?, -- SCU in stock, or wanted
  scarce: boolean, -- Whether that is nearly nothing
  price: number, -- For one SCU
}

export type Market = {
  name: string, -- The goods
  kinds: Kinds, -- What they are
  sell: {Offer}, -- Where to sell them, the best first
  buy: {Offer}, -- Where to buy them, the best first
}

export type Kinds = {
  mineral: boolean?, -- nil if it isn't known
  refined: boolean?, -- The same
  raw: boolean?, -- The same
  harvested: boolean?, -- The same
  illegal: boolean?, -- The same
}

return nil
