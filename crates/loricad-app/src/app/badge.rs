//! The LoriCAD badge as a texture made once from its SVG: `badge_logo.svg` on a
//! light theme, and `badge_logo_reversed.svg` (a light rim, for a dark surface)
//! on a dark one.

use eframe::egui;

/// The texture at exactly `px` square pixels, made on first use at that size
/// and kept in egui's memory. Drawn 1:1 on screen, so its edges stay crisp
/// where scaling a larger picture down would shimmer.
fn texture(ctx: &egui::Context, px: u32, dark: bool) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("loricad_badge_texture", px, dark));
    if let Some(handle) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(handle);
    }
    let svg: &[u8] = if dark {
        include_bytes!("../../../../assets/badge_logo_reversed.svg")
    } else {
        include_bytes!("../../../../assets/badge_logo.svg")
    };
    let rgba = loricad_ui::icon_set::rgba(svg, px).ok()?;
    let side = px as usize;
    let image = egui::ColorImage::from_rgba_unmultiplied([side, side], &rgba);
    let handle = ctx.load_texture("loricad_badge", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
    Some(handle)
}

/// Paint the badge into `rect`, snapped to whole screen pixels. `dark` is
/// whether it sits on a dark surface.
pub(super) fn paint(painter: &egui::Painter, rect: egui::Rect, dark: bool) {
    let ppp = painter.ctx().pixels_per_point();
    let px = (rect.width().min(rect.height()) * ppp).round().max(1.0);
    let Some(texture) = texture(painter.ctx(), px as u32, dark) else {
        return;
    };
    let side = px / ppp;
    let min = egui::pos2(
        ((rect.center().x - side / 2.0) * ppp).round() / ppp,
        ((rect.center().y - side / 2.0) * ppp).round() / ppp,
    );
    let square = egui::Rect::from_min_size(min, egui::vec2(side, side));
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.image(texture.id(), square, uv, egui::Color32::WHITE);
}
