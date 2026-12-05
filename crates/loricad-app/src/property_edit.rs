//! What the Properties panel asks for when a row is committed, and how the
//! app carries it out.

use loricad_core::EntityKind;

use crate::layers::AttrEdit;
use crate::properties::Field;
use crate::state::AppState;
use crate::style_rows::StyleEdit;

/// A committed edit. `kind` limits it to one kind of entity when the type
/// filter is set.
pub enum Edit {
    /// A number typed into a geometry row.
    Value {
        field: Field,
        /// Row label, used for the undo name.
        label: &'static str,
        value: f64,
        kind: Option<EntityKind>,
    },
    /// Layer, colour, linetype or lineweight.
    Attr {
        edit: AttrEdit,
        kind: Option<EntityKind>,
    },
    /// The dimension style of dimensions or the text style of text.
    Style(StyleEdit),
    /// The value of an attribute of the selected block references.
    Attribute {
        tag: String,
        value: String,
        kind: Option<EntityKind>,
    },
    /// A parameter of the selected dynamic block references, as a length in
    /// drawing units.
    /// A field of the parameter or action picked in the Block Editor.
    Schema(crate::schema_pick::SchemaEdit),
    Dynamic {
        parameter: loricad_core::block::ParameterId,
        /// Which of the parameter's values (a polar parameter has two).
        part: u8,
        value: f64,
        kind: Option<EntityKind>,
    },
    /// The block the selected block references are to become.
    Block {
        block: loricad_core::BlockId,
        kind: Option<EntityKind>,
    },
}

impl AppState {
    /// Carry out what the panel's edit asked for.
    pub fn apply_property_edit(&mut self, edit: Edit) {
        match edit {
            Edit::Value {
                field,
                label,
                value,
                kind,
            } => self.set_property(field, label, value, kind),
            Edit::Attr { edit, kind } => self.set_attrs(&edit, kind),
            Edit::Style(edit) => self.set_object_style(&edit),
            Edit::Attribute { tag, value, kind } => self.set_attribute_value(&tag, &value, kind),
            Edit::Schema(edit) => self.apply_schema_edit(edit),
            Edit::Dynamic {
                parameter,
                part,
                value,
                kind,
            } => self.set_dynamic_value(parameter, part, value, kind),
            Edit::Block { block, kind } => self.replace_block(block, kind),
        }
    }
}
