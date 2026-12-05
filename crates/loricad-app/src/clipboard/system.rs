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

#[cfg(all(windows, not(test)))]
pub(super) fn write_copy(text: &str, drawing: &Document, base: Point) -> Option<String> {
    windows::write(text, drawing, base)
}

#[cfg(all(not(windows), not(test)))]
pub(super) fn write_copy(text: &str, _drawing: &Document, _base: Point) -> Option<String> {
    let mut clipboard = match arboard::Clipboard::new() {
        Ok(clipboard) => clipboard,
        Err(error) => return Some(error.to_string()),
    };
    clipboard
        .set_text(text.to_owned())
        .err()
        .map(|error| error.to_string())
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
pub(super) fn write_copy(text: &str, _drawing: &Document, _base: Point) -> Option<String> {
    write(text);
    None
}
