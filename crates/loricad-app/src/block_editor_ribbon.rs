//! The Block panel of the Block Editor's tab: the name of the block being
//! edited and its unit, both of which can be changed there. Like every other
//! change in the editor, they wait in the editor's drawing until BSAVE, and
//! Undo takes them back:
//!
//! - the unit: in the editor the drawing's insert unit is the block's
//!   (`Document::block_editor_document`), so changing it is an ordinary unit
//!   change of the editor's drawing. The references already placed keep
//!   their size, as in AutoCAD;
//! - the name: it is changed in the editor's copy of the block, which
//!   `Document::block_edit_save` reads. The pencil turns the name into a
//!   field; Enter takes it, Escape or a click elsewhere leaves it.

use std::sync::Arc;

use eframe::egui::{self, Align2, FontId, Rect, Ui};
use loricad_commands::SetBlocks;
use loricad_core::block::block_name_problem;
use loricad_core::{Document, InsertUnits};
use loricad_ui::i18n::tr;
use loricad_ui::{icon_set, icons, key, menu, Theme};
use rust_i18n::t;

use crate::ribbon_def::{BLOCK_NAME, BLOCK_UNIT};
use crate::state::{AppState, Doc};

/// Room for the "Name:" and "Unit:" labels.
const LABEL_W: f32 = 52.0;
/// Room for the pencil at the right of the name.
const PENCIL_W: f32 = 24.0;

/// What the Block panel asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum BlockPanelEdit {
    Unit(InsertUnits),
    Name(String),
}

impl AppState {
    pub fn apply_block_panel_edit(&mut self, edit: BlockPanelEdit) {
        match edit {
            BlockPanelEdit::Unit(unit) => self.set_edited_block_unit(unit),
            BlockPanelEdit::Name(name) => {
                if let Err(why) = self.rename_edited_block(&name) {
                    self.tell(crate::why_language::wording(why));
                }
            }
        }
    }

    /// Put the block in the Block Editor in `unit`, as one undo step of the
    /// editor's drawing.
    pub fn set_edited_block_unit(&mut self, unit: InsertUnits) {
        if !self.in_block_editor() {
            return;
        }
        let mut units = self.units();
        units.insert = unit;
        self.set_units(units);
    }

    /// The name the block in the Block Editor is saved under: the one
    /// changed in the ribbon, if it was, else its own.
    pub fn edited_block_name(&self) -> Option<String> {
        let doc = &self.docs[self.active];
        let edit = doc.block_edit.as_ref()?;
        Some(
            doc.session
                .document()
                .block(edit.block)
                .map_or_else(|| edit.name.clone(), |b| b.name.clone()),
        )
    }

    /// Whether the block in the Block Editor can be renamed there: not the
    /// block of a block file, which is the file's.
    pub fn can_rename_edited_block(&self) -> bool {
        self.can_bsave_as()
    }

    /// Give the block in the Block Editor the name `name`, as one undo step
    /// of the editor's drawing; BSAVE writes it into the drawing. Refused
    /// when it cannot be a block's name or another block has it.
    pub fn rename_edited_block(&mut self, name: &str) -> Result<(), &'static str> {
        let name = name.trim();
        if !self.can_rename_edited_block() {
            return Err(key!("The block being edited is no longer in the drawing."));
        }
        let doc = &self.docs[self.active];
        let Some(edit) = doc.block_edit.as_ref() else {
            return Err(key!("The block being edited is no longer in the drawing."));
        };
        if let Some(problem) = block_name_problem(name) {
            return Err(problem);
        }
        let (editor, drawing) = (doc.session.document(), edit.drawing.document());
        let taken = |d: &Document| d.block_named(name).is_some_and(|b| b.id != edit.block);
        if taken(editor) || taken(drawing) {
            return Err(key!("Another block of the drawing already has that name."));
        }
        // After BSAVEAS to a new block, the editor has no copy of it yet.
        let Some(mut def) = editor
            .block(edit.block)
            .or_else(|| drawing.block(edit.block))
            .map(|b| (**b).clone())
        else {
            return Err(key!("The block being edited is no longer in the drawing."));
        };
        if def.name == name {
            return Ok(());
        }
        def.name = name.to_owned();
        let def = Arc::new(def);
        let mut blocks = editor.blocks().to_vec();
        match blocks.iter_mut().find(|b| b.id == def.id) {
            Some(slot) => *slot = def,
            None => blocks.push(def),
        }
        self.perform(SetBlocks::new("Rename block", blocks));
        Ok(())
    }
}

/// Draw the control of a Block panel slot; returns the change made, if any.
pub(crate) fn slot(
    ui: &mut Ui,
    theme: &Theme,
    id: egui::Id,
    slot: &str,
    state: &AppState,
) -> Option<BlockPanelEdit> {
    let doc: &Doc = &state.docs[state.active];
    doc.block_edit.as_ref()?;
    let rect = ui.max_rect();
    let label = if slot == BLOCK_NAME {
        t!("Name:")
    } else {
        t!("Unit:")
    };
    ui.painter().text(
        egui::pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        theme.colors.text_weak,
    );
    let area = Rect::from_min_max(egui::pos2(rect.left() + LABEL_W, rect.top()), rect.max);
    match slot {
        BLOCK_NAME => name_field(ui, theme, id, area, state),
        BLOCK_UNIT => {
            let units: Vec<InsertUnits> = InsertUnits::all().collect();
            let entries: Vec<String> = units.iter().map(|u| tr(u.label()).into_owned()).collect();
            let unit = doc.session.document().units().insert;
            let current = units.iter().position(|u| *u == unit);
            let text = current.map_or("", |i| entries[i].as_str());
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
            let picked = menu::combo(&mut child, theme, id, area.size(), text, &entries, current)?;
            units
                .get(picked)
                .copied()
                .filter(|u| *u != unit)
                .map(BlockPanelEdit::Unit)
        }
        _ => None,
    }
}

/// The block's name with the pencil at its right; while the pencil is on,
/// a field in its place.
fn name_field(
    ui: &mut Ui,
    theme: &Theme,
    id: egui::Id,
    area: Rect,
    state: &AppState,
) -> Option<BlockPanelEdit> {
    let name = state.edited_block_name()?;
    let typing_id = id.with("typing");
    let mut typing: Option<String> = ui.data(|d| d.get_temp(typing_id));
    let (text_area, pencil_area) = (
        Rect::from_min_max(area.min, egui::pos2(area.right() - PENCIL_W, area.bottom())),
        Rect::from_min_max(egui::pos2(area.right() - PENCIL_W, area.top()), area.max),
    );
    // The name and the pencil sit on the row's middle, as the labels do.
    let centred = egui::Layout::left_to_right(egui::Align::Center);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text_area).layout(centred));
    let mut made = None;
    match typing.as_mut() {
        Some(text) => {
            let field =
                child.add(egui::TextEdit::singleline(text).desired_width(text_area.width() - 4.0));
            if !field.has_focus() && !field.lost_focus() {
                field.request_focus();
            }
            if field.lost_focus() {
                if child.input(|i| i.key_pressed(egui::Key::Enter)) && text.trim() != name {
                    made = Some(BlockPanelEdit::Name(text.trim().to_owned()));
                }
                typing = None;
            }
        }
        None => {
            child
                .add(
                    egui::Label::new(egui::RichText::new(&name).strong().color(theme.colors.text))
                        .truncate(),
                )
                .on_hover_text(&name);
        }
    }
    // A square as high as the row, on its middle: the usual icon button is
    // taller than a ribbon row and would hang below the name.
    let side = area.height().min(PENCIL_W);
    let pencil_area = Rect::from_center_size(pencil_area.center(), egui::vec2(side, side));
    let mut pencil = ui.new_child(egui::UiBuilder::new().max_rect(pencil_area));
    if !state.can_rename_edited_block() {
        pencil.disable();
    }
    // Frameless until hovered, as `icon_set::icon_button`.
    let inactive = &mut pencil.style_mut().visuals.widgets.inactive;
    inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
    inactive.bg_stroke = egui::Stroke::NONE;
    let tip = t!("Rename the block (saved with Save Block)");
    let button = icon_set::Icon::new(icons::BLOCK_RENAME, 14.0)
        .button()
        .padding(((side - 14.0) / 2.0).max(0.0));
    if pencil
        .put(pencil_area, button)
        .on_hover_text(tip.as_ref())
        .clicked()
    {
        typing = match typing {
            Some(_) => None,
            None => Some(name),
        };
    }
    ui.data_mut(|d| {
        if let Some(text) = typing {
            d.insert_temp(typing_id, text);
        } else {
            d.remove::<String>(typing_id);
        }
    });
    made
}
