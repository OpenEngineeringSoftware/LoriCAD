//! Starting a drawing from a template, and saving one. A template is only
//! read: what is made from it is a new drawing with no file, which is not
//! counted as changed until it is edited.

use loricad_commands::Session;
use loricad_core::Document;

use crate::io::Done;
use crate::state::AppState;
use crate::templates::{Source, Template};
use loricad_commands::Wording;
use loricad_ui::key;

impl AppState {
    /// A new drawing from `template`: a starter at once, a file after it has
    /// been read in the background.
    pub fn new_from_template(&mut self, template: &Template) {
        match &template.source {
            Source::Starter(starter) => self.start_from(starter.document()),
            Source::File(path) => {
                let path = path.clone();
                let name = template.name.clone();
                self.set_message(Wording::new(
                    key!("Opening template %{name}..."),
                    &[("name", &name)],
                ));
                self.submit(move || Done::FromTemplate {
                    name,
                    result: Box::new(loricad_files::load(&path)),
                });
            }
        }
    }

    /// A template file has been read.
    pub(crate) fn finish_template(
        &mut self,
        name: &str,
        result: Result<loricad_files::Loaded, loricad_files::FileError>,
    ) {
        match result {
            Ok(loaded) => {
                for warning in &loaded.warnings {
                    self.cmdline.say(warning.clone());
                }
                self.start_from(loaded.document);
            }
            Err(error) => self.tell(Wording::new(
                key!("Could not use template %{name}: %{error}"),
                &[("name", name), ("error", &error.to_string())],
            )),
        }
    }

    /// Show `document` as a new untitled drawing.
    fn start_from(&mut self, mut document: Document) {
        // On in a new drawing, unless the template says otherwise.
        if document.zone_sizing().is_none() {
            document.set_zone_sizing(Some(true));
        }
        document.new_objects_by_layer();
        self.abort_command();
        let title = format!("Drawing{}", self.next_doc_number);
        self.next_doc_number += 1;
        let doc = self.install_document(title, Session::with_document(document));
        doc.view.request_zoom_extents();
        let uid = doc.uid;
        self.load_xrefs_at_open(uid);
    }

    /// Ask where, and write a copy of the active drawing there as a template
    /// (starting in the templates folder). The drawing itself stays as it is.
    pub fn save_as_template(&mut self) -> bool {
        self.ask_file(Self::choose_template).unwrap_or(false)
    }

    fn choose_template(&mut self, pass: crate::picker::Cleared) -> bool {
        let doc = &self.docs[self.active];
        let suggested = format!("{}.{}", doc.title, loricad_files::TEMPLATE_EXTENSION);
        let directory = self.templates_dir.clone().inspect(|d| {
            let _ = std::fs::create_dir_all(d);
        });
        let Some(chosen) = self.picker.with(pass).save(
            "Save as template",
            &suggested,
            directory.as_deref(),
            loricad_files::template_filter(),
        ) else {
            return false;
        };
        let path = loricad_files::template_path(&chosen);
        self.begin_export(&path);
        true
    }
}

#[cfg(test)]
#[path = "template_state_tests.rs"]
mod tests;
