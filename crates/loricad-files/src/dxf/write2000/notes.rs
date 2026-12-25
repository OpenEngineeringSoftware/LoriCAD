//! What the R2000 writer tells the user it did.

use loricad_core::{Document, Entity};

/// What the file could not keep as it is in the drawing.
pub(super) fn notes(document: &Document) -> Vec<String> {
    let hatches = document
        .objects()
        .iter()
        .any(|o| matches!(o.entity, Entity::Hatch(_)));
    let texts = document
        .objects()
        .iter()
        .any(|o| matches!(o.entity, Entity::MText(_) | Entity::Text(_)));
    let images: Vec<&loricad_core::ImageEntity> = document.images().collect();
    let mut notes = Vec::new();
    if document
        .objects()
        .iter()
        .any(|o| matches!(o.entity, Entity::Rectangle { .. }))
    {
        notes.push("Rectangles were written as closed polylines.".to_owned());
    }
    if texts {
        notes.push(
            "Text styles that use the bundled font were written as Arial; columns were not written."
                .to_owned(),
        );
    }
    if !document.blocks().is_empty() {
        notes.push(
            "Blocks were written as BLOCK records with INSERT, ATTDEF, ATTRIB and SEQEND; they have not been reopened in AutoCAD, and text that is mirrored by a block is written readable."
                .to_owned(),
        );
    }
    if super::attribute_lines::any(document) {
        notes.push(
            "Multiline attributes need the DXF 2007 format: the file was written in it (AutoCAD 2008 and later read them)."
                .to_owned(),
        );
    }
    if hatches {
        notes.push(
            "Hatches were written without the objects they follow (not associative).".to_owned(),
        );
    }
    if !images.is_empty() {
        notes.push(
            "Images were written by the path of their file: keep the picture files with the drawing."
                .to_owned(),
        );
    }
    let cleaned = images.iter().filter(|image| !image.ops.is_empty()).count();
    if cleaned > 0 {
        notes.push(format!(
            "The clean-up steps of {} (IMAGECLEAN) were not written: the picture shows as its file is.",
            crate::plural(cleaned as u64, "image")
        ));
    }
    if !document.xrefs().is_empty() {
        notes.push(format!(
            "{} written by name and saved path; their contents are not in this DXF, so reload them in the receiving drawing.",
            crate::plural(document.xrefs().len() as u64, "external reference")
        ));
    }
    notes
}
