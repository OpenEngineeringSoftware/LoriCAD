//! The parameter or action picked in the Block Editor: what a click picks,
//! the Properties rows that edit it, and Delete.
//!
//! The schema is no object (see `loricad-canvas`'s `dynamic_overlay.rs`), so
//! the pick is kept in the drawing's view (which draws it), not the
//! selection, and a click on an object or on nothing drops it. Every change swaps the whole schema in one undo
//! step (`SetBlockEditorDynamic`); the pick follows the item's id, so it
//! survives a rename and goes with an undo that removes the item.

use loricad_commands::{SetBlockEditorDynamic, Wording};
use loricad_core::block::{ActionEdit, ActionId, DynamicItem, Handle, ParameterEdit, ParameterId};
use loricad_core::Point;
use loricad_ui::key;

use crate::state::AppState;

/// A change the Properties panel asks for on the picked item.
#[derive(Clone, Debug, PartialEq)]
pub enum SchemaEdit {
    Parameter(ParameterId, ParameterEdit),
    Action(ActionId, ActionEdit),
    /// A point of the item typed in a row: where its handle goes.
    Move(DynamicItem, Handle, Point),
}

impl AppState {
    /// The picked parameter or action, if the Block Editor is open and still
    /// has it.
    pub fn schema_pick(&self) -> Option<DynamicItem> {
        let doc = &self.docs[self.active];
        let schema = doc.session.document().block_editor_dynamic()?;
        doc.view.schema_pick().filter(|item| schema.contains(*item))
    }

    /// Something Esc would deselect: objects, or a parameter or action.
    pub(crate) fn has_selection_or_pick(&self) -> bool {
        let doc = &self.docs[self.active];
        !doc.selection.is_empty() || self.schema_pick().is_some()
    }

    /// Esc with nothing running: nothing selected, nothing picked.
    pub(crate) fn clear_selection_and_pick(&mut self) {
        let doc = &mut self.docs[self.active];
        doc.selection.clear();
        doc.view.set_schema_pick(None);
    }

    /// A click in the Block Editor: it picks `item` (and leaves the objects
    /// selected unselected), or, hitting an object or nothing, drops the
    /// pick. Ignored while a command runs, which owns the clicks.
    pub fn click_schema(&mut self, item: Option<DynamicItem>) {
        if self.command_running() {
            return;
        }
        let doc = &mut self.docs[self.active];
        match item {
            Some(item) if doc.block_edit.is_some() => {
                doc.view.set_schema_pick(Some(item));
                doc.selection.clear();
            }
            _ => {
                doc.view.set_schema_pick(None);
            }
        }
    }

    /// Erase takes the picked parameter, or action, out of the schema: one
    /// undo step. Deleting a parameter takes its actions too.
    pub fn erase_schema_item(&mut self) -> bool {
        let Some(item) = self.schema_pick() else {
            return false;
        };
        let Some(schema) = self.session().document().block_editor_dynamic() else {
            return false;
        };
        let Some(next) = schema.without(item) else {
            return false;
        };
        let went = schema.actions.len() - next.actions.len();
        let (name, said) = match item {
            DynamicItem::Parameter(_) => ("Erase parameter", key!("Erased 1 parameter")),
            DynamicItem::Action(_) => ("Erase action", key!("Erased 1 action")),
        };
        let next = (!next.parameters.is_empty()).then_some(next);
        self.perform(SetBlockEditorDynamic::new(name, next));
        self.docs[self.active].view.set_schema_pick(None);
        let note = if matches!(item, DynamicItem::Parameter(_)) && went > 0 {
            key!("Erased 1 parameter and its %{actions}")
        } else {
            said
        };
        let actions = crate::text::plural(went, "action");
        self.set_message(Wording::new(note, &[("actions", &actions)]));
        true
    }

    /// Carry out a change the panel asked for on the picked item.
    pub fn apply_schema_edit(&mut self, edit: SchemaEdit) {
        let Some(schema) = self.session().document().block_editor_dynamic() else {
            return;
        };
        let (name, next) = match edit {
            SchemaEdit::Parameter(id, edit) => {
                ("Edit parameter", schema.with_parameter_edit(id, edit))
            }
            SchemaEdit::Action(id, edit) => ("Edit action", schema.with_action_edit(id, edit)),
            SchemaEdit::Move(item, handle, to) => {
                ("Move", schema.with_handle_moved(item, handle, to))
            }
        };
        match next {
            Some(next) => self.perform(SetBlockEditorDynamic::new(name, Some(next))),
            None => self.set_message(Wording::plain(key!(
                "Not changed: that value is not allowed here, or another one of the block already uses that name."
            ))),
        }
    }
}
