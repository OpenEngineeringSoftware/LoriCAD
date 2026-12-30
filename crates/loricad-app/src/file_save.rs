//! Choosing a destination when a drawing needs a new file.

use std::path::Path;

use crate::files::same_file;
use crate::picker::Cleared;
use crate::state::AppState;

impl AppState {
    /// Ask where to save drawing `index`, and save it there. Returns false
    /// if the user cancelled or the save failed.
    pub fn save_doc_as(&mut self, index: usize) -> bool {
        let Some(uid) = self.docs.get(index).map(|d| d.uid) else {
            return false;
        };
        let choose = move |state: &mut Self, pass| {
            let index = state.docs.iter().position(|d| d.uid == uid);
            index.is_some_and(|i| state.choose_save(i, pass))
        };
        self.ask_file(choose).unwrap_or(false)
    }

    /// The file dialog of [`save_doc_as`](Self::save_doc_as), and the save.
    pub(crate) fn choose_save(&mut self, index: usize, pass: Cleared) -> bool {
        let Some(doc) = self.docs.get(index) else {
            return false;
        };
        if doc.lcblock.is_some() {
            return self.save_lcblock_as(index, pass);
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
        // A DXF can stay one or become a drawing of our own: the name's
        // extension, which follows the kind picked in the dialog, says which.
        let kinds = [loricad_files::dxf_filter(), loricad_files::native_filter()];
        let kinds = if as_dxf { &kinds[..] } else { &kinds[1..] };
        let Some(chosen) =
            self.picker
                .with(pass)
                .save_as_one_of(title, &suggested, directory.as_deref(), kinds)
        else {
            return false;
        };
        let path = if as_dxf && !loricad_files::is_native(&chosen) {
            chosen.with_extension("dxf")
        } else {
            loricad_files::native_path(&chosen)
        };
        self.begin_save(index, &path)
    }

    /// Write a copy of the active drawing as DXF, for other CAD programs.
    /// The drawing itself stays as it is: still unsaved if it was, and still
    /// tied to its own file.
    pub fn export_dxf(&mut self) -> bool {
        self.ask_file(Self::choose_export).unwrap_or(false)
    }

    fn choose_export(&mut self, pass: Cleared) -> bool {
        if self.docs[self.active].lcblock.is_some() {
            return self.export_lcblock_dxf(pass);
        }
        let doc = &self.docs[self.active];
        let suggested = format!("{}.dxf", doc.title);
        let directory = self.folder_for_dialogs(doc.path.as_deref());
        let Some(chosen) = self.picker.with(pass).save(
            "Export DXF",
            &suggested,
            directory.as_deref(),
            loricad_files::dxf_filter(),
        ) else {
            return false;
        };
        let path = if loricad_files::format_for(&chosen).is_some_and(|f| f.extensions() == ["dxf"])
        {
            chosen
        } else {
            chosen.with_extension("dxf")
        };
        // A drawing shown from above has lost its heights: exporting over the
        // file it came from would lose them there too.
        let doc = &self.docs[self.active];
        if doc.flattened_on_open > 0 && doc.source_path().is_some_and(|p| same_file(p, &path)) {
            self.opens.export_over = Some((doc.uid, path));
            return false;
        }
        self.begin_export(&path);
        true
    }
}
