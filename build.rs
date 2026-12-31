//! Puts `windows.manifest` into the programs, for the looks of the window with the settings.

use std::env;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=windows.manifest");
    // Only the linker of Microsoft knows these. With another one the window looks older.
    if env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        let folder = env::var("CARGO_MANIFEST_DIR").expect("cargo sets it");
        let manifest = Path::new(&folder).join("windows.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", manifest.display());
    }
}
