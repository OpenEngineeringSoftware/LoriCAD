//! The attribute values form: what a block's attributes will hold, typed
//! while it is inserted. A preview of the block as it is placed sits at the
//! top, with the value being typed in the accent colour; below it one row per
//! asked attribute (its prompt, with the tag on hover, and an eye-off icon
//! for an invisible one), and the preset and constant ones folded under
//! "Others" (constant ones shown, not edited). It is a piece on its own, not
//! a window: the insert dialog (`app/attribute_values_dialog.rs`) holds one,
//! and the Blocks palette can embed one the same way.

use eframe::egui;
use loricad_core::block::values_draft::ValuesDraft;
use loricad_core::block::Insert;
use loricad_core::{Attributes, Document, Entity, EntityId, LayerId, Object, Point};
use loricad_ui::{icons, Theme};

use crate::field_text_edit;
use rust_i18n::t;

/// How tall the rows' list may grow before it scrolls.
const LIST_HEIGHT: f32 = 260.0;
/// The prompts' column is as wide as the longest prompt, within these; a
/// longer prompt goes on to more lines, never cut.
const LABEL_MIN: f32 = 120.0;
const LABEL_MAX: f32 = 300.0;
/// The narrowest a value field gets.
const FIELD_MIN: f32 = 200.0;
/// The invisible mark's cell, and the grid's gaps around it.
const MARK_CELL: f32 = 18.0 + 2.0 * 6.0;
/// The field button's cell and the gap before it.
const FIELD_CELL: f32 = 22.0 + 6.0;
/// The "+1" check box's cell (box, gap, label) and the gap before it.
const NUMBER_CELL: f32 = 40.0 + 6.0;
/// The preview is never taller than this.
const PREVIEW_HEIGHT: f32 = 200.0;

/// The form and what it keeps between frames.
pub struct Form {
    pub draft: ValuesDraft,
    /// The row whose field has (or last had) the keyboard: drawn in the
    /// accent colour in the preview.
    focus: Option<usize>,
    /// The first asked field takes the keyboard on the first frame.
    focus_first: bool,
    /// The prompts' column, once measured.
    label_width: Option<f32>,
    preview: Preview,
}

/// What happened in the form this frame.
#[derive(Default)]
pub struct Shown {
    /// Enter was pressed in a field: the form is filled in.
    pub submitted: bool,
    /// The field button of this row was clicked: choose a data field for it.
    pub field: Option<usize>,
}

impl Form {
    pub fn new(draft: ValuesDraft) -> Self {
        let focus = draft
            .resume_at
            .or_else(|| draft.rows.iter().position(|r| r.asked()));
        Self {
            draft,
            focus,
            focus_first: true,
            label_width: None,
            preview: Preview::default(),
        }
    }

    /// How wide the form would like to be: room for the longest prompt (up
    /// to a limit) and a value field. A dialog holding it takes at least this.
    pub fn width_wanted(&mut self, ctx: &egui::Context) -> f32 {
        self.label_width(ctx) + MARK_CELL + FIELD_MIN + FIELD_CELL + NUMBER_CELL
    }

    fn label_width(&mut self, ctx: &egui::Context) -> f32 {
        if let Some(w) = self.label_width {
            return w;
        }
        let font = egui::TextStyle::Body.resolve(&ctx.global_style());
        let widest = ctx.fonts_mut(|fonts| {
            self.draft
                .rows
                .iter()
                .map(|r| {
                    fonts
                        .layout_no_wrap(r.prompt.clone(), font.clone(), egui::Color32::WHITE)
                        .size()
                        .x
                })
                .fold(0.0_f32, f32::max)
        });
        // A little more than measured, so the last letter is never squeezed.
        let w = (widest.ceil() + 4.0).clamp(LABEL_MIN, LABEL_MAX);
        self.label_width = Some(w);
        w
    }

    /// Draw the form in `ui`, `document` lending its layers and text styles
    /// to the preview.
    pub fn show(&mut self, ui: &mut egui::Ui, theme: &Theme, document: &Document) -> Shown {
        let mut shown = Shown::default();
        let label_width = self.label_width(ui.ctx());
        self.preview
            .show(ui, theme, document, &self.draft, self.focus);
        ui.add_space(8.0);
        let asked: Vec<usize> = (0..self.draft.rows.len())
            .filter(|i| self.draft.rows[*i].asked())
            .collect();
        let others: Vec<usize> = (0..self.draft.rows.len())
            .filter(|i| !self.draft.rows[*i].asked())
            .collect();
        egui::ScrollArea::vertical()
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                let rows = Rows { theme, label_width };
                self.rows(ui, &rows, "attribute_values_asked", &asked, &mut shown);
                if !others.is_empty() {
                    ui.add_space(4.0);
                    egui::CollapsingHeader::new(t!("Others"))
                        .id_salt("attribute_values_others")
                        .default_open(false)
                        .show(ui, |ui| {
                            self.rows(ui, &rows, "attribute_values_others", &others, &mut shown);
                        });
                }
            });
        shown
    }

    /// The rows `which`, as a grid: prompt, invisible mark, value, field
    /// button, "+1" check box.
    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        look: &Rows<'_>,
        id: &str,
        which: &[usize],
        shown: &mut Shown,
    ) {
        egui::Grid::new(id)
            .num_columns(5)
            .spacing([6.0, 4.0])
            .show(ui, |ui| {
                for &i in which {
                    self.row(ui, look, i, shown);
                    ui.end_row();
                }
            });
    }

    fn row(&mut self, ui: &mut egui::Ui, look: &Rows<'_>, i: usize, shown: &mut Shown) {
        let theme = look.theme;
        let row = &mut self.draft.rows[i];
        let tag = t!("Tag: %{tag}", tag = row.tag);
        ui.vertical(|ui| {
            ui.set_width(look.label_width);
            ui.add(egui::Label::new(row.prompt.as_str()).wrap())
        })
        .inner
        .on_hover_text(tag.as_ref());
        if row.invisible {
            ui.add(
                loricad_ui::icon_set::Icon::new(icons::BLOCK_ATTRIBUTE_INVISIBLE, 14.0)
                    .color(theme.colors.text_weak),
            )
            .on_hover_text(t!("Invisible: not shown in the drawing"));
        } else {
            // An empty cell as wide as the icon (`add_space` is refused in a
            // grid).
            ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
        }
        let width = (ui.available_width() - FIELD_CELL - NUMBER_CELL).max(120.0);
        let id = egui::Id::unique(("attribute_value", i));
        let edited = ui
            .add_enabled_ui(!row.constant, |ui| {
                field_text_edit::show(ui, theme, id, &mut row.runs, width)
            })
            .inner;
        if let Some(caret) = edited.caret {
            row.caret = Some(caret);
        }
        let response = if row.constant {
            edited
                .response
                .on_disabled_hover_text(t!("Constant: the same in every insert"))
        } else {
            edited.response
        };
        let is_field = row.has_field();
        let icon = loricad_ui::icon_set::Icon::new(icons::INSERT_FIELD, 14.0).button();
        let icon = if is_field {
            icon.color(theme.colors.accent_text)
        } else {
            icon
        };
        if ui
            .add_enabled(!row.constant, icon)
            .on_hover_text(t!("Insert a field"))
            .clicked()
        {
            shown.field = Some(i);
        }
        let mut numbered = row.numbered;
        let ticked = if row.constant {
            // An empty cell: a constant never numbers.
            ui.allocate_exact_size(egui::vec2(40.0, 18.0), egui::Sense::hover());
            false
        } else {
            ui.checkbox(&mut numbered, "+1")
                .on_hover_text(t!("Number: each insert takes the next number"))
                .changed()
        };
        if ticked {
            self.draft.set_numbered(i, numbered);
        }
        if self.focus_first && self.focus == Some(i) {
            response.request_focus();
            self.focus_first = false;
        }
        if response.has_focus() || response.gained_focus() {
            self.focus = Some(i);
        }
        if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            shown.submitted = true;
        }
    }
}

/// What every row is drawn with.
struct Rows<'a> {
    theme: &'a Theme,
    label_width: f32,
}

/// The preview's picture, made again only when what it shows changes.
#[derive(Default)]
struct Preview {
    /// The values and the marked row it was made for.
    made_for: Option<(Vec<String>, Option<usize>)>,
    texture: Option<egui::TextureHandle>,
}

impl Preview {
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        document: &Document,
        draft: &ValuesDraft,
        focus: Option<usize>,
    ) {
        let key = (draft.rows.iter().map(|r| r.text()).collect(), focus);
        if self.made_for.as_ref() != Some(&key) {
            self.texture = picture(ui.ctx(), theme, document, draft, focus);
            self.made_for = Some(key);
        }
        let width = ui.available_width();
        let ratio = loricad_canvas::preview::HEIGHT as f32 / loricad_canvas::preview::WIDTH as f32;
        let height = (width * ratio).min(PREVIEW_HEIGHT);
        let size = egui::vec2(height / ratio, height);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let rect = egui::Rect::from_center_size(rect.center(), size);
        let [r, g, b] = loricad_canvas::preview::BACKGROUND;
        ui.painter()
            .rect_filled(rect, 2.0, egui::Color32::from_rgb(r, g, b));
        if let Some(texture) = &self.texture {
            egui::Image::new((texture.id(), size)).paint_at(ui, rect);
        }
        ui.painter().rect_stroke(
            rect,
            2.0,
            egui::Stroke::new(1.0_f32, theme.colors.border),
            egui::StrokeKind::Inside,
        );
    }
}

/// The block placed as the draft says, with the value of row `focus` (if
/// any) drawn on its own in the accent colour, even when invisible.
fn picture(
    ctx: &egui::Context,
    theme: &Theme,
    document: &Document,
    draft: &ValuesDraft,
    focus: Option<usize>,
) -> Option<egui::TextureHandle> {
    let focus = focus.filter(|i| draft.rows.get(*i).is_some_and(|r| !r.constant));
    let insert = Insert {
        block: draft.block.clone(),
        insertion: Point::default(),
        scale_x: draft.scale.0,
        scale_y: draft.scale.1,
        rotation: draft.rotation,
        attributes: draft.references_but(focus),
        dynamic: None,
        is_xref: false,
    };
    let marked: Vec<Object> = focus
        .and_then(|i| {
            let row = &draft.rows[i];
            let (_, definition) = draft
                .block
                .attribute_definitions()
                .find(|(_, d)| d.id == row.definition)?;
            let text = insert.attribute_text_in_drawing(&definition.text);
            Some(object(Entity::MText(Box::new(
                text.projection(&row.value().display()),
            ))))
        })
        .into_iter()
        .collect();
    let objects = [object(Entity::Insert(Box::new(insert)))];
    // The lighter accent, made for dark grounds like the preview's.
    let accent = theme.colors.accent_text;
    let picture = loricad_canvas::preview_parts::render_marked(
        document,
        &objects,
        &marked,
        [accent.r(), accent.g(), accent.b()],
        loricad_canvas::preview::Palette::Dark,
    )
    .ok()??;
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [picture.width as usize, picture.height as usize],
        &picture.rgba,
    );
    Some(ctx.load_texture(
        "attribute_values_preview",
        image,
        egui::TextureOptions::LINEAR,
    ))
}

fn object(entity: Entity) -> Object {
    Object::new(
        EntityId(0),
        entity,
        Attributes::on_layer(LayerId::DEFAULT),
        None,
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use loricad_core::block::attribute::{
        AttributeDefinition, AttributeDefinitionId, AttributeFlags, AttributeText,
    };
    use loricad_core::block::{BlockEntity, FieldText};
    use loricad_core::{BlockDef, BlockId, BlockObjectId, TextStyleId};

    use super::*;

    fn form(prompt: &str) -> Form {
        let d = AttributeDefinition {
            id: AttributeDefinitionId(1),
            tag: "REF".into(),
            prompt: prompt.into(),
            default_value: FieldText::from("1"),
            flags: AttributeFlags(0),
            lock_position: true,
            field_length: 0,
            numbered: false,
            text: AttributeText::new(Point::default(), 2.5, TextStyleId::STANDARD),
        };
        let block = BlockDef {
            unit: Default::default(),
            id: BlockId(1),
            name: "B".into(),
            base: Point::default(),
            description: String::new(),
            entities: vec![BlockEntity::new(
                BlockObjectId(1),
                Entity::AttributeDefinition(Box::new(d)),
                Attributes::on_layer(LayerId::DEFAULT),
            )],
            dynamic: None,
        };
        Form::new(ValuesDraft::new(Arc::new(block), (1.0, 1.0), 0.0))
    }

    #[test]
    fn the_form_widens_for_a_long_prompt_up_to_a_limit() {
        let ctx = egui::Context::default();
        Theme::default().apply(&ctx);
        ctx.run_pass(egui::RawInput::default(), |_| {})
            .drop_without_applying_deltas();
        let short = form("Ref").width_wanted(&ctx);
        let long = form("Enter the number of the boiler in the plant room").width_wanted(&ctx);
        let huge = form(&"very long prompt ".repeat(20)).width_wanted(&ctx);
        assert_eq!(
            short,
            LABEL_MIN + MARK_CELL + FIELD_MIN + FIELD_CELL + NUMBER_CELL
        );
        assert!(long > short, "{long} > {short}");
        assert_eq!(
            huge,
            LABEL_MAX + MARK_CELL + FIELD_MIN + FIELD_CELL + NUMBER_CELL,
            "longer wraps"
        );
    }
}
