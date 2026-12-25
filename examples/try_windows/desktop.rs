//! What Windows has to say about its desktop, its windows and its consoles.

use std::ffi::c_void;
use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::System::Console::{
    AttachConsole, CTRL_C_EVENT, FreeConsole, GenerateConsoleCtrlEvent, GetConsoleWindow,
    SetConsoleCtrlHandler,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, VK_MENU, keybd_event};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, EnumWindows, FindWindowW, GetClassNameW,
    GetForegroundWindow, GetWindowRect, GetWindowTextW, IsWindowVisible, PM_REMOVE, PeekMessageW,
    PostMessageW, SW_SHOWMINNOACTIVE, SetForegroundWindow, SetProcessDPIAware, ShowWindowAsync,
    WM_CLOSE, WS_POPUP, WS_VISIBLE,
};

/// The part of the desktop that a picture shows, from its top left corner.
pub const WIDTH: usize = 1024;
pub const HEIGHT: usize = 768;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Sizes and places are in real pixels from now on. The programs that are started later
/// listen for Ctrl+C, also if this one was started by something that doesn't.
pub fn begin() {
    // SAFETY: the first takes nothing, and the second only stops ignoring it.
    unsafe {
        SetProcessDPIAware();
        SetConsoleCtrlHandler(None, 0);
    }
}

/// Makes the windows of all others small, as they could be on top of ours.
pub fn clear() {
    unsafe extern "system" fn small(window: HWND, _: LPARAM) -> i32 {
        let mut class = [0; 64];
        // SAFETY: Windows calls this with a window, and the buffer is as long as it says.
        unsafe {
            let length = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
            let class = String::from_utf16_lossy(&class[..length.max(0) as usize]);
            // The desktop and the bar at the bottom aren't windows to make small.
            let desktop = ["Progman", "WorkerW", "Shell_TrayWnd"].contains(&class.as_str());
            if IsWindowVisible(window) != 0 && !desktop {
                ShowWindowAsync(window, SW_SHOWMINNOACTIVE);
            }
        }
        1
    }
    // SAFETY: the function has the signature that Windows asks for.
    unsafe { EnumWindows(Some(small), 0) };
    wait(Duration::from_millis(500));
}

/// Lets time go by. The window of the game has to answer Windows meanwhile.
pub fn wait(time: Duration) {
    let end = std::time::Instant::now() + time;
    loop {
        // SAFETY: Windows fills in the message before anybody reads it.
        unsafe {
            let mut message = zeroed();
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
        }
        if std::time::Instant::now() >= end {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// A window. It may be gone by now, and then it has no place and can't be seen.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Window(HWND);

impl Window {
    /// Stands for the game: a small window in the corner at the bottom, that has the focus.
    /// `None` if Windows doesn't give it.
    pub fn game() -> Option<Self> {
        let (class, title) = (wide("STATIC"), wide("game"));
        let (x, y) = (WIDTH as i32 - 48, HEIGHT as i32 - 96);
        // SAFETY: the texts live longer than the calls, and `STATIC` is always there.
        let window = unsafe {
            CreateWindowExW(
                0, class.as_ptr(), title.as_ptr(), WS_POPUP | WS_VISIBLE, x, y, 40, 40,
                null_mut(), null_mut(), null_mut(), null(),
            )
        };
        if window.is_null() {
            return None;
        }
        // SAFETY: Windows gives the focus only to a program that the player has just used.
        // Pressing Alt counts as that.
        unsafe {
            keybd_event(VK_MENU as u8, 0, 0, 0);
            SetForegroundWindow(window);
            keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
        }
        wait(Duration::from_millis(300));
        (Self::in_front() == Some(Self(window))).then_some(Self(window))
    }

    /// The one with this title.
    pub fn named(title: &str) -> Option<Self> {
        let title = wide(title);
        // SAFETY: the text lives longer than the call.
        let window = unsafe { FindWindowW(null(), title.as_ptr()) };
        (!window.is_null()).then_some(Self(window))
    }

    /// The one that has the focus.
    pub fn in_front() -> Option<Self> {
        // SAFETY: it takes nothing.
        let window = unsafe { GetForegroundWindow() };
        (!window.is_null()).then_some(Self(window))
    }

    pub fn title(self) -> String {
        let mut title = [0; 128];
        // SAFETY: the buffer is as long as it says.
        let length = unsafe { GetWindowTextW(self.0, title.as_mut_ptr(), title.len() as i32) };
        String::from_utf16_lossy(&title[..length.max(0) as usize])
    }

    pub fn is_visible(self) -> bool {
        // SAFETY: any window will do, also one that is gone.
        unsafe { IsWindowVisible(self.0) != 0 }
    }

    /// Left, top, width and height.
    pub fn place(self) -> [i32; 4] {
        // SAFETY: a rectangle is only numbers.
        let mut at: RECT = unsafe { zeroed() };
        // SAFETY: the rectangle is there to be filled in.
        unsafe { GetWindowRect(self.0, &mut at) };
        [at.left, at.top, at.right - at.left, at.bottom - at.top]
    }
}

/// What is on the desktop now: red, green and blue of each pixel, line by line.
pub fn picture() -> Option<Vec<[u8; 3]>> {
    let (width, height) = (WIDTH as i32, HEIGHT as i32);
    let mut pixels = vec![0_u32; WIDTH * HEIGHT];
    // SAFETY: a header is only numbers.
    let mut info: BITMAPINFO = unsafe { zeroed() };
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        // From top to bottom.
        biHeight: -height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..info.bmiHeader
    };
    // SAFETY: what is made here is taken away here, and the pixels have the size that the
    // header says.
    let copied = unsafe {
        let screen = GetDC(null_mut());
        let copy = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(copy, bitmap);
        let blitted = BitBlt(copy, 0, 0, width, height, screen, 0, 0, SRCCOPY);
        SelectObject(copy, before);
        let to = pixels.as_mut_ptr().cast::<c_void>();
        let lines = GetDIBits(copy, bitmap, 0, height as u32, to, &mut info, DIB_RGB_COLORS);
        DeleteObject(bitmap);
        DeleteDC(copy);
        ReleaseDC(null_mut(), screen);
        blitted != 0 && lines == height
    };
    let rgb = |pixel: u32| {
        let [_, red, green, blue] = pixel.to_be_bytes();
        [red, green, blue]
    };
    copied.then(|| pixels.into_iter().map(rgb).collect())
}

/// Goes to the console of a program for `work`, and leaves it again. False if it has none.
fn in_console_of(program: u32, work: impl FnOnce() -> bool) -> bool {
    /// This program goes on.
    unsafe extern "system" fn ignore(_: u32) -> i32 {
        1
    }
    // SAFETY: none of these takes more than numbers, and the function has the signature that
    // Windows asks for.
    unsafe {
        FreeConsole();
        if AttachConsole(program) == 0 {
            return false;
        }
        SetConsoleCtrlHandler(Some(ignore), 1);
        let worked = work();
        // Windows tells every program in the console in a thread of its own.
        thread::sleep(Duration::from_millis(200));
        FreeConsole();
        worked
    }
}

/// Presses Ctrl+C in the console of a program. False if that isn't possible.
pub fn press_ctrl_c(program: u32) -> bool {
    // SAFETY: it takes only numbers. 0 is for all in this console.
    in_console_of(program, || unsafe { GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0) != 0 })
}

/// Closes the console window of a program. False if it has none.
pub fn close_console(program: u32) -> bool {
    let mut window = null_mut();
    in_console_of(program, || {
        // SAFETY: it takes nothing.
        window = unsafe { GetConsoleWindow() };
        !window.is_null()
    });
    // Not from within, or Windows would close this program too.
    // SAFETY: any window will do, also one that is gone.
    !window.is_null() && unsafe { PostMessageW(window, WM_CLOSE, 0, 0) != 0 }
}
