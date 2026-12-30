//! What the Properties panel asks for when a row is committed, and how the
//! app carries it out.

use crate::layers::AttrEdit;
use crate::object_group::Group;
use crate::plugin_rows::FieldEdit;
use crate::properties::Field;
use crate::state::AppState;
use crate::style_rows::StyleEdit;

/// A committed edit. `kind` limits it to one kind of object when the type
/// filter is set.
pub enum Edit {
    /// A number typed into a geometry row.
    Value {
        field: Field,
        /// Row label, used for the undo name.
        label: &'static str,
        value: f64,
        kind: Option<Group>,
    },
    /// Layer, colour, linetype or lineweight.
    Attr { edit: AttrEdit, kind: Option<Group> },
    /// The dimension style of dimensions, or the text style or the
    /// justification of text.
    Style {
        edit: StyleEdit,
        kind: Option<Group>,
    },
    /// The value of an attribute of the selected block references.
    Attribute {
        tag: String,
        value: String,
        kind: Option<Group>,
    },
    /// A text, a mode or the width of the selected attribute definitions.
    Definition {
        edit: loricad_core::block::definition_edit::DefinitionEdit,
        kind: Option<Group>,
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
        kind: Option<Group>,
    },
    /// A field of the data a plugin keeps on the selected objects.
    PluginField {
        edit: FieldEdit,
        kind: Option<Group>,
    },
    /// The block the selected block references are to become.
    Block {
        block: loricad_core::BlockId,
        kind: Option<Group>,
    },
    /// A scale picked in the list of viewport scales, or a change to the list.
    ViewportScale(crate::viewport_scale::ScaleEdit),
    /// Show the External References palette with this xref selected.
    ShowXref(loricad_core::BlockId),
    /// A property of the selected array, as the Array tab sets it.
    Array(crate::array_tab::ArrayTabEdit),
    /// The pattern, by name, the selected hatches are to have.
    HatchPattern { name: String, kind: Option<Group> },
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
            Edit::Style { edit, kind } => self.set_object_style(&edit, kind),
            Edit::Attribute { tag, value, kind } => self.set_attribute_value(&tag, &value, kind),
            Edit::Definition { edit, kind } => self.edit_attribute_definitions(&edit, kind),
            Edit::Schema(edit) => self.apply_schema_edit(edit),
            Edit::Dynamic {
                parameter,
                part,
                value,
                kind,
            } => self.set_dynamic_value(parameter, part, value, kind),
            Edit::PluginField { edit, kind } => self.set_plugin_field(&edit, kind),
            Edit::Block { block, kind } => self.replace_block(block, kind),
            Edit::ViewportScale(edit) => self.apply_scale_edit(edit),
            Edit::HatchPattern { name, kind } => self.set_hatch_pattern(&name, kind),
            Edit::Array(edit) => self.array_tab(edit),
            Edit::ShowXref(_) => {
                self.layout_request = Some(crate::dock::LayoutRequest::Show(
                    crate::dock::PanelTab::Xrefs,
                ));
            }
        }
    }
}
