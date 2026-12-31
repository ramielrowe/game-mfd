//! What is tried, and what has to come of it.

use std::cell::Cell;
use std::error::Error;
use std::fs::{self, File};
use std::io::BufWriter;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf, absolute};
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

use game_mfd::canvas::paint;
use game_mfd::design::Designs;
use game_mfd::program::Program;

use crate::desktop::{self, Errand, HEIGHT, WIDTH, Window};

/// Both MFDs beside each other, and so far up that the square is in view of a small desktop.
const SCREENS: &str = "2@0,-256";
const PLACES: [[i32; 4]; 2] = [[0, -256, 768, 1024], [768, -256, 768, 1024]];

/// The bar of Windows is below this line of the desktop.
const VIEW: usize = 700;

/// The start screens until the second 4. Then NAV on the first MFD, which tells the game
/// something. Its screen goes, it changes to SHIP meanwhile, and its screen comes back. At
/// last its self destruct is held.
const PAGES: &str = "\
4 0 down 49
4.1 0 up 49
4.3 0 down 19
4.4 0 up 19
4.6 0 down 8
4.7 0 up 8
5 0 down 8
5.1 0 up 8
7 screen 0 off
9 0 down 23
9.1 0 up 23
13 screen 0 on
19 0 down 16
";

/// Both screens go. The first one comes back alone, where the second one was. Then it goes
/// once more, for a moment.
const SCREENS_MOVE: &str = "\
4 screen 0 off
4 screen 1 off
5 screen 0 at 768,0
8 screen 0 on
12 screen 0 off
15 screen 0 on
";

/// The self destruct is held as soon as it can be.
const HOLD: &str = "\
1 0 down 49
1.1 0 up 49
1.3 0 down 19
1.4 0 up 19
1.6 0 down 8
1.7 0 up 8
1.9 0 down 23
2 0 up 23
3 0 down 16
";
const DESTRUCT: &str = "v_self_destruct";

/// The settings for all tries.
const SETTINGS: &str =
    r#"{"version": 1, "star_citizen": {"telemetry_passphrase": "rehearsal"}, "more": true}"#;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn main() -> ExitCode {
    if let Some(done) = Errand::from_arguments() {
        return if done { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [program, mock, folder] = &args[..] else {
        eprintln!("try_windows <program> <mock_game> <new folder>");
        return ExitCode::from(2);
    };
    let tries = || -> Result<bool> {
        fs::create_dir(folder)?;
        let tries = Tries::new(absolute(program)?, absolute(mock)?, absolute(folder)?)?;
        tries.pages()?;
        tries.screens()?;
        tries.crash()?;
        tries.console()?;
        tries.tray()?;
        Ok(!tries.wrong.get())
    };
    match tries() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(err) => {
            println!("::error::{err}");
            ExitCode::FAILURE
        }
    }
}

/// A program that ends with this one, whatever happens.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The program with a rehearsal.
struct Rehearsal {
    app: Running,
    log: PathBuf,
    start: Instant,
}

impl Rehearsal {
    /// Waits until this second of the rehearsal.
    fn at(&self, second: f64) {
        let left = Duration::from_secs_f64(second).saturating_sub(self.start.elapsed());
        desktop::wait(left);
    }

    /// The exit code, once it has ended. `None` if it goes on for `seconds`.
    fn end(&mut self, seconds: u64) -> Result<Option<i32>> {
        let mut code = None;
        until(seconds, || {
            code = self.app.0.try_wait().ok().flatten();
            code.is_some()
        });
        Ok(code.map(|code| code.code().unwrap_or(-1)))
    }

    fn log(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }
}

/// Whether it is so within `seconds`.
fn until(seconds: u64, mut so: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        if so() {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        desktop::wait(Duration::from_millis(20));
    }
}

struct Tries {
    program: PathBuf,
    folder: PathBuf,
    /// The program looks for its files where it starts. Nothing from there is kept.
    place: PathBuf,
    /// What the mock game was told.
    told: PathBuf,
    _mock: Running,
    /// The window that has the focus, if Windows gives it.
    game: Option<Window>,
    wrong: Cell<bool>,
    /// Whether Ctrl+C could be pressed there.
    has_console: Cell<bool>,
}

impl Drop for Tries {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.place);
    }
}

impl Tries {
    fn new(program: PathBuf, mock: PathBuf, folder: PathBuf) -> Result<Self> {
        let place = std::env::temp_dir().join(format!("game-mfd-try-{}", std::process::id()));
        fs::create_dir_all(place.join("run"))?;
        // It is the one of the mock.
        fs::write(place.join("settings.json"), SETTINGS)?;
        let (told, log) = (folder.join("game.txt"), folder.join("game.log"));
        let mock = Command::new(mock)
            .stdin(Stdio::null())
            .stdout(File::create(&told)?)
            .stderr(File::create(&log)?)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        let mock = Running(mock);
        let listens = || fs::read_to_string(&log).is_ok_and(|log| log.contains("mock game is at"));
        if !until(10, listens) {
            return Err("the mock game doesn't start".into());
        }
        desktop::begin();
        desktop::clear();
        let tries = Self {
            program,
            folder,
            place,
            told,
            _mock: mock,
            game: Window::game(),
            wrong: Cell::new(false),
            has_console: Cell::new(true),
        };
        if tries.game.is_none() {
            tries.cannot("Windows gives no window the focus, so only ours are looked at");
        }
        Ok(tries)
    }

    /// Says whether something is as it has to be.
    fn check(&self, right: bool, what: &str) {
        if right {
            println!("ok: {what}");
        } else {
            println!("::error::WRONG: {what}");
            self.wrong.set(true);
        }
    }

    /// Something can't be tried here. That is no fault of the program.
    fn cannot(&self, what: &str) {
        println!("::warning::not tried: {what}");
    }

    /// Starts the program, and waits until its windows are there. Its console has no window
    /// that could take the focus.
    fn start(&self, name: &str, script: &str) -> Result<Rehearsal> {
        let log = File::create(self.folder.join(format!("{name}.log")))?;
        let mut command = Command::new(&self.program);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(log);
        command.creation_flags(CREATE_NO_WINDOW);
        self.start_with(name, script, &mut command)
    }

    /// The same with this command. It has to see to it that the log gets to its file.
    fn start_with(&self, name: &str, script: &str, command: &mut Command) -> Result<Rehearsal> {
        let panels = self.place.join(format!("{name}.txt"));
        fs::write(&panels, script)?;
        let log = self.folder.join(format!("{name}.log"));
        let app = command
            .current_dir(self.place.join("run"))
            .env("GAME_MFD_PANELS", &panels)
            .env("GAME_MFD_SCREENS", SCREENS)
            .env("GAME_MFD_SETTINGS", self.place.join("settings.json"))
            .env("NO_COLOR", "1")
            .spawn()?;
        let mut rehearsal = Rehearsal { app: Running(app), log, start: Instant::now() };
        let began = until(10, || rehearsal.log().contains("Rehearsal with"));
        rehearsal.start = Instant::now();
        let there = || windows().iter().flatten().filter(|window| window.is_visible()).count() == 2;
        if !began || !until(5, there) {
            return Err(format!("no windows in {name}:\n{}", rehearsal.log()).into());
        }
        Ok(rehearsal)
    }

    /// The window that had the focus must still have it.
    fn check_focus(&self, when: &str) {
        let front = Window::in_front();
        let ours = front.is_some_and(|front| windows().contains(&Some(front)));
        let kept = !ours && (self.game.is_none() || self.game == front);
        self.check(kept, &format!("the game has the focus {when}"));
        if !kept {
            println!("The focus is with {:?}", front.map(Window::title));
        }
    }

    /// Keeps a picture of the desktop.
    fn picture(&self, name: &str) -> Result<Option<Vec<[u8; 3]>>> {
        let Some(pixels) = desktop::picture() else {
            self.cannot(&format!("Windows gives no picture for {name}"));
            return Ok(None);
        };
        write(&self.folder.join(format!("{name}.png")), &pixels)?;
        Ok(Some(pixels))
    }

    /// Whether something was drawn on the parts of both MFDs that are in view.
    fn check_drawn(&self, name: &str, pixels: &[[u8; 3]]) {
        for (mfd, columns) in [("MFD1", 0..768), ("MFD2", 768..WIDTH)] {
            let part = part(pixels, columns);
            let drawn = part.iter().any(|pixel| *pixel != part[0]);
            self.check(drawn, &format!("{mfd} is more than one colour in {name}"));
        }
    }

    /// How often a hold was finished, as the game was told.
    fn destructs(&self) -> usize {
        let told = fs::read_to_string(&self.told).unwrap_or_default();
        told.lines().filter(|line| *line == DESTRUCT).count()
    }

    fn check_let_go(&self, app: &Rehearsal, how: &str) {
        let log = app.log();
        for thread in ["winwing-rehearsal-0", "sc-telemetry"] {
            let ended = log.contains(&format!("The thread {thread} has ended"));
            self.check(ended, &format!("{how} ends the thread {thread}"));
        }
    }

    /// Pages, screens that go, and Ctrl+C.
    fn pages(&self) -> Result<()> {
        let mut app = self.start("pages", PAGES)?;
        app.at(2.0);
        self.check(places() == PLACES.map(Some), "both windows are in their place");
        self.check_focus("after the windows have opened");
        let start = self.picture("start")?;
        if let Some(start) = &start {
            self.check_drawn("start", start);
            let differ = differences(&part(start, 0..768), &start_screen());
            println!("MFD1 differs from what the program draws in {differ} pixels");
            if differ > 0 {
                println!("::warning::the start screen isn't exactly what the program draws");
            }
        }

        app.at(6.0);
        let page = self.picture("page")?;
        if let Some(page) = &page {
            self.check_drawn("page", page);
            let new = start.as_ref().is_none_or(|start| part(start, 0..768) != part(page, 0..768));
            self.check(new, "another page is on the screen");
        }

        let seen = || windows().map(|window| window.is_some_and(Window::is_visible));
        app.at(7.0);
        self.check(until(5, || seen() == [false, true]), "only MFD1 hides without its screen");
        self.check_focus("after a window has hidden");
        app.at(12.8);
        self.picture("gone")?;

        app.at(13.0);
        self.check(until(5, || seen() == [true, true]), "MFD1 is back with its screen");
        app.at(18.5);
        self.check(places() == PLACES.map(Some), "and in its place");
        self.check_focus("after the window is back");
        if let Some(back) = self.picture("back")? {
            self.check_drawn("back", &back);
            let new = page.is_none_or(|page| part(&page, 0..768) != part(&back, 0..768));
            self.check(new, "it shows the page that was chosen meanwhile");
        }
        let connected = app.log().contains("connected to game telemetry");
        self.check(connected, "the program is connected to the mock game");

        app.at(19.7);
        if Errand::CtrlC.run(app.app.0.id()) {
            let code = app.end(5)?;
            self.check(code == Some(130), &format!("Ctrl+C ends it with 130, here {code:?}"));
            self.check_let_go(&app, "Ctrl+C");
            desktop::wait(Duration::from_secs(1));
            self.check(self.destructs() == 0, "Ctrl+C doesn't finish a hold");
        } else {
            self.has_console.set(false);
            println!("The program has no console, so there is no Ctrl+C");
        }
        Ok(())
    }

    /// Screens that come back elsewhere, and windows that something else moves or minimises.
    fn screens(&self) -> Result<()> {
        let mut app = self.start("screens", SCREENS_MOVE)?;
        let [Some(first), Some(second)] = windows() else { return Err("no windows".into()) };
        let shown_at = |window: Window, place| {
            window.is_visible() && !window.is_minimised() && window.place() == place
        };
        app.at(2.0);
        first.move_to([300, 100]);
        // Windows moves it when the program gets to it.
        until(1, || !shown_at(first, PLACES[0]));
        let back = until(2, || shown_at(first, PLACES[0]));
        self.check(back, "a window that something else has moved goes back");

        app.at(4.0);
        let hidden = until(4, || !first.is_visible() && !second.is_visible());
        self.check(hidden, "both windows hide without their screens");
        app.at(8.0);
        let back = until(4, || shown_at(first, PLACES[1]));
        self.check(back, "MFD1 follows its screen to the place of the other one");
        self.check(!second.is_visible(), "MFD2 waits for its own screen");
        self.check_focus("after a screen is back elsewhere");

        // Windows can do that by itself when a monitor goes.
        app.at(11.9);
        first.minimise();
        self.check(until(1, || first.is_minimised()), "a window can be minimised");
        app.at(14.9);
        self.check(!shown_at(first, PLACES[1]), "it isn't shown without its screen");
        app.at(15.0);
        let back = until(4, || shown_at(first, PLACES[1]));
        self.check(back, "a window that was minimised with its screen comes back too");
        self.check_focus("after a minimised window is back");
        self.check(app.end(0)?.is_none(), "the program goes on after all that");
        Ok(())
    }

    /// A hold that isn't cut short does something, or the other tries would say nothing. Then
    /// a second program has to end, and the first one is ended as in a crash.
    fn crash(&self) -> Result<()> {
        let mut app = self.start("crash", HOLD)?;
        self.check(until(10, || self.destructs() == 1), "a whole hold tells the game");

        // In a console of its own it waits, so that somebody can read why it ends.
        let second = Command::new(&self.program)
            .current_dir(self.place.join("run"))
            .stderr(Stdio::piped())
            .spawn()?;
        let mut second = Rehearsal { app: Running(second), log: PathBuf::new(), start: app.start };
        let code = second.end(25)?;
        self.check(code == Some(1), &format!("a second program ends with 1, here {code:?}"));
        if code.is_some()
            && let Some(said) = second.app.0.stderr.take()
        {
            let said = std::io::read_to_string(said)?;
            self.check(said.contains("running already"), "and it says why");
        }
        self.check(app.end(0)?.is_none(), "the first one goes on");
        Ok(())
    }

    /// Changes the settings from the menu of the icon, and ends the program there while a hold
    /// goes on. What stands in the menu is sent to the hidden window that has the icon.
    fn tray(&self) -> Result<()> {
        let before = self.destructs();
        // The settings come first, so the hold is later than in the other tries.
        let mut app = self.start("tray", &HOLD.replace("3 0 down 16", "9 0 down 16"))?;
        self.check_focus("with an icon beside the clock");
        if app.log().contains("shows no icon") {
            self.cannot("Windows shows no icon beside the clock");
        }
        let Some(icon) = Window::of_class("game-mfd tray") else {
            return Err("the window of the icon is missing".into());
        };
        icon.choose(1);
        let settings = || Window::named("game-mfd settings").filter(|window| window.is_visible());
        self.check(until(5, || settings().is_some()), "the menu opens the settings");
        self.picture("settings")?;
        if let Some(window) = settings() {
            window.fill(101, "a-key");
            window.click(1);
        }
        self.check(until(5, || settings().is_none()), "saving closes the settings");
        let file = fs::read_to_string(self.place.join("settings.json"))?;
        let has = |text: &str| file.contains(text);
        self.check(has("a-key") && has("rehearsal") && has("more"), "the file has the new key");
        // The hold takes a second and a half.
        app.at(9.7);
        icon.choose(3);
        let code = app.end(5)?;
        self.check(code == Some(0), &format!("Quit ends the program with 0, here {code:?}"));
        desktop::wait(Duration::from_secs(1));
        self.check(self.destructs() == before, "Quit doesn't finish a hold");
        self.check(Window::of_class("game-mfd tray").is_none(), "the icon is gone");
        Ok(())
    }

    /// Starts again after the crash, and closes the console window. With Windows Terminal a
    /// program has only a window that nobody sees, so this asks for the older console.
    ///
    /// The version that people use has no console. Then it only starts again.
    fn console(&self) -> Result<()> {
        if !self.has_console.get() {
            let app = self.start("console", HOLD);
            self.check(app.is_ok(), "it starts again after a crash");
            return app.map(drop);
        }
        // Its command line needs no quotes this way.
        fs::write(self.place.join("start.cmd"), "@\"%TRY_PROGRAM%\" 2> \"%TRY_LOG%\"\r\n")?;
        let mut command = Command::new("conhost.exe");
        command.args(["cmd.exe", "/d", "/c", "..\\start.cmd"]);
        command.env("TRY_PROGRAM", &self.program);
        command.env("TRY_LOG", self.folder.join("console.log"));
        // With an input or output it would be the hidden part of another terminal, and it would
        // close as soon as the input ends.
        let app = desktop::without_handles(|| self.start_with("console", HOLD, &mut command));
        self.check(app.is_ok(), "it starts again after a crash");
        let app = app?;
        let Some(program) = windows()[0].and_then(Window::program) else {
            return Err("nobody knows which program has the windows".into());
        };
        app.at(3.7);
        if !Errand::Close.run(program.id) {
            self.cannot("the console has no window to close");
            return Ok(());
        }
        if !until(8, || program.end().is_some()) {
            self.cannot("the console window doesn't close");
            return Ok(());
        }
        println!("After closing the console the exit code is {:?}", program.end());
        self.check_let_go(&app, "closing the console");
        desktop::wait(Duration::from_secs(1));
        self.check(self.destructs() == 1, "closing the console doesn't finish a hold");
        Ok(())
    }
}

fn windows() -> [Option<Window>; 2] {
    ["MFD1", "MFD2"].map(Window::named)
}

fn places() -> [Option<[i32; 4]>; 2] {
    windows().map(|window| window.map(Window::place))
}

/// These columns of the desktop, without the bar at the bottom.
fn part(pixels: &[[u8; 3]], columns: std::ops::Range<usize>) -> Vec<[u8; 3]> {
    pixels.chunks_exact(WIDTH).take(VIEW).flat_map(|line| line[columns.clone()].to_vec()).collect()
}

/// What the first MFD shows before anything is pressed, as far as it is in view.
fn start_screen() -> Vec<[u8; 3]> {
    let mut program = Program::new(Designs::default());
    program.add_mfds(2);
    let _ = program.frame(Duration::ZERO, |_| None);
    let painted = paint(&program.mfds[0].picture, 1.0);
    let pixels = painted.data().chunks_exact(4).map(|rgba| [rgba[0], rgba[1], rgba[2]]);
    pixels.take(768 * VIEW).collect()
}

fn differences(one: &[[u8; 3]], other: &[[u8; 3]]) -> usize {
    one.iter().zip(other).filter(|(one, other)| one != other).count()
}

fn write(file: &Path, pixels: &[[u8; 3]]) -> Result<()> {
    let to = BufWriter::new(File::create(file)?);
    let mut encoder = png::Encoder::new(to, WIDTH as u32, HEIGHT as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.write_header()?.write_image_data(pixels.as_flattened())?;
    Ok(())
}
