//! vJoy virtual-joystick output.
//!
//! Translating MFD bezel presses into a virtual game controller is the whole
//! point of this app, and vJoy is that virtual controller. We call into
//! `vJoyInterface.dll`, loaded at runtime with `libloading`, so the app still
//! starts cleanly on a machine without vJoy installed — vJoy buttons simply go
//! inert, the same way the WinWing HID path degrades when no MFD is attached.

use std::sync::Arc;

use bevy::prelude::*;
use libloading::Library;
use tracing::{debug, info, warn};

/// vJoy device id this app drives. Matches `vjoy.VJoyDevice(1)` in the Python
/// implementation's `main.py`.
const VJOY_DEVICE_ID: u32 = 1;

/// `GetVJDStatus` results we can acquire from (from the SDK's `VjdStat` enum):
/// 0 = already owned by us, 1 = free. 2 = busy, 3 = missing, 4 = unknown.
const VJD_STAT_OWN: i32 = 0;
const VJD_STAT_FREE: i32 = 1;

/// `vJoyInterface.dll` search order: the OS loader path first (vJoy's installer
/// may register it), then the default 64-bit install location.
const DLL_CANDIDATES: &[&str] = &[
    "vJoyInterface.dll",
    r"C:\Program Files\vJoy\x64\vJoyInterface.dll",
];

/// `SetBtn(BOOL value, UINT rID, UCHAR nBtn) -> BOOL`.
type SetBtnFn = unsafe extern "C" fn(i32, u32, u8) -> i32;
/// Shared shape of `GetVJDStatus` / `AcquireVJD` / `ResetVJD` — `fn(UINT) -> int`.
type DeviceFn = unsafe extern "C" fn(u32) -> i32;
/// `RelinquishVJD(UINT rID) -> VOID`.
type RelinquishFn = unsafe extern "C" fn(u32);

/// Resolved entry points from a loaded `vJoyInterface.dll`. The `Library` is
/// held for the life of the program so the function pointers stay valid;
/// dropping it relinquishes the acquired device.
struct VJoyLib {
    _lib: Library,
    set_btn: SetBtnFn,
    relinquish: RelinquishFn,
}

impl VJoyLib {
    /// Loads the DLL, verifies vJoy is enabled, then resets and acquires
    /// device 1. Returns `None` — with a logged reason — if vJoy is unavailable
    /// for any reason, so the caller can carry on without it.
    fn acquire() -> Option<Self> {
        let mut loaded = None;
        for path in DLL_CANDIDATES {
            // SAFETY: loading a DLL runs its initialisers; vJoyInterface.dll is
            // a well-known system library with no unsafe load-time behaviour.
            match unsafe { Library::new(path) } {
                Ok(lib) => {
                    info!("vJoy: loaded {path}");
                    loaded = Some(lib);
                    break;
                }
                Err(e) => debug!("vJoy: could not load {path}: {e}"),
            }
        }
        let lib = match loaded {
            Some(lib) => lib,
            None => {
                warn!("vJoy: vJoyInterface.dll not found — vJoy buttons disabled.");
                return None;
            }
        };

        // SAFETY: every symbol below is a documented `vJoyInterface.dll` export
        // with the C signature declared in its type alias. Pointers are copied
        // out while `lib` stays alive in the returned struct.
        unsafe {
            let enabled = *lib.get::<unsafe extern "C" fn() -> i32>(b"vJoyEnabled\0").ok()?;
            let status = *lib.get::<DeviceFn>(b"GetVJDStatus\0").ok()?;
            let acquire = *lib.get::<DeviceFn>(b"AcquireVJD\0").ok()?;
            let reset = *lib.get::<DeviceFn>(b"ResetVJD\0").ok()?;
            let set_btn = *lib.get::<SetBtnFn>(b"SetBtn\0").ok()?;
            let relinquish = *lib.get::<RelinquishFn>(b"RelinquishVJD\0").ok()?;

            if enabled() == 0 {
                warn!("vJoy: driver reports not enabled — vJoy buttons disabled.");
                return None;
            }
            let stat = status(VJOY_DEVICE_ID);
            if stat != VJD_STAT_FREE && stat != VJD_STAT_OWN {
                warn!(
                    "vJoy: device {VJOY_DEVICE_ID} not available (status {stat}) — vJoy buttons disabled."
                );
                return None;
            }
            if acquire(VJOY_DEVICE_ID) == 0 {
                warn!("vJoy: failed to acquire device {VJOY_DEVICE_ID} — vJoy buttons disabled.");
                return None;
            }
            // Clear any button state left over from a previous session.
            reset(VJOY_DEVICE_ID);

            info!("vJoy: acquired device {VJOY_DEVICE_ID}.");
            Some(Self { _lib: lib, set_btn, relinquish })
        }
    }
}

impl Drop for VJoyLib {
    fn drop(&mut self) {
        // SAFETY: `relinquish` came from the still-loaded library held in `_lib`.
        unsafe { (self.relinquish)(VJOY_DEVICE_ID) };
        info!("vJoy: released device {VJOY_DEVICE_ID}.");
    }
}

/// Cheaply-cloneable, thread-safe handle to vJoy button output. Cloning shares
/// the one acquired vJoy device (the `Arc`); the device is relinquished once
/// the last clone drops.
///
/// The WinWing HID read threads each hold a clone so a bezel press can drive
/// vJoy straight from the read thread, without routing through the Bevy
/// schedule — see `docs/zzz_scratch/todo-11-decouple-input-from-render-loop.md`.
#[derive(Clone)]
pub struct VJoyHandle {
    lib: Arc<Option<VJoyLib>>,
}

impl VJoyHandle {
    /// Loads vJoy and takes hold of its device. Without vJoy, the buttons do nothing.
    pub(crate) fn acquire() -> Self {
        Self { lib: Arc::new(VJoyLib::acquire()) }
    }

    /// A handle with no device behind it.
    #[cfg(test)]
    pub(crate) fn unavailable() -> Self {
        Self { lib: Arc::new(None) }
    }

    /// True if a vJoy device was acquired and button output is live.
    pub fn available(&self) -> bool {
        self.lib.is_some()
    }

    /// Sets virtual button `vbutton` (1-based, matching the `VBUTTON_*` values
    /// in `star_citizen/const.py`) pressed or released. No-op when vJoy is
    /// unavailable. Safe to call from any thread.
    pub fn set_button(&self, vbutton: u32, pressed: bool) {
        let Some(lib) = self.lib.as_ref() else { return };
        // SAFETY: `set_btn` came from the still-loaded library held in `lib`;
        // the `Arc` keeps the library alive for as long as any handle exists.
        unsafe { (lib.set_btn)(pressed as i32, VJOY_DEVICE_ID, vbutton as u8) };
    }
}

/// Bevy resource exposing vJoy button output. Always present; when vJoy is
/// unavailable `set_button` is a no-op so callers never special-case it.
#[derive(Resource)]
pub struct VJoyOutput {
    handle: VJoyHandle,
}

impl VJoyOutput {
    /// True if a vJoy device was acquired and button output is live.
    pub fn available(&self) -> bool {
        self.handle.available()
    }

    /// Sets virtual button `vbutton` pressed or released — see
    /// [`VJoyHandle::set_button`].
    pub fn set_button(&self, vbutton: u32, pressed: bool) {
        self.handle.set_button(vbutton, pressed);
    }

    /// A cloneable handle to the same vJoy device, for threads that need to
    /// drive vJoy outside the Bevy schedule (the WinWing HID read threads).
    pub fn handle(&self) -> VJoyHandle {
        self.handle.clone()
    }
}

/// Loads vJoy and inserts the `VJoyOutput` resource.
pub struct VJoyPlugin;

impl Plugin for VJoyPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(VJoyOutput { handle: VJoyHandle::acquire() });
    }
}
