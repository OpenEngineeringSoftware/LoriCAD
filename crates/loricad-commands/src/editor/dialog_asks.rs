//! Asking for dialogs: the Attribute Definition dialog, the Enhanced
//! Attribute Editor, the attribute values of a block being inserted, the
//! Block Definition dialog and OVERKILL's.

use loricad_core::block::attribute_draft::{DefinitionDraft, EditorDraft};
use loricad_core::block::block_draft::BlockDraft;
use loricad_core::block::values_draft::ValuesDraft;
use loricad_core::block::{DataField, FieldDraft};

use loricad_core::{key, overkill};

use super::{Cancelled, Editor, Options, Prompt, Reply, Wants};
use crate::{BlockDialogButton, ValuesButton};

/// What the user did with the Attribute Definition dialog.
#[derive(Clone, Debug, PartialEq)]
pub enum AttributeDefinitionAnswer {
    /// OK: define the attribute.
    Ok(DefinitionDraft),
    /// Field: choose a data field for the default; what was typed comes
    /// back.
    InsertField(DefinitionDraft),
}

/// What the user did with the Attribute Editor.
#[derive(Clone, Debug, PartialEq)]
pub enum AttributeEditorAnswer {
    /// OK: make the changes and close.
    Ok(EditorDraft),
    /// Apply: make the changes and keep it open.
    Apply(EditorDraft),
    /// Select block: choose another block reference. What was typed comes
    /// back, to be offered again if the user backs out of the pick.
    SelectBlock(EditorDraft),
    /// Field: choose a data field for the value; what was typed comes back.
    InsertField(EditorDraft),
}

/// What the user did with the Field dialog.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldAnswer {
    /// OK: the field to use.
    Ok(Box<DataField>),
    /// Select object: the dialog closed for the user to pick one. What was
    /// chosen so far comes back, to be offered again.
    PickObject(Box<FieldDraft>),
}

impl Editor {
    /// Open the Attribute Definition dialog on `draft` and wait for what the
    /// user does with it. Cancel is `Err(Cancelled)`.
    pub fn ask_attribute_definition(
        &self,
        draft: DefinitionDraft,
    ) -> Result<AttributeDefinitionAnswer, Cancelled> {
        let options = Options::<()>::new(key!("Attribute Definition"));
        let mut prompt = Prompt::new(Wants::AttributeDefinitionDialog, &options, None);
        prompt.attribute_definition = Some(Box::new(draft));
        match self.ask(prompt)? {
            Reply::AttributeDefinition(draft) => Ok(AttributeDefinitionAnswer::Ok(*draft)),
            Reply::AttributeDefinitionField(draft) => {
                Ok(AttributeDefinitionAnswer::InsertField(*draft))
            }
            _ => Err(Cancelled),
        }
    }

    /// Open the Attribute Editor on `draft` and wait for what the
    /// user does with it. Cancel is `Err(Cancelled)`.
    pub fn ask_attribute_editor(
        &self,
        draft: EditorDraft,
    ) -> Result<AttributeEditorAnswer, Cancelled> {
        let options = Options::<()>::new(key!("Attribute Editor"));
        let mut prompt = Prompt::new(Wants::AttributeEditorDialog, &options, None);
        prompt.attribute_editor = Some(Box::new(draft));
        match self.ask(prompt)? {
            Reply::AttributeEditor(draft, true) => Ok(AttributeEditorAnswer::Ok(*draft)),
            Reply::AttributeEditor(draft, false) => Ok(AttributeEditorAnswer::Apply(*draft)),
            Reply::AttributeEditorSelect(draft) => Ok(AttributeEditorAnswer::SelectBlock(*draft)),
            Reply::AttributeEditorField(draft) => Ok(AttributeEditorAnswer::InsertField(*draft)),
            _ => Err(Cancelled),
        }
    }

    /// Open the attribute values form of a block being inserted on `draft`
    /// and wait: the draft as it was closed, and the button that closed it.
    pub fn ask_attribute_values(
        &self,
        draft: ValuesDraft,
    ) -> Result<(ValuesDraft, ValuesButton), Cancelled> {
        let options = Options::<()>::new("Edit Attributes");
        let mut prompt = Prompt::new(Wants::AttributeValuesDialog, &options, None);
        prompt.attribute_values = Some(Box::new(draft));
        match self.ask(prompt)? {
            Reply::AttributeValues(draft, button) => Ok((*draft, button)),
            _ => Err(Cancelled),
        }
    }

    /// Open the Field dialog on `draft` and wait for what the user does with
    /// it. Cancel is `Err(Cancelled)`.
    pub fn ask_field_dialog(&self, draft: FieldDraft) -> Result<FieldAnswer, Cancelled> {
        let options = Options::<()>::new(key!("Field"));
        let mut prompt = Prompt::new(Wants::FieldDialog, &options, None);
        prompt.field_dialog = Some(Box::new(draft));
        match self.ask(prompt)? {
            Reply::Field(field) => Ok(FieldAnswer::Ok(field)),
            Reply::FieldPick(draft) => Ok(FieldAnswer::PickObject(draft)),
            _ => Err(Cancelled),
        }
    }

    /// Open the Block Definition dialog on `draft` and wait for a button.
    /// Cancel is `Err(Cancelled)`.
    pub fn ask_block_dialog(
        &self,
        draft: BlockDraft,
    ) -> Result<(BlockDialogButton, BlockDraft), Cancelled> {
        let options = Options::<()>::new(key!("Block Definition"));
        let mut prompt = Prompt::new(Wants::BlockDialog, &options, None);
        prompt.block_dialog = Some(Box::new(draft));
        match self.ask(prompt)? {
            Reply::BlockDialog(draft, button) => Ok((button, *draft)),
            _ => Err(Cancelled),
        }
    }

    /// Open the OVERKILL dialog on `settings` and wait for OK. Cancel is
    /// `Err(Cancelled)`.
    pub fn ask_overkill(
        &self,
        settings: overkill::Settings,
    ) -> Result<overkill::Settings, Cancelled> {
        let options = Options::<()>::new(key!("Object Comparison Settings"));
        let mut prompt = Prompt::new(Wants::OverkillDialog, &options, None);
        prompt.overkill = Some(settings);
        match self.ask(prompt)? {
            Reply::Overkill(settings) => Ok(settings),
            _ => Err(Cancelled),
        }
    }
}
