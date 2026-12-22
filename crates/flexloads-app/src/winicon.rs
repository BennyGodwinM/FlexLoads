//! The FlexLoads window icon. Shared with the installer, which also writes it out as an .ico file.

use eframe::egui;

/// Draws the window icon procedurally (a swept wing on a blue tile), so no resource compiler
/// is needed in the build.
pub fn window_icon() -> egui::IconData {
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
