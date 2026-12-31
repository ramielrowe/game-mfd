# game-mfd

This app turns your WinWing MFDs into working cockpit displays for Star Citizen.

MFD is short for multi-function display. It is a small screen with buttons around the edge. This app draws a label next to each button. Press a button, and your ship responds. The labels change to show what your ship is doing.

The design is primarily based on the displays in the F-16. The gauge visuals are inspired by the F-22 and F-35. There are two newer designs to pick from as well.

<p align="center">
  <img src="docs/images/nav.png" width="49%" alt="The navigation page, with a compass, and round gauges for fuel, boost, and the quantum drive">
  <img src="docs/images/prices.png" width="49%" alt="The commodity page. A box at the top shows stileron and its price, and the list is below it">
</p>

*The screenshots on this page use a sample ship and sample prices. All of the figures are made up.*

This page helps you get set up. After that, the [user manual](docs/README.md) shows you how to use the app. It has one guide for your first few sessions, and another that explains every button. Each of the two newer designs has a guide too.

## What it can do

- **Control your ship.** You can work the landing gear, lights, doors, power, weapons, and more.
- **Show live status.** You can see your speed and route. A compass shows your heading. Round gauges show your fuel, shields, and hull. On foot, they show your health, oxygen, food, and water.
- **Warn you.** You see it on every page when you are about to crash, or when a missile locks on to you. You also see it when a ship fires at you, when your shields are down, or when your fuel is low. The gauges change color when something runs low.
- **Find good prices.** You can look up where to buy and sell cargo. For your ore, you can see where to refine it and where to sell it.

<p align="center">
  <img src="docs/images/warnings.png" width="49%" alt="The navigation page with five warnings above the bottom row. PROX and FUEL have thin yellow boxes. MISL, HIT, and SHLD have filled red boxes.">
  <img src="docs/images/faults.png" width="49%" alt="The ship page with several problems. PWR and COOL are yellow, THR is red, and QDRV is off. The gauge of the left shield is yellow.">
</p>

*On the left, all five warnings are lit at once. On the right, the ship page shows what is broken. Yellow is a small problem, and red is a serious one.*

## The pages

There are seven main pages.

- **NAV** is the navigation page. Use it for flying, landing, and quantum travel. It also shows your fuel.
- **WPN** is the weapons page. Use it in a fight. It covers your targets, your aim, and your power. It also shows your shields, your guns, and how many decoys you have left.
- **SHIP** is the page for the ship itself. It shows your shields and hull, and tells you if a system has a problem. You can turn systems on and off, and open the doors.
- **UTIL** is the utility page. Use it for mining, salvage, and scanning. The buttons change to match what you are doing.
- **PLYR** is the player page. It shows your health, oxygen, food, water, and current contract.
- **TRDE** is the commodity page. The name is short for trade. Use it to find the best prices for cargo.
- **BINDS** helps you set up the last few controls. You should only need it once.

<p align="center">
  <img src="docs/images/weapons.png" width="49%" alt="The weapons page, with gauges for shields and hull, three guns, and a red missile warning at the bottom">
  <img src="docs/images/mining.png" width="49%" alt="The utility page in mining mode. A box at the top says where to sell and refine quantainium, and a list of ores is below it">
</p>

## Three designs

The app can look three ways. All three can do the same things in the game.

- **Classic** is based on the green displays in the F-16. The other pictures on this page show it.
- **Modern** has the same pages and the same buttons as Classic. It adds larger numbers and longer names.
- **Futuristic** has its own pages, and its buttons are in their own places. It uses rounded shapes and plain words.

<p align="center">
  <img src="docs/images/modern/nav.png" width="49%" alt="The navigation page in Modern, with the heading at the top and the quantum drive in the middle">
  <img src="docs/images/futuristic/fly.png" width="49%" alt="The Fly page in Futuristic, with the speed in the middle of a compass">
</p>

<p align="center">
  <img src="docs/images/modern/faults.png" width="49%" alt="The ship page in Modern, with a ring of shields around the hull, and a word next to each problem">
  <img src="docs/images/futuristic/faults.png" width="49%" alt="The Ship page in Futuristic, with the hull drawn as a ship, and a colored box for each problem">
</p>

*Modern is on the left, and Futuristic is on the right. The lower two show the same problems as the ship page further up.*

The app starts in Classic. To change the design in Classic or Modern, press the **brightness knob**, then **SYS**, then **DESIGN**. In Futuristic, press the knob, then **Design**. Each press goes on to the next design. All your MFDs change together, and the app remembers your choice.

You can also change a design, or write one of your own. The guide [Make it your own](docs/make-it-your-own.md) shows you how. You don't have to build the app again for that.

## What you need

- One or more WinWing MFDs with screens
- A Windows PC with Star Citizen
- [Rust](https://rustup.rs), version 1.88 or newer
- [The Protocol Buffers compiler](https://protobuf.dev/installation/), called `protoc`

Make sure you can run `protoc` from a terminal. The build needs it.

Two more things are useful, but you can skip them.

- [vJoy](https://github.com/jshafer817/vJoy) adds a virtual joystick. Twelve of the buttons need it.
- [UEX](https://uexcorp.space) is a trading site run by players. You need a key from them to see prices.

The app also builds on Linux. You need a C++ compiler there. But vJoy only works on Windows, so those twelve buttons will do nothing.

## Setting it up

### 1. Let the game talk to the app

Star Citizen can share live ship data with apps on your computer. You need to turn this on first.

1. In the game, open **Options**, then **Comms, FOIP, VR & Head Tracking**.
2. Scroll to the end of the list.
3. Set **Game Telemetry** to **Yes**.
4. Set **Game Telemetry Actions** to **Yes**. This lets the buttons work.
5. Click **Game Telemetry Passphrase** to copy your passphrase.

You will paste it into the app in [step 4](#4-add-your-keys).

### 2. Get a UEX key

Skip this step if you do not want prices.

You get a key from [UEX](https://uexcorp.space). Keep it private, just like your passphrase.

### 3. Start the app

Plug in your MFDs first. The app only looks for screens when it starts.

Open a terminal in the project folder and run this command:

```sh
cargo run --release --bin game-mfd
```

The first build takes a while. After that, it starts quickly.

There is also [a newer program](#the-newer-program) that you can try.

### 4. Add your keys

The app has an icon next to the clock of Windows. It may be behind the small arrow there.

1. Double-click the icon. You can also right-click it and pick **Settings**.
2. Paste your **UEX key** and your **Game Telemetry Passphrase**.
3. Click **Save**. You do not need to restart the app.

The app keeps both in a file in your Windows user folder. They are not encrypted, so please do not share that file. If you had them in `uexkeys.txt` and `sc_passphrase.txt` before, the app takes them over by itself. It does not use those two files after that.

The icon is only there on Windows. The [advanced guide](docs/advanced-guide.md#the-settings-file) tells you where the file is on Linux.

### 5. Match each screen to its buttons

Each screen shows a label, such as **MFD1**. Press the button next to that label. The app now knows which buttons belong to which screen.

Then press **GAMES**, and press **STAR CITIZEN**. You are ready to fly.

### 6. Set up the vJoy buttons

Most buttons work through the game's own link. A few controls are not part of that link. For those, the app uses vJoy to act like a joystick.

1. In the vJoy settings, give device 1 at least 96 buttons.
2. Start the app, and open the **BINDS** page on an MFD.
3. In the game, open the keybinding menu and pick a control.
4. Press the matching button on the MFD.

Do this for each label on the page. Every label has a button number and a short name.

<p align="center">
  <img src="docs/images/binds.png" width="49%" alt="The binds page, listing twelve vJoy buttons by number and name">
</p>

## Finding your way around

This part is about Classic. Most of it is true for Modern too. Futuristic works in its own way. The guides to [Modern](docs/modern-guide.md) and [Futuristic](docs/futuristic-guide.md) tell you more.

The bottom row holds three pages. Press one to open it.

With one MFD, you start with **NAV**, **WPN**, and **SHIP**. With two MFDs, each one starts with its own three pages. The first has **NAV**, **SHIP**, and **WPN**. The second has **PLYR**, **UTIL**, and **TRDE**.

You can change which pages are in the row. Press the highlighted page name to open the menu. Then pick the page you want in that spot.

If you have two or more MFDs, press **SWAP** to trade pages with the next one.

A few buttons work the same way everywhere.

- **DAY** and **NIGHT** change the colors. There are six sets to choose from.
- **GAIN** turns the pages of a long list. Down goes forward, and up goes back.

### Reading the labels

- A **highlighted** label means that something is on.
- A **second line** shows the current setting. For example, **GEAR** with **UP** below it means the landing gear is up.
- **Yellow** is a small warning. A gauge turns yellow when it gets low. The two quantum drive gauges are different. They are yellow until they are full. On the price pages, yellow means that supply or demand is low.
- **Red** is a serious warning.
- A **blank** spot means there is nothing to press. Your ship may not have that feature.

These are the starting colors. Most of the other sets use the same two for warnings. In the yellow set, a small warning is orange. In the red set, a serious warning is orange.

<p align="center">
  <img src="docs/images/menu.png" width="49%" alt="The menu, with all seven pages to choose from">
  <img src="docs/images/weapons.png" width="49%" alt="The weapons page, with gauges for shields and hull, three guns, and a red missile warning at the bottom">
</p>

### Buttons you need to hold

Some buttons are too risky for a quick press. They are self destruct, eject, leaving your seat, and dropping volatile cargo. Hold the button for a second and a half. A bar fills up while you hold it. If you let go early, nothing happens.

Hold these buttons by themselves. If you press another button on the same MFD, the hold stops, and nothing is sent.

The power buttons on the **SHIP** page are similar. Press one quickly to turn a system on. Hold it for one second to turn the system off.

<p align="center">
  <img src="docs/images/hold.png" width="49%" alt="A bar filling up while the self destruct button is held">
</p>

## The newer program

There are two programs that do the same. They have the same pages and buttons, and they read the same files.

- **game-mfd** is the one from the steps above. Use this one if you are not sure.
- **game-mfd-next** is newer. It does without the game engine that the other one is built on, so there is less to build and less to run. It has not been used with real MFDs yet.

To build and start the newer one, run this command in the project folder:

```sh
cargo run --release --no-default-features --features winit,lua --bin game-mfd-next
```

Only one of them can run at a time. With both, each press would count twice. If you start a second one, it tells you so and ends. Versions from before this was added do not notice each other, so please close those yourself.

The newer one also does better when a screen goes away. If an MFD is unplugged or asleep, its window hides, and it does not end up on top of your game. The window comes back with the screen.

Would you like to help with testing? The [Windows test](docs/windows-test.md) goes through everything step by step.

## If something does not work

- **No screens appear.** Check that Windows sees each MFD as a display of 768 by 1024 pixels. Then restart the app.
- **The page says NO DATA.** Check that the game is running and that both telemetry options are on. Then check your passphrase in the [settings](#4-add-your-keys). You can fix it while the app is running.
- **The page says NO UEX KEY.** Add your key in the [settings](#4-add-your-keys).
- **One of the vJoy buttons does nothing.** Check that you have set it up in the game. The **BINDS** page lists them all.
- **An MFD was unplugged.** Plug it back in and restart the app. Without that, its buttons do nothing.
- **The app says that it is running already.** Close the other one first. It can be either of the [two programs](#the-newer-program).

The terminal window shows messages from the app. They often explain what went wrong.

## Good to know

- Some of the newer buttons have not been tried in the live game yet. Test them somewhere safe first.
- The warnings only work while the game is sending data. Please do not rely on them alone.
- The prices come from other players, and so do the figures for the refineries. Some may be old.
- Your ship data stays on your computer. The app only goes online to get prices and refinery figures from UEX.
- Each version of the app is made for one version of the game. After a game update, the app may need an update too.

## For developers

The app is written in Rust. Its windows come from the [Bevy](https://bevyengine.org) game engine, or from [winit](https://github.com/rust-windowing/winit) in [the newer program](#the-newer-program). Everything else is the same in both. The app talks to the game through the official [Star Citizen SDK](https://github.com/cig-oss/starcitizen-sdk). The SDK version is set in `Cargo.toml`, and it should match your version of the game.

Run the tests with these commands. The second one is for the newer program.

```sh
cargo test --lib
cargo test --lib --no-default-features --features winit,lua
```

There is also a small tool that shows the raw button data from an MFD:

```sh
cargo run --bin hid_debug
```

A good place to start reading is `src/lib.rs`. It lists every module and what it does.

### Pictures of the pages

This makes a picture of every page, with a sample ship and sample prices. It needs no MFD and no game, and it never goes online.

```sh
cargo run --release --example pictures -- classic <folder>
```

It can also show you whether a change has moved anything. Make the pictures before your change, and again after it into another folder. Add `--compare <first folder>` the second time. It counts the pixels that differ.

### Trying it without MFDs

On Linux, a script can take either program through a whole session. It has pretend panels, screens, and prices, and a pretend game. It makes pictures on the way, and it notes what the game was told. It can also compare the session with an earlier one. The top of `tools/session.sh` shows you how.

### Designs

The app has three designs: Classic, Modern, and Futuristic. They are scripts in the folder `scripts`, and they are built into the program. People can add their own.

- A script says what each button does, and gives back a list of shapes and texts. `src/canvas` paints it.
- `src/scripts` runs the scripts. If one breaks, it can't take the app with it.
- To work on the scripts, start the app with `GAME_MFD_LUA=scripts`. Then it reads the files from the folder, and a page changes as soon as you save it.
- `src/classic`, `src/modern`, and `src/futuristic` have the same pages in Rust. They are from before the scripts, and they step in if a script breaks. `GAME_MFD_LUA=off` shows them all the time. They will go at some point.
- `src/design.rs` holds the list of designs. The app keeps your choice in a file called `design.txt`.
- `src/bevy_shell` and `src/shell` open the windows of the two programs and show each finished picture. They draw no part of a page themselves, and they don't read the buttons. `src/winwing.rs` does that.
- `src/seen.rs` holds what a design gets to see. `src/actions.rs` holds what can be sent to the game. All three designs share both.
- Modern uses the pages and buttons of Classic. Futuristic has its own.

To see what the other two draw, put `modern` or `futuristic` in place of `classic` in the command above.

## License

This project uses the [MIT license](LICENSE).

The fonts in `assets/fonts` have the SIL Open Font License. You can find its text next to them.

The Star Citizen SDK has [its own license](https://github.com/cig-oss/starcitizen-sdk/blob/main/LICENSE). It only allows free, non-commercial projects for Star Citizen.

This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space Industries or Cloud Imperium Games.
