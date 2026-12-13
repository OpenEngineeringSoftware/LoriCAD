//! The Spelling page of Settings: which dictionary the check uses, what it
//! leaves out, the dictionaries installed, and the words the user has added.
//! It edits a draft of [`Memory`](crate::spell_memory::Memory); the dialog
//! commits it with OK or Apply, as the other pages do.

use eframe::egui;
use loricad_core::spell::Language;
use loricad_files::spell::{DictionaryInfo, ScanNote};
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

use crate::spell_memory::Memory;

/// Most added words listed at once; the rest are reached by the language's
/// own list shrinking as words are removed.
const LISTED_WORDS: usize = 200;

/// What the page needs besides the draft, and what it asks for.
pub struct Page<'a> {
    pub memory: &'a mut Memory,
    /// The dictionaries installed, and what the last scan skipped.
    pub infos: &'a [DictionaryInfo],
    pub notes: &'a [ScanNote],
    /// The dictionary folder in use, for the page to show.
    pub folder: Option<String>,
    /// Set when the user pressed Rescan.
    pub rescan: bool,
    /// Set when the user pressed Add dictionary.
    pub add: bool,
}

pub fn page(ui: &mut egui::Ui, theme: &Theme, page: &mut Page<'_>) {
    language(ui, theme, page);
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("Leave out"), |ui| {
        ui.checkbox(
            &mut page.memory.as_you_type,
            t!("Underline misspelt words while editing text"),
        );
        ui.checkbox(
            &mut page.memory.ignore_uppercase,
            t!("Words in capital letters, such as CAD"),
        );
        ui.checkbox(
            &mut page.memory.ignore_with_digits,
            t!("Words with numbers, such as M8"),
        );
    });
    ui.add_space(6.0);
    installed(ui, theme, page);
    ui.add_space(6.0);
    words(ui, theme, page);
}

/// The language the check starts with.
fn language(ui: &mut egui::Ui, theme: &Theme, page: &mut Page<'_>) {
    widgets::group_box(ui, theme, &t!("Check text against"), |ui| {
        let chosen = page.memory.chosen();
        let shown = page
            .infos
            .iter()
            .find(|i| Some(&i.language) == chosen.as_ref())
            .or_else(|| page.infos.first())
            .map_or_else(String::new, |i| i.name.clone());
        let width = ui.available_width().min(280.0);
        widgets::dropdown(ui, theme, "spell_language_setting", &shown, width, |ui| {
            for info in page.infos {
                let on = Some(&info.language) == chosen.as_ref();
                if ui.selectable_label(on, &info.name).clicked() {
                    page.memory.language = Some(info.language.code().to_owned());
                }
            }
        });
        note(
            ui,
            theme,
            &t!("The language of the text in your drawings. It is not the language of the interface."),
        );
    });
}

/// The dictionaries found, and the files that could not be used.
fn installed(ui: &mut egui::Ui, theme: &Theme, page: &mut Page<'_>) {
    widgets::group_box(ui, theme, &t!("Dictionaries"), |ui| {
        for info in page.infos {
            let from = if info.built_in {
                t!("built in")
            } else {
                t!("from the dictionary folder")
            };
            ui.label(format!("{} ({}, {})", info.name, info.language, from));
        }
        for skipped in page.notes {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("{}: {}", skipped.file, skipped.reason),
            );
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if widgets::secondary_button(ui, theme, &t!("Rescan")).clicked() {
                page.rescan = true;
            }
            if widgets::secondary_button(ui, theme, &t!("Add dictionary...")).clicked() {
                page.add = true;
            }
        });
        if let Some(folder) = &page.folder {
            note(
                ui,
                theme,
                &t!(
                    "To add a language, put its .aff and .dic files in %{folder} (the Files page chooses the folder), then press Rescan.",
                    folder = folder
                ),
            );
        }
    });
}

/// Ask for a `.aff` or `.dic` file and copy its pair into `folder`; the
/// line to show the user, and whether the dictionaries need loading again.
pub fn add_dictionary(
    picker: &mut dyn crate::picker::FilePicker,
    folder: Option<&std::path::Path>,
) -> Option<(String, bool)> {
    let Some(folder) = folder else {
        return Some((
            t!("There is no dictionary folder to add to.").into_owned(),
            false,
        ));
    };
    let picked = picker.open_file(
        &t!("Add dictionary"),
        None,
        ("Hunspell dictionary", &["aff", "dic"]),
    )?;
    Some(match loricad_files::spell::install(&picked, folder) {
        Ok(language) => (
            t!("Added the dictionary %{language}.", language = language).into_owned(),
            true,
        ),
        Err(why) => (reason(&why).into_owned(), false),
    })
}

fn reason(why: &loricad_files::spell::InstallError) -> std::borrow::Cow<'static, str> {
    use loricad_files::spell::InstallError as E;
    match why {
        E::NotALanguage => t!("The file's name must be a language code, such as fr_FR.aff."),
        E::Unreadable => t!("Both the .aff and the .dic file are needed, as UTF-8 text."),
        E::NotHunspell => t!("That is not a Hunspell dictionary this version can read."),
        E::Folder => t!("The dictionary folder could not be written to."),
    }
}

/// The words added with Add to Dictionary, for the language being checked.
fn words(ui: &mut egui::Ui, theme: &Theme, page: &mut Page<'_>) {
    let language = page
        .memory
        .chosen()
        .or_else(|| page.infos.first().map(|i| i.language.clone()));
    let Some(language) = language else { return };
    widgets::group_box(ui, theme, &t!("Your words"), |ui| {
        let typed_id = ui.make_persistent_id("spell_new_word");
        let mut typed: String = ui.data_mut(|d| d.get_temp(typed_id)).unwrap_or_default();
        ui.horizontal(|ui| {
            let add = ui.add(egui::TextEdit::singleline(&mut typed).desired_width(180.0));
            let enter = add.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = widgets::secondary_button(ui, theme, &t!("Add")).clicked();
            if (enter || clicked) && page.memory.add(&language, &typed) {
                typed.clear();
            }
        });
        ui.data_mut(|d| d.insert_temp(typed_id, typed));
        let list: Vec<String> = page
            .memory
            .words
            .get(language.code())
            .map(|set| set.iter().take(LISTED_WORDS).cloned().collect())
            .unwrap_or_default();
        if list.is_empty() {
            note(ui, theme, &t!("No words added for this language yet."));
        }
        let mut removed = None;
        egui::ScrollArea::vertical()
            .max_height(140.0)
            .id_salt("spell_words")
            .show(ui, |ui| {
                for word in &list {
                    ui.horizontal(|ui| {
                        if widgets::secondary_button(ui, theme, &t!("Remove")).clicked() {
                            removed = Some(word.clone());
                        }
                        ui.label(word);
                    });
                }
            });
        if let Some(word) = removed {
            remove(page.memory, &language, &word);
        }
    });
}

/// Take `word` out of the list of `language`.
pub(crate) fn remove(memory: &mut Memory, language: &Language, word: &str) {
    if let Some(set) = memory.words.get_mut(language.code()) {
        set.remove(&word.to_lowercase());
        if set.is_empty() {
            memory.words.remove(language.code());
        }
    }
}

fn note(ui: &mut egui::Ui, theme: &Theme, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(theme.font_size_small)
            .color(theme.colors.text_weak),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_the_last_word_drops_the_language_entry() {
        let en = Language::parse("en-US").unwrap();
        let mut m = Memory::default();
        m.add(&en, "Kitemark");
        m.add(&en, "widget");
        remove(&mut m, &en, "KITEMARK");
        assert!(!m.knows(&en, "kitemark") && m.knows(&en, "widget"));
        remove(&mut m, &en, "widget");
        assert!(m.words.is_empty());
        remove(&mut m, &en, "absent");
    }
}
