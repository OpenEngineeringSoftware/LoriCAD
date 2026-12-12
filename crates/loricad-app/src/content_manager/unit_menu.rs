//! A drawing block's unit in its details, with a pencil beside it that
//! opens the list of units: choosing one puts the block in that unit. And
//! the unit an import puts the blocks in.

use eframe::egui;
use loricad_core::InsertUnits;
use loricad_ui::{icons, Theme};

use super::chrome::icon_button;
use loricad_ui::key;
use rust_i18n::t;

/// What the unit shows as, beside a block's name.
pub(super) fn unit_text(unit: InsertUnits) -> String {
    if unit == InsertUnits::UNITLESS {
        rust_i18n::t!("unitless").into_owned()
    } else {
        loricad_ui::i18n::tr(unit.label()).into_owned()
    }
}

/// The unit, then its pencil and list. Returns the unit chosen this frame,
/// and whether the list is open (keys then belong to it: Escape closes it).
pub(super) fn unit_with_pencil(
    ui: &mut egui::Ui,
    theme: &Theme,
    unit: InsertUnits,
) -> (Option<InsertUnits>, bool) {
    ui.weak(unit_text(unit));
    let tip = key!("Change the block's unit");
    let pencil = icon_button(ui, theme, icons::CONTENT_RENAME, false, true, tip);
    let mut chosen = None;
    // Not on any click: the list scrolls, and a click on its bar must not close it.
    let close = egui::PopupCloseBehavior::CloseOnClickOutside;
    let popup = egui::Popup::from_toggle_button_response(&pencil)
        .id(egui::Id::unique("content_manager_unit_menu"))
        .close_behavior(close);
    let id = popup.get_id();
    popup.show(|ui| {
        ui.set_min_width(170.0);
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                for choice in InsertUnits::all() {
                    if ui
                        .selectable_label(choice == unit, choice.label())
                        .clicked()
                    {
                        chosen = Some(choice);
                        ui.close();
                    }
                }
            });
    });
    (chosen, egui::Popup::is_id_open(ui.ctx(), id))
}

/// The unit the blocks are put in: the file's, or one chosen for a file
/// whose unit is missing or wrong.
pub(super) fn unit_choice(ui: &mut egui::Ui, draft: &mut super::import::ImportDraft) {
    let kept = match draft.file_unit() {
        Some(unit) => t!("As in the file (%{unit})", unit = unit_text(unit)),
        None => t!("As in the file (each block its own)"),
    };
    let shown = draft.unit.map_or_else(|| kept.to_string(), unit_text);
    egui::ComboBox::from_id_salt("cm_block_import_unit")
        .selected_text(shown)
        .height(260.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut draft.unit, None, kept);
            for choice in InsertUnits::all() {
                ui.selectable_value(&mut draft.unit, Some(choice), unit_text(choice));
            }
        });
}
