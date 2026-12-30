//! The Content Manager's linetypes and the drawing (issue #324): importing a
//! `.lin` file into the library, and loading a built-in or library linetype
//! into the drawing, sized for its `MEASUREMENT`, as one undo step. A
//! linetype the drawing has under the same name with another pattern is not
//! replaced until the user agrees, as everything that uses it would change.
//! The Linetype Manager's Load window reads the library and Recent here too.

use loricad_content::library::Shelved;
use loricad_core::linetype::LinetypeDef;
use rust_i18n::t;

use crate::content_manager::{Linetypes, Loaded};
use crate::state::AppState;

impl AppState {
    /// Asks for a `.lin` file and offers its linetypes to the Content
    /// Manager for import.
    pub(crate) fn pick_linetypes_to_import(&mut self) {
        self.ask_file(Self::import_linetypes);
    }

    fn import_linetypes(&mut self, pass: crate::picker::Cleared) {
        const LIN: crate::picker::Filter = ("Linetype files", &["lin"]);
        let title = t!("Import linetypes");
        let Some(path) = self.picker.with(pass).open_file(&title, None, LIN) else {
            return;
        };
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let content = &mut self.command_dialogs.content;
        match std::fs::read(&path) {
            // AutoCAD's own .lin files are not all UTF-8: only descriptions
            // can lose a character, never the lengths.
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                content.start_shelf_import::<Linetypes>(&file, &text);
            }
            Err(error) => content.say(format!("Could not read {file}: {error}")),
        }
    }

    /// Loads the built-in or library linetype `name` into the drawing.
    /// Returns what to say, or the name of a linetype the drawing has with
    /// another pattern when `replace` is not set.
    pub(crate) fn load_library_linetype(&mut self, name: &str, replace: bool) -> Loaded {
        let Some(def) = self.library_linetype(name) else {
            let said = t!("No linetype is called \"%{name}\".", name = name);
            return Loaded::Said(said.into_owned());
        };
        let document = self.session().document();
        let elements = def.for_drawing(document.units().metric());
        let mut table = document.linetypes().clone();
        let scale = document.linetype_scale();
        let said = match table.named(&def.name) {
            Some(record) if record.elements == elements => {
                t!("The drawing already has \"%{name}\".", name = record.name).into_owned()
            }
            Some(record) if !replace => return Loaded::Differs(record.name.clone()),
            _ => {
                if let Err(error) = table.load_definition(&def.name, &def.description, elements) {
                    return Loaded::Said(error.to_string());
                }
                self.set_linetypes(table, scale);
                let mut said = t!("\"%{name}\" loaded into the drawing.", name = def.name);
                if def.complex {
                    said = format!("{said} {}", t!("Its text or shapes are not drawn yet.")).into();
                }
                said.into_owned()
            }
        };
        self.touch_recent_linetype(&def.name);
        Loaded::Said(said)
    }

    /// The built-in linetype called `name` (any case), else the library's
    /// live one.
    fn library_linetype(&self, name: &str) -> Option<LinetypeDef> {
        let stock = LinetypeDef::stock()
            .into_iter()
            .find(|d| d.name.eq_ignore_ascii_case(name));
        stock.or_else(|| {
            self.defaults()
                .library
                .with(|lib| lib.find_live::<LinetypeDef>(name))
                .unwrap_or(None)
        })
    }

    /// The library's live linetypes, for the Linetype Manager's Load window.
    /// A library that cannot be opened is said, and offers none.
    pub(crate) fn library_linetypes(&mut self) -> Vec<Shelved<LinetypeDef>> {
        let live = self
            .defaults()
            .library
            .with(|lib| lib.live::<LinetypeDef>().to_vec());
        live.unwrap_or_else(|error| {
            self.message = error.to_string();
            Vec::new()
        })
    }

    /// Puts `name` first in the Content Manager's Recent linetypes. Recent
    /// is a convenience: a library that cannot be written to does not stop
    /// a load.
    pub(crate) fn touch_recent_linetype(&self, name: &str) {
        let _ = self
            .defaults()
            .library
            .with(|lib| lib.touch_shelved::<LinetypeDef>(name));
    }
}
