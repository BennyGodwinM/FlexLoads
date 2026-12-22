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

fn main() -> eframe::Result<()> {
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

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("FlexLoads - Aeroelastic Loads Workbench")
            .with_inner_size(if walkthrough.is_some() { [1600.0, 900.0] } else { [1560.0, 940.0] })
            .with_min_inner_size([1100.0, 680.0])
            .with_icon(Arc::new(winicon::window_icon())),
        ..Default::default()
    };
    eframe::run_native(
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
    )
}
