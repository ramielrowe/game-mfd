//! The window for the settings. It is a dialog of Windows, which sees to the keyboard, the
//! clipboard and the size on each monitor. All that it does is to change the file.

use std::cell::RefCell;
use std::io::Error;
use std::ptr::null_mut;

use tracing::info;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    BST_CHECKED, EM_SETPASSWORDCHAR, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX,
    InitCommonControlsEx, IsDlgButtonChecked,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, CreateDialogIndirectParamW, DS_CENTER, DS_SETFONT,
    DestroyWindow, ES_AUTOHSCROLL, ES_PASSWORD, GetDlgItem, GetDlgItemTextW, HICON, ICON_SMALL,
    IDCANCEL, IDOK, IsIconic, SW_RESTORE, SW_SHOW, SendMessageW, SetDlgItemTextW,
    SetForegroundWindow, ShowWindow, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_INITDIALOG, WM_SETICON,
    WS_BORDER, WS_CAPTION, WS_CHILD, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use super::windows::{settings_closed, wide};
use crate::settings::{Keys, Store, Trouble};

/// `examples/try_windows` uses these too.
const TITLE: &str = "game-mfd settings";
pub(super) const UEX: u16 = 101;
pub(super) const PASSPHRASE: u16 = 102;
pub(super) const SHOW_UEX: u16 = 103;
const SHOW_PASSPHRASE: u16 = 104;
pub(super) const MESSAGE: u16 = 105;

/// What stands in place of each letter.
const DOT: usize = '\u{25cf}' as usize;

/// More than any key has, in letters.
const LONGEST: usize = 4096;

thread_local! {
    static STORE: RefCell<Store> = RefCell::default();
}

const BUTTON: u16 = 0x80;
const EDIT: u16 = 0x81;
const STATIC: u16 = 0x82;

/// The parts of the window: what it is, its number, its style, its text and its place. The
/// places are in the units of dialogs, which go with the size of the letters.
fn parts() -> [(u16, u16, u32, &'static str, [i16; 4]); 11] {
    const TAB: u32 = WS_TABSTOP;
    const FIELD: u32 = WS_TABSTOP | WS_BORDER | (ES_AUTOHSCROLL | ES_PASSWORD) as u32;
    const CHECK: u32 = WS_TABSTOP | BS_AUTOCHECKBOX as u32;
    // 0xffff is for texts that nobody asks for.
    [
        (STATIC, 0xffff, 0, "&UEX key", [10, 10, 250, 9]),
        (EDIT, UEX, FIELD, "", [10, 21, 210, 13]),
        (BUTTON, SHOW_UEX, CHECK, "Sho&w", [228, 22, 40, 11]),
        (
            STATIC, 0xffff, 0,
            "For prices. You get one at uexcorp.space. If prices work already, a new key is first \
             used at the next update.",
            [10, 37, 260, 18],
        ),
        (STATIC, 0xffff, 0, "Game Telemetry &Passphrase", [10, 64, 250, 9]),
        (EDIT, PASSPHRASE, FIELD, "", [10, 75, 210, 13]),
        (BUTTON, SHOW_PASSPHRASE, CHECK, "S&how", [228, 76, 40, 11]),
        (
            STATIC, 0xffff, 0,
            "For the link to Star Citizen. In the game, open Options, then Comms, FOIP, VR && Head \
             Tracking. It is near the end.",
            [10, 91, 260, 18],
        ),
        (STATIC, MESSAGE, 0, "", [10, 116, 260, 36]),
        (BUTTON, IDOK as u16, TAB | BS_DEFPUSHBUTTON as u32, "Save", [162, 158, 50, 14]),
        (BUTTON, IDCANCEL as u16, TAB, "Cancel", [220, 158, 50, 14]),
    ]
}

/// The window as Windows wants to be told about it. It begins at a multiple of 4 bytes.
fn template() -> Vec<u32> {
    let mut words: Vec<u16> = Vec::new();
    let long = |words: &mut Vec<u16>, value: u32| words.extend([value as u16, (value >> 16) as u16]);
    let parts = parts();
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_SETFONT | DS_CENTER) as u32;
    long(&mut words, style);
    long(&mut words, 0);
    words.push(parts.len() as u16);
    words.extend([0, 0, 280, 182]);
    // No menu, and the usual class.
    words.extend([0, 0]);
    words.extend(wide(TITLE));
    words.push(9);
    words.extend(wide("Segoe UI"));
    for (class, id, style, text, place) in parts {
        words.resize(words.len().next_multiple_of(2), 0);
        long(&mut words, WS_CHILD | WS_VISIBLE | style);
        long(&mut words, 0);
        words.extend(place.map(|n| n as u16));
        words.extend([id, 0xffff, class]);
        words.extend(wide(text));
        words.push(0);
    }
    words.resize(words.len().next_multiple_of(2), 0);
    words.chunks_exact(2).map(|two| u32::from(two[0]) | u32::from(two[1]) << 16).collect()
}

/// Opens the window with the keys that there are. If it isn't to be seen, nobody sees it.
pub(super) fn open(store: Store, icon: HICON, seen: bool) -> Result<HWND, Error> {
    STORE.replace(store);
    let template = template();
    let classes = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_STANDARD_CLASSES,
    };
    // SAFETY: the template is as Windows describes it and lives longer than the call. The
    // function has the signature that Windows asks for.
    let window = unsafe {
        // For the looks of today, with the manifest of the program.
        InitCommonControlsEx(&classes);
        let this = GetModuleHandleW(std::ptr::null());
        CreateDialogIndirectParamW(this, template.as_ptr().cast(), null_mut(), Some(on_message), 0)
    };
    if window.is_null() {
        return Err(Error::last_os_error());
    }
    // SAFETY: the icon is there as long as the thread.
    unsafe { SendMessageW(window, WM_SETICON, ICON_SMALL as WPARAM, icon as LPARAM) };
    if seen {
        // SAFETY: the window belongs to this thread.
        unsafe { ShowWindow(window, SW_SHOW) };
        to_front(window);
    }
    Ok(window)
}

pub(super) fn to_front(window: HWND) {
    // SAFETY: the window belongs to this thread. Windows allows it, as the player has just used
    // the icon.
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
    }
}

/// Windows calls this for each message to the window. 1 says that nothing is left to do.
unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    what: WPARAM,
    _: LPARAM,
) -> isize {
    match message {
        WM_INITDIALOG => {
            fill(window);
            // 0, as the focus is where it belongs.
            return 0;
        }
        WM_COMMAND => match what as u16 {
            SHOW_UEX => show(window, SHOW_UEX, UEX),
            SHOW_PASSPHRASE => show(window, SHOW_PASSPHRASE, PASSPHRASE),
            id if i32::from(id) == IDOK => save(window),
            id if i32::from(id) == IDCANCEL => close(window),
            _ => return 0,
        },
        WM_CLOSE => close(window),
        WM_DESTROY => settings_closed(),
        _ => return 0,
    }
    1
}

fn close(window: HWND) {
    // SAFETY: the window belongs to this thread.
    unsafe { DestroyWindow(window) };
}

fn fill(window: HWND) {
    for field in [UEX, PASSPHRASE] {
        // SAFETY: the field is there.
        unsafe { SendMessageW(GetDlgItem(window, field.into()), EM_SETPASSWORDCHAR, DOT, 0) };
    }
    match STORE.with_borrow(Store::read) {
        Ok(keys) => {
            set_text(window, UEX, keys.uex.as_deref().unwrap_or_default());
            set_text(window, PASSPHRASE, keys.passphrase.as_deref().unwrap_or_default());
        }
        Err(trouble) => {
            let then = match trouble {
                Trouble::Damaged(_) => "Save makes a new one, and keeps this one beside it.",
                Trouble::Locked(_) => "Close what uses it, and open this window again.",
            };
            set_text(window, MESSAGE, &format!("There is a settings file, but {trouble}. {then}"));
        }
    }
    // SAFETY: the field is there.
    unsafe { SetFocus(GetDlgItem(window, UEX.into())) };
}

/// Shows the letters of a field, or hides them.
fn show(window: HWND, check: u16, field: u16) {
    // SAFETY: both are there.
    unsafe {
        let is_shown = IsDlgButtonChecked(window, check.into()) == BST_CHECKED;
        let field = GetDlgItem(window, field.into());
        SendMessageW(field, EM_SETPASSWORDCHAR, if is_shown { 0 } else { DOT }, 0);
        InvalidateRect(field, std::ptr::null(), 1);
    }
}

fn save(window: HWND) {
    let saved = Keys::typed(&text(window, UEX), &text(window, PASSPHRASE))
        .and_then(|keys| STORE.with_borrow(|store| store.save(&keys)));
    match saved {
        Ok(kept) => {
            info!("The settings are saved");
            if let Some(kept) = kept {
                info!("The damaged file is {} now", kept.display());
            }
            close(window);
        }
        Err(why) => set_text(window, MESSAGE, &format!("Not saved. {why}")),
    }
}

fn text(window: HWND, field: u16) -> String {
    let mut text = vec![0; LONGEST];
    // SAFETY: the text has room for as many letters as it says.
    let length =
        unsafe { GetDlgItemTextW(window, field.into(), text.as_mut_ptr(), LONGEST as i32) };
    String::from_utf16_lossy(&text[..length as usize])
}

fn set_text(window: HWND, field: u16, text: &str) {
    // SAFETY: the text lives longer than the call.
    unsafe { SetDlgItemTextW(window, field.into(), wide(text).as_ptr()) };
}

/// The window that this thread has open.
#[cfg(test)]
pub(super) fn find(thread: u32) -> HWND {
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, GetWindowTextW};

    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> i32 {
        let mut title = [0; 64];
        // SAFETY: the buffer is as long as it says, and `found` is the one from below.
        unsafe {
            let length = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
            if String::from_utf16_lossy(&title[..length as usize]) == TITLE {
                *(found as *mut HWND) = window;
            }
        }
        1
    }
    let mut found: HWND = null_mut();
    // SAFETY: `found` is there until the call has ended.
    unsafe { EnumThreadWindows(thread, Some(look), &raw mut found as LPARAM) };
    found
}
