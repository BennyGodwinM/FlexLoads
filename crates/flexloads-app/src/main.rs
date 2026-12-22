//! FlexLoads workbench entry point.
//!
//!   FlexLoads.exe                      start with the example project
//!   FlexLoads.exe <project.json>       open a project
//!   FlexLoads.exe --selfcheck <dir>    scripted UI smoke test: drives the workbench through
//!                                      every page and writes a screenshot of each into <dir>

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod learn;
mod panels;
mod selfcheck;
mod settings;
mod theme;
mod update;
mod view3d;
mod views;

use eframe::egui;
use std::path::PathBuf;
use std::sync::Arc;

/// Draws the window icon procedurally (a swept wing on a blue tile), so no resource compiler
/// is needed in the build.
fn window_icon() -> egui::IconData {
    const N: usize = 64;
    let wing: [(f32, f32); 4] = [(8.0, 44.0), (56.0, 14.0), (56.0, 24.0), (30.0, 46.0)];
    let inside = |x: f32, y: f32| {
        let mut c = false;
        let mut j = wing.len() - 1;
        for i in 0..wing.len() {
            let (xi, yi) = wing[i];
            let (xj, yj) = wing[j];
            if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                c = !c;
            }
            j = i;
        }
        c
    };
    let mut rgba = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // Rounded tile.
            let (dx, dy) = ((fx - 32.0).abs() - 22.0, (fy - 32.0).abs() - 22.0);
            let d = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
            let alpha = ((10.0 - d).clamp(0.0, 1.0) * 255.0) as u8;
            // 2x2 supersampling of the wing for smooth edges.
            let mut cover = 0.0;
            for (ox, oy) in [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] {
                if inside(fx + ox, fy + oy) {
                    cover += 0.25;
                }
            }
            let t = fy / N as f32;
            let base = [0x1f as f32 + 20.0 * (1.0 - t), 0x5f as f32 + 30.0 * (1.0 - t), 0xb4 as f32 + 20.0 * (1.0 - t)];
            for b in base {
                rgba.push((b + (250.0 - b) * cover) as u8);
            }
            rgba.push(alpha);
        }
    }
    egui::IconData { rgba, width: N as u32, height: N as u32 }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut project: Option<PathBuf> = None;
    let mut selfcheck: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--selfcheck" {
            i += 1;
            selfcheck = Some(PathBuf::from(args.get(i).map(|s| s.as_str()).unwrap_or("selfcheck")));
        } else if !args[i].starts_with("--") {
            project = Some(PathBuf::from(&args[i]));
        }
        i += 1;
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("FlexLoads - Aeroelastic Loads Workbench")
            .with_inner_size([1560.0, 940.0])
            .with_min_inner_size([1100.0, 680.0])
            .with_icon(Arc::new(window_icon())),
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
