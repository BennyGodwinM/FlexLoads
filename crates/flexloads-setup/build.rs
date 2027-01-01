//! Build script of the installer.
//!
//! 1. Embeds the payload. `FLEXLOADS_PAYLOAD` names a folder that holds exactly what is to be
//!    installed (the build script of the project, `build.ps1 -Installer`, stages it). Every file
//!    in it is compiled into the installer with `include_bytes!`. Without the variable the
//!    installer still builds, with an empty payload, so `cargo build` of the whole workspace
//!    keeps working; such an installer says so when started and installs nothing.
//! 2. Provides the empty `libshlwapi.a` the Rust GNU toolchain lacks (see the workbench's
//!    build script for the explanation).
//! 3. Links the file icon and the version details.

use flexloads_core::winres::{self, FileInfo};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir).map(|r| r.filter_map(|e| e.ok()).map(|e| e.path()).collect()).unwrap_or_default();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(&p, base, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push((rel.to_string_lossy().replace('\\', "/"), p.clone()));
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=FLEXLOADS_PAYLOAD");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));

    let mut files = Vec::new();
    if let Ok(dir) = env::var("FLEXLOADS_PAYLOAD") {
        let dir = PathBuf::from(dir);
        if dir.is_dir() {
            walk(&dir, &dir, &mut files);
        } else {
            println!("cargo:warning=FLEXLOADS_PAYLOAD is not a folder: {}", dir.display());
        }
    }
    let mut code = String::from("/// (path inside the installation, contents)\npub static FILES: &[(&str, &[u8])] = &[\n");
    for (rel, abs) in &files {
        println!("cargo:rerun-if-changed={}", abs.display());
        writeln!(code, "    ({:?}, include_bytes!({:?})),", rel, abs.to_string_lossy()).unwrap();
    }
    code.push_str("];\n");
    fs::write(out.join("payload.rs"), code).expect("write payload.rs");

    if env::var("TARGET").unwrap_or_default().ends_with("windows-gnu") {
        fs::write(out.join("libshlwapi.a"), b"!<arch>\n").expect("write libshlwapi.a");
        println!("cargo:rustc-link-search=native={}", out.display());
        // The logo as the file icon, and the version details. Built without a payload, this
        // program is what gets installed as the uninstaller.
        let setup = format!("FlexLoads-{}-setup.exe", flexloads_core::VERSION);
        let info = if files.is_empty() { FileInfo { description: "FlexLoads uninstaller", file_name: "uninstall.exe", icon: true } } else { FileInfo { description: "FlexLoads installer", file_name: &setup, icon: true } };
        let resources = out.join("resources.o");
        fs::write(&resources, winres::object(&info)).expect("write resources.o");
        println!("cargo:rustc-link-arg-bins={}", resources.display());
    }
}
