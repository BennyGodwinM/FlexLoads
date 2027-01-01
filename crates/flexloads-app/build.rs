//! Build script for the workbench.
//!
//! The Rust GNU toolchain bundles only a subset of the MinGW import libraries and has no
//! `libshlwapi.a`, which one dependency (`webbrowser`, used for hyperlinks) asks the linker for.
//! The single function it needs is already provided by the Windows API import library that the
//! `windows-sys` crates ship, so an empty archive named `libshlwapi.a` is enough to satisfy the
//! `-lshlwapi` request. A full MinGW installation has the real library; either one links fine.

use flexloads_core::winres::{self, FileInfo};
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("TARGET").unwrap_or_default().ends_with("windows-gnu") {
        let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
        // An `ar` archive with no members is just the 8-byte magic string.
        fs::write(out.join("libshlwapi.a"), b"!<arch>\n").expect("write libshlwapi.a");
        println!("cargo:rustc-link-search=native={}", out.display());
        // The logo as the file icon, and the version details.
        let resources = out.join("resources.o");
        let info = FileInfo { description: "FlexLoads workbench", file_name: "FlexLoads.exe", icon: true };
        fs::write(&resources, winres::object(&info)).expect("write resources.o");
        println!("cargo:rustc-link-arg-bins={}", resources.display());
    }
}
