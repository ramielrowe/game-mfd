# Windows test

This is a list of things to try with the app after a big change. It needs a real PC with real MFDs. It takes about an hour, and you can do it in one sitting.

Most of it is only looking and pressing buttons. The game comes last. You can stop at any time and go back to the version that you had.

## What we know already

The program has run on a Windows PC at GitHub. That one has no MFDs, no vJoy, and no game, so it used pretend ones. These things worked there:

- Two windows open in the right place, and the pictures in them are right.
- Another window keeps the focus while they open.
- A window hides when its screen goes, and comes back with it.
- When the screens move, each page follows its own screen.
- A window that was minimized when its screen went comes back too.
- **Ctrl+C** ends the program. A hold that was going on sends nothing.
- Closing the terminal with the **X** also sends nothing of a hold that was not finished.
- A second program ends and says why.
- After a crash, the program starts again.

It has also been used on a PC with real MFDs and the live game. Everything that was tried there worked. That was normal use, and not this list step by step.

So this list is about the details. Those are real screens, real buttons, vJoy, and the game.

## 1. Get ready

Keep a version that works.

1. Build the one that you use today, if you have not done that yet.
2. Copy `target\release\game-mfd.exe` to `game-mfd-old.exe` in the project folder.

An old copy may not notice that another program is running. With two of them, **every press counts twice**. So always close one before you start another.

Now get the new version, and build it. Run this in the project folder:

```sh
cargo build --release --bin game-mfd
```

You can also use the `game-mfd.exe` that GitHub has built. Put it in the project folder, and use its name in the commands below. It also has the parts for the pretend MFDs, but they do nothing in normal use.

Plug in your MFDs. Leave the game closed for now.

## 2. Start it with a log

Open a terminal in the project folder, and run this:

```sh
cmd /c "set RUST_LOG=info,game_mfd=debug&& target\release\game-mfd.exe 2> new.log"
```

The messages now go to the file `new.log`. The terminal stays empty, and that is fine. Each start makes a new file, so copy it first if something went wrong.

- [ ] There is one window on each MFD.
- [ ] Each window fills its screen exactly. There is no line around the edge, and there are no round corners.
- [ ] Nothing flashes white when the windows open.
- [ ] The part above the square is black.
- [ ] The terminal still has the focus. If you type, the letters show up there.

Open `new.log` in an editor. Look for the lines that end with a place, such as `is at [-1536, 0]`. There is one for each MFD, and it begins with `\\?\DISPLAY#`. That is how Windows names the screen.

- [ ] Each MFD has a name like that, and the names are different.

## 3. Press everything

Match each screen to its buttons, as on any other day.

- [ ] Go through all pages of Classic.
- [ ] Try **DAY**, **NIGHT**, and **GAIN**.
- [ ] Try **SWAP** and the price lists.
- [ ] Change to Modern, and then to Futuristic. Go through their pages too.

Leave the program on a page that you like, and take a photo. Then close the program, start `game-mfd-old.exe`, and open the same page.

- [ ] The colors are the same, and the letters are just as sharp.

Close the old one, and start the new one again.

## 4. Get in its way

- [ ] Move another window over an MFD, and away again. The picture is whole.
- [ ] Press **Win+D** to show the desktop. Press it again. The MFDs are back.
- [ ] Is one of your MFDs set to a scale other than 100% in Windows? Its window still has the right size.

## 5. Take the screens away

Look at each step for about five seconds. The program needs a moment to notice.

Unplug only the cable for the picture here. If yours has one cable for everything, the buttons stop as well. Then look only at the windows, and restart the program at the end.

- [ ] Let the screens go to sleep, and wake them. The windows come back, each on its own MFD.
- [ ] Unplug the screen of the first MFD. Its window hides. Nothing pops up on your main monitor.
- [ ] Plug it in again. The window comes back.
- [ ] Unplug both screens. Plug in only the first one. It shows the page of the first MFD, and its buttons work on that page.
- [ ] Plug in the second one. It shows its own page.
- [ ] Change the resolution of your main monitor, and change it back. The windows end up on the MFDs, and do not stay on top of the main monitor.

Now look at `new.log` again.

- [ ] Each MFD still has the same name as at the start.

If you like, plug the screen into another socket of the PC. Windows may give it a new name then. If only this one was away, it still gets its page back. The program can only guess if both of them are new.

A few things are known already. The first two are about pages on the wrong MFD. A restart puts them right.

- If you swap the plugs of the two screens, their pages swap too.
- An MFD that was off at the start can get the page of one whose screen is away just then.

- After you unplug the USB cable of the buttons, they do nothing until you restart the program. The log says so.
- Otherwise, an MFD that was off at the start is not used until the next start.

## 6. Try vJoy

Open the vJoy monitor. Then open the **BINDS** page on an MFD.

- [ ] Hold one of its buttons. The light in the monitor goes on at once. It goes out when you let go.
- [ ] Hold it again, and unplug the USB cable of that MFD. The light goes out.

## 7. Close it in every way

Start the program again after each step. The log must say `vJoy: acquired device 1` each time.

- [ ] Hold **EXIT** on the first page in Classic or Modern, or **Close app** in Futuristic.
- [ ] Hold a vJoy button on one MFD, and hold **EXIT** on the other. The light in the vJoy monitor goes out.
- [ ] Click on an MFD and press **Alt+F4**. Only that window closes. Do the same with the last one, and the program ends.
- [ ] Press **Ctrl+C** in the terminal.
- [ ] Hold a vJoy button, and close the terminal with the **X** in its corner. The light in the vJoy monitor goes out.

For that last step, start the program in a terminal of its own. It worked at GitHub, but there was no vJoy there.

- [ ] None of these shows a message that the program has stopped working.

## 8. Try the icon and the settings

The icon is next to the clock. It may be behind the small arrow there.

- [ ] The icon is sharp, and its name is **game-mfd**.
- [ ] Double-click it. The settings open, and have your keys in them as dots. **Show** makes them readable.
- [ ] Move the window to a monitor with another scale. It has the right size there, and nothing is cut off.
- [ ] Press **Tab** to go through it, and **Esc** to close it.
- [ ] Right-click the icon, and pick **Open settings folder**. The folder opens, with `settings.json` in it.
- [ ] While the menu is open, the pages on the MFDs still change when you press a button.
- [ ] Open the Task Manager, find **Windows Explorer**, and restart it. The icon comes back.
- [ ] Hold a vJoy button, and pick **Quit** in the menu. The program ends, the icon goes, and the light in the vJoy monitor goes out.

## 9. Start two of them

Start the program without a log this time, so that you can read what it says:

```sh
target\release\game-mfd.exe
```

- [ ] Start it once more in a second terminal. It says that one is running already, and it ends.
- [ ] Close the first one, and start it again right away. It starts, and it does not complain.

There is one case that it does not notice. Windows can ask for the password of another account when you run a terminal as administrator. Programs in there belong to that other user, and each user can have one. So do not start one there while yours is running.

## 10. Fly

Start the game first. Go somewhere safe, and start the program with the log from step 2.

- [ ] The game keeps the focus. You can go on flying while the windows open.
- [ ] The gauges move, and the landing gear works.
- [ ] Start a hold, such as **self destruct**, and let go early. Nothing happens.
- [ ] Hold a power button on the **SHIP** page to the end. The system turns off. Press it quickly, and it turns on again.
- [ ] A vJoy button does what you have set up for it.
- [ ] Fly for a while. The buttons feel as quick as before.

Look for lines in `new.log` that say `The MFDs stood still`, and how often. A heavy game can hold up the windows for a moment. Until a new page is on the screen, the keys still belong to the page before. A few times are fine, for example while the game loads. If it happens again and again, keep the log and treat it as something that is wrong.

Open the Task Manager and find the program. Write down how much processor time, memory, and graphics it needs. Do the same with the old one on the same page.

- [ ] The new one does not need more than the old one.

## If something is wrong

1. Keep `new.log`, and write down what time it was.
2. Try it once more with `RUST_LOG=debug` in the command from step 2.
3. Write down which step it was, and what you saw instead.

The log has the names and serial numbers of your screens and panels. It never has your passphrase or your UEX key.

One thing can look like a fault. If the messages go to the terminal, do not select any text there. That stops the program until you press a key.

## Going back

Close the new version, and start `game-mfd-old.exe`. That is all. Nothing was installed. A version from before the settings window still reads your keys from `uexkeys.txt` and `sc_passphrase.txt`, so keep those files until you no longer need it.
