//! What a script gets to see: the ship, the prices, the MFD. [`KINDS`] and [`CONTROLS`] have
//! every name there is. A name that isn't there is an error for a script, so that a mistake
//! in writing doesn't look like a ship that has no such thing.

use std::collections::HashMap;
use std::sync::Mutex;

use mlua::{IntoLua, Lua, Table, Value};

use crate::actions::{self, Switch, may_be_on, power_press};
use crate::buttons::GameAction;
use crate::canvas::{self, Rgb};
use crate::classic;
use crate::classic::settings::ColorClass;
use crate::design::Design;
use crate::f16::CurrentPage;
use crate::futuristic::Look;
use crate::limits::{self, Level};
use crate::modern::Light;
use crate::seen::Seen;
use crate::ship::{Controls, Deploy, MasterMode, QuantumPhase, Reading, SeatMode, Tool, Warning};
use crate::trade::{Age, Offer, Refining, SALVAGED, SIZES, SYSTEMS, Trade};
use crate::uex::{AggMode, Failure, Refinery, UexStatus};

use super::about::About;
use super::host::{Script, wrong};
use super::{Kept, Memory, Own};

/// A name, its type as Luau has it, and what it is.
type Field = (&'static str, &'static str, &'static str);

/// One kind of table, and the names in it.
pub struct Kind {
    pub name: &'static str,
    pub fields: &'static [Field],
}

/// What a warning light can be.
const LIGHT: &str = "string?";

/// Without the [`CONTROLS`], which are in `seen` too.
pub const KINDS: &[Kind] = &[
    Kind { name: "seen", fields: &[
        ("page", "string", "The page that is open"),
        ("seconds", "number", "The clock, for what moves"),
        ("mfd", "number", "The number of this MFD, from 1"),
        ("mfds", "number", "How many MFDs are in use"),
        ("can_swap", "boolean", "Whether there is another MFD to swap with"),
        ("can_change_design", "boolean", "Whether there is more than one design"),
        ("design", "string", "The name of the design that is on"),
        ("designs", "{string}", "The names of all of them, in the order of the button"),
        ("connected", "boolean", "Whether the game is connected"),
        ("look", "string", "What the DAY and NIGHT buttons have set: night, day or standard"),
        ("colors", "Colors?", "The colours that are chosen, in Classic"),
        ("row", "{Row}?", "The pages at the bottom, in Classic and Modern"),
        ("last", "Last?", "The pages that were open last, in Futuristic"),
        ("memory", "Memory", "What the buttons have asked to remember"),
        ("seat_mode", "string?", "inactive, flight, guns, turret, missile, scan, mining, quantum, refuel or salvage. nil outside a seat"),
        ("flight", "Flight?", "How the ship flies. nil while the game sends nothing"),
        ("trip", "Trip?", "The quantum drive and its destination"),
        ("trip_done", "number?", "How much of the trip is over, from 0 to 1"),
        ("player", "Player?", "The pilot"),
        ("contract", "Contract?", "The one that the pilot tracks"),
        ("hull", "number?", "Percent"),
        ("shield_level", "number?", "Percent, all shields together. nil if the ship has none"),
        ("shield_faces", "{number}", "Percent. None, one, two or four: front, back, left and right"),
        ("warnings", "Warnings?", "The warning lights. nil if the ship has no panel for them"),
        ("alerts", "Alerts", "What needs an answer at once, whatever page is open"),
        ("lit", "boolean", "Whether what flashes is bright now, in step with the alerts"),
        ("stores", "Stores?", "The weapons"),
        ("tool", "string?", "mining, salvage or scan: whose controls are of use now"),
        ("scan", "Scan?", "The scan that the app has started, while it runs"),
        ("limits", "Limits", "From which percentage on something is low or critical"),
        ("trade", "Trade?", "The prices, on the pages about them"),
    ] },
    Kind { name: "colors", fields: &[
        ("primary", "number", "For nearly everything"),
        ("secondary", "number", "For what is less important"),
        ("caution", "number", "For a caution"),
        ("warning", "number", "For a warning"),
    ] },
    Kind { name: "row", fields: &[
        ("page", "string", "The page"),
        ("on", "boolean", "Whether it is the one that is open, or a page below it is"),
    ] },
    Kind { name: "last", fields: &[
        ("game", "string", "The page of the game"),
        ("fifth", "string?", "The one of trade, on_foot and set_up, if the pilot has picked one"),
    ] },
    Kind { name: "flight", fields: &[
        ("speed", "number", "Metres in a second"),
        ("heading", "number", "Degrees"),
        ("altitude", "number?", "Metres. nil far from a planet"),
        ("radar_altitude", "number?", "Metres above the ground"),
        ("climb", "number?", "Metres in a second"),
        ("hydrogen", "number?", "Percent"),
        ("quantum_fuel", "number?", "Percent"),
        ("boost", "number?", "Percent"),
        ("boost_low", "boolean", "Whether the game says that the boost is low"),
        ("force", "number?", "The one that the pilot feels, in g"),
        ("peak_force", "number?", "The most so far"),
    ] },
    // Each of the lights is nominal, off, minor, minor_flashing, major or major_flashing.
    Kind { name: "warnings", fields: &[
        ("power", LIGHT, "nil if the ship has no such light, as with all of them"),
        ("thrusters", LIGHT, ""),
        ("weapons", LIGHT, ""),
        ("shields", LIGHT, ""),
        ("coolers", LIGHT, ""),
        ("drive", LIGHT, "The quantum drive"),
        ("radar", LIGHT, "Who has this ship in their radar"),
        ("proximity", LIGHT, "Something is in the way"),
        ("missile", LIGHT, ""),
        ("hit", LIGHT, ""),
    ] },
    Kind { name: "alerts", fields: &[
        ("proximity", LIGHT, "nil if all is well, as with all of them. Else as in Warnings"),
        ("missile", LIGHT, ""),
        ("hit", LIGHT, ""),
        ("shields", LIGHT, ""),
        ("fuel", LIGHT, "The lower of the two tanks. The game has no light for it"),
    ] },
    Kind { name: "stores", fields: &[
        ("group", "string", "The name of the weapon group"),
        ("guns", "{Gun}", "All of them"),
        ("decoys", "number?", "How many are left. nil if the ship has no launcher for them"),
        ("noise", "number?", "The same"),
    ] },
    Kind { name: "gun", fields: &[
        ("name", "string", "Its name"),
        ("selected", "boolean", "Whether it is in the weapon group"),
        ("powered", "boolean", "Whether it has power"),
        ("ready", "boolean", "Whether it can fire"),
    ] },
    Kind { name: "scan", fields: &[
        ("done", "number", "How much of it, from 0 to 1"),
        ("seconds", "number", "What is left of them"),
    ] },
    Kind { name: "limits", fields: &[
        ("fuel", "{Limit}", "Hydrogen and quantum fuel"),
        ("hull", "{Limit}", "The hull"),
        ("shield", "{Limit}", "One shield"),
        ("vital", "{Limit}", "Health and oxygen"),
        ("supply", "{Limit}", "Food and water"),
    ] },
    Kind { name: "player", fields: &[
        ("health", "number?", "Percent, as the next three"),
        ("oxygen", "number?", ""),
        ("food", "number?", ""),
        ("water", "number?", ""),
        ("breathable", "boolean?", "Whether the air is safe"),
        ("crime_stat", "number?", "The level of the crime stat"),
        ("place", "Place?", "nil while the game doesn't know where the pilot is"),
    ] },
    Kind { name: "place", fields: &[
        ("law", "string?", "Whose law applies. nil outside of any, and empty if the game doesn't name it"),
        ("armistice", "boolean", "Whether weapons are banned"),
    ] },
    Kind { name: "contract", fields: &[
        ("title", "string", "Its title"),
        ("seconds", "number?", "What is left of them. nil if there is no limit"),
    ] },
    Kind { name: "trip", fields: &[
        ("destination", "string?", "Its name"),
        ("seconds", "number?", "To the destination"),
        ("metres", "number?", "To the destination"),
        ("spool", "number", "Percent"),
        ("calibration", "number", "Percent"),
    ] },
    Kind { name: "trade", fields: &[
        ("age", "string?", "minutes, hours or unknown. nil while there are no prices"),
        ("age_count", "number?", "How many of them"),
        ("status", "string", "loading, ready, no_key, no_connection, key_rejected, blocked, rate_limited or uex_error"),
        ("systems", "{string}", "The star systems to choose from"),
        ("system", "string?", "The one that is chosen"),
        ("side", "string", "sell or buy"),
        ("filters", "Filters", "What else is chosen"),
        ("box_sizes", "{number}", "The sizes of a box to choose from, in SCU"),
        ("planets", "{Planet}", "Those of the chosen system"),
        ("goods", "{Offer}", "The best offer for each"),
        ("line", "number", "The place of the chosen one in goods, from 1"),
        ("chosen", "string?", "Its id, once the pilot has moved the line. It can be gone from the list"),
        ("expanded", "boolean", "Whether the details are open"),
        ("market", "Market?", "The details"),
        ("ores", "{Offer}", "The best place to sell each refined ore, whatever is chosen above"),
        ("ore_line", "number", "The place of the chosen one in ores, from 1"),
        ("ores_hidden", "boolean", "Whether the pilot has put the ores away"),
        ("refining", "Refining", "The best refinery for the chosen ore"),
        ("ore", "Ore", "More about the chosen ore"),
        ("salvaged", "{Salvaged}", "What the beams of a salvage ship bring in"),
    ] },
    Kind { name: "filters", fields: &[
        ("mineral", "boolean?", "true for only these, false for all but these, nil for any"),
        ("refined", "boolean?", "The same"),
        ("raw", "boolean?", "The same"),
        ("harvested", "boolean?", "The same"),
        ("illegal", "boolean?", "The same"),
        ("in_shops", "boolean?", "The same"),
        ("box_size", "number?", "SCU"),
    ] },
    Kind { name: "planet", fields: &[
        ("name", "string", "Its name"),
        ("set", "boolean?", "true for only this one, false for all but this one"),
    ] },
    Kind { name: "ore", fields: &[
        ("name", "string", "What it is refined into. Empty if there is none"),
        ("sell", "{Offer}", "Everywhere to sell it, the best first"),
        ("sell_line", "number", "The place of the chosen one, from 1"),
        ("refine", "{Refinery}", "Everywhere to refine it: the best first, and last those that nothing is known about"),
        ("refine_line", "number", "The place of the chosen one, from 1"),
        ("refining", "Refining", "The chosen refinery"),
    ] },
    Kind { name: "refinery", fields: &[
        ("id", "string", "For `choose`"),
        ("place", "string", "Its name"),
        ("system", "string", "Its star system"),
        ("bonus", "number?", "How much more than usual comes out, or less if negative. nil if it isn't known"),
    ] },
    Kind { name: "refining", fields: &[
        ("state", "string", "known, or not_known for this ore, or not_loaded for all"),
        ("place", "string?", "The name of the refinery"),
        ("system", "string?", "Its star system"),
        ("bonus", "number?", "As in Refinery"),
        ("equal", "number?", "How many are as good, with this one, if it is one of the best. Else 1"),
    ] },
    Kind { name: "salvaged", fields: &[
        ("name", "string", "What it is"),
        ("sell", "{Offer}", "Everywhere to sell it, the best first"),
    ] },
    Kind { name: "offer", fields: &[
        ("id", "string", "For `choose`, in a list that has a line"),
        ("name", "string", "The goods"),
        ("terminal", "string", "The place"),
        ("system", "string", "Its star system"),
        ("amount", "number?", "SCU in stock, or wanted"),
        ("scarce", "boolean", "Whether that is nearly nothing"),
        ("price", "number", "For one SCU"),
    ] },
    Kind { name: "market", fields: &[
        ("name", "string", "The goods"),
        ("kinds", "Kinds", "What they are"),
        ("sell", "{Offer}", "Where to sell them, the best first"),
        ("buy", "{Offer}", "Where to buy them, the best first"),
    ] },
    Kind { name: "kinds", fields: &[
        ("mineral", "boolean?", "nil if it isn't known"),
        ("refined", "boolean?", "The same"),
        ("raw", "boolean?", "The same"),
        ("harvested", "boolean?", "The same"),
        ("illegal", "boolean?", "The same"),
    ] },
];

/// Something of the ship that has a state and a button. Both have the same name.
pub struct Control {
    pub name: &'static str,
    /// `unknown`, `none` if the ship hasn't got it, or its state.
    pub state: fn(&Controls) -> &'static str,
    /// What the states are called, for [`types`].
    #[cfg_attr(not(test), expect(dead_code))]
    pub states: &'static str,
    /// What a press sends now.
    pub press: fn(&Controls) -> Option<GameAction>,
}

/// `unknown`, `none` if it isn't fitted, or its state.
fn word<T>(r: Reading<T>, of: impl Fn(T) -> &'static str) -> &'static str {
    match r {
        Reading::Unknown => "unknown",
        Reading::NotFitted => "none",
        Reading::Is(now) => of(now),
    }
}

macro_rules! control {
    // Something that moves.
    (part $name:ident, $switch:ident) => {
        Control {
            name: stringify!($name),
            state: |c| word(c.$name, |d| match d {
                Deploy::Retracted => "retracted",
                Deploy::Moving => "moving",
                Deploy::Deployed => "deployed",
            }),
            states: "retracted, moving or deployed",
            press: |c| actions::$switch.press(actions::deployed(c.$name)),
        }
    };
    (power $name:ident, $group:ident) => {
        Control {
            name: stringify!($name),
            state: |c| word(c.$name, |on| if on { "on" } else { "off" }),
            states: "on or off. A press turns it on, and a hold turns it off",
            press: |c| power_press(c.$name, may_be_on(c.$name), actions::$group),
        }
    };
    ($name:literal, $field:ident, $switch:ident, $on:literal, $off:literal) => {
        Control {
            name: $name,
            state: |c| word(c.$field, |on| if on { $on } else { $off }),
            states: concat!($on, " or ", $off),
            press: |c| {
                const SWITCH: Switch = actions::$switch;
                SWITCH.press(c.$field)
            },
        }
    };
    ($name:ident, $switch:ident) => {
        control!(stringify!($name), $name, $switch, "on", "off")
    };
}

pub const CONTROLS: &[Control] = &[
    control!(part gear, GEAR),
    control!(part wings, WINGS),
    control!(part vtol, VTOL),
    control!("lights", lights, LIGHTS, "on", "off"),
    control!("doors", doors_open, DOORS, "open", "closed"),
    control!("locks", doors_locked, LOCKS, "locked", "unlocked"),
    control!(power engines, ENGINE_POWER),
    control!(power shields, SHIELD_POWER),
    control!(power weapons, WEAPON_POWER),
    Control {
        name: "all_power",
        state: |c| word(c.all_power, |on| if on { "on" } else { "off" }),
        states: "on or off. A press turns it on, and a hold turns it off",
        press: |c| {
            let any = [c.engines, c.shields, c.weapons].into_iter().any(may_be_on);
            power_press(c.all_power, any, actions::ALL_POWER)
        },
    },
    Control {
        name: "master_mode",
        state: |c| word(c.master_mode, |m| match m {
            MasterMode::Nav => "nav",
            MasterMode::Scm => "scm",
            MasterMode::Stealth => "stealth",
            MasterMode::Smp => "smp",
        }),
        states: "nav, scm, stealth or smp",
        press: actions::master_mode,
    },
    Control {
        name: "quantum",
        state: |c| word(c.quantum, |p| match p {
            QuantumPhase::Off => "off",
            QuantumPhase::Standby => "standby",
            QuantumPhase::Spooling => "spooling",
            QuantumPhase::Spooled => "spooled",
            QuantumPhase::Calibrating => "calibrating",
            QuantumPhase::Ready => "ready",
            QuantumPhase::Aligning => "aligning",
            QuantumPhase::Traveling => "traveling",
            QuantumPhase::Cooldown => "cooldown",
        }),
        states: "off, standby, spooling, spooled, calibrating, ready, aligning, traveling or cooldown",
        press: actions::quantum_step,
    },
    control!("coupled", coupled, COUPLED, "on", "off"),
    control!("esp", esp, ESP, "on", "off"),
    control!("gravity_compensation", gravity_compensation, GRAVITY_COMPENSATION, "on", "off"),
    control!("g_safe", g_safe, G_SAFE, "on", "off"),
    control!("cruise", cruise, CRUISE, "on", "off"),
    control!("speed_limiter", speed_limiter, SPEED_LIMITER, "on", "off"),
    control!("proximity_assist", proximity_assist, PROXIMITY_ASSIST, "on", "off"),
    control!("stability", stability, STABILITY, "on", "off"),
    control!("wind_compensation", wind_compensation, WIND_COMPENSATION, "on", "off"),
    control!("command_behavior", command_behaviour, COMMAND_BEHAVIOUR, "on", "off"),
    control!("light_amplification", light_amplification, LIGHT_AMPLIFICATION, "on", "off"),
    control!("gimbals", gimbals_locked, GIMBALS, "fixed", "free"),
    control!("aim_mark", lag_pips, LAG_PIPS, "lag", "lead"),
    control!("precision_lines", precision_lines, PRECISION_LINES, "on", "off"),
    control!("staggered_fire", staggered_fire, STAGGERED_FIRE, "on", "off"),
    Control {
        name: "aim_marks",
        state: |c| word(c.single_pips, |each| if each { "each_gun" } else { "group" }),
        states: "group or each_gun",
        press: |c| match c.single_pips {
            Reading::Is(true) => Some(actions::PIP_FOR_GROUP),
            Reading::Is(false) => Some(actions::PIP_FOR_EACH),
            // Nothing is known that would be safe to send.
            Reading::Unknown | Reading::NotFitted => None,
        },
    },
];

/// Every name with its type and what it is, for an editor that knows Luau.
#[cfg(test)]
pub fn types() -> String {
    let mut text = String::from(
        "-- What a script gets to see. The app writes this file: see `src/scripts/seen.rs`.\n\n\
         export type Limit = { number | string }\n\
         export type Memory = { [string]: boolean | number | string }\n",
    );
    for kind in KINDS {
        let name = kind.name[..1].to_uppercase() + &kind.name[1..];
        text += &format!("\nexport type {name} = {{\n");
        for (name, luau, what) in kind.fields {
            text += &format!("  {name}: {luau}, -- {what}\n");
        }
        if kind.name == "seen" {
            text += "\n  -- What has a button too: `control` with the same name. Each can also be unknown, or\n\
                     \x20 -- none if the ship hasn't got it.\n";
            for Control { name, states, .. } in CONTROLS {
                text += &format!("  {name}: string, -- {states}\n");
            }
        }
        text += "}\n";
    }
    text + "\nreturn nil\n"
}

/// The metatables that know the names, by kind.
pub struct Names(HashMap<&'static str, (&'static Kind, Table)>);

impl Names {
    pub fn new(lua: &Lua) -> mlua::Result<Self> {
        let mut all = HashMap::new();
        for kind in KINDS {
            let index = lua.create_function(move |_, (_, name): (Value, Value)| {
                match name.as_string().map(|name| name.to_string_lossy()) {
                    Some(name) if knows(kind, &name) => Ok(Value::Nil),
                    _ => Err(wrong(format!("`{}` has no {}", kind.name, name.to_string()?))),
                }
            })?;
            let meta = lua.create_table()?;
            meta.raw_set("__index", index)?;
            // No script can change it, or it would change what others see. It isn't kept from
            // them, as `table.clone` would refuse a table with one that is.
            meta.set_readonly(true);
            all.insert(kind.name, (kind, meta));
        }
        Ok(Self(all))
    }
}

fn knows(kind: &Kind, name: &str) -> bool {
    kind.fields.iter().any(|(known, ..)| *known == name)
        || kind.name == "seen" && CONTROLS.iter().any(|control| control.name == name)
}

/// A table of one kind that is being filled.
struct Fields<'a> {
    kind: &'static Kind,
    meta: &'a Table,
    table: Table,
}

impl Fields<'_> {
    fn set(&self, name: &str, value: impl IntoLua) -> mlua::Result<()> {
        if !knows(self.kind, name) {
            return Err(wrong(format!("the app has no {name} in `{}`", self.kind.name)));
        }
        self.table.raw_set(name, value)
    }

    /// Nobody can change it any more.
    fn done(self) -> mlua::Result<Table> {
        self.table.set_metatable(Some(self.meta.clone()))?;
        self.table.set_readonly(true);
        Ok(self.table)
    }
}

/// The last lists that were handed over. They rarely change, and are too long to hand over
/// anew several times in each frame.
pub type Lists = Mutex<Vec<(Rows, Table)>>;
/// All that are in `trade`, for two MFDs.
const LISTS: usize = 16;

#[derive(PartialEq)]
pub enum Rows {
    Goods(Vec<Offer>),
    Places(Vec<Offer>),
    Refineries(Vec<Refinery>),
}

impl Rows {
    fn are(&self, list: &Shown) -> bool {
        match (self, list) {
            (Rows::Goods(known), Shown::Goods(now)) | (Rows::Places(known), Shown::Places(now)) => known == now,
            (Rows::Refineries(known), Shown::Refineries(now)) => known == now,
            _ => false,
        }
    }
}

/// A list to hand over. Goods differ in their names, and offers for the same goods in the
/// place.
enum Shown<'a> {
    Goods(&'a [Offer]),
    Places(&'a [Offer]),
    Refineries(&'a [Refinery]),
}

fn rgb(Rgb(r, g, b): Rgb) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

impl Script {
    fn fields(&self, kind: &str) -> mlua::Result<Fields<'_>> {
        let (kind, meta) = self.names.0.get(kind).ok_or_else(|| wrong(format!("no kind {kind}")))?;
        Ok(Fields { kind, meta, table: self.lua.create_table()? })
    }

    /// A list that nobody can change.
    fn list(&self, items: impl IntoIterator<Item = mlua::Result<Table>>) -> mlua::Result<Table> {
        let list = self.lua.create_table()?;
        for item in items {
            list.raw_push(item?)?;
        }
        list.set_readonly(true);
        Ok(list)
    }

    /// All that a script gets to see.
    pub fn seen(
        &self,
        seen: &Seen,
        own: &Own,
        about: &About,
        (designs, on): (&[&str], usize),
    ) -> mlua::Result<Table> {
        let t = self.fields("seen")?;
        t.set("page", about.name_now(seen.page))?;
        t.set("seconds", seen.now.as_secs_f64())?;
        t.set("mfd", seen.mfd)?;
        t.set("mfds", seen.in_use)?;
        t.set("can_swap", seen.can_swap())?;
        t.set("can_change_design", seen.design_key)?;
        t.set("design", designs.get(on).copied())?;
        let designs = self.lua.create_sequence_from(designs.iter().copied())?;
        designs.set_readonly(true);
        t.set("designs", designs)?;
        t.set("connected", seen.ship.linked)?;
        t.set("memory", self.memory(seen.memory.get(seen.scripts.which(own.design())))?)?;
        self.of_design(&t, seen, own, about)?;
        self.of_ship(&t, seen, own)?;
        let prices = ["trade", "filters", "planets", "util", "work", "ore"];
        // The app doesn't know what else a page of its own is about.
        let unknown = matches!(seen.page, CurrentPage::Registered(page) if about.is_of_its_own(page));
        if unknown || about.name_now(seen.page).is_some_and(|page| prices.contains(&page)) {
            t.set("trade", self.trade(seen.trade)?)?;
        }
        t.done()
    }

    /// Any name can be in it.
    fn memory(&self, memory: &Memory) -> mlua::Result<Table> {
        let t = self.lua.create_table()?;
        for (name, value) in memory.iter() {
            match value {
                Kept::Yes(yes) => t.raw_set(name, *yes)?,
                Kept::Number(n) => t.raw_set(name, *n)?,
                Kept::Text(text) => t.raw_set(name, text.as_str())?,
            }
        }
        t.set_readonly(true);
        Ok(t)
    }

    fn of_design(&self, t: &Fields, seen: &Seen, own: &Own, about: &About) -> mlua::Result<()> {
        let design = own.design();
        // Each design flashes in its own time.
        t.set("lit", match design {
            Design::Classic => classic::flash_lit(seen.now),
            Design::Modern | Design::Futuristic => canvas::flash_lit(seen.now),
        })?;
        t.set("look", match own {
            Own::Classic(_) => "standard",
            Own::Modern(Light::Night) => "night",
            Own::Modern(Light::Standard) => "standard",
            Own::Modern(Light::Day) => "day",
            Own::Futuristic(my) => match my.look {
                Look::Night => "night",
                Look::Day => "day",
            },
        })?;
        if let Own::Classic(settings) = own {
            let colors = self.fields("colors")?;
            for (name, class) in [
                ("primary", ColorClass::Primary),
                ("secondary", ColorClass::Secondary),
                ("caution", ColorClass::Highlight),
                ("warning", ColorClass::Negative),
            ] {
                colors.set(name, rgb(settings.color(class)))?;
            }
            t.set("colors", colors.done()?)?;
        }
        if let Own::Futuristic(my) = own {
            let last = self.fields("last")?;
            last.set("game", about.page_name(my.last()))?;
            last.set("fifth", my.fifth.and_then(|page| about.page_name(page)))?;
            return t.set("last", last.done()?);
        }
        t.set("row", self.list(seen.formats.row().map(|(page, on)| {
            let entry = self.fields("row")?;
            entry.set("page", about.page_name(page))?;
            entry.set("on", on)?;
            entry.done()
        }))?)
    }

    fn of_ship(&self, t: &Fields, seen: &Seen, own: &Own) -> mlua::Result<()> {
        let c = &seen.ship.controls;
        for control in CONTROLS {
            t.set(control.name, (control.state)(c))?;
        }
        t.set("seat_mode", c.seat_mode.map(|m| match m {
            SeatMode::Inactive => "inactive",
            SeatMode::Flight => "flight",
            SeatMode::Guns => "guns",
            SeatMode::Turret => "turret",
            SeatMode::Missile => "missile",
            SeatMode::Scan => "scan",
            SeatMode::Mining => "mining",
            SeatMode::Quantum => "quantum",
            SeatMode::Refuel => "refuel",
            SeatMode::Salvage => "salvage",
        }))?;
        if let Some(f) = &seen.ship.readouts.flight {
            let flight = self.fields("flight")?;
            flight.set("speed", f.speed)?;
            flight.set("heading", f.heading)?;
            flight.set("altitude", f.altitude)?;
            flight.set("radar_altitude", f.radar_altitude)?;
            flight.set("climb", f.climb)?;
            flight.set("hydrogen", f.hydrogen_fuel)?;
            flight.set("quantum_fuel", f.quantum_fuel)?;
            flight.set("boost", f.boost.map(|b| b.reserve))?;
            flight.set("boost_low", f.boost.is_some_and(|b| b.low))?;
            flight.set("force", f.g.map(|(now, _)| f64::from(now) / 10.0))?;
            flight.set("peak_force", f.g.map(|(_, peak)| f64::from(peak) / 10.0))?;
            t.set("flight", flight.done()?)?;
        }
        if let Some(q) = &seen.ship.readouts.quantum {
            let trip = self.fields("trip")?;
            trip.set("destination", q.destination.as_deref())?;
            trip.set("seconds", q.eta_seconds)?;
            trip.set("metres", q.metres)?;
            trip.set("spool", q.spool)?;
            trip.set("calibration", q.calibration)?;
            t.set("trip", trip.done()?)?;
        }
        t.set("trip_done", seen.ship.trip_done())?;
        if let Some(p) = &seen.ship.readouts.player {
            let player = self.fields("player")?;
            for (name, percent) in [("health", p.health), ("oxygen", p.oxygen), ("food", p.food), ("water", p.water)] {
                player.set(name, percent)?;
            }
            player.set("breathable", p.breathable)?;
            player.set("crime_stat", p.crime_stat)?;
            if let Some(at) = &p.place {
                let place = self.fields("place")?;
                place.set("law", at.law.as_deref())?;
                place.set("armistice", at.armistice)?;
                player.set("place", place.done()?)?;
            }
            t.set("player", player.done()?)?;
        }
        if let Some(c) = &seen.ship.readouts.contract {
            let contract = self.fields("contract")?;
            // To Luau, only some of the spaces that there are part two words.
            let plain = |c: char| if c.is_whitespace() { ' ' } else { c };
            let futuristic = matches!(own, Own::Futuristic(_));
            let title = if futuristic { c.title.clone() } else { c.title.chars().map(plain).collect() };
            contract.set("title", title)?;
            contract.set("seconds", c.seconds_left)?;
            t.set("contract", contract.done()?)?;
        }
        self.of_combat(t, seen)?;
        t.set("tool", c.tool().map(|tool| match tool {
            Tool::Mining => "mining",
            Tool::Salvage => "salvage",
            Tool::Scan => "scan",
        }))?;
        if let Some(it) = seen.held.scan {
            let whole = it.until.saturating_sub(it.since).as_secs_f64();
            let done = (seen.now.saturating_sub(it.since).as_secs_f64() / whole).min(1.0);
            let scan = self.fields("scan")?;
            scan.set("done", done)?;
            scan.set("seconds", whole * (1.0 - done))?;
            t.set("scan", scan.done()?)?;
        }
        t.set("limits", self.limits()?)
    }

    /// Whether she is whole, and what she can fight with.
    fn of_combat(&self, t: &Fields, seen: &Seen) -> mlua::Result<()> {
        let readouts = &seen.ship.readouts;
        t.set("hull", readouts.hull)?;
        t.set("shield_level", readouts.shield_level)?;
        let faces = self.lua.create_sequence_from(readouts.shield_faces.iter().copied())?;
        faces.set_readonly(true);
        t.set("shield_faces", faces)?;
        if !readouts.warnings.is_empty() {
            t.set("warnings", self.lights("warnings", &readouts.warnings)?)?;
        }
        t.set("alerts", self.lights("alerts", &readouts.alerts())?)?;
        let Some(on_board) = &readouts.stores else { return Ok(()) };
        let stores = self.fields("stores")?;
        stores.set("group", on_board.group.as_str())?;
        stores.set("guns", self.list(on_board.guns.iter().map(|gun| {
            let one = self.fields("gun")?;
            one.set("name", gun.name.as_str())?;
            one.set("selected", gun.selected)?;
            one.set("powered", gun.powered)?;
            one.set("ready", gun.ready)?;
            one.done()
        }))?)?;
        stores.set("decoys", on_board.decoys)?;
        stores.set("noise", on_board.noise)?;
        t.set("stores", stores.done()?)
    }

    fn lights(&self, kind: &str, lights: &[(&'static str, Warning)]) -> mlua::Result<Table> {
        let t = self.fields(kind)?;
        for (light, warning) in lights {
            let name = match *light {
                "PWR" => "power",
                "THR" => "thrusters",
                "WPN" => "weapons",
                "SHLD" => "shields",
                "COOL" => "coolers",
                "QDRV" => "drive",
                "RADR" => "radar",
                "PROX" => "proximity",
                "MISL" => "missile",
                "HIT" => "hit",
                "FUEL" => "fuel",
                other => return Err(wrong(format!("the light {other} has no name for scripts"))),
            };
            t.set(name, match warning {
                Warning::Nominal => "nominal",
                Warning::Off => "off",
                Warning::Minor => "minor",
                Warning::MinorFlashing => "minor_flashing",
                Warning::Major => "major",
                Warning::MajorFlashing => "major_flashing",
            })?;
        }
        t.done()
    }

    fn limits(&self) -> mlua::Result<Table> {
        let t = self.fields("limits")?;
        for (name, limits) in [
            ("fuel", limits::FUEL),
            ("hull", limits::HULL),
            ("shield", limits::SHIELD),
            ("vital", limits::VITAL),
            ("supply", limits::SUPPLY),
        ] {
            t.set(name, self.list(limits.iter().map(|(limit, level)| {
                let level = match level {
                    Level::Critical => "critical",
                    _ => "low",
                };
                self.lua.create_sequence_from([limit.into_lua(&self.lua)?, level.into_lua(&self.lua)?])
            }))?)?;
        }
        t.done()
    }

    fn rows(&self, list: Shown) -> mlua::Result<Table> {
        let mut lists = self.lists.lock().unwrap();
        if let Some((_, table)) = lists.iter().find(|(known, _)| known.are(&list)) {
            return Ok(table.clone());
        }
        let (rows, table) = match list {
            Shown::Goods(offers) => (Rows::Goods(offers.to_vec()), self.offers(offers, |it| it.name.clone())?),
            Shown::Places(offers) => (Rows::Places(offers.to_vec()), self.offers(offers, Offer::place_id)?),
            Shown::Refineries(all) => (Rows::Refineries(all.to_vec()), self.refineries(all)?),
        };
        if lists.len() == LISTS {
            lists.remove(0);
        }
        lists.push((rows, table.clone()));
        Ok(table)
    }

    fn refineries(&self, all: &[Refinery]) -> mlua::Result<Table> {
        self.list(all.iter().map(|it| {
            let one = self.fields("refinery")?;
            one.set("id", it.id())?;
            one.set("place", it.place.as_str())?;
            one.set("system", it.system.as_str())?;
            one.set("bonus", it.bonus)?;
            one.done()
        }))
    }

    fn refining(&self, refining: Refining) -> mlua::Result<Table> {
        let t = self.fields("refining")?;
        t.set("state", match refining {
            Refining::NotLoaded => "not_loaded",
            Refining::NotKnown => "not_known",
            Refining::In(..) => "known",
        })?;
        if let Refining::In(it, equal) = refining {
            t.set("place", it.place.as_str())?;
            t.set("system", it.system.as_str())?;
            t.set("bonus", it.bonus)?;
            t.set("equal", equal)?;
        }
        t.done()
    }

    fn offers(&self, offers: &[Offer], id: fn(&Offer) -> String) -> mlua::Result<Table> {
        self.list(offers.iter().map(|offer| {
            let one = self.fields("offer")?;
            one.set("id", id(offer))?;
            one.set("name", offer.name.as_str())?;
            one.set("terminal", offer.terminal.as_str())?;
            one.set("system", offer.system.as_str())?;
            one.set("amount", offer.amount)?;
            one.set("scarce", offer.scarce)?;
            one.set("price", offer.price)?;
            one.done()
        }))
    }

    /// The prices, and what this MFD looks up in them.
    fn trade(&self, trade: &Trade) -> mlua::Result<Table> {
        let t = self.fields("trade")?;
        t.set("age", trade.age.map(|age| match age {
            Age::Minutes(_) => "minutes",
            Age::Hours(_) => "hours",
            Age::Unknown => "unknown",
        }))?;
        t.set("age_count", match trade.age {
            Some(Age::Minutes(count) | Age::Hours(count)) => Some(count),
            _ => None,
        })?;
        t.set("status", match trade.status {
            UexStatus::Loading => "loading",
            UexStatus::Ready => "ready",
            UexStatus::NoKey => "no_key",
            UexStatus::Failed(Failure::NoConnection) => "no_connection",
            UexStatus::Failed(Failure::KeyRejected) => "key_rejected",
            UexStatus::Failed(Failure::Blocked) => "blocked",
            UexStatus::Failed(Failure::RateLimited) => "rate_limited",
            UexStatus::Failed(Failure::UexError) => "uex_error",
        })?;

        let f = &trade.filter;
        t.set("systems", SYSTEMS.map(|(name, _)| name))?;
        t.set("system", f.star_system)?;
        t.set("side", match f.agg {
            AggMode::BestSellPrice => "sell",
            AggMode::BestBuyPrice => "buy",
        })?;
        let filters = self.fields("filters")?;
        for (name, set) in [
            ("mineral", f.mineral),
            ("refined", f.refined),
            ("raw", f.raw),
            ("harvested", f.harvestable),
            ("illegal", f.illegal),
            ("in_shops", f.buyable),
        ] {
            filters.set(name, set)?;
        }
        t.set("box_sizes", SIZES)?;
        filters.set("box_size", f.container_size)?;
        t.set("filters", filters.done()?)?;
        t.set("planets", self.list(trade.planets().iter().map(|name| {
            let planet = self.fields("planet")?;
            planet.set("name", *name)?;
            planet.set("set", f.places.get(name).copied())?;
            planet.done()
        }))?)?;

        t.set("goods", self.rows(Shown::Goods(trade.goods.offers()))?)?;
        t.set("line", trade.goods.line() + 1)?;
        t.set("chosen", trade.goods.chosen())?;
        t.set("expanded", trade.expanded)?;
        let market = &trade.market;
        if trade.expanded && !market.name.is_empty() {
            let one = self.fields("market")?;
            one.set("name", market.name.as_str())?;
            let kinds = self.fields("kinds")?;
            if let Some(c) = &market.commodity {
                kinds.set("mineral", c.is_mineral == 1)?;
                kinds.set("refined", c.is_refined == 1)?;
                kinds.set("raw", c.is_raw == 1)?;
                kinds.set("harvested", c.is_harvestable == 1)?;
                kinds.set("illegal", c.is_illegal == 1)?;
            }
            one.set("kinds", kinds.done()?)?;
            one.set("sell", self.rows(Shown::Places(&market.sell))?)?;
            one.set("buy", self.rows(Shown::Places(&market.buy))?)?;
            t.set("market", one.done()?)?;
        }

        t.set("ores", self.rows(Shown::Goods(trade.ore.offers()))?)?;
        t.set("ore_line", trade.ore.line() + 1)?;
        t.set("ores_hidden", trade.ores_hidden)?;
        let best = trade.ore.selected().map_or(Refining::NotKnown, |on| trade.refining(on));
        t.set("refining", self.refining(best)?)?;
        let (one, ore) = (&trade.one_ore, self.fields("ore")?);
        ore.set("name", one.name.as_str())?;
        ore.set("sell", self.rows(Shown::Places(one.sell.offers()))?)?;
        ore.set("sell_line", one.sell.line() + 1)?;
        ore.set("refine", self.rows(Shown::Refineries(one.refine.entries()))?)?;
        ore.set("refine_line", one.refine.line() + 1)?;
        ore.set("refining", self.refining(trade.refining_one())?)?;
        t.set("ore", ore.done()?)?;
        t.set("salvaged", self.list(SALVAGED.iter().zip(&trade.salvaged).map(|(name, offers)| {
            let one = self.fields("salvaged")?;
            one.set("name", *name)?;
            one.set("sell", self.rows(Shown::Places(offers))?)?;
            one.done()
        }))?)?;
        t.done()
    }
}
