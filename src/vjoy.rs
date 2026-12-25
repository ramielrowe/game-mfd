//! vJoy virtual-joystick output.
//!
//! Translating MFD bezel presses into a virtual game controller is the whole
//! point of this app, and vJoy is that virtual controller. We call into
//! `vJoyInterface.dll`, loaded at runtime with `libloading`, so the app still
//! starts cleanly on a machine without vJoy installed — vJoy buttons simply go
//! inert, the same way the WinWing HID path degrades when no MFD is attached.

use std::mem::ManuallyDrop;
use std::sync::Arc;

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

/// Resolved entry points from a loaded `vJoyInterface.dll`. Dropping it gives
/// the device back, but never unloads the DLL. That one starts threads of its own
/// which never end, and they would crash the program once their code is gone.
struct VJoyLib {
    _lib: ManuallyDrop<Library>,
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
            // From here on, as a device that can't be had may have started a thread too.
            Some(lib) => ManuallyDrop::new(lib),
            None => {
                warn!("vJoy: vJoyInterface.dll not found — vJoy buttons disabled.");
                return None;
            }
        };

        // SAFETY: every symbol below is a documented `vJoyInterface.dll` export
        // with the C signature declared in its type alias. Pointers are copied
        // out, and stay good as `lib` is never unloaded.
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
        // SAFETY: `relinquish` came from the library, which is never unloaded.
        unsafe { (self.relinquish)(VJOY_DEVICE_ID) };
        info!("vJoy: released device {VJOY_DEVICE_ID}.");
    }
}

/// Cheaply-cloneable, thread-safe handle to vJoy button output. Cloning shares
/// the one acquired vJoy device (the `Arc`); the device is relinquished once
/// the last clone drops.
///
/// The WinWing HID read threads each hold a clone so a bezel press can drive
/// vJoy straight from the read thread, without waiting for a
/// frame of the app. See `docs/zzz_scratch/todo-11-decouple-input-from-render-loop.md`.
#[derive(Clone)]
pub struct VJoyHandle {
    lib: Arc<Option<VJoyLib>>,
    /// Gets what a test sets, in place of the device.
    #[cfg(test)]
    sets: Option<crossbeam_channel::Sender<(u32, bool)>>,
}

impl VJoyHandle {
    /// Loads vJoy and takes hold of its device. Without vJoy, the buttons do nothing.
    pub(crate) fn acquire() -> Self {
        Self {
            lib: Arc::new(VJoyLib::acquire()),
            #[cfg(test)]
            sets: None,
        }
    }

    /// A handle with no device behind it.
    #[cfg(test)]
    pub(crate) fn unavailable() -> Self {
        Self { lib: Arc::new(None), sets: None }
    }

    /// A handle that tells the test which buttons are set. That ends when the last clone is
    /// gone, which is when a real device would be given back.
    #[cfg(test)]
    pub(crate) fn recording() -> (Self, crossbeam_channel::Receiver<(u32, bool)>) {
        let (sets, seen) = crossbeam_channel::unbounded();
        (Self { lib: Arc::new(None), sets: Some(sets) }, seen)
    }

    /// Sets virtual button `vbutton` (1-based, matching the `VBUTTON_*` values
    /// in `star_citizen/const.py`) pressed or released. No-op when vJoy is
    /// unavailable. Safe to call from any thread.
    pub fn set_button(&self, vbutton: u32, pressed: bool) {
        #[cfg(test)]
        if let Some(sets) = &self.sets {
            let _ = sets.send((vbutton, pressed));
        }
        let Some(lib) = self.lib.as_ref() else { return };
        // SAFETY: `set_btn` came from the library, which is never unloaded. The `Arc` keeps
        // the device for as long as any handle exists.
        unsafe { (lib.set_btn)(pressed as i32, VJOY_DEVICE_ID, vbutton as u8) };
    }
}
