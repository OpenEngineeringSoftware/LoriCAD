//! Turn clipboard vector payloads into a drawing that PASTECLIP can absorb.

use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};

use loricad_core::InsertUnits;
use loricad_files::{read_svg_vectors, DwgFormat, DxfFormat, FileError, FileFormat, Loaded};

#[cfg_attr(any(not(windows), test), allow(dead_code))]
pub(super) enum Payload {
    Svg(Vec<u8>),
    File(PathBuf),
    Unavailable(&'static str),
}

const MAX_DRAWING_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy)]
enum Kind {
    Svg,
    Dxf,
    Dwg,
}

fn kind(path: &Path) -> Option<Kind> {
    let ext = path.extension().and_then(OsStr::to_str)?;
    if ext.eq_ignore_ascii_case("svg") {
        Some(Kind::Svg)
    } else if ext.eq_ignore_ascii_case("dxf") {
        Some(Kind::Dxf)
    } else if ext.eq_ignore_ascii_case("dwg") {
        Some(Kind::Dwg)
    } else {
        None
    }
}

#[cfg(all(windows, not(test)))]
pub(super) fn is_vector_file(path: &Path) -> bool {
    kind(path).is_some()
}

impl Payload {
    pub(super) fn from_text(text: &str) -> Option<Self> {
        is_svg(text).then(|| Self::Svg(text.as_bytes().to_vec()))
    }

    pub(super) fn load(self, units: InsertUnits) -> Result<Loaded, FileError> {
        match self {
            Self::Svg(bytes) => read_svg_vectors(&bytes, units),
            Self::File(path) => file(&path, units),
            Self::Unavailable(reason) => Err(FileError::Unsupported(reason.to_owned())),
        }
    }
}

fn is_svg(text: &str) -> bool {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let leading = &text[..text.floor_char_boundary(4096)];
    leading.starts_with("<svg") || (leading.starts_with('<') && leading.contains("<svg"))
}

fn file(path: &Path, units: InsertUnits) -> Result<Loaded, FileError> {
    let kind = kind(path).ok_or_else(|| FileError::UnknownFormat(path.into()))?;
    let file = std::fs::File::open(path)?;
    let limit = if matches!(kind, Kind::Svg) {
        8 * 1024 * 1024
    } else {
        MAX_DRAWING_BYTES
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(FileError::Unsupported(
            "clipboard drawing is too large or is not a regular file".to_owned(),
        ));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(FileError::Unsupported(
            "clipboard drawing exceeds its size limit".to_owned(),
        ));
    }
    match kind {
        Kind::Svg => read_svg_vectors(&bytes, units),
        Kind::Dxf => DxfFormat.read(&bytes),
        Kind::Dwg => DwgFormat.read(&bytes),
    }
}
