//! FlexLoads workbench entry point.
//!
//!   FlexLoads.exe                      start with the example project
//!   FlexLoads.exe <project.json>       open a project
//!   FlexLoads.exe --walkthrough <dir>  renders the frames of the worked-examples video
//!   FlexLoads.exe --selfcheck <dir>    scripted UI smoke test: drives the workbench through
//!                                      every page and writes a screenshot of each into <dir>

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod learn;
mod panels;
mod png;
mod selfcheck;
mod settings;
mod theme;
mod update;
mod view3d;
mod views;
mod winicon;

use eframe::egui;
use std::path::PathBuf;
use std::sync::Arc;

/// What to tell the user when the window could not be opened.
fn startup_error_message(error: &str) -> String {
    let advice = flexloads_core::opengl_advice(error).map(|a| format!("{}\n\n", a)).unwrap_or_default();
    format!(
        "FlexLoads could not open its window.\n\n\
         {}The command-line program, flexloads-cli, works without graphics.\n\n\
         Original error: {}",
        advice, error
    )
}

#[cfg(windows)]
fn show_error(text: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(owner: *mut std::ffi::c_void, text: *const u16, caption: *const u16, flags: u32) -> i32;
    }
    const MB_ICONERROR: u32 = 0x10;
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (text, caption) = (wide(text), wide("FlexLoads"));
    // SAFETY: both strings are NUL-terminated and outlive the call; a null owner is allowed.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_ICONERROR);
    }
}

#[cfg(not(windows))]
fn show_error(_text: &str) {}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut project: Option<PathBuf> = None;
    let mut selfcheck: Option<PathBuf> = None;
    let mut walkthrough: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--selfcheck" {
            i += 1;
            selfcheck = Some(PathBuf::from(args.get(i).map(|s| s.as_str()).unwrap_or("selfcheck")));
        } else if args[i] == "--walkthrough" {
            i += 1;
            walkthrough = Some(PathBuf::from(args.get(i).map(|s| s.as_str()).unwrap_or("walkthrough")));
        } else if !args[i].starts_with("--") {
            project = Some(PathBuf::from(&args[i]));
        }
        i += 1;
    }

    // The scripted modes run unattended: they never open a dialog or tidy the user's files.
    let interactive = selfcheck.is_none() && walkthrough.is_none();
    if interactive {
        update::clean_downloads();
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("FlexLoads - Aeroelastic Loads Workbench")
            .with_inner_size(if walkthrough.is_some() { [1600.0, 900.0] } else { [1560.0, 940.0] })
            .with_min_inner_size([1100.0, 680.0])
            .with_icon(Arc::new(winicon::window_icon())),
        ..Default::default()
    };
    let result = eframe::run_native(
        "FlexLoads",
        options,
        Box::new(move |cc| {
            let mut app = app::App::new(cc);
            if let Some(path) = project {
                app.open_path(path);
            }
            if let Some(dir) = walkthrough {
                // Frames for the worked-examples video, in the dark theme.
                app.script = Some(selfcheck::Script::walkthrough(dir));
                app.th = theme::Theme::new(true);
                app.th.apply(&cc.egui_ctx);
            }
            if let Some(dir) = selfcheck {
                app.script = Some(selfcheck::Script::new(dir));
                // The script assumes it starts in the light theme, whatever the saved preference.
                app.th = theme::Theme::new(false);
                app.th.apply(&cc.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = result {
        let message = startup_error_message(&format!("{:?}", e));
        eprintln!("{}", message);
        if interactive {
            show_error(&message);
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_opengl_is_explained() {
        let error = r#"OpenGL(PainterError("egui_glow requires opengl 2.0+. "))"#;
        let message = startup_error_message(error);
        for part in ["OpenGL 2.0 or newer", "virtual machines", "remote desktop", "Update the graphics driver", "flexloads-cli", error] {
            assert!(message.contains(part), "missing: {}", part);
        }
    }

    #[test]
    fn other_startup_errors_keep_their_text() {
        let message = startup_error_message("AppCreation(\"out of memory\")");
        assert!(message.starts_with("FlexLoads could not open its window."));
        assert!(message.contains("flexloads-cli, works without graphics"));
        assert!(message.ends_with("Original error: AppCreation(\"out of memory\")"));
        assert!(!message.to_ascii_lowercase().contains("opengl") && !message.contains("graphics driver"));
    }
}
