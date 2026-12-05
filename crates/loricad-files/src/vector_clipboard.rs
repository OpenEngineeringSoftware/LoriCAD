//! Portable formats for copying drawing objects through a system clipboard.

use loricad_core::{plot, Document};

pub use crate::svg_vectors::read_svg_vectors;

/// The same vector artwork offered under two clipboard formats.
pub struct ClipboardVectors {
    pub svg: String,
    pub pdf: Vec<u8>,
}

pub fn clipboard_vectors(document: &Document) -> Option<ClipboardVectors> {
    let sheet = plot::vector_selection(document).ok()?;
    Some(ClipboardVectors {
        svg: crate::plot::svg_artwork(&sheet),
        pdf: crate::plot::pdf(&sheet),
    })
}
