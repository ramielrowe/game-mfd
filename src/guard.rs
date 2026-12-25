//! Sees to it that only one of the two programs runs on the PC. Both read the panels, so
//! with two of them the game would get each press twice.
//!
//! The one that runs keeps a file open that nobody else may open meanwhile. Windows closes
//! it with the program, also after a crash, so there is nothing to clean up. A program from
//! before this was built doesn't know about it. Each user of the PC has a file of their own,
//! so a program that runs as another user isn't noticed either.
//!
//! On any other system there is no game, so any number can run.

/// Keep it for as long as the program runs.
#[must_use]
pub struct Guard {
    #[cfg(windows)]
    _file: Option<std::fs::File>,
}

/// Says no if one of the two programs runs already, and doesn't end soon. It says so to the
/// player too, and gives them time to read it.
#[cfg(windows)]
pub fn only_one() -> Option<Guard> {
    use std::time::Duration;

    let guard = windows::take_soon(&std::env::temp_dir().join("game-mfd.lock"));
    if guard.is_none() {
        // There is no log yet in one of the two programs.
        eprintln!(
            "ERROR: game-mfd or game-mfd-next is running already. With two of them, each \
             press would count twice, so this one ends. Close the other one first."
        );
        if crate::console::is_ours_alone() {
            eprintln!("This window closes in 15 seconds.");
            std::thread::sleep(Duration::from_secs(15));
        }
    }
    guard
}

#[cfg(not(windows))]
pub fn only_one() -> Option<Guard> {
    Some(Guard {})
}

#[cfg(windows)]
mod windows {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::Guard;

    /// The error of Windows for a file that another program keeps to itself.
    const ERROR_SHARING_VIOLATION: i32 = 32;

    /// How long the other program may take to end. After its windows have closed it needs up
    /// to a second to let go of all that is held.
    pub const PATIENCE: Duration = Duration::from_secs(2);

    /// The same as [`take`], but it waits a bit if another program has it.
    pub fn take_soon(path: &Path) -> Option<Guard> {
        let start = Instant::now();
        loop {
            let guard = take(path);
            if guard.is_some() || start.elapsed() >= PATIENCE {
                return guard;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// `None` if another program has it. A file that can't be opened for any other reason,
    /// such as a full disk, must not keep the player from their panels.
    pub fn take(path: &Path) -> Option<Guard> {
        let mut options = OpenOptions::new();
        match options.write(true).create(true).truncate(false).share_mode(0).open(path) {
            Ok(file) => Some(Guard { _file: Some(file) }),
            Err(err) if err.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => None,
            Err(err) => {
                eprintln!("WARN: can't tell whether another game-mfd runs: {err}");
                Some(Guard { _file: None })
            }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use super::windows::{PATIENCE, take, take_soon};

    #[test]
    fn the_second_one_is_told_no_until_the_first_is_gone() {
        let path = std::env::temp_dir().join(format!("game-mfd-test-{}.lock", std::process::id()));
        for _ in 0..2 {
            let first = take(&path).expect("nobody has it");
            assert!(first._file.is_some());
            assert!(take(&path).is_none());
            assert!(take(&path).is_none());
            drop(first);
        }
        // A crash leaves the file behind, and that is no obstacle.
        assert!(path.exists());
        drop(take(&path).expect("nobody has it"));
        std::fs::remove_file(&path).unwrap();
    }

    /// Such as a program that has just been closed, and still lets go of what is held.
    #[test]
    fn it_waits_for_one_that_is_about_to_end() {
        let name = format!("game-mfd-test-soon-{}.lock", std::process::id());
        let path = std::env::temp_dir().join(name);
        let first = take(&path).expect("nobody has it");
        let start = Instant::now();
        assert!(take_soon(&path).is_none());
        assert!((PATIENCE..PATIENCE * 2).contains(&start.elapsed()), "{:?}", start.elapsed());
        let ends = thread::spawn(move || {
            thread::sleep(Duration::from_millis(500));
            drop(first);
        });
        let start = Instant::now();
        assert!(take_soon(&path).is_some());
        assert!(start.elapsed() < PATIENCE, "{:?}", start.elapsed());
        ends.join().unwrap();
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_made_stops_nobody() {
        let nowhere = std::env::temp_dir().join("game-mfd-no-such-folder").join("lock");
        assert!(take(&nowhere).expect("the player comes first")._file.is_none());
    }
}
