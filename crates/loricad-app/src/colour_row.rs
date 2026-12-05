//! One row for a colour the user may override: a swatch that opens the
//! picker, what it is now, and an icon to go back to the default. The same
//! row serves every colour setting, so they read alike.

use eframe::egui;
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

/// `#RRGGBB`.
pub fn hex(rgb: [u8; 3]) -> String {
    let [r, g, b] = rgb;
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Edit `value`, where `None` is the default `default`, described as
/// `default_text` while it is in force. A `warn` text puts a warning sign
/// after the row that says it on hover; true is returned when it is clicked.
pub fn row(
    ui: &mut egui::Ui,
    theme: &Theme,
    value: &mut Option<[u8; 3]>,
    default: [u8; 3],
    default_text: &str,
    hover: &str,
    warn: Option<&str>,
) -> bool {
    ui.horizontal(|ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        let mut rgb = value.unwrap_or(default);
        if ui
            .color_edit_button_srgb(&mut rgb)
            .on_hover_text(hover)
            .changed()
        {
            *value = Some(rgb);
        }
        match value {
            Some(rgb) => ui.label(hex(*rgb)),
            None => ui.weak(format!("{default_text} {}", hex(default))),
        };
        ui.add_enabled_ui(value.is_some(), |ui| {
            // An icon, not a word: the row stays narrow in every language.
            let tip = t!("Reset");
            if widgets::icon_button(ui, theme, loricad_ui::icons::COLOUR_RESET, &tip).clicked() {
                *value = None;
            }
        });
        warn.is_some_and(|text| warning_sign(ui, text))
    })
    .inner
}

/// A small amber warning sign that says `text` when hovered and is true when
/// clicked.
fn warning_sign(ui: &mut egui::Ui, text: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(16.0), egui::Sense::click());
    loricad_ui::icon_set::paint(
        ui.painter(),
        rect.center(),
        egui::Align2::CENTER_CENTER,
        loricad_ui::icons::DIALOG_WARNING,
        15.0,
        egui::Color32::from_rgb(235, 170, 40),
    );
    let response = response.on_hover_text(text);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

#[cfg(test)]
mod tests {
    use super::hex;

    #[test]
    fn hex_is_upper_case_and_padded() {
        assert_eq!(hex([0, 10, 255]), "#000AFF");
    }
}
