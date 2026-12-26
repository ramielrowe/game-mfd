//! Writes down what a script can see and do: `scripts/types.luau` for an editor that knows
//! Luau, and `docs/script-reference.md` to read. A test fails if they aren't up to date, and
//! `WRITE_TYPES=1 cargo test` writes them anew.

use crate::actions::*;
use crate::buttons::Press;
use crate::design::Design;

use super::buttons::is_power_off;
use super::seen::{CONTROLS, Control, KINDS};
use super::pages;

/// A name, its type as Luau has it, and what it is.
type Entry = (&'static str, &'static str, &'static str);

/// What the pen `g` can do. Each needs a line here, as a test checks.
pub const PEN: &[Entry] = &[
    ("rect", "(x: number, y: number, w: number, h: number, fill: number?, line: number?, line_color: number?, round: (number | {number})?) -> ()",
        "A box, filled, with a line, or both. `line` is how wide that is. `round` is the radius of the corners, or four of them from the top left on"),
    ("path", "(steps: {Step}, fill: number?, line: number?, line_color: number?, clip: {number}?, ends: string?) -> ()",
        "Any other shape. Only what is inside of `clip` shows, which is x, y, w and h. `ends` of the line are `round`, `flat`, or `sharp` with sharp corners"),
    ("text", "(x: number, y: number, align: string, pieces: {Piece}) -> ()",
        "One line of text. `x` is its left end, its center or its right end, as `align` says: `left`, `center` or `right`. `y` is where the letters stand"),
    ("symbol", "(steps: {Step}, fill: number) -> ()",
        "A small filled shape beside letters of Cascadia Mono, with an edge as soft as theirs"),
    ("width", "(text: string, size: number, font: string?) -> number", "How wide a text is"),
    ("baseline", "(font: string, size: number, top: number, height: number) -> number",
        "Where letters stand in a line of this height, for `text`"),
    ("upper", "(text: string) -> string", "The text in capitals, in any language"),
    ("lower", "(text: string) -> string", "The text in small letters, in any language"),
];

const PIECE: &[Entry] = &[
    ("text", "string", "The words"),
    ("size", "number", "In pixels"),
    ("color", "number", "Such as 0xffb020"),
    ("font", "string?", "`cascadia mono` if it isn't there. The others are in the list of fonts in the reference"),
    ("spacing", "number?", "More room between the letters, or less if negative"),
    ("steady", "boolean?", "All digits are as wide as each other, for a number that keeps changing"),
];

/// What the app reads of a button: see `buttons.rs`.
const BUTTON: &[Entry] = &[
    ("control", "string?", "Sends what this control needs now. The names are below"),
    ("action", "string?", "Sends this action to the game. The names are below"),
    ("vjoy", "number?", "Presses this button of vJoy, for as long as it is down. The numbers are below"),
    ("choose", "{ list: string, id: string? }?", "Puts the line of a list on this item: `goods`, `ores`, `sell_at` or `refine_at`. Without an `id`, on the first one"),
    ("prices", "string?", "Changes the lists: `system`, `price`, `reset`, `mineral`, `refined`, `raw`, `harvested`, `illegal`, `in_shops`, `box_size`, `expand` for the details, or `ores` to put the ores away"),
    ("planet", "string?", "Goes on to the next setting of this planet: any, only this one, or not this one"),
    ("remember", "Memory?", "Keeps these values. They are in `seen.memory` from then on"),
    ("page", "string?", "Opens this page"),
    ("row", "number?", "Opens page 1, 2 or 3 of the bottom row, in Classic and Modern. If it is open, it leads to the menu"),
    ("pick", "string?", "Opens this page and puts it in the bottom row, in Classic and Modern"),
    ("app", "string?", "`swap` trades the pages with the next MFD, and `next_design` changes the design. `close` closes the app after a hold"),
    ("rests", "boolean?", "The button does nothing for a moment after a press, so that a second one by mistake is harmless"),
];

/// What the app adds to a button before it is drawn.
const DRAWN: &[Entry] = &[
    ("down", "boolean", "Whether it is pressed"),
    ("hold", "boolean", "Whether it has to be held"),
    ("run", "number?", "How far the hold is, from 0 to 1. nil if none runs"),
];

const PAGE: &[Entry] = &[
    ("draw", "(g: Pen, seen: Seen, buttons: Buttons) -> ()", "Draws the page. Only this one has to be there"),
    ("center", "((g: Pen, seen: Seen, buttons: Buttons) -> ())?", "Draws the part that makes room for the hold screen"),
    ("buttons", "((seen: Seen) -> Buttons)?", "Says what each button is"),
    ("keys", "({number} | (seen: Seen) -> {number})?", "Two numbers: how far the labels come in from the left and the right, in pixels. The hold screen leaves room for them"),
    ("ground", "number?", "The color of the empty screen"),
    ("rest_after", "boolean?", "Buttons that send something rest for a moment after the page is left"),
];

/// What the buttons of vJoy are for, each with its name in `common/vjoy`.
pub const VJOY: &[(u32, &str, &str)] = &[
    (VBUTTON_ENGINE_MAX, "more_to_engines", "More power to the engines"),
    (VBUTTON_SHIELDS_MAX, "more_to_shields", "More power to the shields"),
    (VBUTTON_WEAPONS_MAX, "more_to_weapons", "More power to the weapons"),
    (VBUTTON_POWER_RESET, "split_evenly", "The same power for all three"),
    (VBUTTON_RESPAWN, "respawn", "Respawn"),
    (VBUTTON_PLAYER_EXIT_SEAT, "get_up", "Get up from your seat"),
    (VBUTTON_PIT_MENU, "inner_thoughts", "The menu of your inner thoughts"),
    (VBUTTON_TGT_CYCLE_ALL_FORWARD, "next_target", "The next target"),
    (VBUTTON_TGT_CYCLE_ALL_BACK, "previous_target", "The target before it"),
    (VBUTTON_TGT_CYCLE_ALL_RESET, "first_target", "Back to the first target"),
    (VBUTTON_GUN_MODE, "fire_mode", "The next fire mode of the guns"),
    (VBUTTON_JUMP, "jump_point", "Asks to go through a jump point"),
];

/// What the files are for that all designs share.
pub const SHARED: &[(&str, &str)] = &[
    ("common/keys", "What each button does on the pages of Classic and Modern"),
    ("common/lists", "Moves the line of a list up and down, or by a page"),
    ("common/vjoy", "The numbers of the vJoy buttons by name, such as `get_up`"),
];

const FONTS: &[&str] = &[
    "cascadia mono", "titillium semibold", "titillium bold", "geist light", "geist regular", "geist medium",
    "geist semibold",
];

fn capital(name: &str) -> String {
    name[..1].to_uppercase() + &name[1..]
}

fn fields(text: &mut String, entries: &[Entry]) {
    for (name, luau, what) in entries {
        // One line each, and the same words as in the guide but for its marks.
        let what = if what.is_empty() { String::new() } else { format!(" -- {what}") };
        *text += &format!("  {name}: {luau},{what}\n");
    }
}

/// Every name with its type and what it is, for an editor that knows Luau.
pub fn types() -> String {
    let mut text = String::from(
        "-- What a script can see and do, for an editor that knows Luau. The app writes this file:\n\
         -- see `src/scripts/reference.rs`. No design needs it.\n\n\
         export type Limit = { number | string }\n\
         export type Memory = { [string]: boolean | number | string }\n\
         -- { \"move\", x, y }, { \"line\", x, y }, { \"arc\", x, y, radius, clockwise, the long way }, or { \"close\" }\n\
         export type Step = { any }\n",
    );
    for kind in KINDS {
        text += &format!("\nexport type {} = {{\n", capital(kind.name));
        fields(&mut text, kind.fields);
        if kind.name == "seen" {
            text += "\n  -- What has a button too: `control` with the same name. Each can also be unknown, or\n\
                     \x20 -- none if the ship hasn't got it.\n";
            for Control { name, states, .. } in CONTROLS {
                text += &format!("  {name}: string, -- {states}\n");
            }
        }
        text += "}\n";
    }
    for (name, entries) in [("Piece", PIECE), ("Pen", PEN)] {
        text += &format!("\nexport type {name} = {{\n");
        fields(&mut text, entries);
        text += "}\n";
    }
    text += "\n-- Anything else in it is for the script itself, such as a label.\nexport type Button = {\n";
    fields(&mut text, BUTTON);
    text += "\n  -- Only in `draw` and `center`.\n";
    let drawn = DRAWN.iter().map(|(name, luau, what)| format!("  {name}: {}?, -- {what}\n", luau.trim_end_matches('?')));
    text.extend(drawn);
    text += "  [string]: any,\n}\nexport type Buttons = { [string]: Button }\n\nexport type Page = {\n";
    fields(&mut text, PAGE);
    text + "}\n\nreturn {}\n"
}

/// The same to read, with all names that there are.
pub fn reference() -> String {
    // A bar would end the cell.
    let cell = |text: &str| text.replace('|', "\\|");
    let table = |text: &mut String, head: &str, entries: &mut dyn Iterator<Item = [String; 2]>| {
        *text += &format!("| {head} | |\n|---|---|\n");
        for [name, what] in entries {
            *text += &format!("| {} | {} |\n", cell(&name), cell(&what));
        }
        *text += "\n";
    };
    let of = |entries: &'static [Entry]| {
        entries.iter().map(|(name, luau, what)| {
            let kind = if luau.contains("->") { String::new() } else { format!(" *{luau}*") };
            [format!("`{name}`{kind}"), what.to_string()]
        })
    };
    let mut text = String::from(
        "# What a script can see and do\n\n\
         This is the full list for the guide [Make it your own](make-it-your-own.md). The app writes it itself, so it is always right.\n\n\
         A `?` after a type means that the value can be missing. It is `nil` then.\n\n\
         ## A page\n\n\
         A file gives back a table with these.\n\n",
    );
    table(&mut text, "Field", &mut of(PAGE));
    text += "## The buttons\n\n\
             `L1` to `L5` and `R1` to `R5` go down the sides. `T1` to `T5` and `B1` to `B5` go from left to right. \
             `gain_up` and `gain_down` are the GAIN rocker, which can only `choose`, `remember`, change the lists, or open a page.\n\n\
             A button is a table with any of these. Anything else in it is for you, such as its label.\n\n";
    table(&mut text, "Field", &mut of(BUTTON));
    text += "A press can send only one of `control`, `action` and `vjoy`. All others happen when you let go.\n\n\
             When a page is drawn, each button has these too.\n\n";
    table(&mut text, "Field", &mut of(DRAWN));

    text += "## Drawing\n\n\
             The screen is 768 pixels wide and high. `0, 0` is the top left corner. A color is a number such as `0xffb020`.\n\n";
    for (name, luau, what) in PEN {
        let (all, back) = luau.trim_start_matches('(').split_once(") -> ").unwrap_or((luau, ""));
        // The names are enough here. The types say the rest.
        let names: Vec<_> = named(all);
        let back = if back == "()" { String::new() } else { format!(" gives back a {back}") };
        text += &format!("**`g.{name}({})`**{back}\n\n{what}.\n\n", names.join(", "));
    }
    text += "The steps of a path are `{ \"move\", x, y }`, `{ \"line\", x, y }`, `{ \"close\" }` and `{ \"arc\", x, y, radius, clockwise, long }`. \
             An arc ends at `x, y`. `clockwise` and `long` are true or false. `long` takes the long way round.\n\n\
             A text is made of pieces. Each is a table with these.\n\n";
    table(&mut text, "Field", &mut of(PIECE));
    text += &format!("The fonts are {}.\n\n", FONTS.map_code());

    text += "## What a script sees\n\n\
             These are in `seen`. A name that isn't in the list is an error, so you notice a typing mistake at once.\n\n";
    for kind in KINDS {
        if kind.name != "seen" {
            text += &format!("### {}\n\n", capital(kind.name));
        }
        table(&mut text, "Field", &mut of(kind.fields));
        if kind.name == "seen" {
            text += "### Controls\n\n\
                     These are in `seen` too, as words. A button with `control` and the same name works it. \
                     Each can also be `unknown`, or `none` if your ship hasn't got it.\n\n";
            table(&mut text, "Control", &mut CONTROLS.iter().map(|it| [format!("`{}`", it.name), it.states.into()]));
        }
    }

    text += "## Pages of the app\n\n\
             A file with one of these names is that page. A design on top of another one has all of its pages.\n\n";
    for (title, design) in [("Classic and Modern", Design::Classic), ("Futuristic", Design::Futuristic)] {
        let names: Vec<_> = pages::all(design).iter().map(|(name, _)| *name).collect();
        text += &format!("**{title}:** {}.\n\n", names.map_code());
    }
    text += "These files are for all designs. A script gets one with `require`, such as `require(\"common/vjoy\")`.\n\n";
    table(&mut text, "File", &mut SHARED.iter().map(|(name, what)| [format!("`{name}`"), what.to_string()]));

    text += "## Actions\n\n\
             The app decides how each action is pressed, and a script can't change that. If something has a control, \
             use that instead. It knows what state your ship is in.\n\n";
    let (mut held, mut plain, mut repeated) = (Vec::new(), Vec::new(), Vec::new());
    for action in ACTIONS.iter().filter(|action| !is_power_off(action.name)) {
        match action.press {
            Press::Confirm { .. } => held.push(action.name),
            Press::Repeat => repeated.push(action.name),
            Press::Tap | Press::HoldFor(_) => plain.push(action.name),
        }
    }
    let mut switches: Vec<_> = SWITCHES.iter().flat_map(|switch| [switch.on, switch.off, switch.toggle]).collect();
    switches.retain(|name| !ACTIONS.iter().any(|action| action.name == *name));
    for (title, mut names) in [
        ("You have to hold the button", held),
        ("It repeats while the button is down", repeated),
        ("One press", plain),
        ("One press, for something that has a control", switches),
    ] {
        names.sort_unstable();
        names.dedup();
        text += &format!("**{title}:** {}.\n\n", names.map_code());
    }
    text += "## vJoy buttons\n\n\
             The game takes these only from a joystick, so the app presses a button of vJoy. \
             You set each one once in the game: see [the vJoy page](advanced-guide.md#binds-the-vjoy-page). There are no other numbers.\n\n";
    table(&mut text, "Number", &mut VJOY.iter().map(|(number, _, what)| [number.to_string(), what.to_string()]));
    text.trim_end().to_string() + "\n"
}

/// The names of what goes into the brackets, without their types.
fn named(all: &str) -> Vec<&str> {
    let (mut names, mut deep, mut from) = (Vec::new(), 0, 0);
    for (at, c) in all.char_indices() {
        match c {
            '(' | '{' => deep += 1,
            ')' | '}' => deep -= 1,
            ',' if deep == 0 => {
                names.push(&all[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    names.push(&all[from..]);
    names.into_iter().filter_map(|name| name.split(':').next()).map(str::trim).collect()
}

trait Listed {
    /// Each as code, with commas between them.
    fn map_code(&self) -> String;
}

impl Listed for [&str] {
    fn map_code(&self) -> String {
        self.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")
    }
}
