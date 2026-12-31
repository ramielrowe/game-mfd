# Advanced guide

This guide explains the whole app in detail. It covers every page, every button, and every message.

Read the [main guide](main-guide.md) first if you are new. You can use this guide to look things up.

**The basics in depth**

- [Screens and menus](#screens-and-menus)
- [The bottom row](#the-bottom-row)
- [How buttons behave](#how-buttons-behave)
- [How labels behave](#how-labels-behave)
- [Colors](#colors)
- [Warnings](#warnings)

**Every page**

- [NAV, the navigation page](#nav-the-navigation-page)
- [CNTL, the flight settings](#cntl-the-flight-settings)
- [MODE, the seat modes](#mode-the-seat-modes)
- [WPN, the weapons page](#wpn-the-weapons-page)
- [SHIP, the ship page](#ship-the-ship-page)
- [UTIL, the utility page](#util-the-utility-page)
- [PLYR, the player page](#plyr-the-player-page)
- [TRDE, the commodity page](#trde-the-commodity-page)
- [BINDS, the vJoy page](#binds-the-vjoy-page)

**Behind the scenes**

- [The connection to the game](#the-connection-to-the-game)
- [The connection to UEX](#the-connection-to-uex)
- [The settings file](#the-settings-file)
- [Known limits](#known-limits)

## Screens and menus

### Finding your MFDs

The app looks for displays that are exactly 768 by 1024 pixels. It opens one window on each. It only looks once, when it starts. If you plug in an MFD later, restart the app.

Each window shows a start screen. The label for the first screen is at the top left. The label for the second screen is one place to the right of that, and so on. Go to the MFD that shows the label, and press the button next to it. The two are now matched.

Each MFD can only be matched to one screen. If you match the wrong one, restart the app.

The start screen also has an **EXIT** button at the bottom right. It closes the whole app.

### The first page

After you match an MFD, you see the first page. It has three choices.

- **GAMES** opens the list of games. For now, Star Citizen is the only one.
- **SYS** opens the system page.
- **EXIT** closes the app on every screen. It needs a [long press](#long-presses).

When you press **STAR CITIZEN** again later, you go back to the page you had open in the bottom row.

### The system page

- **BLK** makes the screen black, apart from a thin frame. It has no buttons of its own. The [warnings](#warnings) still show here.
- **TEST** opens a test page. Every button around the screen should react here. The left side and the bottom switch on and off. The right side and the top show a thin box while you hold them.
- **DESIGN** changes how the whole app looks. The line below it shows the design you are using. Each press goes on to the next one, on all your MFDs at once. There are guides to the [Modern](modern-guide.md) and [Futuristic](futuristic-guide.md) designs.
- **ROOT** goes back to the first page.

The brightness knob on the MFD is also a home button. Press the knob in, and you go to the first page. It works from any page after the start screen. It is the only way to leave **BLK** and **TEST**.

Hold the knob in for two seconds, and you get to a page of the app itself. It is there for designs that you have made yourself. You can read about it in [make it your own](make-it-your-own.md#the-way-out). From that page, **BACK** takes you back.

## The bottom row

The bottom row works like the one in the F-16. It holds three pages, and you can pick any three.

- Press a page to open it.
- Press the page you are already on to open the menu.
- In the menu, press a page to put it in that place.

A page can only be in the row once. If you pick a page that is already there, the two pages trade places.

Some pages have smaller pages below them. The flight settings are one example. To go back up, press the highlighted name in the bottom row.

Each MFD has its own bottom row. What it starts with depends on how many MFDs you have.

- With one MFD, you start with **NAV**, **WPN**, and **SHIP**.
- With two MFDs, the first starts with **NAV**, **SHIP**, and **WPN**. The second starts with **PLYR**, **UTIL**, and **TRDE**.
- With three or more, each one starts with **NAV**, **WPN**, and **SHIP**.

The numbers are the ones on the start screen. The first is **MFD1**, and the second is **MFD2**.

### SWAP

**SWAP** only shows when at least two MFDs are in use. It trades these things with the next MFD:

- the page on the screen
- the bottom row
- your place and your choices on the price pages
- the ore you have open

The colors stay where they are. If you have three or more MFDs, each one swaps with the next. The last one swaps with the first.

## How buttons behave

### Quick presses

Buttons that control your ship act when you press them. Buttons that change the page act when you let go.

On most buttons, a thin box shows around the label while you press.

The four power buttons on the **SHIP** page are a little different. If the system is on, a quick press acts when you let go, because a hold does something else.

### The same place on every page

Some buttons are on more than one page. They keep their place, so your hand can learn it. **MODE** and **MSTR** are always at the top. **EJECT** is always at the bottom right.

There is one exception. **LIGHTS** is at the bottom left on the **NAV** page. On the **UTIL** page, it is at the top.

### A short rest

The [page about one ore](#the-details-of-one-ore) has no buttons that send anything to the game. When you leave it, every button that does so rests for half a second. This way, a press that was meant for the list does not fire a mining module.

It does not matter how you leave the page. Buttons also rest when the design changes, or when a page changes by itself. Buttons that only change the page do not rest. If you press a resting button, let go and press it again.

### Long presses

These buttons need a hold of a second and a half:

- **SELF DEST** on the **SHIP** page
- **EJECT** on the **SHIP** page and the **WPN** page
- **SHIP SEAT** on the **NAV** page
- **S-J** on the **UTIL** page
- **EXIT** on the first page

The hold is there for your safety. The game acts at once when it gets one of the commands. It does not ask you again.

Hold these buttons by themselves. If you press any other button on the same MFD, the hold ends, and nothing is sent. The same goes if the MFD is unplugged during a hold.

The four power buttons on the **SHIP** page need a hold of one second to turn something off. When a system is off already, one press turns it on. Other buttons do not end this hold. To stop it, let go.

When the hold is over, the screen shows what happened.

- **STAND BY** means that the app is waiting for the game to answer.
- **REL** and **COMMAND SENT** mean that the game took the command.
- **NOT SENT** and **NO CONNECTION** mean that the app is not connected to the game.
- **NOT SENT** and **TOO SOON** mean that you sent the same command a moment ago.
- **NOT SENT** and **GAME REFUSED** mean that the game said no. Check your passphrase, and check that **Game Telemetry Actions** is on.
- **NO ANSWER** means that the game did not reply. The command may still have worked.

**COMMAND SENT** does not promise that your ship did it. Check your ship to be sure.

### Buttons that repeat

The two arrowheads for the speed limiter keep working while you hold them. A quick press makes a small change. A long press keeps going for up to ten seconds.

### When there is no connection

If the app is not connected to the game, your presses are dropped. They are not saved for later. This way, nothing surprising happens when the game comes back.

The [vJoy buttons](#binds-the-vjoy-page) do not use this connection. They work even when it is down.

## How labels behave

Most labels follow your ship. If you turn on your lights with the keyboard, the **LIGHTS** label changes too.

- **Highlighted** means on, or picked.
- **A second line** is the current setting.
- **MOVE** means that something is moving, such as the landing gear.
- **An empty spot** means that there is nothing to press right now. Your ship may not have that part.

Sometimes the game does not report a setting. Then the label shows only the name, with no highlight. The button still works, and it flips the setting.

If the app gets no new data for five seconds, it stops showing the old data. The middle of the page says **NO DATA**. This is better than showing you something that is no longer true.

## Colors

There are six color sets. **DAY** goes to the next one, and **NIGHT** goes to the one before. Each MFD has its own setting.

The sets are named after their main color. They are white, yellow, orange, red, blue, and green. White is the first.

Each set has four colors.

- The **main color** is for normal text.
- The **second color** marks the letter **M** on prices in the millions.
- The **small warning color** is yellow. In the yellow set, it is orange.
- The **serious warning color** is red. In the red set, it is orange.

The gauges use the two warning colors too.

Blue and green never mean a warning. A serious warning also has a filled box, so you can tell it apart in any set. If the warning flashes, the fill comes and goes.

## Warnings

Five warnings can show just above the bottom row. They work on every page after the start screen. Each one has its own place, so it never moves.

<p align="center">
  <img src="images/warnings.png" width="49%" alt="The navigation page with five warnings above the bottom row. PROX and FUEL have thin yellow boxes. MISL, HIT, and SHLD have filled red boxes.">
</p>

In this picture, all five are lit. You are about four seconds from a crash. A missile has locked on, a ship is firing at you, and your shields are down. Your fuel is low too.

- **PROX** is yellow when you are about four seconds from a crash. It is red when you have about two seconds.
- **MISL** is yellow while a missile tries to lock on to you. It is red once the missile has locked on. It flashes red when the missile is flying at you.
- **HIT** means that a ship is firing at you. It always flashes red, and it can light up even if the shots miss.
- **SHLD** is red when all your shields are down. It flashes red when a shield generator is too hot. It flashes yellow when a generator is misfiring.
- **FUEL** is yellow when your hydrogen fuel or your quantum fuel is at 30 percent or less. It flashes red at 15 percent or less. If both are low, the lower one decides the color.

Here is how they work.

- They appear as soon as the game reports them.
- **FUEL** is the only one that the app works out by itself. It uses the same limits as the **H2** and **QF** gauges on the **NAV** page. It stays on while your fuel is low.
- **HIT** stays lit for at least one second, so that you do not miss it.
- A thin box is a small warning, and a filled box is a serious one. They are yellow and red in most [color sets](#colors).

**SHLD** does not show here when it is a steady yellow. That means that one generator has stopped working, and you can see it on the [SHIP page](#the-warning-lights).

Take flashing yellow seriously. The game shows it when a generator misfires, even if all your shields are down. Open the **SHIP** page or the **WPN** page to see how strong your shields are.

A damaged hull and low health do not show here. You only see them on the gauges of the **WPN**, **SHIP**, and **PLYR** pages.

These lights depend on data from the game. If there is no data, there is no warning. This can happen when the game is not connected. It may also happen when you control a turret from another seat. Please do not rely on the lights alone.

## NAV, the navigation page

<p align="center">
  <img src="images/nav.png" width="49%" alt="The navigation page, with the drive warm and still getting a fix on the target">
</p>

### Buttons on the left

- **GEAR** raises or lowers the landing gear. It shows **UP**, **DN**, or **MOVE**.
- **WING** moves the wings, on ships that can change shape. The game does not report where the wings are, so the label never changes.
- **VTOL** turns vertical thrust on or off, on ships that have it.
- **JUMP** asks to enter a jump point. It needs vJoy.
- **LIGHTS** turns the ship lights on or off.

### Buttons along the top

- **MAP** opens the star map.
- **QD** is your quantum drive. Each press takes the next step of a trip. See [quantum travel](#quantum-travel) below.
- **MODE** opens the [seat modes](#mode-the-seat-modes). The second line shows your current mode.
- **MSTR** changes the master mode. **SCM** is for normal flight and fighting. **NAV** is for travel. You may also see **STLTH** for stealth, or **SMP**. From those two, a press takes you to **SCM**.
- **CNTL** opens the [flight settings](#cntl-the-flight-settings).

### Buttons on the right

- **RDY** gets the ship ready to fly.
- **ATC** calls air traffic control.
- **DOCK REQ** asks for permission to dock. Press it again to cancel.
- **LOAD AREA** asks for a cargo loading area.
- **SHIP SEAT** gets you out of the seat. It needs a [long press](#long-presses). It works in flight too, so take care.

### The middle of the page

The page has three parts. Each part always stays in the same place.

**The gauges at the top**

- **H2** is your hydrogen fuel.
- **QF** is your quantum fuel. It only shows on ships with a quantum fuel tank.
- **BOOST** is your boost reserve. It turns yellow and says **LOW** when it is about to run out.

The number on a gauge is a percentage. The needle points straight up at zero. It turns clockwise, and it points left at 100. The small marks around the gauge are at 25, 50, 75, and 100.

The two fuel gauges also have colored marks, in place of the one at 25. When your fuel is down to the yellow mark at 30, the gauge turns yellow and says **LOW**. At the red mark at 15, it turns red and its name has a filled box. Low fuel also turns on the **FUEL** [warning](#warnings) on every page. The game does not say how much fuel is low. We picked these numbers ourselves.

**The compass in the middle**

The compass turns as your ship turns. The small triangle at the top does not move. It points at the way you are heading. The number in the middle is the same heading, from 0 to 359 degrees. North is 0, east is 90, south is 180, and west is 270.

We do not know what the game uses as north when you are far from a planet.

More figures sit around the compass. Each one has its own corner.

- **SPD** is your speed in meters per second. A very high speed shows in **KM/S**, or in **MM/S**. **MM** is one thousand kilometers.
- **ALT** is your height above sea level. It only shows near a planet.
- **VS** is how fast you climb. A minus sign means that you are going down.
- **RALT** is your height above the ground. It only shows when the ground is in range.

**Quantum travel at the bottom**

This part changes as you go.

- **SPOOL** and **CAL** are two more gauges. They show while the drive gets ready, and they stay full until you go. Each one is yellow until it reaches 100. This is not a warning. It means that the drive is not ready yet. **SPOOL** is how warm the drive is. **CAL** is how close it is to a fix on the target.
- **TO** is where you are going. It shows once your ship starts to line up.
- **ETA** is how much time is left. It only shows while you are traveling.
- **DIST** is how far you still have to go. It only shows while you are traveling. **GM** is one million kilometers. **MM** is one thousand kilometers.

**ETA** is in minutes and seconds. On a very long trip, it starts with the hours.

### Quantum travel

The second line of **QD** tells you what the drive is doing. It also decides what a press does.

1. **OFF** means that the drive is off. A press sends the command to go, but we do not expect it to help.
2. **STBY** means that the drive is waiting. A press puts your ship in **NAV** mode.
3. **SPOOL** means that the drive is warming up. A press turns on quantum mode.
4. **SPLD** means that the drive is warm. A press turns on quantum mode here too. Then pick a place to go, and point your ship at it.
5. **CAL** means that the drive is getting a fix on your target. Wait for the next step.
6. **RDY** means that you can go. Press **QD** once.
7. **ALGN** means that your ship is lining up. A press now cancels the trip.
8. **TRVL** means that you are traveling. A press now stops the trip.
9. **COOL** means that the drive is cooling down. A press takes you back to flight mode.

You can also take the steps by hand. **MSTR** changes the master mode, and **MODE** has a button for quantum mode.

Here are a few more things to know.

- One press takes one step. If the label does not change, the game did not do it. You can press again.
- **COOL** does not last long. If you miss it, press **MODE**, and then press **FLT**.
- In a turret, **QD** does not turn on quantum mode. It sends the command to go instead. It does the same when the game does not report your mode.
- We have not tested in the live game if you need quantum mode for every trip. If the drive gets to **RDY** without it, you can just go.

<p align="center">
  <img src="images/nav-aligning.png" width="49%" alt="The navigation page while the ship lines up, with TO HURSTON below the compass">
</p>

If your ship has no quantum drive, there is no **QD** label.

**QD** and **JUMP** are not the same. **QD** is for quantum travel inside a star system. **JUMP** is for a jump point that leads to another system.

## CNTL, the flight settings

Press **CNTL** on the **NAV** page to get here. Press it again to go back.

<p align="center">
  <img src="images/flight-settings.png" width="49%" alt="The flight settings page, with several settings highlighted and the G meter in the middle">
</p>

Highlighted means that you have turned the setting on. Your ship may still hold a setting back for a moment. The label stays highlighted when that happens.

### Buttons on the left

These change how your ship answers to you.

- **CPLD** is coupled flight. Turn it off to drift.
- **STAB** is stability assist. It keeps your speeds steady for safer flight. Your ship can do more with it off, but it is less safe.
- **CMD** is what the game calls command behavior. In the air, it moves the control surfaces for you to keep the ship steady.
- **ESP** makes it easier to aim at a target.
- **LT AMP** is light amplification. It helps you see in the dark.

### Buttons along the top

These are about the forces on your ship.

- **G COMP** uses your thrusters to push back against gravity.
- **WIND** uses your thrusters to push back against the wind.
- **G SAFE** limits turns that could make you pass out.
- **G RST** clears the highest G reading.

### Buttons on the right

These are about your speed.

- **SPD LIM** turns the speed limiter on or off.
- The **up arrowhead** raises the speed limit while you hold it.
- The **down arrowhead** lowers the speed limit while you hold it. The game does not tell us what the limit is, so the page cannot show it.
- **CRUIS** is cruise mode. It keeps your speed, so you do not have to hold the throttle.
- **PROX** is proximity assist. It slows your ship down when you are about to hit something.

### The middle of the page

**G** is the force you feel now. **G PEAK** is the highest since the last reset. **SPD** is your speed.

## MODE, the seat modes

Press **MODE** on the **NAV**, **WPN**, or **UTIL** page to get here. Press it again to go back.

<p align="center">
  <img src="images/modes.png" width="49%" alt="The mode page, with FLT highlighted on the left">
</p>

Your current mode is highlighted. When you pick a mode, the app sends it to the game. Then it goes back to the page you came from.

- **FLT** is normal flight.
- **GUNS** is for fighting.
- **SCAN** is for scanning.
- **MINE** is for mining.
- **SALV** is for salvage.
- **QT** is for quantum travel.
- **RFUEL** is for refueling other ships.
- **TRRT 1**, **TRRT 2**, and **TRRT 3** put you in control of a remote turret. Your ship may have fewer than three.

Your ship only accepts the modes it can use.

The **MODE** label on those pages has a few more words. **TRRT** is a turret, and **MSL** is missiles. **NONE** means that no mode is on.

There is no button for missile mode, because the game does not let apps turn it on.

## WPN, the weapons page

<p align="center">
  <img src="images/weapons.png" width="49%" alt="The weapons page, with two gauges, a radar light, and two of three guns highlighted">
</p>

### Buttons on the left

- The **up and down arrows** next to **TGT ALL** go through all targets, forward or back. They need vJoy.
- **TGT RST** starts again from the first target. It needs vJoy.
- **PIP** changes the aiming marks. See [below](#the-aiming-marks).
- **PREC** turns the precision lines on or off.

### Buttons along the top

- **GMBL** is for gimbals. **FREE** lets your guns turn. **FIX** locks them straight ahead.
- **STGR** is staggered fire. When it is on, your guns take turns.
- **MODE** and **MSTR** work the same as on the [NAV page](#nav-the-navigation-page). Press **MODE**, and then **GUNS**, to get ready for a fight.
- **HAIL** calls the ship you have targeted.

### Buttons on the right

- **WPN MAX**, **ENG MAX**, and **SHLD MAX** send more power to one system.
- **PWR RST** goes back to an even split.

All four need vJoy. The game does not tell the app how the power is split. That is why these labels never change.

### The button at the bottom right

**EJECT** throws you out of the ship. It needs a [long press](#long-presses).

### The aiming marks

**PIP** holds two settings at once, so it has four positions. Each press goes to the next one.

1. **LEAD GRP**
2. **LEAD EACH**
3. **LAG EACH**
4. **LAG GRP**

Here is what the words mean.

- **LEAD** shows where to aim. **LAG** shows where your shots will go.
- **GRP** gives one mark for the whole weapon group. **EACH** gives every gun its own mark.

The game's own notes do not agree about **GRP** and **EACH**. If they look swapped on your screen, please tell us.

### The middle of the page

**The gauges at the top**

- **SHLD** is the strength of all your shields together. The game works out this number. One weak side can hide behind a good total, so look at the [SHIP page](#ship-the-ship-page) to see each side. This gauge does not show if your ship has no shields.
- **HULL** is the state of your hull.

They change color in the same way as the gauges on the [SHIP page](#ship-the-ship-page).

**The line below the gauges**

- **DECOY** and **NOISE** are your countermeasures. The number is how many are left. If one is missing, your ship does not carry that kind.
- **RADR** lights up when someone targets you. Yellow means that they are not hostile. Red means that they are.

**The guns**

The first line is the name of your weapon group. Below it is a list of your guns.

- A **highlighted** gun is in your current group.
- **RDY** means that the gun can fire.
- **OFF** means that the gun has no power.
- **No word** means that the gun has power but cannot fire yet.

The list has room for ten guns. If your ship has more, you see nine. The last line then tells you how many are left out.

## SHIP, the ship page

<p align="center">
  <img src="images/ship.png" width="49%" alt="The ship page, with four shield gauges around a hull gauge, and six warning lights below">
</p>

### Buttons on the left

- **DOOR** opens or closes all the doors. It says **OPEN** if any door is open.
- **LOCKS** locks or unlocks all the doors. It shows **LKD** or **UNLK**.
- **SELF DEST** starts the self destruct. It needs a [long press](#long-presses). A second long press may stop the countdown. We have not tested this, so do not count on it.

Some players say that locking does not always work in the game. The label shows what the game reports. If it still says **UNLK**, your doors are not locked.

### Buttons on the right

- **WPN PWR** is the power for your weapons.
- **ENG PWR** is the power for your engines.
- **SHLD PWR** is the power for your shields.
- **ALL PWR** is the power for the whole ship.

A quick press turns the power on. A hold of one second turns it off.

<p align="center">
  <img src="images/power-off.png" width="49%" alt="A bar filling up while the shield power button is held, with the words shield power off">
</p>

There is a reason for the hold. On the **WPN** page, these places have the **MAX** buttons. If you press the wrong page in a fight, you do not turn anything off. But a hold of a full second does turn it off here, so watch for the bar.

A label is highlighted while that system has power. **ALL PWR** is only highlighted when every power group is on. Some ships do not have all the groups, so it may never light up on them. The button still works.

If your ship does not have one of these systems, its place is empty.

### The button at the bottom right

**EJECT** throws you out of the ship. It needs a [long press](#long-presses).

### The gauges

You see a round gauge for your hull and one for each shield side. They read the same way as the [gauges on the NAV page](#nav-the-navigation-page).

The layout depends on your ship.

- With four shield sides, **FRONT**, **BACK**, **LEFT**, and **RIGHT** sit around the hull.
- With two sides, **FRONT** is above the hull and **BACK** is below it.
- With one shield, **SHIELD** is next to the hull.
- With no shields, you only see the hull.

The colored marks show where a gauge changes color.

- The hull turns yellow at 50 and says **LOW**. At 25 it turns red, and its name has a filled box.
- A shield turns yellow at 25. At zero it turns red, and its name has a filled box.

The game does not tell us how much is low. We picked these numbers ourselves. The hull warns you early because it stays damaged until you repair it. Shields drop and recharge all through a fight, so they warn you later.

A shield only shows 100 percent when it is really full. It only shows 0 percent when it is really gone.

### The warning lights

The ship reports up to ten lights. Six of them are on the **SHIP** page, because they are about the ship's own systems. A light is left out if the game does not report it.

- **PWR** is power.
- **THR** is the thrusters.
- **WPN** is the weapons.
- **SHLD** is the shields.
- **COOL** is the cooling.
- **QDRV** is the quantum drive.

The other four are about what is around you.

- **RADR** tells you that someone is targeting you. It is on the [WPN page](#wpn-the-weapons-page).
- **PROX** tells you that you are about to crash into something.
- **HIT** tells you that a ship is firing at you.
- **MISL** tells you about missiles.

You only see the last three when they light up. They then show on every page. See [warnings](#warnings). The **FUEL** warning is not one of these lights. The app makes it from your fuel gauges.

<p align="center">
  <img src="images/faults.png" width="49%" alt="The ship page with several problems. PWR and COOL are yellow, THR is red, and QDRV is off. The gauge of the left shield is yellow.">
</p>

Each light has four states. This picture shows all of them.

- A **thin box** in the main color means that all is well.
- The word **OFF** and no box means that the system is turned off.
- A **thin yellow box** is a small problem.
- A **filled red box** is a serious problem.

A yellow or red light can also flash. This tells you more about the problem.

**What yellow means**

- **PWR** means that your ship does not make enough power.
- **THR** means that a thruster is not working well.
- **WPN** means that a weapon is not working well.
- **SHLD** means that a shield generator has stopped working.
- **COOL** means that a cooler is not working well.
- **QDRV** means that a quantum boost has failed.
- **RADR** means that someone who is not hostile is targeting you.
- **PROX** means that you will crash in about four seconds if you do not turn or slow down.
- **MISL** means that a missile is trying to lock on to you.

**HIT** is never yellow.

**What flashing yellow means**

A part is misfiring. You can see this on **PWR**, **THR**, **WPN**, and **SHLD**.

**What red means**

- **PWR** means that your ship cannot make any power.
- **THR** means that a thruster has stopped working.
- **WPN** means that a weapon has stopped working.
- **SHLD** means that all your shields are down.
- **COOL** means that a cooler has stopped working.
- **QDRV** means that the drive has failed. It can also turn red while the drive hands control back to your ship.
- **RADR** means that someone hostile is targeting you.
- **PROX** means that you will crash in about two seconds.
- **MISL** means that a missile has locked on to you.

**What flashing red means**

- **PWR**, **THR**, **WPN**, and **SHLD** mean that a part is too hot.
- **QDRV** means that the drive is falling apart.
- **HIT** means that a ship that targets you is firing. It can light up even if the shots miss.
- **MISL** means that a missile is flying at you.

**COOL**, **RADR**, and **PROX** never flash.

Here are a few more things to know.

- **RADR** does not tell you if your radar is broken.
- **PROX** depends on your speed. It stays quiet when you move very slowly, so do not use it to park.
- Do not ignore flashing yellow. It can hide a steady red light. This happens when one part misfires while another part of the same system has stopped working.

These meanings come from the game's own files. We have not tested each one in the live game.

## UTIL, the utility page

This page changes with your [seat mode](#mode-the-seat-modes).

- In **mining** mode, it shows mining tools.
- In **salvage** mode, it shows salvage tools.
- In **scanning** mode, it shows scanning tools.
- In other modes, it shows no tools.

To change the mode, press **MODE** and pick one. You come back to this page when you do. To put the tools away, press **MODE** and pick **FLT**.

In a turret, the page keeps the last tools you used. It does the same when it does not know your mode.

These buttons are almost always there.

- **MODE** opens the [seat modes](#mode-the-seat-modes). The second line shows your current mode.
- **LIGHTS** turns the ship lights on or off. It is at the top on this page, next to **PING**.
- **PING** sends out a radar ping.
- **S-J** drops your volatile cargo. The name comes from the F-16, where it is short for selective jettison. It needs a [long press](#long-presses). In salvage mode, another button takes its place. The game may only accept it while you are mining.

### Mining tools

<p align="center">
  <img src="images/mining.png" width="49%" alt="The utility page in mining mode, with mining tools on the left, a box about quantainium at the top, and a list of ores below it">
</p>

- **HEAD** switches the type of mining laser.
- **MOD1**, **MOD2**, and **MOD3** use your mining modules.
- **PERM MOD** uses the permanent module.

### Scanning tools

<p align="center">
  <img src="images/scanning.png" width="49%" alt="The utility page in scanning mode, with FOCUS and SCAN on the left">
</p>

- The **arrows** next to **FOCUS** make the scan wider or narrower.
- **SCAN** scans what you are looking at. One press holds the scan for five seconds. You do not need to keep the button down.

A scan cannot be stopped early. If you press **SCAN** again before it ends, nothing happens.

### Salvage tools

<p align="center">
  <img src="images/salvage.png" width="49%" alt="The utility page in salvage mode, with tools on every side">
</p>

What belongs to the left head is on the left. What belongs to the right head is on the right.

**Buttons on the left**

- **LEFT** picks the left salvage head.
- **L MOD** changes the module on the left head.
- The **arrows** next to **SPACE** change the space between the beams.
- **AIM** changes how the heads aim.

**Buttons along the top**

- **AXIS** changes the direction of the space between the beams.
- **HEAD MOD** changes the module on the head you are using.

**Buttons on the right**

- **RIGHT** picks the right salvage head.
- **R MOD** changes the module on the right head.
- **FRACT** picks the tool that breaks up the hull.
- **DSNTG** picks the tool that takes in the pieces.
- **STRUC MOD** changes the module for structural salvage.

**The button at the bottom right**

- **ALL HEADS** uses all the heads together.

### Ore prices and refineries

The middle of the page lists refined ores and the best place to sell each one. You will not see it in salvage mode, because the tools need the room.

The box at the top tells you more about the highlighted line.

- The large number is the best price, for one SCU.
- **SELL** is the place that pays it.
- **REFINE** is the refinery that gets the most out of this ore. The number on the right is its bonus.

**About the bonus**

Each refinery is better with some ores than with others. The bonus tells you how much. At **+6**, you get a little more than usual. At **-2**, you get a little less, and the number is yellow. At **0**, there is no difference.

- **3 AT +7** means that three refineries share the best bonus. The box names the one in the system where the ore sells best, if there is one.
- **NOT KNOWN** means that UEX has no bonus for this ore, at any refinery.
- **NO DATA** means that the app has not received the refineries yet. It keeps trying by itself. The prices still work.

The number is only about the refinery. The refining method you pick in the game matters too, and so do the cost and the time. The app does not know about those.

**The buttons for the list**

- **ORES** hides the list or shows it again. It is highlighted while the list shows. Each MFD has its own setting.
- **NORM** opens the [details of one ore](#the-details-of-one-ore). It is only there while the list shows.
- The **arrows** next to **LINE** move the highlighted line.
- **GAIN** turns the page. Down goes forward, and up goes back.
- The letter before the price is the star system. **S** is Stanton, **P** is Pyro, and **N** is Nyx.

The choices you make on the **TRDE** page do not change this list. It always covers every system.

### The details of one ore

Press **NORM** to see every place for the highlighted ore. The label changes to **EXP**.

<p align="center">
  <img src="images/ore-details.png" width="49%" alt="The details for bexalite, with places to sell it in the upper list, and refineries in the lower list. The refinery with -2 is yellow">
</p>

There are two lists on this page. Each one has its own highlighted line.

- **SELL AT** lists the places that buy the ore. The best price is at the top.
- **REFINE AT** lists the refineries. The best bonus is at the top. Refineries with a dash are at the end. UEX does not know their bonus for this ore.

The numbers next to the titles tell you where you are. **SELL AT 1/7** means that you are on the first of seven places.

- The **arrows** next to **SELL** move the line in the upper list.
- The **arrows** next to **REFINE** move the line in the lower list.
- **GAIN** goes to another ore. Down goes to the next one, and up goes back. Both lines start at the best place again.
- **EXP** takes you back to the list of ores.

The box at the top follows both lines. The price and **SELL** belong to the upper list, and **REFINE** belongs to the lower one. So you can put any two places next to each other.

If there is only one place in a list, its arrows are gone. If no bonus is known, the places to sell get more room.

This page has no mining tools, and no **S-J**. Go back to the list to use them. They [rest for half a second](#a-short-rest) after you leave.

A few more things are good to know.

- If you change the seat mode in the game, the page stays open.
- If you go to another page, **UTIL** brings you back to the list of ores.
- When new prices arrive, your lines stay on the same places. If you have not moved a line, it stays on the best place.
- If UEX no longer lists the ore, the page shows the nearest one in the list.

## PLYR, the player page

<p align="center">
  <img src="images/player.png" width="49%" alt="The player page, with round gauges for health, oxygen, food, and water, and location and contract details below them">
</p>

### Buttons on the left

- **HELMET** puts your helmet on or takes it off.
- **VISOR WIPE** wipes your visor clean.
- **GUN MODE** changes how your gun fires, such as single shots or full auto. It needs vJoy.
- **LIGHT** turns your flashlight on or off.

### Buttons along the top

- **MAP** opens the star map.
- **MOBI GLAS** opens your mobiGlas.
- **INV** opens your inventory.
- **RESPAWN** is for when you are down. It needs vJoy.

### Buttons on the right

- **HEAD TRACK** turns head tracking on or off.
- **HEAD RST** centers your head tracker.
- **PIT** opens the personal inner thought wheel. It needs vJoy.
- **PLAY SEAT** gets you up from a seat. It needs vJoy.

The game does not report what these buttons do, so their labels never change.

### The middle of the page

**The gauges at the top**

- **HEALTH** is your health.
- **O2** is the oxygen in your blood. It is not how much is left in your suit. The game does not send us that.
- **FOOD** and **WATER** show how well you have eaten and drunk. They go down over time.

They read the same way as the [gauges on the NAV page](#nav-the-navigation-page). For all four, 100 is good. The colored marks show where a gauge changes color.

- **HEALTH** and **O2** turn yellow at 50 and red at 25.
- **FOOD** and **WATER** turn yellow at 25 and red at 10. They drop slowly, so they warn you later.

A low gauge says **LOW**. When it is red, its name also has a filled box. The game does not tell us how much is low, so we picked these numbers.

**The lines below the gauges**

- **AIR** says **SAFE** if you can breathe without a helmet. It says **UNSAFE** if you cannot.
- **CRIME** is your crime level.
- **LAW** is who makes the rules where you are. **NONE** means that nobody does. **UNKNOWN** means that the game did not give a name.
- **ARMISTICE** says **YES** if weapons are not allowed here.

If you are tracking a contract, its name comes next. **TIME** shows how long you have left, if there is a limit. It is in minutes and seconds. From one hour up, it starts with the hours.

## TRDE, the commodity page

<p align="center">
  <img src="images/prices.png" width="49%" alt="The commodity page. The box at the top is about stileron. The list is below it, and two filters show below the list">
</p>

### Reading the list

Each line is one kind of cargo, at the best place for it. The box at the top is about the highlighted line. It has the name, the price for one SCU, and the full name of the place.

- **COMMODITY** is the cargo.
- **TERMINAL** is the shop. The letter after it is the star system.
- **DMND** is how much the shop still wants, in SCU. You see this when you are selling.
- **STOCK** is how much the shop has left, in SCU. You see this when you are buying.
- **PRICE** is for one SCU. A colored **M** means millions.

A dash means that UEX does not know the amount. This is common for **DMND**. A yellow number means that the shop has almost no stock left, or wants almost no more.

The highest price is always at the top. When you are buying, this means that the most expensive cargo comes first.

Shops that cannot trade right now are left out. For example, a shop that is sold out does not show up when you want to buy.

### Buttons on this page

- **BEST** picks between **SELL** and **BUY**.
- **SYS** picks a star system. The choices are **ALL**, **STANTON**, **PYRO**, and **NYX**.
- **NORM** and **EXP** switch between the list and the details.
- **PLNT** opens the [planets](#choosing-planets).
- **CNTL** opens the [filters](#choosing-kinds-of-cargo).
- **SCU** picks a box size. The sizes go from 32 down to 1. **ANY** covers them all.
- The **arrows** next to **LINE** move the highlighted line.
- **RST** clears every choice, sets **BEST** back to **SELL**, and closes the details. It clears your planets in every system too.
- **GAIN** on the MFD turns the page. Down goes forward, and up goes back.

**RST** is also on the filter page and the planet page. There, it clears your choices, and you stay on the same page. It clears the star system too, so pick one again before you choose planets.

### The details

Press **NORM** to see more about the highlighted item. The label changes to **EXP**.

<p align="center">
  <img src="images/price-details.png" width="49%" alt="The details for beryl, with a margin of 299 in the box at the top, four places to sell, and three places to buy">
</p>

The top half shows the best places to sell. The bottom half shows the best places to buy. Each half has room for five. If there are more, the title tells you how many.

The large number in the box is the **MARGIN**. It is the best selling price minus the best buying price, for one SCU. If you would lose money, the box says **LOSS**, and the number has a minus sign. Below the name, you see what kind of cargo it is.

Many things can only be sold, or only be bought. Then there is no margin, and the box shows a price instead.

- **SELL** comes with the best price you can get, and the place that pays it.
- **BUY** comes with the lowest price you can pay, and the place that has it.
- **NOT TRADED** means that nobody buys it and nobody sells it. If you have picked a system, planets, or a box size, this is only about those.

The margin follows your choices. If you pick one system, it only compares places in that system. It does not look at how much stock there is. It also does not look at how far you have to fly.

The **arrows** and **GAIN** move to another item. You can also change **SYS**, **PLNT**, or **SCU** here. The page stays on the same item, so this is a good way to compare places.

You may see **NOBODY BUYS IT** or **NOT FOR SALE**. If your own choices could be the reason, the message says so. One example is **NOT FOR SALE HERE IN 32 SCU**.

### Choosing kinds of cargo

Press **CNTL** to open the filters. Press it again to go back.

<p align="center">
  <img src="images/price-filters.png" width="49%" alt="The filter page, set to minerals only and no raw cargo">
</p>

Each filter has three settings. Press the button to go through them.

- **ANY** means that it does not matter.
- **ONLY** shows just this kind.
- **OMIT** hides this kind.

There are six filters.

- **MINERAL** is for ores and other minerals.
- **REFINED** is for cargo that has been refined.
- **RAW** is for cargo that has not been refined.
- **HARVEST** is for things you can gather.
- **ILLEGAL** is for cargo that is against the law.
- **BUYABLE** is for cargo that shops also sell. It only shows when **BEST** is set to **SELL**.

The middle of the page shows how many kinds of cargo are left, and the first six. This way, you can see what your choices do.

If you set two filters to **ONLY**, the cargo must match both. **REFINED** and **RAW** can never match together, so that pair gives you **NO MATCHES**.

Back on the list, a line at the bottom shows your filters. A plus sign means **ONLY**. A minus sign means **OMIT**. If the line gets too long, it only shows a count, such as **4 FILTERS**.

### Choosing planets

First pick a star system with **SYS**. Then press **PLNT**. Press it again to go back.

<p align="center">
  <img src="images/price-planets.png" width="49%" alt="The planet page for Pyro, with Bloom and Terminus left out">
</p>

Planets use the same three settings as the filters. If any planet is set to **ONLY**, the list shows just those planets. If none are, it shows all but the ones set to **OMIT**.

The **PLNT** label sums this up.

- **ALL** means every planet.
- A **name** means just that planet.
- A **number** means that many planets.
- A **minus sign** means all but those.

The app remembers your planets for each star system. They come back when you go back to that system.

UEX does not link every shop to a planet. Some space stations and gateways have none. If you set a planet to **ONLY**, those shops are left out.

### Using two MFDs

Each MFD has its own choices. You can look up where to buy on one screen, and where to sell on the other.

## BINDS, the vJoy page

Most buttons talk to the game directly. The game does not offer this for twelve controls. For those, the app presses a button on a virtual joystick. You choose what each one does in the game's keybinding menu.

<p align="center">
  <img src="images/binds.png" width="49%" alt="The binds page, with a number and a name for each vJoy button">
</p>

The [README](../README.md#6-set-up-the-vjoy-buttons) explains how to set them up. This list tells you what each one is for. It also gives the game's own key, which can help you find the right control. These were the keys when this guide was written.

**Power**

- **49 ENG MAX** gives more power to the engines. The game's key is F6, held down.
- **52 SHLD MAX** gives more power to the shields. The game's key is F7, held down.
- **55 WPN MAX** gives more power to the weapons. The game's key is F5, held down.
- **57 PWR RST** goes back to an even split. The game's key is F8.

**Flying**

- **96 JUMP** asks to enter a jump point. The game calls it Request Jump. It uses the left mouse button.

**Targets**

- **86 TGT +** goes to the next target. The game's key is 7.
- **87 TGT -** goes to the target before. The game has no key for it.
- **88 TGT RST** starts again from the first target.

**On foot**

- **75 RESPAWN** brings you back after you die. The game's key is F.
- **76 PLAY SEAT** gets you up from a seat.
- **82 PIT** opens the personal inner thought wheel. The game's key is F, with the left Alt key.
- **95 GUN MODE** changes how your gun fires. The game's key is B.

The buttons on this page are real. When you press one, the game reacts. Take care with **RESPAWN**.

A vJoy button stays pressed for as long as you hold it. If the game wants a long press, hold the button.

The app uses vJoy device number 1. It connects when it starts. If you install vJoy later, restart the app. If another program is using the device, close that program. Then restart the app.

## The connection to the game

The app connects to the game on your own computer. It uses the address `127.0.0.1` and port `2942`. These are the game's own defaults.

You can start the app and the game in any order. If the connection drops, the app tries again by itself.

### The passphrase

You set the passphrase in the [settings](../README.md#4-add-your-keys).

The app checks for a new one every two seconds. If you make a new passphrase in the game, paste it into the settings and save. You do not need to restart.

### If the buttons do nothing

The page may show live data while the buttons do nothing. In that case, check that **Game Telemetry Actions** is set to **Yes** in the game options.

## The connection to UEX

The app gets its prices from UEX, and the bonus of each refinery too. Without a key, it does not contact UEX at all.

### The key

You set the key in the [settings](../README.md#4-add-your-keys).

The app checks for a new one every ten seconds. If your key was missing or wrong, the prices then load by themselves. If UEX has asked the app to wait, it waits first. If your prices are up to date, the app first uses a new key at the next update.

### How often prices update

- Prices update every half hour.
- The list of goods updates every hour.
- The list of shops updates every twelve hours.
- The list of refineries updates once a day.

The app also asks for each list once when it starts.

The app keeps the old prices until it gets new ones. The line at the bottom says how long ago they were **FETCHED**. This is when the app got them. It is not when a player last saw the price in the game.

If an update fails, the app tries again after one minute. If it keeps failing, it waits longer each time, up to half an hour. UEX can also ask the app to wait longer than that.

Players report the figures for the refineries, just like the prices. If those figures fail to load, the prices still work.

### Messages about prices

- **LOADING** means that the first prices are on their way.
- **NO MATCHES** means that nothing fits your choices. Press **RST** to clear them.
- **SELECT A SYSTEM** means that you need to pick a star system first. Then you can pick planets.
- **NO UEX KEY** means that the app cannot find your key.
- **KEY REJECTED** means that UEX did not accept your key.
- **NO CONNECTION** means that the app cannot reach UEX. Check your internet connection.
- **RATE LIMITED** means that UEX asked the app to slow down. Just wait.
- **UEX BLOCKED** means that the site's protection turned the app away. Wait and see if it clears up.
- **UEX ERROR** means that something went wrong at UEX. Just wait.
- **AGE UNKNOWN** means that your computer's clock was set back.

If the app already has prices, it shows them along with the message.

## The settings file

Right-click the icon next to the clock and pick **Open settings folder**. The file is called `settings.json`. These are the places for it:

- On Windows, `%APPDATA%\game-mfd\settings.json`
- On Linux, `~/.config/game-mfd/settings.json`

This is what is in it:

```json
{
  "version": 1,
  "uex": { "key": "your UEX key" },
  "star_citizen": { "telemetry_passphrase": "your passphrase" }
}
```

You can change it by hand while the app is running. If you make a mistake, the app goes on with the last keys that it could read, and the [log](#the-log) says what is wrong. If you then save in the settings window, the app makes a new file and keeps the broken one as `settings.json.bad`.

The keys are not encrypted. Anyone who can read your files can read them.

**Quit** in the menu of the icon closes the app. It lets go of all buttons first.

### The log

The app has no terminal window. It writes its messages to `game-mfd.log`, in the same folder as `settings.json`. Each start makes a new file. The one before is kept as `game-mfd.old.log`.

To have the messages somewhere else, start the app from a terminal and send them to a file of your choice:

```sh
cmd /c "target\release\game-mfd.exe 2> my.log"
```

On Linux, and if you build the app without `--release`, the messages go to the terminal.

## Known limits

Some things are not possible yet, because the game does not share them.

- The app cannot show how many missiles you have.
- It cannot show your target or your cargo.
- It cannot show how your power is split.
- It cannot show what is inside a rock.
- It cannot turn on missile mode or land for you.

Some things have not been tested in the live game yet.

- We do not know if five seconds is the right time for **SCAN**.
- We do not know if a quick press is enough for **PING**.
- We do not know if you need quantum mode for every quantum trip.
- We do not know if the speed limiter arrowheads work on every ship.

The app remembers which design you use. It keeps that in a file called `design.txt`. Your keys are in the [settings file](#the-settings-file). It does not save anything else. Your pages, colors, and price choices start fresh each time.

If you find something that is wrong in this guide, please tell us. The app and the game both change often.
