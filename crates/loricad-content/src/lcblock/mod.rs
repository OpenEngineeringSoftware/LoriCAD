//! The `.lcblock` file: exactly one block, with what it needs, in a file of its
//! own (the file `WBLOCK` writes). It opens in the Block Editor and nowhere
//! else; a bundle of blocks is an `.lcpack`.
//!
//! In its development phase: `format_version` 0, changed in place with no
//! conversion, written the way `.lcad` is.
//!
//! ```text
//! { "format": "lcblock", "format_version": 0,
//!   "package": { ... the `loricad.blocks` payload ... } }
//! ```
//!
//! The payload is the library's own (see `blocks_payload`): a drawing that
//! holds the block's definition and the blocks it nests, with the layers,
//! linetypes and text styles they use, and one entry for each block. Exactly
//! one entry is the block itself; the rest are components. So the library
//! stores a block in the form this file has, and importing or exporting one is
//! a copy. A block's name, description, base point and unit are its
//! definition's; the entry adds a stable id and tags.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use loricad_core::{BlockDef, BlockId, Document, InsertUnits};
use serde_json::{json, Value};

use crate::blocks_payload::{BlockUuid, BlocksPackage, Entry, PayloadError};
use crate::envelope::strict_json::{self, JsonError};

pub use dxf::DxfBlock;
pub use from_file::{
    in_unit, read_file_block, read_for_import, FileBlock, FileImport, FILE_EXTENSIONS,
    IMPORT_EXTENSIONS,
};

pub const FORMAT: &str = "lcblock";
/// 0 is the development phase: see the module notes.
pub const FORMAT_VERSION: u64 = 0;
pub const EXTENSION: &str = "lcblock";
/// A file is at most this big, checked before it is parsed.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_DEPTH: usize = 32;
const MAX_VALUES: usize = 4_000_000;

/// What [`LcblockError::HoldsImage`] says; the app translates it.
pub const HOLDS_IMAGE: &str =
    "A block with an image can only be used inside its drawing for now: it cannot go in the library or in a file of its own.";

/// Why a file is not a readable `.lcblock`, or a block cannot be one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LcblockError {
    TooLarge {
        max: usize,
    },
    Json(JsonError),
    /// `format` is missing or is not `lcblock`.
    NotLcblock,
    /// `format_version` is missing or is not the one this app reads.
    FormatVersion(Option<u64>),
    /// A top-level field that is not `format`, `format_version` or `package`.
    UnknownField(String),
    Payload(PayloadError),
    /// The payload does not hold exactly one block that is not a component.
    NotOneBlock(usize),
    /// The block is not in the drawing it is taken from.
    NoSuchBlock,
    /// The block, or one it nests, holds an image: a block file and the
    /// library stand alone, and the image's file is somewhere else.
    HoldsImage,
    /// Taking the block from its drawing failed.
    Refused(String),
    Io(String),
}

impl std::fmt::Display for LcblockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LcblockError::TooLarge { max } => write!(f, "is larger than {} MB", max >> 20),
            LcblockError::Json(e) => write!(f, "{e}"),
            LcblockError::NotLcblock => write!(f, "is not an lcblock file"),
            LcblockError::FormatVersion(Some(v)) => {
                write!(f, "is lcblock version {v}; this app reads {FORMAT_VERSION}")
            }
            LcblockError::FormatVersion(None) => write!(f, "has no readable version"),
            LcblockError::UnknownField(name) => write!(f, "has an unknown field {name:?}"),
            LcblockError::Payload(e) => write!(f, "{e}"),
            LcblockError::NotOneBlock(0) => write!(f, "holds no block"),
            LcblockError::NotOneBlock(n) => write!(f, "holds {n} blocks, not one"),
            LcblockError::NoSuchBlock => write!(f, "There is no such block."),
            LcblockError::HoldsImage => write!(f, "{HOLDS_IMAGE}"),
            LcblockError::Refused(why) | LcblockError::Io(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for LcblockError {}

impl From<PayloadError> for LcblockError {
    fn from(e: PayloadError) -> Self {
        LcblockError::Payload(e)
    }
}

/// One block and what it needs. Always valid: every way to make one checks it.
#[derive(Debug, Clone)]
pub struct BlockFile {
    package: BlocksPackage,
}

impl BlockFile {
    /// Block `block` of `source`, with the blocks it nests and the layers,
    /// linetypes and text styles they use, and `tags`. What did not carry
    /// over exactly is worded in the second part.
    pub fn from_block(
        source: &Document,
        block: BlockId,
        tags: &[String],
    ) -> Result<(BlockFile, Vec<String>), LcblockError> {
        let mut drawing = Document::default();
        let brought = drawing
            .bring_block(source, block, &HashMap::new())
            .map_err(|e| match e {
                loricad_core::BringError::NoSuchBlock => LcblockError::NoSuchBlock,
                other => LcblockError::Refused(other.to_string()),
            })?;
        let entries = brought
            .blocks
            .iter()
            .map(|(from, made)| Entry {
                uuid: BlockUuid::new(),
                block: made.id,
                folder: String::new(),
                tags: if *from == block {
                    tags.to_vec()
                } else {
                    Vec::new()
                },
                component: *from != block,
            })
            .collect();
        let warnings = brought.warnings.iter().map(ToString::to_string).collect();
        let file = BlockFile::from_package(BlocksPackage { drawing, entries })?;
        Ok((file, warnings))
    }

    /// A package that holds exactly one block that is not a component.
    pub fn from_package(package: BlocksPackage) -> Result<BlockFile, LcblockError> {
        let roots = package.entries.iter().filter(|e| !e.component).count();
        if roots != 1 {
            return Err(LcblockError::NotOneBlock(roots));
        }
        if package.drawing.images().next().is_some() {
            return Err(LcblockError::HoldsImage);
        }
        package.validate()?;
        Ok(BlockFile { package })
    }

    /// The payload, as the library holds it.
    pub fn package(&self) -> &BlocksPackage {
        &self.package
    }

    pub fn into_package(self) -> BlocksPackage {
        self.package
    }

    /// The drawing that holds the block and the blocks it nests.
    pub fn drawing(&self) -> &Document {
        &self.package.drawing
    }

    fn root_entry(&self) -> &Entry {
        // `from_package` checked there is one.
        self.package
            .entries
            .iter()
            .find(|e| !e.component)
            .unwrap_or(&self.package.entries[0])
    }

    /// The block's id in `drawing()`.
    pub fn root(&self) -> BlockId {
        self.root_entry().block
    }

    pub fn uuid(&self) -> BlockUuid {
        self.root_entry().uuid
    }

    pub fn tags(&self) -> &[String] {
        &self.root_entry().tags
    }

    pub fn definition(&self) -> Option<&BlockDef> {
        self.package.drawing.block(self.root()).map(|b| &**b)
    }

    pub fn name(&self) -> &str {
        self.definition().map_or("", |d| d.name.as_str())
    }

    /// The same block after it was edited: `drawing` is the container's
    /// drawing as the Block Editor left it. A block it gained is a component;
    /// one it lost leaves the file. The block itself must still be there.
    pub fn with_drawing(&self, drawing: Document) -> Result<BlockFile, LcblockError> {
        let root = self.root();
        if drawing.block(root).is_none() {
            return Err(LcblockError::NoSuchBlock);
        }
        let mut entries: Vec<Entry> = self
            .package
            .entries
            .iter()
            .filter(|e| drawing.block(e.block).is_some())
            .cloned()
            .collect();
        let known: HashSet<BlockId> = entries.iter().map(|e| e.block).collect();
        for def in drawing.blocks().iter().filter(|b| !known.contains(&b.id)) {
            entries.push(Entry {
                uuid: BlockUuid::new(),
                block: def.id,
                folder: String::new(),
                tags: Vec::new(),
                component: true,
            });
        }
        BlockFile::from_package(BlocksPackage { drawing, entries })
    }

    /// The block's own name, as another one. The blocks it nests keep theirs,
    /// and the new name may not be one of them.
    pub fn set_name(&mut self, name: &str) -> Result<(), LcblockError> {
        self.redefine(|d| d.name = name.trim().to_owned())
    }

    /// Puts the block and the blocks it nests in `unit`.
    pub fn set_unit(&mut self, unit: InsertUnits) -> Result<(), LcblockError> {
        let mut package = self.package.clone();
        package.drawing = in_unit(&package.drawing, unit)?;
        *self = BlockFile::from_package(package)?;
        Ok(())
    }

    pub fn set_description(&mut self, text: &str) -> Result<(), LcblockError> {
        self.redefine(|d| d.description = text.to_owned())
    }

    /// Replaces the tags, after checking them with the payload's rules.
    pub fn set_tags(&mut self, tags: Vec<String>) -> Result<(), LcblockError> {
        let mut package = self.package.clone();
        if let Some(entry) = package.entries.iter_mut().find(|e| !e.component) {
            entry.tags = tags;
        }
        *self = BlockFile::from_package(package)?;
        Ok(())
    }

    /// The same block under another stable id.
    pub(crate) fn with_uuid(mut self, uuid: BlockUuid) -> Result<BlockFile, LcblockError> {
        if let Some(entry) = self.package.entries.iter_mut().find(|e| !e.component) {
            entry.uuid = uuid;
        }
        BlockFile::from_package(self.package)
    }

    fn redefine(&mut self, change: impl FnOnce(&mut BlockDef)) -> Result<(), LcblockError> {
        let mut def = (*self
            .package
            .drawing
            .block(self.root())
            .ok_or(LcblockError::NoSuchBlock)?
            .clone())
        .clone();
        change(&mut def);
        let mut package = self.package.clone();
        let redefinition = package
            .drawing
            .redefined_blocks(def)
            .map_err(|why| LcblockError::Refused(why.to_owned()))?;
        package.drawing.set_blocks(redefinition.blocks);
        *self = BlockFile::from_package(package)?;
        Ok(())
    }

    /// Reads a file's bytes: the size cap, then the strict parse, then the
    /// format, then the payload and its rules.
    pub fn read(bytes: &[u8]) -> Result<BlockFile, LcblockError> {
        if bytes.len() > MAX_BYTES {
            return Err(LcblockError::TooLarge { max: MAX_BYTES });
        }
        let value = strict_json::parse(bytes, MAX_DEPTH, MAX_VALUES).map_err(LcblockError::Json)?;
        let Value::Object(mut top) = value else {
            return Err(LcblockError::NotLcblock);
        };
        if top.remove("format").as_ref().and_then(Value::as_str) != Some(FORMAT) {
            return Err(LcblockError::NotLcblock);
        }
        let version = top.remove("format_version").and_then(|v| v.as_u64());
        if version != Some(FORMAT_VERSION) {
            return Err(LcblockError::FormatVersion(version));
        }
        let package = top.remove("package").ok_or(LcblockError::NotLcblock)?;
        if let Some(name) = top.keys().next() {
            return Err(LcblockError::UnknownField(name.clone()));
        }
        BlockFile::from_package(BlocksPackage::from_value(&package)?)
    }

    /// The file's bytes: indented so it can be read and compared by eye.
    /// What is written is read back first, so this never produces a file that
    /// `read` would refuse.
    pub fn to_bytes(&self) -> Result<Vec<u8>, LcblockError> {
        let file = json!({
            "format": FORMAT,
            "format_version": FORMAT_VERSION,
            "package": self.package.to_value()?,
        });
        let mut bytes =
            serde_json::to_vec_pretty(&file).map_err(|e| LcblockError::Io(e.to_string()))?;
        bytes.push(b'\n');
        BlockFile::read(&bytes)?;
        Ok(bytes)
    }

    /// Writes the file to `path`: to a temporary file beside it, then renamed
    /// over the old one, so a crash leaves the old file or the new one.
    pub fn save(&self, path: &Path) -> Result<(), LcblockError> {
        let bytes = self.to_bytes()?;
        write_atomic(path, &bytes).map_err(|e| LcblockError::Io(e.to_string()))
    }

    /// Reads the file at `path`.
    pub fn load(path: &Path) -> Result<BlockFile, LcblockError> {
        let len = std::fs::metadata(path)
            .map_err(|e| LcblockError::Io(e.to_string()))?
            .len();
        if len > MAX_BYTES as u64 {
            return Err(LcblockError::TooLarge { max: MAX_BYTES });
        }
        let bytes = std::fs::read(path).map_err(|e| LcblockError::Io(e.to_string()))?;
        BlockFile::read(&bytes)
    }
}

/// Writes `bytes` to `path` atomically: to a temporary file in the same
/// folder, then renamed over the old one, so a crash leaves the old file or
/// the new one and never half of one.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let temp = path.with_file_name(format!("{}.tmp", name.unwrap_or_default()));
    let result = (|| {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

mod dxf;
#[cfg(test)]
mod dxf_tests;
mod from_file;
#[cfg(test)]
mod from_file_tests;
#[cfg(test)]
mod tests;
