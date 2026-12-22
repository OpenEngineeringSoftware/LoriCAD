//! Windows clipboard formats are read or written under one clipboard lock.

use clipboard_win::{formats, raw, Clipboard as WinClipboard};
use loricad_core::{Document, Point};

use crate::clipboard::{
    autocad,
    autocad_record::{is_format_name, staged_file, CLIP_FORMATS},
    external::{is_vector_file, Payload},
    system::{CopyError, Stamp},
};

const NATIVE: &str = "application/x-loricad-clipboard";
const MAX_NATIVE_BYTES: usize = 64 * 1024 * 1024;
const SVG: &str = "image/svg+xml";
const SVG_NAMES: [&str; 3] = [SVG, "image/x-inkscape-svg", "SVG"];
const PDF_NAMES: [&str; 2] = ["Portable Document Format", "application/pdf"];
const MAX_VECTOR_BYTES: usize = 8 * 1024 * 1024;

/// Replace the clipboard with this copy, and say what marks it there.
pub(super) fn write(native: &str, document: &Document) -> Result<Option<Stamp>, CopyError> {
    let vectors = loricad_files::clipboard_vectors(document);
    let lock = lock()?;
    fill(native, vectors.as_ref(), None)?;
    drop(lock);
    Ok(raw::seq_num())
}

/// Prepare a DWG with AutoCAD's console and write the copy `stamp` marks
/// again with it. A newer copy, from here or another program, is left alone.
pub(super) fn add_autocad(
    native: &str,
    document: &Document,
    base: Point,
    stamp: Stamp,
) -> Result<(), CopyError> {
    let Some(prepared) = autocad::prepare(document, base)
        .map_err(|reason| format!("AutoCAD clipboard: {reason}"))?
    else {
        return Ok(());
    };
    let vectors = loricad_files::clipboard_vectors(document);
    let _lock = lock()?;
    if raw::seq_num() == Some(stamp) {
        fill(native, vectors.as_ref(), Some(&prepared.data))?;
        prepared.keep();
    }
    Ok(())
}

fn lock() -> Result<WinClipboard, CopyError> {
    WinClipboard::new_attempts(3).map_err(|_| "The system clipboard is busy.".into())
}

/// Empty the clipboard and write every form of a copy, under the caller's
/// lock. A program may take the first form it knows, so AutoCAD's goes first.
fn fill(
    native: &str,
    vectors: Option<&loricad_files::ClipboardVectors>,
    acad: Option<&[u8]>,
) -> Result<(), CopyError> {
    let Some(native_format) = raw::register_format(NATIVE) else {
        return Err("The system clipboard format could not be registered.".into());
    };
    if raw::empty().is_err() {
        return Err("The system clipboard could not be cleared.".into());
    }
    let published = acad.is_none_or(|data| {
        // Offer every name, even if one cannot be written.
        let written = CLIP_FORMATS.map(|name| put(name, data));
        written.into_iter().all(|done| done)
    });
    // Native objects stay in a private format so AutoCAD cannot paste JSON as text.
    if raw::set_without_clear(native_format.get(), native.as_bytes()).is_err() {
        return Err("The native drawing could not be written to the system clipboard.".into());
    }
    if let Some(vectors) = vectors {
        put(SVG, vectors.svg.as_bytes());
        for name in PDF_NAMES {
            put(name, &vectors.pdf);
        }
    }
    if published {
        Ok(())
    } else {
        Err("The AutoCAD clipboard format could not be published.".into())
    }
}

pub(super) fn read_native() -> Option<String> {
    let format = raw::register_format(NATIVE)?.get();
    let _lock = WinClipboard::new_attempts(3).ok()?;
    let mut data = read(format, MAX_NATIVE_BYTES)?;
    if let Some(end) = data.iter().position(|&byte| byte == 0) {
        data.truncate(end);
    }
    String::from_utf8(data).ok()
}

fn put(name: &str, bytes: &[u8]) -> bool {
    raw::register_format(name)
        .is_some_and(|format| raw::set_without_clear(format.get(), bytes).is_ok())
}

pub(super) fn vectors() -> Option<Payload> {
    let _lock = WinClipboard::new_attempts(3).ok()?;
    let mut refused = None;
    for name in SVG_NAMES {
        let Some(id) = raw::register_format(name).map(|id| id.get()) else {
            continue;
        };
        if raw::is_format_avail(id) {
            if let Some(bytes) = read(id, MAX_VECTOR_BYTES) {
                return Some(Payload::Svg(bytes));
            }
            refused = Some("SVG clipboard data could not be read or exceeds 8 MiB");
        }
    }

    for format in raw::EnumFormats::new()
        .take(128)
        .filter(|id| is_autocad_format(*id))
    {
        if let Some(path) = read(format, 64 * 1024).and_then(|bytes| staged_file(&bytes)) {
            return Some(Payload::File(path));
        }
        refused = Some("this AutoCAD clipboard payload does not contain a readable local DWG path");
    }

    if raw::size(formats::CF_HDROP).is_some_and(|size| size.get() <= 64 * 1024) {
        let mut paths = Vec::new();
        if raw::get_file_list_path(&mut paths).is_ok() {
            if let Some(path) = paths.into_iter().find(|p| is_vector_file(p)) {
                return Some(Payload::File(path));
            }
        }
    }
    refused
        .or_else(unsupported_format)
        .map(Payload::Unavailable)
}

fn has_registered(name: &str) -> bool {
    raw::register_format(name).is_some_and(|id| raw::is_format_avail(id.get()))
}

fn unsupported_format() -> Option<&'static str> {
    if [formats::CF_ENHMETAFILE, formats::CF_METAFILEPICT]
        .into_iter()
        .any(raw::is_format_avail)
        || has_registered("image/x-emf")
    {
        Some("this application copied an EMF or WMF picture; use SVG or DXF for editable paste")
    } else if PDF_NAMES.into_iter().any(has_registered) {
        Some("this application copied a PDF; use SVG or DXF for editable paste")
    } else {
        None
    }
}

pub(super) fn has_vectors() -> bool {
    has_registered(NATIVE)
        || SVG_NAMES.into_iter().any(has_registered)
        || unsupported_format().is_some()
        || raw::is_format_avail(formats::CF_HDROP)
        || WinClipboard::new_attempts(1)
            .ok()
            .is_some_and(|_lock| raw::EnumFormats::new().take(128).any(is_autocad_format))
}

fn is_autocad_format(format: u32) -> bool {
    raw::format_name_big(format).is_some_and(|name| is_format_name(&name))
}

fn read(format: u32, limit: usize) -> Option<Vec<u8>> {
    let size = raw::size(format)?.get();
    if size > limit {
        return None;
    }
    let mut out = Vec::with_capacity(size);
    raw::get_vec(format, &mut out).ok()?;
    Some(out)
}
