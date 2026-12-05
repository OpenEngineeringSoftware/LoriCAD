//! What the window offers on a block of the open drawing ("This drawing").

use eframe::egui;
use loricad_core::BlockId;

use super::actions::{Action, Taken};
use super::contents::{tile, Picture};
use super::list::{empty_state, list_header, list_row, list_widths};
use super::snapshot::Snapshot;
use super::{Editing, Env, Selected, View, Window};
use crate::block_export::Exported;
use loricad_ui::{key, Theme};
use rust_i18n::t;

/// The right-click menu of a block of the drawing.
pub(super) fn drawing_menu(ui: &mut egui::Ui, id: BlockId, name: &str, actions: &mut Vec<Action>) {
    if ui.button(t!("Insert")).clicked() {
        actions.push(Action::InsertDrawing(name.to_owned()));
        ui.close();
    }
    if ui.button(t!("Add to library")).clicked() {
        actions.push(Action::AddFromDrawing(name.to_owned(), Taken::Cancel));
        ui.close();
    }
    if ui.button(t!("Rename")).clicked() {
        actions.extend(rename(id, name));
        ui.close();
    }
    if ui.button(t!("Export...")).clicked() {
        actions.push(Action::Export(Exported::Drawing(name.to_owned())));
        ui.close();
    }
}

/// Choose the block and open the name bar on its name.
pub(super) fn rename(id: BlockId, name: &str) -> [Action; 2] {
    [
        Action::Select(Selected::Drawing(name.to_owned())),
        Action::Edit(Some(Editing::RenameDrawingBlock {
            id,
            text: name.to_owned(),
        })),
    ]
}

impl Window {
    pub(super) fn drawing_items(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        env: &Env,
        snap: &Snapshot,
        actions: &mut Vec<Action>,
    ) {
        if snap.drawing.is_empty() {
            let plain = key!("This drawing has no blocks. Make one with BLOCK.");
            empty_state(ui, theme, snap.narrowed, plain);
            return;
        }
        if self.view == View::List {
            self.drawing_rows(ui, theme, snap, actions);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            for block in &snap.drawing {
                let selected = self.selected == Selected::Drawing(block.name.clone());
                let texture = self
                    .thumbs
                    .drawing_block(ui.ctx(), env, &block.name, block.id);
                let picture = match &texture {
                    Ok(Some(t)) => Picture::Texture(t),
                    Ok(None) => Picture::Empty,
                    Err(()) => Picture::Pending,
                };
                let response = tile(ui, theme, &block.name, selected, picture);
                if response.clicked() {
                    actions.push(Action::Select(Selected::Drawing(block.name.clone())));
                }
                let name = block.name.clone();
                if response.double_clicked() {
                    actions.push(Action::InsertDrawing(name.clone()));
                }
                response.context_menu(|ui| drawing_menu(ui, block.id, &name, actions));
            }
        });
    }

    /// The blocks of the drawing as a list: name, how many times each is
    /// inserted, and whether the library has one of that name.
    fn drawing_rows(
        &self,
        ui: &mut egui::Ui,
        theme: &Theme,
        snap: &Snapshot,
        actions: &mut Vec<Action>,
    ) {
        let widths = list_widths(ui);
        let names = [key!("Name"), key!("References"), key!("In library")];
        list_header(ui, theme, widths, names);
        for block in &snap.drawing {
            let selected = self.selected == Selected::Drawing(block.name.clone());
            let references = block.references.to_string();
            let library = if block.in_library {
                t!("Yes")
            } else {
                "".into()
            };
            let cells = [block.name.as_str(), references.as_str(), &library];
            let response = list_row(ui, theme, widths, selected, cells, None);
            if response.clicked() {
                actions.push(Action::Select(Selected::Drawing(block.name.clone())));
            }
            let name = block.name.clone();
            if response.double_clicked() {
                actions.push(Action::InsertDrawing(name.clone()));
            }
            response.context_menu(|ui| drawing_menu(ui, block.id, &name, actions));
        }
    }
}
