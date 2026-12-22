use std::borrow::Cow;
use std::fmt;

use loricad_core::{Document, Point};

#[cfg(all(windows, not(test)))]
#[path = "windows.rs"]
mod windows;

#[cfg(not(test))]
pub(super) fn read() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

pub(super) fn read_native() -> Option<String> {
    #[cfg(all(windows, not(test)))]
    {
        windows::read_native()
    }
    #[cfg(any(not(windows), test))]
    {
        None
    }
}

/// Why a copy did not reach the system clipboard, in words for the user.
#[derive(Debug)]
pub(super) struct CopyError(Cow<'static, str>);

impl From<&'static str> for CopyError {
    fn from(why: &'static str) -> Self {
        Self(Cow::Borrowed(why))
    }
}

impl From<String> for CopyError {
    fn from(why: String) -> Self {
        Self(Cow::Owned(why))
    }
}

impl fmt::Display for CopyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CopyError {}

/// The state of the system clipboard just after a copy, to tell whether it
/// still holds that copy.
pub(super) type Stamp = std::num::NonZeroU32;

/// Put a copy on the clipboard. The stamp is for `add_autocad`; there is none
/// where nothing can be added.
#[cfg(all(windows, not(test)))]
pub(super) fn write_copy(text: &str, drawing: &Document) -> Result<Option<Stamp>, CopyError> {
    windows::write(text, drawing)
}

/// Add the drawing in AutoCAD's own form to the copy `stamp` marks, whose
/// native form is `text`. Slow.
pub(super) fn add_autocad(
    text: &str,
    drawing: &Document,
    base: Point,
    stamp: Stamp,
) -> Result<(), CopyError> {
    #[cfg(all(windows, not(test)))]
    {
        windows::add_autocad(text, drawing, base, stamp)
    }
    #[cfg(any(not(windows), test))]
    {
        let _ = (text, drawing, base, stamp);
        Ok(())
    }
}

#[cfg(all(not(windows), not(test)))]
pub(super) fn write_copy(text: &str, _drawing: &Document) -> Result<Option<Stamp>, CopyError> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.set_text(text.to_owned()))
        .map(|()| None)
        .map_err(|error| error.to_string().into())
}

pub(super) fn vectors() -> Option<super::external::Payload> {
    #[cfg(all(windows, not(test)))]
    {
        windows::vectors()
    }
    #[cfg(any(not(windows), test))]
    {
        None
    }
}

/// egui emits a paste event only when it reads nonempty clipboard text.
pub(super) fn has_vector_only() -> bool {
    #[cfg(all(windows, not(test)))]
    {
        read().is_none_or(|text| text.is_empty()) && windows::has_vectors()
    }
    #[cfg(any(not(windows), test))]
    {
        false
    }
}

#[cfg(test)]
thread_local! {
    static TEXT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(super) fn read() -> Option<String> {
    TEXT.with(|t| t.borrow().clone())
}

#[cfg(test)]
pub(super) fn write(text: &str) {
    TEXT.with(|t| *t.borrow_mut() = Some(text.to_owned()));
}

#[cfg(test)]
pub(super) fn write_copy(text: &str, _drawing: &Document) -> Result<Option<Stamp>, CopyError> {
    write(text);
    Ok(None)
}
