//! Build script of the command-line program: links its version details, so the file says what
//! it is and which version. It has no file icon.

use flexloads_core::winres::{self, FileInfo};
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("TARGET").unwrap_or_default().ends_with("windows-gnu") {
        let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
        let info = FileInfo { description: "FlexLoads command-line runner", file_name: "flexloads-cli.exe", icon: false };
        let resources = out.join("resources.o");
        fs::write(&resources, winres::object(&info)).expect("write resources.o");
        println!("cargo:rustc-link-arg-bins={}", resources.display());
    }
}
