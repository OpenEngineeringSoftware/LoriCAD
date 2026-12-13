//! What kind of answer a prompt wants, and the default it offers.

use loricad_core::Point;

#[cfg(doc)]
use crate::Prompt;

/// What kind of answer a prompt wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
    Point,
    /// A length: typed, or picked as the distance from the base point. With
    /// no base point a pick answers with the point, and `Editor::ask_distance`
    /// asks for a second one to measure to.
    Distance,
    /// An angle in radians, counter-clockwise: typed in degrees, or picked as
    /// the direction from the base point. With no base point a pick answers
    /// with the point, as for [`Wants::Distance`].
    Angle,
    /// An angle as a typed value, or a first point (the caller then asks for
    /// a second to measure the direction between them).
    AngleOrPoint,
    /// Likewise for a length.
    DistanceOrPoint,
    Number,
    Text,
    /// One of the keywords, nothing else.
    Keyword,
    /// Objects chosen on the canvas; Enter accepts the current selection.
    Selection,
    /// One object, clicked: the answer is the object and where it was clicked.
    Object,
    /// The text in [`Prompt::mtext`] edited in place; the answer is the
    /// edited text.
    MTextEditor,
    /// The OVERKILL settings dialog, opened on [`Prompt::overkill`]; the
    /// answer is the settings it was closed with.
    OverkillDialog,
    /// The Attribute Definition dialog, opened on
    /// [`Prompt::attribute_definition`].
    AttributeDefinitionDialog,
    /// The Attribute Editor, opened on [`Prompt::attribute_editor`].
    AttributeEditorDialog,
    /// The attribute values of a block being inserted (`ATTDIA` 1), opened
    /// on [`Prompt::attribute_values`].
    AttributeValuesDialog,
    /// The Block Definition dialog, opened on [`Prompt::block_dialog`].
    BlockDialog,
    /// The Field dialog, opened on [`Prompt::field_dialog`].
    FieldDialog,
    /// An external reference's source is being read and planned; the answer
    /// is a plan or the reason it failed.
    XrefLoad,
    /// The Attach External Reference dialog, opened on
    /// [`Prompt::xref_attach`].
    XrefAttachDialog,
    /// The Attach Image dialog, opened on [`Prompt::image_attach`].
    ImageAttachDialog,
    /// The Image Adjust dialog, opened on [`Prompt::image_adjust`].
    ImageAdjustDialog,
    /// The Insert Table dialog, opened on [`Prompt::table_insert`].
    TableInsertDialog,
    /// The Check Spelling dialog, opened on [`Prompt::spell`].
    SpellDialog,
}

/// The default a prompt offers, left as a value so the UI can write it in the
/// drawing's units (`<0'-5">`, `<45d30'>`) once it knows which kind it is.
#[derive(Clone, Debug, PartialEq)]
pub enum Hint {
    Text(String),
    /// A distance, an angle (radians) or a plain number, by the prompt's
    /// [`Wants`].
    Number(f64),
    Point(Point),
}
