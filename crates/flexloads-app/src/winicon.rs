//! The FlexLoads logo as a window icon and as a texture. Shared with the installer, which also
//! writes it out as an .ico file. The drawing itself is in `flexloads_core::logo`.

use eframe::egui;

/// The window and taskbar icon.
pub fn window_icon() -> egui::IconData {
    const N: usize = 64;
    egui::IconData { rgba: flexloads_core::logo::rgba(N), width: N as u32, height: N as u32 }
}

/// The logo as a texture for drawing inside the window. Made once and kept by the context.
#[allow(dead_code)]
pub fn texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("flexloads_logo_texture");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    const N: usize = 192;
    let image = egui::ColorImage::from_rgba_unmultiplied([N, N], &flexloads_core::logo::rgba(N));
    let t = ctx.load_texture("flexloads_logo", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}
