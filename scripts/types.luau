-- What a script can see and do, for an editor that knows Luau. The app writes this file:
-- see `src/scripts/reference.rs`. No design needs it.

export type Limit = { number | string }
export type Memory = { [string]: boolean | number | string }
-- { "move", x, y }, { "line", x, y }, { "arc", x, y, radius, clockwise, the long way }, or { "close" }
export type Step = { any }

export type Seen = {
  page: string, -- The page that is open
  seconds: number, -- The clock, for what moves. A page that reads it is asked about 30 times a second
  mfd: number, -- The number of this MFD, from 1
  mfds: number, -- How many MFDs are in use
  can_swap: boolean, -- Whether there is another MFD to swap with
  can_change_design: boolean, -- Whether there is more than one design
  design: string, -- The name of the design that is on
  designs: {string}, -- The names of all of them, in the order of the button
  connected: boolean, -- Whether the game is connected
  look: string, -- What the DAY and NIGHT buttons have set: night, day or standard
  colors: Colors?, -- The colors that are chosen, in Classic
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
  lit: boolean, -- Whether what flashes is bright now, in step with the alerts. Read it only for what flashes
  stores: Stores?, -- The weapons
  tool: string?, -- mining, salvage or scan: whose controls are of use now
  scan: Scan?, -- The scan that the app has started, while it runs
  limits: Limits, -- From which percentage on something is low or critical
  trade: Trade?, -- The prices. Only on the pages that show them, and on your own pages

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
  speed: number, -- Meters in a second
  heading: number, -- Degrees
  altitude: number?, -- Meters. nil far from a planet
  radar_altitude: number?, -- Meters above the ground
  climb: number?, -- Meters in a second
  hydrogen: number?, -- Percent
  quantum_fuel: number?, -- Percent
  boost: number?, -- Percent
  boost_low: boolean, -- Whether the game says that the boost is low
  force: number?, -- The one that the pilot feels, in g
  peak_force: number?, -- The most so far
}

export type Warnings = {
  power: string?, -- nominal, off, minor, minor_flashing, major or major_flashing. nil if the ship has no such light. All the others are the same
  thrusters: string?, -- The engines
  weapons: string?, -- The guns
  shields: string?, -- The shield generators
  coolers: string?, -- The coolers
  drive: string?, -- The quantum drive
  radar: string?, -- Who has this ship in their radar
  proximity: string?, -- Something is in the way
  missile: string?, -- One is on its way
  hit: string?, -- Something has hit the ship
}

export type Alerts = {
  proximity: string?, -- Something is in the way. The words are those of Warnings, and nil if all is well
  missile: string?, -- One is on its way
  hit: string?, -- Something has hit the ship
  shields: string?, -- They are down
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
  fuel: {Limit}, -- Hydrogen and quantum fuel. Each limit is a figure and a word: { 15, "critical" }, and then { 30, "low" }
  hull: {Limit}, -- The hull
  shield: {Limit}, -- One shield
  vital: {Limit}, -- Health and oxygen
  supply: {Limit}, -- Food and water
}

export type Player = {
  health: number?, -- Percent
  oxygen: number?, -- Percent, in the blood
  food: number?, -- Percent
  water: number?, -- Percent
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
  meters: number?, -- To the destination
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

export type Piece = {
  text: string, -- The words
  size: number, -- In pixels
  color: number, -- Such as 0xffb020
  font: string?, -- `cascadia mono` if it isn't there. The others are in the list of fonts in the reference
  spacing: number?, -- More room between the letters, or less if negative
  steady: boolean?, -- All digits are as wide as each other, for a number that keeps changing
}

export type Pen = {
  rect: (x: number, y: number, w: number, h: number, fill: number?, line: number?, line_color: number?, round: (number | {number})?) -> (), -- A box, filled, with a line, or both. `line` is how wide that is. `round` is the radius of the corners, or four of them from the top left on
  path: (steps: {Step}, fill: number?, line: number?, line_color: number?, clip: {number}?, ends: string?) -> (), -- Any other shape. Only what is inside of `clip` shows, which is x, y, w and h. `ends` of the line are `round`, `flat`, or `sharp` with sharp corners
  text: (x: number, y: number, align: string, pieces: {Piece}) -> (), -- One line of text. `x` is its left end, its center or its right end, as `align` says: `left`, `center` or `right`. `y` is where the letters stand
  symbol: (steps: {Step}, fill: number) -> (), -- A small filled shape beside letters of Cascadia Mono, with an edge as soft as theirs
  width: (text: string, size: number, font: string?) -> number, -- How wide a text is
  baseline: (font: string, size: number, top: number, height: number) -> number, -- Where letters stand in a line of this height, for `text`
  upper: (text: string) -> string, -- The text in capitals, in any language
  lower: (text: string) -> string, -- The text in small letters, in any language
}

-- Anything else in it is for the script itself, such as a label.
export type Button = {
  control: string?, -- Sends what this control needs now. The names are below
  action: string?, -- Sends this action to the game. The names are below
  vjoy: number?, -- Presses this button of vJoy, for as long as it is down. The numbers are below
  choose: { list: string, id: string? }?, -- Puts the line of a list on this item: `goods`, `ores`, `sell_at` or `refine_at`. Without an `id`, on the first one
  prices: string?, -- Changes the lists: `system`, `price`, `reset`, `mineral`, `refined`, `raw`, `harvested`, `illegal`, `in_shops`, `box_size`, `expand` for the details, or `ores` to put the ores away
  planet: string?, -- Goes on to the next setting of this planet: any, only this one, or not this one
  remember: Memory?, -- Keeps these values. They are in `seen.memory` from then on
  page: string?, -- Opens this page
  row: number?, -- Opens page 1, 2 or 3 of the bottom row, in Classic and Modern. If it is open, it leads to the menu
  pick: string?, -- Opens this page and puts it in the bottom row, in Classic and Modern
  app: string?, -- `swap` trades the pages with the next MFD, and `next_design` changes the design. `close` closes the app after a hold
  rests: boolean?, -- The button does nothing for a moment after a press, so that a second one by mistake is harmless

  -- Only in `draw` and `center`.
  down: boolean?, -- Whether it is pressed
  hold: boolean?, -- Whether it has to be held
  run: number?, -- How far the hold is, from 0 to 1. nil if none runs
  [string]: any,
}
export type Buttons = { [string]: Button }

export type Page = {
  draw: (g: Pen, seen: Seen, buttons: Buttons) -> (), -- Draws the page. Only this one has to be there
  center: ((g: Pen, seen: Seen, buttons: Buttons) -> ())?, -- Draws the part that makes room for the hold screen
  buttons: ((seen: Seen) -> Buttons)?, -- Says what each button is
  keys: ({number} | (seen: Seen) -> {number})?, -- Two numbers: how far the labels come in from the left and the right, in pixels. The hold screen leaves room for them
  ground: number?, -- The color of the empty screen
  rest_after: boolean?, -- Buttons that send something rest for a moment after the page is left
}

return {}
