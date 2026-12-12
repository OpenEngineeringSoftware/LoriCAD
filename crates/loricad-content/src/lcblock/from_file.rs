//! A file the user picked read as a block, for the Blocks palette's "Insert a
//! block from a file": an `.lcblock` is the block it holds; a DXF or a DWG is
//! one block made of its model space, named after the file, with the blocks it
//! holds as the blocks it nests (see `from_drawing`). A drawing with nothing in
//! model space gives its named blocks instead, to be added as they are.

use std::collections::HashSet;
use std::path::Path;

use loricad_core::{BlockId, Document, InsertUnits, Point};
use loricad_files::{DxfFormat, FileFormat, Loaded};

use super::{BlockFile, LcblockError, EXTENSION, MAX_BYTES};

/// The kinds of file read as a block.
pub const FILE_EXTENSIONS: &[&str] = &[EXTENSION, "dxf", "dwg"];

/// What a file read as a block gave.
#[derive(Debug)]
pub enum FileBlock {
    /// One block. `warnings` say what did not come across.
    One {
        file: Box<BlockFile>,
        warnings: Vec<String>,
    },
    /// Model space is empty: the drawing's named blocks that no other one
    /// nests (`roots`, in the drawing's order), each to be added with the
    /// blocks it nests.
    Blocks {
        drawing: Box<Document>,
        roots: Vec<BlockId>,
        warnings: Vec<String>,
    },
    /// Nothing in model space and no named block.
    Empty,
}

/// Reads `path` as a block, by its extension.
pub fn read_file_block(path: &Path) -> Result<FileBlock, LcblockError> {
    let extension = extension_of(path);
    if extension == EXTENSION {
        let file = BlockFile::load(path)?;
        return Ok(FileBlock::One {
            file: Box::new(file),
            warnings: Vec::new(),
        });
    }
    let stem = stem_of(path);
    let (loaded, insbase, marker) = read_drawing(path, &extension, Some(MAX_BYTES))?;
    let in_model = loaded.document.objects().iter().any(|o| o.layout.is_none());
    if !in_model {
        let roots = roots(&loaded.document);
        if roots.is_empty() {
            return Ok(FileBlock::Empty);
        }
        return Ok(FileBlock::Blocks {
            drawing: Box::new(loaded.document),
            roots,
            warnings: loaded.warnings,
        });
    }
    let read = BlockFile::from_drawing(
        loaded.document,
        loaded.warnings,
        insbase,
        marker.as_deref(),
        &stem,
    )?;
    match read {
        Some((file, warnings)) => Ok(FileBlock::One {
            file: Box::new(file),
            warnings,
        }),
        None => Ok(FileBlock::Empty),
    }
}

/// What a file offers the Content Manager's import: the drawing, whose named
/// blocks can be imported one by one, and the file itself as one block.
#[derive(Debug)]
pub struct FileImport {
    /// The drawing read; `None` for a block file, which is only one block.
    pub drawing: Option<Document>,
    /// What reading the drawing could not carry over.
    pub warnings: Vec<String>,
    /// The file as one block made of its model space, named after the file,
    /// with the drawing's blocks as the blocks it nests, and what making it
    /// could not carry over; `None` when model space is empty.
    pub whole: Option<(BlockFile, Vec<String>)>,
}

/// The kinds of file the Content Manager imports blocks from.
pub const IMPORT_EXTENSIONS: &[&str] = &["dxf", "dwg", "lcad", EXTENSION];

/// `doc` with every block in `unit`: for an import that says what unit the
/// file was drawn in, the blocks it nests included, so they keep their size
/// inside the others.
pub fn in_unit(doc: &Document, unit: InsertUnits) -> Result<Document, LcblockError> {
    let mut doc = doc.clone();
    let ids: Vec<BlockId> = doc.blocks().iter().map(|b| b.id).collect();
    for id in ids {
        let Some(def) = doc.block(id).filter(|d| d.unit != unit) else {
            continue;
        };
        let mut def = (**def).clone();
        def.unit = unit;
        // Redefined, so the inserts that hold the block hold the new one.
        let change = doc
            .redefined_blocks(def)
            .map_err(|why| LcblockError::Refused(why.to_owned()))?;
        doc.set_blocks(change.blocks);
        for (object, entity) in change.objects {
            doc.replace(object, entity);
        }
    }
    Ok(doc)
}

/// Reads `path` for the Content Manager's import. Unlike `read_file_block`, a
/// DXF of any size is read: its blocks may be small even when it is not.
pub fn read_for_import(path: &Path) -> Result<FileImport, LcblockError> {
    let extension = extension_of(path);
    if extension == EXTENSION {
        let file = BlockFile::load(path)?;
        return Ok(FileImport {
            drawing: None,
            warnings: Vec::new(),
            whole: Some((file, Vec::new())),
        });
    }
    let (loaded, insbase, marker) = read_drawing(path, &extension, None)?;
    let mut warnings = loaded.warnings;
    let made = BlockFile::from_drawing(
        loaded.document.clone(),
        Vec::new(),
        insbase,
        marker.as_deref(),
        &stem_of(path),
    );
    let whole = match made {
        Ok(whole) => whole,
        Err(error) => {
            warnings.push(error.to_string());
            None
        }
    };
    Ok(FileImport {
        drawing: Some(loaded.document),
        warnings,
        whole,
    })
}

fn extension_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn stem_of(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A drawing file read, with its insertion base and our block marker (DXF
/// only). A DXF longer than `limit` bytes is refused.
fn read_drawing(
    path: &Path,
    extension: &str,
    limit: Option<usize>,
) -> Result<(Loaded, Point, Option<String>), LcblockError> {
    let refused = |e: &dyn std::fmt::Display| LcblockError::Refused(e.to_string());
    if extension == "dxf" {
        let len = std::fs::metadata(path)
            .map_err(|e| LcblockError::Io(e.to_string()))?
            .len();
        if let Some(max) = limit.filter(|max| len > *max as u64) {
            return Err(LcblockError::TooLarge { max });
        }
        let bytes = std::fs::read(path).map_err(|e| LcblockError::Io(e.to_string()))?;
        let loaded = DxfFormat.read(&bytes).map_err(|e| refused(&e))?;
        let header = loricad_files::block_header(&bytes);
        return Ok((loaded, header.insbase, header.marker));
    }
    let loaded = loricad_files::load(path).map_err(|e| refused(&e))?;
    let base = loaded.document.insert_base();
    Ok((loaded, base, None))
}

/// The named blocks of `doc` that no other named block nests: not the
/// anonymous ones a drawing makes for itself (`*U1`, `*D3`...), nor the
/// blocks of external references.
pub fn roots(doc: &Document) -> Vec<BlockId> {
    let named: Vec<_> = doc
        .blocks()
        .iter()
        .filter(|b| !b.name.starts_with('*') && doc.xref(b.id).is_none())
        .collect();
    let nested: HashSet<BlockId> = named.iter().flat_map(|b| b.nested_blocks()).collect();
    named
        .iter()
        .map(|b| b.id)
        .filter(|id| !nested.contains(id))
        .collect()
}
