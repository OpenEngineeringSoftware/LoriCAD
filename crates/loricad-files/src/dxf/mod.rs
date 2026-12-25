//! AutoCAD DXF: an exchange format for drawings, not one the app can keep a
//! drawing in without loss. Opening a DXF is an import (the result is a new
//! unsaved drawing) and saving one is an export; the notes and warnings
//! returned say what did not carry over.

mod attribute_numbering;
pub(crate) mod block_file;
mod blocks;
mod caret;
pub(crate) mod ccs;
mod current_layer;
mod dimensions;
pub(crate) mod dimstyle_codec;
mod gradient_record;
mod header;
#[cfg(test)]
mod linetype_tests;
mod linetypes;
mod model_freeze;
mod modify_settings;
mod point_style;
mod read;
mod zone_scale;
use loricad_dwg::{GROUP_TREE_KEY, GROUP_TREE_TAG};
mod units;
mod write;
mod write2000;
pub use write::{r12_refusals, R12Refusal};

use loricad_core::Document;

use crate::{Encoded, FileError, FileFormat, Loaded};

/// The dynamic blocks a DXF holds, read into plain values (not yet used to
/// build blocks).
pub mod dynamic {
    pub use super::read::dynamic::{
        dynamic_blocks, Action, Column, DynamicBlocks, DynamicDefinition, DynamicInstance, Node,
        NodeKind, NodeState, Parameter, Table,
    };
}

pub struct DxfFormat;

/// The largest DXF read, as for DWG: the reader holds the whole file and
/// its groups in memory.
const MAX_FILE_BYTES: u64 = 1 << 30;

impl FileFormat for DxfFormat {
    fn name(&self) -> &'static str {
        "AutoCAD DXF"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["dxf"]
    }

    fn read(&self, bytes: &[u8]) -> Result<Loaded, FileError> {
        read::read(bytes)
    }

    fn check_size(&self, len: u64) -> Result<(), FileError> {
        if len > MAX_FILE_BYTES {
            return Err(FileError::Unsupported(
                "this DXF exceeds the safe file size limit".into(),
            ));
        }
        Ok(())
    }

    fn write(&self, document: &Document) -> Result<Encoded, FileError> {
        write_document(document, None)
    }
}

/// DXF R12, for old software that reads nothing newer: only ever an export the
/// user asked for, so it is not in [`crate::FORMATS`] and no file name picks
/// it. It refuses a drawing in which [`r12_refusals`] finds something.
pub struct R12Format;

impl FileFormat for R12Format {
    fn name(&self) -> &'static str {
        "AutoCAD R12 DXF"
    }

    fn extensions(&self) -> &'static [&'static str] {
        DxfFormat.extensions()
    }

    fn read(&self, bytes: &[u8]) -> Result<Loaded, FileError> {
        DxfFormat.read(bytes)
    }

    fn check_size(&self, len: u64) -> Result<(), FileError> {
        DxfFormat.check_size(len)
    }

    fn write(&self, document: &Document) -> Result<Encoded, FileError> {
        write::write_r12(document)
    }
}

/// The DXF of `document`: for a drawing, or (with `block`) for a block file.
fn write_document(
    document: &Document,
    block: Option<&block_file::BlockExtras>,
) -> Result<Encoded, FileError> {
    // DXF cannot keep a dynamic block's parameters and actions, so each
    // reference is written as the block it draws now.
    let materialized = document.materialized_static();
    let document = materialized.as_ref().map_or(document, |m| &m.document);
    let (flat, count) = dimensions::exploded(document);
    let mut encoded = write2000::write_with(&flat, block)?;
    let fields = blocks::attributes_with_fields(document);
    if fields > 0 {
        encoded.notes.push(format!(
            "{} held data fields, which the DXF file does not keep: written as the text shown.",
            crate::plural(fields as u64, "attribute")
        ));
    }
    let tables = document
        .objects()
        .iter()
        .filter(|o| matches!(o.entity, loricad_core::Entity::Table(_)))
        .count();
    if tables > 0 {
        encoded.notes.push(format!(
            "{tables} table{} written as ACAD_TABLE entities with their pictures as anonymous blocks and their styles as TABLESTYLE objects; merges and alignments are kept, fills, borders and number formats are not, and they have not been reopened in AutoCAD.",
            if tables == 1 { " was" } else { "s were" }
        ));
    }
    if count > 0 {
        encoded.notes.push(format!(
            "{count} jog line dimension{} written as plain lines, arcs and multiline text: a DIMENSION has no place for the jog line.",
            if count == 1 { " was" } else { "s were" }
        ));
    }
    let real = flat
        .objects()
        .iter()
        .filter(|o| matches!(&o.entity, loricad_core::Entity::Dimension(_)))
        .count();
    if real > 0 {
        encoded.notes.push(
            "Dimensions were written as DIMENSION entities with their pictures as anonymous blocks and their styles in the DIMSTYLE table; they have not been reopened in AutoCAD.".to_owned(),
        );
    }
    if flat
        .objects()
        .iter()
        .any(|o| matches!(o.entity, loricad_core::Entity::MLeader(_)))
    {
        encoded.notes.push(
            "Multileaders were written as DXF 2007 MULTILEADER objects following the layout of AutoCAD 2018; they have not been reopened in AutoCAD, arrowheads other than closed filled are written as closed filled, and override flags and preview graphics are not written.".to_owned(),
        );
    }
    if let Some(m) = &materialized {
        let (count, noun) = if m.references > 0 {
            (m.references, "dynamic block reference")
        } else {
            (m.definitions, "dynamic block")
        };
        encoded.notes.push(format!(
            "{} {} written as ordinary blocks of the shape they have now: the parameters and actions are not in the DXF file.",
            crate::plural(count as u64, noun),
            if count == 1 { "was" } else { "were" }
        ));
    }
    Ok(encoded)
}

#[cfg(test)]
mod dynamic_tests;
