//! The words that name a kind of definition in the Content Manager, as
//! English keys, translated where they are shown.

use loricad_ui::i18n::tr;

/// The words that name a kind, as English keys (`key!`), translated where
/// they are shown. `%{...}` parts are filled in by [`fill`].
pub struct Words {
    /// The kind's tab.
    pub heading: &'static str,
    pub mine: &'static str,
    pub built_in: &'static str,
    pub favourites: &'static str,
    pub recent: &'static str,
    pub trash: &'static str,
    pub empty_mine: &'static str,
    pub empty_favourites: &'static str,
    pub empty_recent: &'static str,
    pub delete_folder: &'static str,
    pub details_hint: &'static str,
    /// The button and menu item that does what a double-click does.
    pub use_it: &'static str,
    pub search: &'static str,
    pub import_tip: &'static str,
    pub import_title: &'static str,
    /// With `%{file}`.
    pub import_from: &'static str,
    /// With `%{file}`.
    pub none_in_file: &'static str,
    pub no_match: &'static str,
    pub point_at: &'static str,
    pub tick: &'static str,
    /// With `%{count}` and `%{into}`.
    pub imported: &'static str,
    pub moved_to_mine: &'static str,
    /// The heading of This drawing's contents.
    pub drawing: &'static str,
    pub empty_drawing: &'static str,
    /// How a definition of the drawing stands against the built-in one of
    /// its name, then against the library's, when they differ.
    pub built_in_same: &'static str,
    pub built_in_differs: &'static str,
    pub library_differs: &'static str,
    /// The status line's questions, with `%{name}`: a built-in name, then a
    /// library one with another pattern.
    pub built_in_taken: &'static str,
    pub library_taken: &'static str,
    /// With `%{name}`.
    pub nothing_to_add: &'static str,
    /// With `%{name}`.
    pub added: &'static str,
    /// With `%{name}`.
    pub not_in_drawing: &'static str,
    /// The icon of the Built-in row.
    pub icon: char,
    /// Keeps the kind's egui ids apart from another kind's.
    pub id: &'static str,
}

/// The translation of `key` with each `%{name}` replaced.
pub fn fill(key: &str, values: &[(&str, &str)]) -> String {
    let mut text = tr(key).into_owned();
    for (name, value) in values {
        text = text.replace(&format!("%{{{name}}}"), value);
    }
    text
}
