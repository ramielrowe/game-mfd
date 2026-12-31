//! The icon, its menu and its thread.

use std::cell::{Cell, OnceCell};
use std::io::Error;
use std::mem::zeroed;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use tracing::{debug, warn};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetSystemMetricsForDpi,
    SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NIN_SELECT,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreateIconFromResourceEx, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW,
    EndMenu, GetCursorPos, GetMessageW, HICON, IsDialogMessageW, LR_DEFAULTCOLOR, MF_SEPARATOR,
    MF_STRING, MSG, MSGFLT_ALLOW, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SM_CXSMICON, SetForegroundWindow, SetMenuDefaultItem, TPM_RIGHTBUTTON,
    TrackPopupMenu, TranslateMessage, WM_APP, WM_COMMAND, WM_CONTEXTMENU, WM_LBUTTONDBLCLK,
    WM_NULL, WNDCLASSW, WS_POPUP,
};

use super::settings_window as settings;
use super::{Tray, icon};
use crate::settings::Store;

/// The hidden window that the icon belongs to. `examples/try_windows` looks for it.
const CLASS: &str = "game-mfd tray";

/// What happens to the icon.
const ON_ICON: u32 = WM_APP;
/// The program ends.
const LEAVE: u32 = WM_APP + 1;

/// What is in the menu. `examples/try_windows` uses these numbers too.
const SETTINGS: u16 = 1;
const FOLDER: u16 = 2;
const QUIT: u16 = 3;

/// The keyboard has chosen the icon. It is missing among the constants.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

pub(super) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The hidden window, as far as other threads may know it.
pub(super) struct Address(isize);

impl Address {
    /// It is a message for the window and not for the thread. An open menu would lose that one.
    pub(super) fn close(&self) {
        self.post(LEAVE, 0);
    }

    fn post(&self, message: u32, what: WPARAM) {
        // SAFETY: any window will do, also one that is gone.
        unsafe { PostMessageW(self.0 as HWND, message, what, 0) };
    }
}

/// What the thread keeps. Windows calls a plain function, so it can't be handed over.
struct Kept {
    store: Store,
    quit: Arc<AtomicBool>,
    /// Whether anybody is to see any of it. The tests don't want that.
    seen: bool,
    icon: HICON,
    /// What Windows says when its bar is new, as after a crash of the Explorer.
    bar_is_new: u32,
}

thread_local! {
    static KEPT: OnceCell<Kept> = const { OnceCell::new() };
    /// The window for the settings, while it is open.
    static OPEN: Cell<HWND> = const { Cell::new(null_mut()) };
}

/// Puts the icon there. The thread ends after [`Tray::close`].
pub(crate) fn start(store: Store) -> (Tray, Option<JoinHandle<()>>) {
    start_with(store, true)
}

fn start_with(store: Store, seen: bool) -> (Tray, Option<JoinHandle<()>>) {
    let quit = Arc::new(AtomicBool::new(false));
    let (tell, told) = crossbeam_channel::bounded(1);
    let theirs = quit.clone();
    let thread = thread::Builder::new().name("tray".into()).spawn(move || {
        match make_window() {
            Ok(window) => {
                let _ = tell.send(Address(window as isize));
                run(window, store, theirs, seen);
            }
            Err(e) => warn!("There is no icon beside the clock: {e}"),
        }
    });
    let thread = thread.map_err(|e| warn!("There is no icon beside the clock: {e}")).ok();
    // It is told right after the window is there, or never if that fails.
    let window = told.recv().ok();
    (Tray { quit, window }, thread)
}

fn make_window() -> Result<HWND, Error> {
    let class = wide(CLASS);
    // SAFETY: the texts live longer than the calls, and the function has the signature that
    // Windows asks for. The class can be there already, which is no error.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let this = GetModuleHandleW(null());
        let looks = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: this,
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&looks);
        // One for messages only wouldn't hear when the bar is new.
        let window = CreateWindowExW(
            0, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), this,
            null(),
        );
        if window.is_null() { Err(Error::last_os_error()) } else { Ok(window) }
    }
}

/// Everything the thread does.
fn run(window: HWND, store: Store, quit: Arc<AtomicBool>, seen: bool) {
    let name = wide("TaskbarCreated");
    // SAFETY: the text lives longer than the call. A program that runs as administrator hears
    // of the bar only if it says so.
    let bar_is_new = unsafe {
        let message = RegisterWindowMessageW(name.as_ptr());
        ChangeWindowMessageFilterEx(window, message, MSGFLT_ALLOW, null_mut());
        message
    };
    KEPT.with(|kept| {
        let _ = kept.set(Kept { store, quit, seen, icon: make_icon(), bar_is_new });
    });
    show_icon(window);
    // SAFETY: Windows fills in the message before anybody reads it.
    unsafe {
        let mut message: MSG = zeroed();
        // It is 0 at the end, and -1 for an error that can't be here.
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            let open = OPEN.get();
            if open.is_null() || IsDialogMessageW(open, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    kept(|kept| {
        // SAFETY: nobody uses it any more.
        unsafe { DestroyIcon(kept.icon) }
    });
}

fn kept<T>(look: impl FnOnce(&Kept) -> T) -> Option<T> {
    KEPT.with(|kept| kept.get().map(look))
}

fn make_icon() -> HICON {
    // SAFETY: these take only numbers, and the image is as long as it says.
    unsafe {
        let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()).max(16);
        let image = icon::image(size as u32);
        let length = image.len() as u32;
        // The number is the only version that there is.
        CreateIconFromResourceEx(image.as_ptr(), length, 1, 0x0003_0000, size, size, LR_DEFAULTCOLOR)
    }
}

fn icon_of(window: HWND) -> NOTIFYICONDATAW {
    let size = size_of::<NOTIFYICONDATAW>() as u32;
    NOTIFYICONDATAW { cbSize: size, hWnd: window, uID: 1, ..Default::default() }
}

fn show_icon(window: HWND) {
    let Some((true, picture)) = kept(|kept| (kept.seen, kept.icon)) else { return };
    let mut icon = icon_of(window);
    icon.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    icon.uCallbackMessage = ON_ICON;
    icon.hIcon = picture;
    for (to, from) in icon.szTip.iter_mut().zip(wide("game-mfd")) {
        *to = from;
    }
    icon.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    // SAFETY: it has the size that it says.
    let there = unsafe {
        Shell_NotifyIconW(NIM_ADD, &icon) != 0 && Shell_NotifyIconW(NIM_SETVERSION, &icon) != 0
    };
    if there {
        debug!("The icon is beside the clock");
    } else {
        warn!("Windows shows no icon beside the clock for now");
    }
}

/// Windows calls this for each message to the hidden window.
unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    what: WPARAM,
    more: LPARAM,
) -> LRESULT {
    match message {
        ON_ICON => match more as u32 & 0xffff {
            WM_CONTEXTMENU => show_menu(window),
            WM_LBUTTONDBLCLK | NIN_KEYSELECT => open_settings(),
            _ => {}
        },
        WM_COMMAND => match what as u16 {
            SETTINGS => open_settings(),
            FOLDER => open_folder(),
            QUIT => {
                kept(|kept| kept.quit.store(true, Ordering::Relaxed));
            }
            _ => {}
        },
        LEAVE => leave(window),
        _ if kept(|kept| kept.bar_is_new) == Some(message) => show_icon(window),
        // SAFETY: it gets what this one got.
        _ => return unsafe { DefWindowProcW(window, message, what, more) },
    }
    0
}

fn leave(window: HWND) {
    // SAFETY: both windows belong to this thread. It does no harm if there is no icon or menu.
    unsafe {
        EndMenu();
        let open = OPEN.replace(null_mut());
        if !open.is_null() {
            DestroyWindow(open);
        }
        Shell_NotifyIconW(NIM_DELETE, &icon_of(window));
        DestroyWindow(window);
        PostQuitMessage(0);
    }
}

/// What is chosen comes back as a message.
fn show_menu(window: HWND) {
    let items = [(SETTINGS, "&Settings..."), (FOLDER, "&Open settings folder"), (QUIT, "&Quit")];
    // SAFETY: the texts live longer than the calls, and the menu goes away at the end.
    unsafe {
        let menu = CreatePopupMenu();
        for (item, text) in items {
            if item == QUIT {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            AppendMenuW(menu, MF_STRING, item.into(), wide(text).as_ptr());
        }
        SetMenuDefaultItem(menu, SETTINGS.into(), 0);
        let mut at = POINT { x: 0, y: 0 };
        GetCursorPos(&mut at);
        // Without these two the menu stays when somebody clicks elsewhere.
        SetForegroundWindow(window);
        TrackPopupMenu(menu, TPM_RIGHTBUTTON, at.x, at.y, 0, window, null());
        PostMessageW(window, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

/// There is only ever one. If it is open, it comes to the front.
fn open_settings() {
    if OPEN.get().is_null() {
        let Some((store, icon, seen)) = kept(|kept| (kept.store.clone(), kept.icon, kept.seen))
        else { return };
        match settings::open(store, icon, seen) {
            Ok(window) => OPEN.set(window),
            Err(e) => warn!("The window for the settings doesn't open: {e}"),
        }
    } else {
        settings::to_front(OPEN.get());
    }
}

/// The window for the settings is gone.
pub(super) fn settings_closed() {
    OPEN.set(null_mut());
}

fn open_folder() {
    let Some(Some(folder)) = kept(|kept| kept.store.folder().map(|it| it.to_path_buf())) else {
        return warn!("There is no folder for the settings");
    };
    let opened = std::fs::create_dir_all(&folder)
        .and_then(|()| Command::new("explorer.exe").arg(&folder).spawn());
    if let Err(e) = opened {
        warn!("{} can't be opened: {e}", folder.display());
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows_sys::Win32::UI::Controls::EM_GETPASSWORDCHAR;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BM_CLICK, GetDlgItemTextW, GetWindowThreadProcessId, IDCANCEL, IDOK, IsWindow,
        SendDlgItemMessageW, SetDlgItemTextW,
    };

    use super::settings::{MESSAGE, PASSPHRASE, SHOW_UEX, UEX};
    use super::*;
    use crate::settings::tests::{Folder, keys};

    fn until(what: &str, mut so: impl FnMut() -> bool) {
        let start = Instant::now();
        while !so() {
            assert!(start.elapsed() < Duration::from_secs(9), "never: {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The icon with its thread. Nothing of it can be seen.
    struct Stage {
        tray: Tray,
        thread: JoinHandle<()>,
    }

    impl Stage {
        fn new(folder: &Folder) -> Self {
            let (tray, thread) = start_with(folder.store(), false);
            Self { tray, thread: thread.unwrap() }
        }

        fn choose(&self, item: u16) {
            self.tray.window.as_ref().unwrap().post(WM_COMMAND, item.into());
        }

        /// Opens the window for the settings, or finds the one that is open.
        fn settings(&self) -> Form {
            self.choose(SETTINGS);
            let mut form = null_mut();
            until("the settings are open", || {
                form = settings::find(self.thread_id());
                !form.is_null()
            });
            Form(form)
        }

        fn thread_id(&self) -> u32 {
            let window = self.tray.window.as_ref().unwrap().0 as HWND;
            // SAFETY: any window will do.
            unsafe { GetWindowThreadProcessId(window, null_mut()) }
        }

        fn close(self) {
            self.tray.close();
            until("the thread has ended", || self.thread.is_finished());
            self.thread.join().unwrap();
        }
    }

    struct Form(HWND);

    // SAFETY, for all of these: the texts are as long as they say, and any window will do.
    impl Form {
        fn text(&self, field: u16) -> String {
            let mut text = [0; 512];
            let length =
                unsafe { GetDlgItemTextW(self.0, field.into(), text.as_mut_ptr(), text.len() as i32) };
            String::from_utf16(&text[..length as usize]).unwrap()
        }

        fn fill(&self, field: u16, text: &str) {
            unsafe { SetDlgItemTextW(self.0, field.into(), wide(text).as_ptr()) };
        }

        fn click(&self, button: i32) {
            unsafe { SendDlgItemMessageW(self.0, button, BM_CLICK, 0, 0) };
        }

        fn is_hidden(&self, field: u16) -> bool {
            unsafe { SendDlgItemMessageW(self.0, field.into(), EM_GETPASSWORDCHAR, 0, 0) != 0 }
        }

        fn is_open(&self) -> bool {
            unsafe { IsWindow(self.0) != 0 }
        }
    }

    #[test]
    fn the_settings_window_changes_the_file() {
        let folder = Folder::new("window");
        let store = folder.store();
        store.save(&keys("old", "one two")).unwrap();
        let stage = Stage::new(&folder);
        let form = stage.settings();
        until("it is filled in", || form.text(UEX) == "old");
        assert_eq!(form.text(PASSPHRASE), "one two");
        assert!(form.is_hidden(UEX) && form.is_hidden(PASSPHRASE));
        form.click(SHOW_UEX.into());
        assert!(!form.is_hidden(UEX) && form.is_hidden(PASSPHRASE));
        form.click(SHOW_UEX.into());
        assert!(form.is_hidden(UEX));

        // What can't be right is said, and nothing is saved.
        form.fill(UEX, "a b");
        form.click(IDOK);
        assert!(form.is_open() && form.text(MESSAGE).contains("UEX key"));
        assert!(store.read() == Ok(keys("old", "one two")));
        form.fill(UEX, " new ");
        form.click(IDOK);
        assert!(!form.is_open());
        assert!(store.read() == Ok(keys("new", "one two")));

        // Another one opens after that, and there is only one at a time.
        let form = stage.settings();
        assert_eq!(stage.settings().0, form.0);
        form.fill(UEX, "never");
        form.click(IDCANCEL);
        assert!(!form.is_open());
        assert!(store.read() == Ok(keys("new", "one two")));
        stage.close();
    }

    #[test]
    fn a_damaged_file_is_said_in_the_window() {
        let folder = Folder::new("window-damaged");
        folder.has("{");
        let stage = Stage::new(&folder);
        let form = stage.settings();
        until("it is said", || form.text(MESSAGE).contains("damaged"));
        form.fill(UEX, "new");
        form.click(IDOK);
        assert!(!form.is_open());
        assert!(folder.store().read() == Ok(keys("new", "")));
        assert!(folder.file().with_extension("json.bad").exists());
        stage.close();
    }

    #[test]
    fn quit_is_heard_and_closing_takes_an_open_window_along() {
        let folder = Folder::new("window-quit");
        let stage = Stage::new(&folder);
        assert!(!stage.tray.wants_to_quit());
        let form = stage.settings();
        stage.choose(QUIT);
        until("it wants to quit", || stage.tray.wants_to_quit());
        stage.close();
        assert!(!form.is_open());
        assert!(!folder.file().exists(), "nobody has saved anything");
    }

    #[test]
    fn windows_takes_the_picture() {
        let icon = make_icon();
        assert!(!icon.is_null());
        // SAFETY: nobody uses it any more.
        unsafe { DestroyIcon(icon) };
    }
}
