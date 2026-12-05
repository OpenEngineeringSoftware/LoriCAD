//! The right-click menu of a library block.

use eframe::egui;
use loricad_content::blocks_payload::BlockUuid;
use rust_i18n::t;

use super::actions::Action;
use super::{Editing, Selected};
use crate::block_export::Exported;

/// Insert, favourite, rename, export or delete a library block.
pub(super) fn library_menu(
    ui: &mut egui::Ui,
    id: BlockUuid,
    name: &str,
    favourite: bool,
    actions: &mut Vec<Action>,
) {
    if ui.button(t!("Insert")).clicked() {
        actions.push(Action::Insert(id));
        ui.close();
    }
    let star = if favourite {
        t!("Remove from Favourites")
    } else {
        t!("Add to Favourites")
    };
    if ui.button(star).clicked() {
        actions.push(Action::Favourite(id, !favourite));
        ui.close();
    }
    if ui.button(t!("Rename")).clicked() {
        actions.push(Action::Select(Selected::Block(id)));
        actions.push(Action::Edit(Some(Editing::RenameBlock {
            id,
            text: name.to_owned(),
        })));
        ui.close();
    }
    if ui.button(t!("Export...")).clicked() {
        actions.push(Action::Export(Exported::Library(id)));
        ui.close();
    }
    if ui.button(t!("Delete")).clicked() {
        actions.push(Action::Delete(id));
        ui.close();
    }
}
