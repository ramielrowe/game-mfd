# Make it your own

The three designs of this app are small text files, called scripts. You can change them, or write a design of your own. You don't have to build the app for that.

This guide starts with one new button. It ends with a small design made from nothing.

You need a text editor, and a little patience. If you have never seen a script before, start with the first example and change one thing at a time. The language is [Luau](https://luau.org/), which is a kind of Lua.

**In this guide**

- [Where your designs go](#where-your-designs-go)
- [Your first change](#your-first-change)
- [The way out](#the-way-out)
- [Other colors](#other-colors)
- [Another order for a list](#another-order-for-a-list)
- [Copy a whole design](#copy-a-whole-design)
- [A design from nothing](#a-design-from-nothing)
- [How a page works](#how-a-page-works)
- [When something goes wrong](#when-something-goes-wrong)
- [What the app looks after](#what-the-app-looks-after)
- [Designs from other people](#designs-from-other-people)

All examples here are in the folder `scripts/examples`. You can copy any of them to your `designs` folder and try it.

## Where your designs go

Make a folder called `designs` in the project folder. That is where you start the app. Each design has a folder of its own in there.

The name of a folder can be anything, apart from Classic, Modern and Futuristic. You can have up to seven designs.

The app looks at your files while it runs. When you save a file, the page on your MFD changes a moment later.

## Your first change

This adds a button for the star map to the Trade page of Futuristic. You need two small files.

```
designs/
  star_map/
    design.luau
    trade.luau
```

The first one, `design.luau`, tells the app about your design.

```lua
return { api = 1, name = "Star map", based_on = "futuristic" }
```

- **`api`** is always 1 for now. It would only go up if a new version of the app could not use old scripts any more.
- **`name`** is what you see on the screen.
- **`based_on`** is the design below yours: `classic`, `modern` or `futuristic`.

The second one, `trade.luau`, is the page. It takes the page of the app and adds a button.

```lua
local page = require("futuristic/trade")

return {
  buttons = function(seen)
    local at = page.buttons(seen)
    at.L5 = { kind = "once", name = "Star\nmap", action = "v_starmap" }
    return at
  end,
  draw = page.draw,
  center = page.center,
  keys = page.keys,
}
```

`L5` is the lowest button on the left. `action` is what it sends to the game.

Save both files. Then press the **DESIGN** button on your MFD until you see **Star map**. In Classic and Modern, it is on the **SYS** page. In Futuristic, it is on **All pages**. Open Trade, and there is your button.

<p align="center">
  <img src="images/own-star-map.png" width="49%" alt="The Trade page of Futuristic, with a new button called Star map at the bottom left">
</p>

You only need a file for the pages that you change. All others come from the app.

## The way out

Press the brightness knob in and hold it for two seconds. This opens the app's own page. It looks the same in every design, and no script can change it.

<p align="center">
  <img src="images/own-app-page.png" width="49%" alt="The app's own page, with a list of designs down the sides, and BACK and EXIT at the bottom">
</p>

- **The names down the sides** are your designs and the ones of the app. Press one to use it.
- **The middle** shows what is wrong with your scripts, with the file and the line.
- **BACK** goes back to where you were.
- **FORGET** clears what your design has kept on this MFD. It only shows up if there is something to clear.
- **EXIT** closes the app. You need to hold it.

If one of your scripts has a mistake, the page of the design below takes its place. If there is none below, you see the app's own page. Fix the file and save it, and your page comes back.

## Other colors

All pages of a design share one file with its colors and sizes. For Futuristic this is `futuristic.luau`, for Modern `modern.luau`, and for Classic `classic.luau`. Classic is a little different: it takes its colors from the **DAY** and **NIGHT** buttons, so its file has mostly sizes.

If you put a file with the same name in your folder, every page uses yours. The pages of the app do too. So one file is enough to change them all.

```lua
local F = require("futuristic/futuristic")

local OURS = {
  night = { plate = 0x1c322b, tab = 0x3a7a63, live = 0x0f8a5f },
  day = { plate = 0xdcefe6, tab = 0x2c6b54, live = 0x0b7a53 },
}

local sets = {}
for look, ours in OURS do
  sets[look] = table.clone(F.colors({ look = look }))
  for name, color in ours do sets[look][name] = color end
end

function F.colors(seen) return sets[seen.look] end

return F
```

The first line is the important one. `require("futuristic/futuristic")` is always the file of the app. `require("futuristic")` would be your own file, and a file can't need itself.

<p align="center">
  <img src="images/own-colors.png" width="49%" alt="The Fly page of Futuristic with green buttons">
</p>

The warnings and the hold screens keep their colors. They come from the app.

Your folder needs a `design.luau` too, as in the first example. You can find both files in `scripts/examples/other_colors`.

## Another order for a list

The third example gives the Trade page a **Sort** button. The app knows nothing about sorting. It only remembers which order you picked.

```lua
at.L4 = {
  kind = "choice", n = #SORTS, lit = by, name = "Sort", value = SORTS[by][2],
  remember = { sort = SORTS[by % #SORTS + 1][1] },
}
```

When you let go of the button, the app keeps what is in `remember`. From then on your script finds it in `seen.memory`. Each MFD has a memory of its own, and so does each design. It is empty again when you restart the app.

Don't keep anything in your script itself. Both MFDs share the script, and it starts over whenever you save a file.

<p align="center">
  <img src="images/own-sorted.png" width="49%" alt="The Trade page with its list in the order of the names, and a button called Sort on the left">
</p>

You can find the whole example in `scripts/examples/sorted_trade`.

## Copy a whole design

Open a terminal in the project folder. This writes all files of Futuristic to a new design called `mine`:

```sh
cargo run --release --bin game-mfd -- --copy-design futuristic mine
```

It is a good way to see how the pages are made. Then delete every file that you don't want to change. The app uses its own file instead, and that one can get better with a new version of the app.

The copy also has the file `types.luau`. It tells an editor for Luau what a script can use. The app doesn't need it.

## A design from nothing

A design does not have to be based on another one. Leave out `based_on`, and it shows nothing but your own pages.

```lua
return {
  api = 1,
  name = "First design",
  looks = "futuristic",
  home = "flying",
  pages = { flying = {}, fuel = {} },
}
```

- **`looks`** says which warnings and hold screens you get. Those are the only parts that still come from the app.
- **`home`** is the page that opens when you press the knob.
- **`pages`** has the names of your pages. Each one is a file.

This is the page `flying`. The parts that draw the labels are in a file of their own, `drawing.luau`, which the first line of the real file loads as `D`:

```lua
return {
  buttons = function(seen)
    return {
      L1 = { label = "Gear", on = seen.gear == "deployed", control = "gear" },
      R1 = { label = "Fuel", page = "fuel" },
      B5 = { label = "Design", app = "next_design" },
    }
  end,

  draw = D.buttons,

  center = function(g, seen)
    local flight = seen.flight
    if not flight then return D.write(g, 384, 384, "center", "No ship", 40, D.DIM) end
    D.write(g, 384, 360, "center", string.format("%.0f", flight.speed), 120, D.INK)
  end,
}
```

<p align="center">
  <img src="images/own-first-design.png" width="49%" alt="A page with the speed in large figures, and plain labels beside the buttons">
  <img src="images/own-first-design-fuel.png" width="49%" alt="A second page with a bar for each fuel tank">
</p>

The whole design is in `scripts/examples/first_design`. It has four short files.

A design that is based on another one can have new pages too. Then you can say which page the new one belongs to. When you change to a design that doesn't have your page, you see that one instead.

```lua
pages = { notes = { above = "trade" } }
```

## How a page works

A page is a file that gives back a table. The app asks it the same few questions whenever there is something new to show.

- **`buttons(seen)`** says what each button is. `L1` to `L5` and `R1` to `R5` go down the sides. `T1` to `T5` and `B1` to `B5` go from left to right.
- **`draw(g, seen, buttons)`** draws the page.
- **`center(g, seen, buttons)`** draws the part that makes room when you hold a button.

**`seen`** is all that the app knows: your ship, the prices, and which page is open. You can read it, but not change it. A value can be `nil`, which means that the game hasn't sent it. Your page has to work without it.

**`g`** is the pen. It draws boxes, other shapes and text. The screen is 768 pixels wide and high.

You can find every name in the [full list](script-reference.md).

### When the app asks your page

You don't have to tell the app when to draw your page again. It looks at everything in `seen`. When something in there changes, it asks your page again. It also does so when you press or hold a button. If nothing changes, the app keeps showing what your page drew the last time. This saves a lot of work for your computer. Now and then it asks your page anyway, to see if the answer is still the same.

The clock is special, because it changes all the time. If your page reads `seen.seconds`, the app asks it about 30 times a second. That is right for things that move. But read the clock only while something does move:

```lua
-- This reads the clock all the time.
local seconds = seen.seconds
local color = if seen.gear == "moving" then blink(seconds) else WHITE

-- This reads it only while the gear moves.
local color = if seen.gear == "moving" then blink(seen.seconds) else WHITE
```

Both draw the same picture. The second one lets your computer rest while the gear is still. The same goes for `seen.lit`, which is for things that flash.

Two more things are good to know:

- **Don't keep anything in the script itself.** The picture and the buttons could disagree for a moment. Use `remember` when you need to keep something, and `seen.seconds` when you need the time. Don't count how often your page is asked either. That number means nothing.
- **You have to name `seconds` and `lit`.** A loop over all of `seen` does not find them.

## When something goes wrong

Mistakes are part of this. Nothing bad happens to the app.

1. Hold the brightness knob in for two seconds, and read the middle of the page. It names the file and the line.
2. Fix the file and save it. You don't have to restart the app.

If your design is based on another one, a broken page can look quite normal. You see the page of the design below, and only your change is missing. So look at the app's own page whenever a change does not show up.

The same messages go to the terminal where you started the app. If you write `print("hello")` in a script, that goes there too. The line comes each time something is new for your page, and only the first 50 show up. They start again when you save a file.

There are a few limits, so that one page can't hold up the whole app:

- A page can take up to 200 milliseconds once, but no more than 10 on average. A good page needs less than one.
- A page can draw up to 2000 shapes.
- A file can be up to 256 KB long.

## What the app looks after

Some things are not up to a script.

- **Holds stay holds.** Eject and self-destruct always need the full time, whatever a script says. So does closing the app.
- **Warnings and hold screens are always on top.** No script can hide them.
- **A press only does what was under your finger.** If the page changes while you press, nothing happens when you let go.
- **A script can't press anything by itself.** It can't open files or use the internet either.
- **A script that is too slow is stopped.** The app gives it another chance a little later. After the third time, it waits until you change the file.

## Designs from other people

You can send a design to a friend. It is only a folder.

Be a little careful with designs that you get from others. A script can't get at your computer. But many things in the game need no hold, such as opening the doors or respawning. A design could give such a button the wrong label. Look at the `action`, `control` and `vjoy` lines before you fly with it.
