//! What a person sets once and keeps: the key for UEX and the passphrase of the game. It is in
//! `%APPDATA%\game-mfd\settings.json`, whichever of the two programs runs and wherever it is
//! started. Elsewhere than on Windows it is in the folder for such files, mostly `~/.config`.
//!
//! ```json
//! {
//!   "version": 1,
//!   "uex": { "key": "..." },
//!   "star_citizen": { "telemetry_passphrase": "..." }
//! }
//! ```
//!
//! Nobody has to be told about a change. The threads that need a key read the file again every
//! few seconds, so it can be changed by hand too.
//!
//! Without a `version` the file is one from before this was built, or there is none. Then the
//! keys also come from where they were kept before: see [`Store::read`].

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use sc_telemetry_client::Passphrase;
use serde_json::{Map, Value, json};
use tracing::{info, warn};

/// Where the two keys were kept before, looked for in this order.
const OLD_UEX_FILES: [&str; 2] = ["uexkeys.txt", "../uexkeys.txt"];
const OLD_PASSPHRASE_FILES: [&str; 2] = ["sc_passphrase.txt", "../sc_passphrase.txt"];
/// The field for the key of UEX in a file without a version.
const OLD_UEX_FIELD: &str = "uex_api_key";

const UEX: [&str; 2] = ["uex", "key"];
const PASSPHRASE: [&str; 2] = ["star_citizen", "telemetry_passphrase"];

/// The keys that there are. None of them is ever empty.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Keys {
    pub uex: Option<String>,
    pub passphrase: Option<String>,
}

/// Says only which ones there are, as it could end up in the log.
impl fmt::Debug for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hidden = |key: &Option<String>| key.as_ref().map(|_| "***");
        f.debug_struct("Keys")
            .field("uex", &hidden(&self.uex))
            .field("passphrase", &hidden(&self.passphrase))
            .finish()
    }
}

impl Keys {
    /// What a person has typed or pasted. If it can't be right, it says why. An empty text is
    /// no key.
    pub fn typed(uex: &str, passphrase: &str) -> Result<Self, String> {
        let uex = uex.trim();
        if !uex.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err("The UEX key has a space or a special character in it.".into());
        }
        Passphrase::parse(passphrase)
            .map_err(|e| format!("The passphrase can't be right: {e}."))?;
        Ok(Self { uex: filled(uex), passphrase: filled(passphrase) })
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

fn filled(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Why the keys can't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The file is there, but it isn't what it should be. It never holds what is in the file.
    Damaged(String),
    /// Windows doesn't give it.
    Locked(String),
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Damaged(why) => write!(f, "it is damaged: {why}"),
            Self::Locked(why) => write!(f, "it can't be opened: {why}"),
        }
    }
}

/// Where the settings are kept.
#[derive(Debug, Clone, Default)]
pub struct Store {
    /// `None` if there is no place for them. Then there are no keys, and none can be saved.
    path: Option<PathBuf>,
    /// The folder where the older files are looked for.
    old: Option<PathBuf>,
}

impl Store {
    /// The settings of the person who has started the program.
    ///
    /// A rehearsal never looks at those. It has the file that `GAME_MFD_SETTINGS` names, or none.
    pub fn of_this_person() -> Self {
        let variable = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
        #[cfg(feature = "rehearsal")]
        if let Some(store) = Self::rehearsed(variable) {
            return store;
        }
        let path = folder(variable).map(|folder| folder.join("game-mfd").join("settings.json"));
        if path.is_none() {
            warn!("There is no folder for settings, so there are no keys.");
        }
        Self { path, old: Some(PathBuf::new()) }
    }

    /// `None` if this is no rehearsal.
    #[cfg(any(test, feature = "rehearsal"))]
    fn rehearsed(variable: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let names = ["GAME_MFD_PANELS", "GAME_MFD_SCREENS", "GAME_MFD_PRICES"];
        let is_one = names.iter().any(|name| variable(name).is_some());
        is_one.then(|| Self { path: variable("GAME_MFD_SETTINGS").map(Into::into), old: None })
    }

    /// The folder with the file. It may not be there yet.
    pub fn folder(&self) -> Option<&Path> {
        self.path.as_deref()?.parent()
    }

    /// The keys as they are now.
    ///
    /// As long as the file has no version, a key that isn't in it can still come from a text
    /// file in the folder where the program starts, or in the one above. After those comes the
    /// field that an earlier try at these settings had.
    pub fn read(&self) -> Result<Keys, Trouble> {
        let fields = self.fields()?.unwrap_or_default();
        let mut keys = Keys { uex: get(&fields, UEX), passphrase: get(&fields, PASSPHRASE) };
        if !fields.contains_key("version") {
            let old_field = || filled(fields.get(OLD_UEX_FIELD)?.as_str()?);
            keys.uex = keys.uex.or_else(|| self.old_key(&OLD_UEX_FILES)).or_else(old_field);
            keys.passphrase = keys.passphrase.or_else(|| self.old_key(&OLD_PASSPHRASE_FILES));
        }
        Ok(keys)
    }

    /// Moves keys from where they were before to the file. The text files stay as they are, and
    /// nobody looks at them any more. Without any keys there is nothing to do, so the text
    /// files can still come later.
    pub fn take_over(&self) {
        let is_old = matches!(self.fields(), Ok(fields) if !has_version(fields.as_ref()));
        let Some(path) = self.path.as_ref().filter(|_| is_old) else { return };
        let Ok(keys) = self.read() else { return };
        if keys.is_empty() {
            return;
        }
        match self.save(&keys) {
            Ok(_) => info!("The keys are in {} from now on", path.display()),
            Err(e) => warn!("The keys stay where they are. {e}"),
        }
    }

    /// Writes the keys, and leaves all else in the file as it is. A damaged file is kept beside
    /// it under another name, which is returned. If it fails, it says why.
    pub fn save(&self, keys: &Keys) -> Result<Option<PathBuf>, String> {
        let path = self.path.as_ref().ok_or("There is no folder for the settings.")?;
        let failed = |e: std::io::Error| format!("{} can't be written: {e}", path.display());
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(failed)?;
        }
        let (mut fields, kept) = match self.fields() {
            Ok(fields) => (fields.unwrap_or_default(), None),
            Err(Trouble::Damaged(_)) => (Map::new(), Some(keep_beside(path).map_err(failed)?)),
            Err(trouble) => return Err(format!("{}: {trouble}", path.display())),
        };
        set(&mut fields, UEX, keys.uex.as_deref());
        set(&mut fields, PASSPHRASE, keys.passphrase.as_deref());
        // The old field goes once its key has moved. Another key may be the only copy.
        let old = fields.get(OLD_UEX_FIELD).and_then(Value::as_str).map(str::trim);
        if old.is_some_and(|old| Some(old) == keys.uex.as_deref()) {
            fields.remove(OLD_UEX_FIELD);
        }
        if !has_version(Some(&fields)) {
            fields.insert("version".into(), json!(1));
        }
        let text = serde_json::to_string_pretty(&fields).map_err(|e| e.to_string())?;
        write_whole(path, &format!("{text}\n")).map_err(failed)?;
        Ok(kept)
    }

    /// Gives one of the keys, as it is whenever that is asked for. While the file can't be read
    /// it stays the last one, or an editor that has the file open would end the connection to
    /// the game.
    pub fn follow(
        &self,
        which: fn(Keys) -> Option<String>,
    ) -> impl Fn() -> Option<String> + Send + 'static {
        let (store, last) = (self.clone(), RefCell::new(None));
        let said = Cell::new(false);
        move || {
            match store.read() {
                Ok(keys) => {
                    said.set(false);
                    last.replace(which(keys));
                }
                Err(trouble) => {
                    if !said.replace(true) {
                        let path = store.path.as_deref().unwrap_or(Path::new(""));
                        warn!("{}: {trouble}. The last keys still count.", path.display());
                    }
                }
            }
            last.borrow().clone()
        }
    }

    /// All that is in the file. `None` if there isn't one.
    fn fields(&self) -> Result<Option<Map<String, Value>>, Trouble> {
        let Some(path) = &self.path else { return Ok(None) };
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Trouble::Locked(e.to_string())),
        };
        parse(&bytes).map(Some).map_err(Trouble::Damaged)
    }

    fn old_key(&self, files: &[&str]) -> Option<String> {
        let folder = self.old.as_ref()?;
        files.iter().find_map(|file| first_line(&fs::read_to_string(folder.join(file)).ok()?))
    }
}

/// The folder for the settings of all programs.
fn folder(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if cfg!(windows) {
        return variable("APPDATA").map(PathBuf::from);
    }
    let named = variable("XDG_CONFIG_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    named.or_else(|| Some(PathBuf::from(variable("HOME")?).join(".config")))
}

/// The errors say where something is wrong, but not what is there. That could be a key.
fn parse(bytes: &[u8]) -> Result<Map<String, Value>, String> {
    // Some Windows editors start a file with a byte order mark.
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let Value::Object(fields) = value else { return Err("it doesn't begin with {".into()) };
    for [part, name] in [UEX, PASSPHRASE] {
        match fields.get(part) {
            None | Some(Value::Null) => {}
            Some(Value::Object(part_fields)) => match part_fields.get(name) {
                None | Some(Value::Null | Value::String(_)) => {}
                Some(_) => return Err(format!("{part}.{name} is no text")),
            },
            Some(_) => return Err(format!("{part} has no {{ }}")),
        }
    }
    Ok(fields)
}

fn has_version(fields: Option<&Map<String, Value>>) -> bool {
    fields.is_some_and(|fields| fields.contains_key("version"))
}

fn get(fields: &Map<String, Value>, [part, name]: [&str; 2]) -> Option<String> {
    filled(fields.get(part)?.get(name)?.as_str()?)
}

fn set(fields: &mut Map<String, Value>, [part, name]: [&str; 2], key: Option<&str>) {
    let part = fields.entry(part).or_insert(Value::Null);
    if !part.is_object() {
        *part = json!({});
    }
    part[name] = json!(key);
}

/// The first line of a text file with anything on it.
fn first_line(text: &str) -> Option<String> {
    text.trim_start_matches('\u{feff}').lines().find_map(filled)
}

/// Copies a file to a new name beside it.
fn keep_beside(path: &Path) -> std::io::Result<PathBuf> {
    let name = |i: u32| match i {
        1 => path.with_extension("json.bad"),
        _ => path.with_extension(format!("json.bad{i}")),
    };
    let free = (1..).map(name).find(|path| !path.exists()).expect("there are many numbers");
    fs::copy(path, &free)?;
    Ok(free)
}

/// Whoever reads the file meanwhile gets all of the old text or all of the new one.
fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let new = path.with_extension("json.new");
    let written = File::create(&new).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    let done = written.and_then(|()| fs::rename(&new, path));
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A folder of its own for one test, removed at the end. The program would start in `app`.
    pub(crate) struct Folder(PathBuf);

    impl Folder {
        pub(crate) fn new(test: &str) -> Self {
            let name = format!("game-mfd-settings-{test}-{}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(folder.join("app")).unwrap();
            Self(folder)
        }

        pub(crate) fn store(&self) -> Store {
            Store { path: Some(self.file()), old: Some(self.0.join("app")) }
        }

        pub(crate) fn file(&self) -> PathBuf {
            self.0.join("roaming/game-mfd/settings.json")
        }

        pub(crate) fn has(&self, text: &str) {
            fs::create_dir_all(self.file().parent().unwrap()).unwrap();
            fs::write(self.file(), text).unwrap();
        }

        fn old(&self, file: &str, text: &str) {
            fs::write(self.0.join(file), text).unwrap();
        }

        pub(crate) fn json(&self) -> Value {
            serde_json::from_slice(&fs::read(self.file()).unwrap()).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn keys(uex: &str, passphrase: &str) -> Keys {
        Keys { uex: filled(uex), passphrase: filled(passphrase) }
    }

    #[test]
    fn what_is_saved_is_read_again() {
        let folder = Folder::new("round");
        let store = folder.store();
        assert_eq!(store.read(), Ok(Keys::default()));
        for keys in [keys("a", "b c"), keys("", "b"), keys("a", ""), keys("", "")] {
            assert_eq!(store.save(&keys), Ok(None));
            assert!(store.read() == Ok(keys));
        }
        assert_eq!(folder.json()["version"], 1);
        assert_eq!(fs::read_dir(store.folder().unwrap()).unwrap().count(), 1, "nothing is left");
    }

    #[test]
    fn saving_leaves_all_else_alone() {
        let folder = Folder::new("else");
        folder.has(
            "\u{feff}{\"version\": 7, \"new\": [1], \"uex\": {\"key\": \"a\", \"often\": true}}",
        );
        folder.store().save(&keys("b", "c")).unwrap();
        let expected = json!({
            "version": 7, "new": [1], "uex": {"key": "b", "often": true},
            "star_citizen": {"telemetry_passphrase": "c"},
        });
        assert_eq!(folder.json(), expected);
    }

    #[test]
    fn a_damaged_file_is_kept_when_another_is_saved() {
        let folder = Folder::new("damaged");
        let store = folder.store();
        let mut names = Vec::new();
        for text in ["{\"uex\": {\"key\": \"secret", "[]", "{\"uex\": 5}", "{\"uex\": {\"key\": 5}}"] {
            folder.has(text);
            let Err(Trouble::Damaged(why)) = store.read() else { panic!("{text}") };
            assert!(!why.contains("secret"));
            store.take_over();
            assert_eq!(fs::read_to_string(folder.file()).unwrap(), text, "only a person can");
            let kept = store.save(&keys("a", "")).unwrap().unwrap();
            assert_eq!(fs::read_to_string(&kept).unwrap(), text);
            assert!(store.read() == Ok(keys("a", "")));
            assert!(!names.contains(&kept));
            names.push(kept);
        }
    }

    #[test]
    fn the_text_files_move_to_the_settings_once() {
        let folder = Folder::new("moves");
        let store = folder.store();
        store.take_over();
        assert!(!folder.file().exists(), "there is nothing to keep");
        folder.old("uexkeys.txt", "\u{feff}\n  \n abc \ndef\n");
        folder.old("app/sc_passphrase.txt", "one two\r\n");
        assert!(store.read() == Ok(keys("abc", "one two")), "they count before that too");
        store.take_over();
        assert_eq!(folder.json()["uex"]["key"], "abc");
        assert!(store.read() == Ok(keys("abc", "one two")));
        // What a person takes away stays away.
        store.save(&Keys::default()).unwrap();
        store.take_over();
        assert_eq!(store.read(), Ok(Keys::default()));
    }

    /// As an earlier try at these settings has left it.
    #[test]
    fn a_file_from_before_gives_its_key_and_keeps_the_rest() {
        let before =
            r#"{"default_palette_idx": 2, "uex_api_key": "old", "fps_meter": true, "fps_limit": 60}"#;
        let folder = Folder::new("before");
        folder.has(before);
        folder.store().take_over();
        let expected = json!({
            "version": 1, "default_palette_idx": 2, "fps_meter": true, "fps_limit": 60,
            "uex": {"key": "old"}, "star_citizen": {"telemetry_passphrase": null},
        });
        assert_eq!(folder.json(), expected);
        // The text file is what the program has used up to now. The other key isn't lost.
        folder.has(before);
        folder.old("app/uexkeys.txt", "newer");
        folder.store().take_over();
        assert_eq!(folder.json()["uex"]["key"], "newer");
        assert_eq!(folder.json()["uex_api_key"], "old");
    }

    #[test]
    fn the_last_keys_count_while_the_file_cannot_be_read() {
        let folder = Folder::new("follow");
        let store = folder.store();
        let key = store.follow(|keys| keys.uex);
        assert_eq!(key(), None);
        store.save(&keys("a", "")).unwrap();
        assert_eq!(key().as_deref(), Some("a"));
        folder.has("{");
        assert_eq!(key().as_deref(), Some("a"));
        folder.has(r#"{"version": 1}"#);
        assert_eq!(key(), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_another_program_has_is_not_replaced() {
        use std::os::windows::fs::OpenOptionsExt;

        let folder = Folder::new("locked");
        let store = folder.store();
        store.save(&keys("a", "")).unwrap();
        let key = store.follow(|keys| keys.uex);
        assert_eq!(key().as_deref(), Some("a"));
        let open = File::options().read(true).share_mode(0).open(folder.file()).unwrap();
        assert!(matches!(store.read(), Err(Trouble::Locked(_))));
        assert_eq!(key().as_deref(), Some("a"));
        assert!(store.save(&keys("b", "")).is_err());
        drop(open);
        assert!(store.read() == Ok(keys("a", "")));
    }

    #[test]
    fn a_rehearsal_never_has_the_settings_of_a_person() {
        let with = |set: &[&str]| {
            Store::rehearsed(|name| set.contains(&name).then(|| "there".into()))
        };
        assert!(with(&[]).is_none());
        assert!(with(&["GAME_MFD_SETTINGS"]).is_none(), "alone it is no rehearsal");
        for name in ["GAME_MFD_PANELS", "GAME_MFD_SCREENS", "GAME_MFD_PRICES"] {
            let store = with(&[name]).unwrap();
            assert!(store.path.is_none() && store.old.is_none());
            assert_eq!(store.read(), Ok(Keys::default()));
            assert!(store.save(&keys("a", "")).is_err());
            let store = with(&[name, "GAME_MFD_SETTINGS"]).unwrap();
            assert!(store.path == Some("there".into()) && store.old.is_none());
        }
    }

    #[test]
    fn what_is_typed_is_looked_at() {
        assert!(Keys::typed(" a-1 \r\n", "\tone two ").unwrap() == keys("a-1", "one two"));
        assert!(Keys::typed("  ", "").unwrap() == Keys::default());
        for (uex, passphrase) in [("my secret", ""), ("secr\u{e9}t", ""), ("", "secr\u{e9}t")] {
            let why = Keys::typed(uex, passphrase).unwrap_err();
            assert!(!why.contains("secr"), "{why}");
        }
    }

    #[test]
    fn a_key_is_never_in_the_log() {
        let said = format!("{:?}", keys("secret", ""));
        assert_eq!(said, r#"Keys { uex: Some("***"), passphrase: None }"#);
    }
}
