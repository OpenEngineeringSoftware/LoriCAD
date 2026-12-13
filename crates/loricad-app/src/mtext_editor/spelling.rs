//! Spelling inside the in-place text editor: a wavy red line under each word
//! the dictionary does not know, and a menu of suggestions on a right click
//! on one. Only the text being edited is checked. The words are found with
//! the same pure code `SPELL` uses; this file only draws them and applies
//! a choice.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use eframe::egui::{self, Color32, Pos2, Shape, Stroke};
use loricad_core::spell::{misspellings, Language, Place, Slot, Speller, TextForm};
use loricad_core::{EntityId, TextStyle};
use loricad_files::spell::Dictionaries;
use rust_i18n::t;

use super::state::MTextEditor;
use crate::defaults::CommandDefaults;
use crate::spell_memory::Memory;
use crate::spell_scope::match_case;

/// How many suggestions the menu offers.
const SUGGESTIONS: usize = 5;
/// The size of the wave, in screen pixels.
const WAVE_HEIGHT: f32 = 1.6;
const WAVE_STEP: f32 = 3.0;

/// What the editor window is given besides the draft: the drawing's text
/// styles, and the spelling dictionaries and memory when it should check.
pub struct Aids<'a> {
    pub styles: &'a [TextStyle],
    pub spell: Option<Arc<CommandDefaults>>,
}

impl<'a> Aids<'a> {
    /// Styles only: nothing is checked.
    #[cfg(test)]
    pub fn styles(styles: &'a [TextStyle]) -> Self {
        Self {
            styles,
            spell: None,
        }
    }
}

/// The words found, kept while nothing they depend on changes.
#[derive(Clone, Default)]
struct Marks {
    key: (String, String, usize, usize, usize),
    found: Vec<Range<usize>>,
}

/// Words skipped for the rest of the session (Ignore All in the menu).
#[derive(Clone, Default)]
struct Ignored(HashSet<String>);

/// The word under the pointer when the menu was opened.
#[derive(Clone)]
struct Target {
    range: Range<usize>,
    word: String,
}

fn marks_id() -> egui::Id {
    egui::Id::unique("mtext_spell_marks")
}

fn ignored_id() -> egui::Id {
    egui::Id::unique("mtext_spell_ignored")
}

fn target_id() -> egui::Id {
    egui::Id::unique("mtext_spell_target")
}

/// The language checked: the one chosen, else the first dictionary.
fn language_of(memory: &Memory, dictionaries: &Dictionaries) -> Option<Language> {
    memory
        .chosen()
        .or_else(|| dictionaries.languages().into_iter().next())
}

/// The byte ranges of the misspelt words of the draft. Empty when checking
/// is off or the language has no dictionary.
fn found(
    ctx: &egui::Context,
    editor: &MTextEditor,
    defaults: &CommandDefaults,
) -> Vec<Range<usize>> {
    let memory = defaults.spell.get();
    if !memory.as_you_type {
        return Vec::new();
    }
    let dictionaries = defaults.dictionaries.get();
    let Some(language) = language_of(&memory, &dictionaries) else {
        return Vec::new();
    };
    let ignored: Ignored = ctx.data(|d| d.get_temp(ignored_id())).unwrap_or_default();
    let contents = editor.text().contents.as_str();
    let key = (
        contents.to_owned(),
        language.code().to_owned(),
        memory.words.get(language.code()).map_or(0, |w| w.len()),
        ignored.0.len(),
        Arc::as_ptr(&dictionaries) as usize,
    );
    let cached: Marks = ctx.data(|d| d.get_temp(marks_id())).unwrap_or_default();
    if cached.key == key && !key.0.is_empty() {
        return cached.found;
    }
    let skip =
        |word: &str| ignored.0.contains(&word.to_lowercase()) || memory.knows(&language, word);
    let place = Place {
        id: EntityId(0),
        slot: Slot::MText,
    };
    let found = misspellings(
        place,
        contents,
        TextForm::Formatted,
        &language,
        &*dictionaries,
        memory.token_options(),
        &skip,
    )
    .map(|list| list.into_iter().map(|m| m.word.range).collect())
    .unwrap_or_default();
    ctx.data_mut(|d| {
        d.insert_temp(
            marks_id(),
            Marks {
                key,
                found: Vec::clone(&found),
            },
        )
    });
    found
}

/// Draw a wavy line under each misspelt word. A word the caret is in is left
/// alone, so it is not underlined while it is being typed.
pub(super) fn paint(
    ctx: &egui::Context,
    painter: &egui::Painter,
    to_screen: &dyn Fn(f64, f64) -> Pos2,
    editor: &MTextEditor,
    aids: &Aids<'_>,
    colour: Color32,
) {
    let Some(defaults) = &aids.spell else { return };
    let layout = editor.layout();
    let caret = layout.carets.get(editor.caret()).map(|c| c.source);
    for range in found(ctx, editor, defaults) {
        if caret.is_some_and(|c| (range.start..=range.end).contains(&c)) {
            continue;
        }
        let ends = (
            layout.caret_at(range.start, false),
            layout.caret_at(range.end, true),
        );
        let (Some(from), Some(to)) = ends else {
            continue;
        };
        for rect in layout.selection_rects(from, to) {
            let (a, b) = (
                to_screen(rect.x0, rect.bottom),
                to_screen(rect.x1, rect.bottom),
            );
            painter.add(Shape::line(wave(a, b), Stroke::new(1.0_f32, colour)));
        }
    }
}

/// A zig-zag from `a` to `b`, a little below the line between them.
fn wave(a: Pos2, b: Pos2) -> Vec<Pos2> {
    let along = b - a;
    let length = along.length();
    if length < 1.0 {
        return vec![a, b];
    }
    let dir = along / length;
    let down = egui::vec2(-dir.y, dir.x);
    let steps = (length / WAVE_STEP).ceil().max(1.0) as usize;
    (0..=steps)
        .map(|i| {
            let t = (i as f32 * WAVE_STEP).min(length);
            let up = if i % 2 == 0 { 0.0 } else { WAVE_HEIGHT };
            a + dir * t + down * (up + 1.0)
        })
        .collect()
}

/// A right click on a misspelt word opens a menu of replacements. The word
/// is the one under the caret, which the click has just placed.
pub(super) fn menu(
    response: &egui::Response,
    ctx: &egui::Context,
    editor: &mut MTextEditor,
    aids: &Aids<'_>,
    now: f64,
) {
    let Some(defaults) = &aids.spell else { return };
    if response.secondary_clicked() {
        let at = editor.layout().carets.get(editor.caret()).map(|c| c.source);
        let target = at.and_then(|at| {
            found(ctx, editor, defaults)
                .into_iter()
                .find(|r| (r.start..=r.end).contains(&at))
        });
        let target = target.and_then(|range| {
            let word = editor
                .text()
                .contents
                .as_str()
                .get(range.clone())?
                .to_owned();
            Some(Target { range, word })
        });
        ctx.data_mut(|d| match target {
            Some(t) => {
                d.insert_temp(target_id(), t);
            }
            None => d.remove::<Target>(target_id()),
        });
    }
    let Some(target) = ctx.data(|d| d.get_temp::<Target>(target_id())) else {
        return;
    };
    response.context_menu(|ui| menu_items(ui, ctx, editor, defaults, &target, now));
}

fn menu_items(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    editor: &mut MTextEditor,
    defaults: &CommandDefaults,
    target: &Target,
    now: f64,
) {
    let memory = defaults.spell.get();
    let dictionaries = defaults.dictionaries.get();
    let Some(language) = language_of(&memory, &dictionaries) else {
        return;
    };
    let word = loricad_core::spell::lookup_form(&target.word);
    let suggestions = dictionaries.suggest(&language, &word, SUGGESTIONS);
    if suggestions.is_empty() {
        ui.add_enabled(false, egui::Button::new(t!("(no suggestions)")));
    }
    for suggestion in suggestions {
        let shown = match_case(&target.word, &suggestion);
        if ui.button(egui::RichText::new(&shown).strong()).clicked() {
            editor.replace_range(target.range.clone(), &shown, now);
            ui.close();
        }
    }
    ui.separator();
    if ui.button(t!("Ignore All")).clicked() {
        let lower = target.word.to_lowercase();
        ctx.data_mut(|d| {
            let mut list: Ignored = d.get_temp(ignored_id()).unwrap_or_default();
            list.0.insert(lower);
            d.insert_temp(ignored_id(), list);
        });
        ui.close();
    }
    if ui.button(t!("Add to Dictionary")).clicked() {
        let word = target.word.clone();
        defaults.spell.change(|m| m.add(&language, &word));
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{MText, Point, TextStyleId};

    use super::*;

    fn editor(contents: &str) -> MTextEditor {
        let text = MText::new(Point::new(0.0, 0.0), 2.5, contents, TextStyleId::STANDARD);
        MTextEditor::new(text, TextStyle::standard())
    }

    #[test]
    fn the_misspelt_words_are_found_and_the_cache_follows_the_text_and_the_words() {
        let ctx = egui::Context::default();
        let defaults = CommandDefaults::default();
        let mut e = editor("\\fArial|b1;the windw is {\\C1;open} agian");
        let words = |r: &[Range<usize>], e: &MTextEditor| -> Vec<String> {
            r.iter()
                .map(|r| e.contents()[r.clone()].to_owned())
                .collect()
        };
        let first = found(&ctx, &e, &defaults);
        assert_eq!(words(&first, &e), ["windw", "agian"]);
        // Asked again with nothing changed: the same answer.
        assert_eq!(found(&ctx, &e, &defaults), first);
        // An added word is no longer marked.
        let en = Language::parse("en-US").unwrap();
        defaults.spell.change(|m| m.add(&en, "agian"));
        assert_eq!(words(&found(&ctx, &e, &defaults), &e), ["windw"]);
        // So is one the menu ignored.
        ctx.data_mut(|d| d.insert_temp(ignored_id(), Ignored(["windw".to_owned()].into())));
        assert!(found(&ctx, &e, &defaults).is_empty());
        // Typing changes what is marked.
        e.insert(" wrold", 0.0);
        assert_eq!(words(&found(&ctx, &e, &defaults), &e), ["wrold"]);
    }

    #[test]
    fn turning_checking_off_marks_nothing() {
        let ctx = egui::Context::default();
        let defaults = CommandDefaults::default();
        defaults.spell.change(|m| m.as_you_type = false);
        assert!(found(&ctx, &editor("windw"), &defaults).is_empty());
    }

    #[test]
    fn a_replacement_goes_in_through_the_editor_and_undoes() {
        let mut e = editor("a windw here");
        assert!(e.replace_range(2..7, "window", 0.0));
        assert_eq!(e.contents(), "a window here");
        assert!(e.undo());
        assert_eq!(e.contents(), "a windw here");
    }

    /// The editor shown over a canvas with the spelling aids, as the app does.
    fn frames(
        ctx: &egui::Context,
        editor: &mut MTextEditor,
        defaults: &Arc<CommandDefaults>,
        events: Vec<egui::Event>,
    ) {
        use loricad_canvas::Camera;
        use loricad_ui::Theme;
        let (theme, camera) = (Theme::default(), Camera::default());
        let looks = super::super::window_tests::style(&theme);
        let aids = Aids {
            styles: &[],
            spell: Some(Arc::clone(defaults)),
        };
        let input = egui::RawInput {
            screen_rect: Some(super::super::window_tests::CANVAS),
            events,
            ..egui::RawInput::default()
        };
        ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                super::super::show(
                    ui,
                    super::super::window_tests::CANVAS,
                    &camera,
                    &looks,
                    &theme,
                    editor,
                    &aids,
                );
            });
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn a_right_click_on_a_misspelt_word_targets_it_and_one_elsewhere_does_not() {
        use loricad_canvas::Camera;
        let ctx = egui::Context::default();
        let defaults = Arc::new(CommandDefaults::default());
        let mut text = MText::new(
            Point::new(50.0, 160.0),
            8.0,
            "the windw is open",
            TextStyleId::STANDARD,
        );
        text.reference_width = 400.0;
        let mut e = MTextEditor::new(text, TextStyle::standard());
        frames(&ctx, &mut e, &defaults, Vec::new());
        // The middle of "windw" and of "open", on screen.
        let camera = Camera::default();
        let at = |e: &MTextEditor, byte: usize| {
            let layout = e.layout();
            let i = layout.caret_at(byte, false).expect("a caret");
            let (x, bottom, top) = layout.caret_rect(i).expect("a rect");
            camera.world_to_screen(
                e.text().world_point(layout, x + 1.0, (bottom + top) / 2.0),
                super::super::window_tests::CANVAS,
            )
        };
        let click = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let on_word = at(&e, 6);
        frames(
            &ctx,
            &mut e,
            &defaults,
            vec![egui::Event::PointerMoved(on_word)],
        );
        frames(&ctx, &mut e, &defaults, vec![click(on_word, true)]);
        frames(&ctx, &mut e, &defaults, vec![click(on_word, false)]);
        let target = ctx.data(|d| d.get_temp::<Target>(target_id()));
        assert_eq!(target.map(|t| t.word), Some("windw".to_owned()));
        let elsewhere = at(&e, 14);
        frames(
            &ctx,
            &mut e,
            &defaults,
            vec![egui::Event::PointerMoved(elsewhere)],
        );
        frames(&ctx, &mut e, &defaults, vec![click(elsewhere, true)]);
        frames(&ctx, &mut e, &defaults, vec![click(elsewhere, false)]);
        assert!(ctx.data(|d| d.get_temp::<Target>(target_id())).is_none());
    }

    #[test]
    fn the_wave_runs_between_its_ends_below_the_line() {
        let w = wave(Pos2::new(0.0, 10.0), Pos2::new(12.0, 10.0));
        assert_eq!(w.first().map(|p| p.x), Some(0.0));
        assert!((w.last().map_or(0.0, |p| p.x) - 12.0).abs() < 1e-4);
        assert!(w.iter().all(|p| p.y > 10.0));
        assert_eq!(wave(Pos2::new(1.0, 1.0), Pos2::new(1.2, 1.0)).len(), 2);
    }
}
