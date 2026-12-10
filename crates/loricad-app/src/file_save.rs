//! Choosing a destination when a drawing needs a new file.

use std::path::Path;

use crate::state::AppState;

impl AppState {
    /// Ask where to save drawing `index`, and save it there. Returns false
    /// if the user cancelled or the save failed.
    pub fn save_doc_as(&mut self, index: usize) -> bool {
        let Some(doc) = self.docs.get(index) else {
            return false;
        };
        if doc.lcblock.is_some() {
            return self.save_lcblock_as(index);
        }
        let as_dxf = doc.recovery_origin.is_none()
            && doc
                .path
                .as_deref()
                .and_then(loricad_files::format_for)
                .is_some_and(|format| format.extensions() == ["dxf"]);
        // A recovered drawing has no file of its own: its original is only
        // where to start, so saving can never silently replace it.
        let (title, suggested, directory) = match &doc.recovery_origin {
            Some(origin) => (
                "Save recovered drawing as",
                origin.file_name().map_or_else(
                    || format!("{}.{}", doc.title, loricad_files::NATIVE_EXTENSION),
                    |n| n.to_string_lossy().into_owned(),
                ),
                origin.parent().map(Path::to_owned),
            ),
            None => (
                "Save drawing as",
                format!(
                    "{}.{}",
                    doc.title,
                    if as_dxf {
                        "dxf"
                    } else {
                        loricad_files::NATIVE_EXTENSION
                    }
                ),
                self.folder_for_dialogs(doc.source_path()),
            ),
        };
        let Some(chosen) = self.picker.save(
            title,
            &suggested,
            directory.as_deref(),
            if as_dxf {
                loricad_files::dxf_filter()
            } else {
                loricad_files::native_filter()
            },
        ) else {
            return false;
        };
        let path = if as_dxf {
            chosen.with_extension("dxf")
        } else {
            loricad_files::native_path(&chosen)
        };
        self.begin_save(index, &path)
    }
}
