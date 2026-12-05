//! A one-line box for a value made of text and data fields, as AutoCAD's
//! dialogs have it: each field reads as its value on a grey ground and
//! counts as one unit. The caret jumps over it, an edit that touches any of
//! it takes it away whole, and text may be typed right before or after it
//! (the rules are `loricad_core::block::field_edit`, tested there).

use std::sync::Arc;

use eframe::egui::{self, text::CCursor, text::LayoutJob, Color32, TextFormat};
use loricad_core::block::field_edit;
use loricad_core::block::FieldRun;
use loricad_ui::Theme;

/// What the box did this frame.
pub struct Edited {
    pub response: egui::Response,
    /// Where the caret is, in characters of the value as it reads, while the
    /// box has the keyboard.
    pub caret: Option<usize>,
}

/// Draw the box for `runs`, `width` points wide, `id` keeping its caret.
pub fn show(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    runs: &mut Vec<FieldRun>,
    width: f32,
) -> Edited {
    let shown = field_edit::shown(runs);
    let spans = field_edit::field_spans(runs);
    let mut buffer = shown.clone();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let ink = if ui.is_enabled() {
        ui.visuals().text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    let ground = theme.colors.pressed;
    let mut layouter =
        |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| -> Arc<egui::Galley> {
            let text = text.as_str();
            let mut job = LayoutJob::default();
            // Mid-edit the text is not yet the value's: draw it plain until the
            // next frame.
            let marks: &[std::ops::Range<usize>] = if text == shown { &spans } else { &[] };
            let mut piece = String::new();
            let mut in_field = false;
            for (at, c) in text.chars().enumerate() {
                let field = marks.iter().any(|s| s.contains(&at));
                if field != in_field && !piece.is_empty() {
                    append(&mut job, &piece, &font, ink, in_field.then_some(ground));
                    piece.clear();
                }
                in_field = field;
                piece.push(c);
            }
            append(&mut job, &piece, &font, ink, in_field.then_some(ground));
            job.wrap.max_width = wrap;
            ui.fonts_mut(|f| f.layout_job(job))
        };
    let mut output = egui::TextEdit::singleline(&mut buffer)
        .id(id)
        .desired_width(width)
        .layouter(&mut layouter)
        .show(ui);
    let before_id = id.with("field_text_caret");
    let before: Option<(usize, usize)> = ui.data(|d| d.get_temp(before_id));
    let mut range = output.state.cursor.char_range();
    if output.response.response.changed() {
        let at = range.map_or(buffer.chars().count(), |r| r.primary.index.0);
        let (edited, caret) = field_edit::edited_at(runs, &buffer, at);
        *runs = edited;
        range = Some(egui::text::CCursorRange::one(CCursor::new(caret)));
    }
    let spans = field_edit::field_spans(runs);
    let mut caret = None;
    if let Some(mut r) = range {
        let (p, s) = (r.primary.index.0, r.secondary.index.0);
        let (from_p, from_s) = before.unwrap_or((p, s));
        let p2 = field_edit::snapped(&spans, p, from_p);
        let s2 = field_edit::snapped(&spans, s, from_s);
        if (p2, s2) != (p, s) || output.response.response.changed() {
            r.primary = CCursor::new(p2);
            r.secondary = CCursor::new(s2);
            output.state.cursor.set_char_range(Some(r));
            output.state.store(ui.ctx(), id);
        }
        ui.data_mut(|d| d.insert_temp(before_id, (p2, s2)));
        if output.response.response.has_focus() {
            caret = Some(p2);
        }
    }
    Edited {
        response: output.response.response,
        caret,
    }
}

fn append(
    job: &mut LayoutJob,
    text: &str,
    font: &egui::FontId,
    ink: Color32,
    ground: Option<Color32>,
) {
    if text.is_empty() {
        return;
    }
    let mut format = TextFormat::simple(font.clone(), ink);
    if let Some(ground) = ground {
        format.background = ground;
    }
    job.append(text, 0.0, format);
}
