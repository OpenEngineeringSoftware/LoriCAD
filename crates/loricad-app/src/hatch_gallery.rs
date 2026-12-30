//! The pattern gallery of the hatch tabs: one row of pictures as
//! wide as the ribbon leaves room for (SOLID, USER, the gradients, the
//! favourites, then the built-in patterns), the chosen one outlined, and a
//! button at its end that opens every pattern and gradient, the library's
//! patterns included, in a larger list under the
//! ribbon, by group, with their names and a filter. Choosing a pattern closes
//! the list. The Properties panel's Pattern row opens the same list.

use eframe::egui::{self, pos2, vec2, Align2, FontId, Id, Rect, Sense, Stroke, Ui};
use loricad_ui::{icons, Theme};
use rust_i18n::t;

use crate::content_library::LibraryHandle;
use crate::hatch_choices::{entries, matches, row_order, shown, Entry, Group};
use crate::hatch_gradient::GradientMemory;
use crate::hatch_memory::{FillChoice, Memory};
use crate::hatch_tab::HatchTabEdit;
use crate::{hatch_tab_gradient, hatch_thumbs};

/// Side of a picture in the ribbon row.
const SWATCH: f32 = 40.0;
const GAP: f32 = 4.0;
/// Width of the button that opens the list.
const MORE_W: f32 = 16.0;
/// Side of a picture in the list, and the width of one with its name.
const BIG: f32 = 64.0;
const CELL_W: f32 = BIG + 3.0 * GAP;
/// The list's width and the height of its pictures: at first (five
/// pictures a row), and the least and most the grip makes them.
const DEFAULT_SIZE: egui::Vec2 = vec2(5.0 * CELL_W + 2.0 * GAP, 320.0);
const MIN_SIZE: egui::Vec2 = vec2(2.0 * CELL_W + 2.0 * GAP, 120.0);
const MAX_SIZE: egui::Vec2 = vec2(14.0 * CELL_W + 2.0 * GAP, 900.0);

/// One picture, outlined when chosen; returns whether it was clicked. A
/// gradient is drawn as `gradient` says.
fn picture(
    ui: &mut Ui,
    theme: &Theme,
    rect: Rect,
    (entry, gradient): (&Entry, &GradientMemory),
    chosen: bool,
) -> bool {
    let c = &theme.colors;
    let response = ui
        .interact(
            rect,
            ui.scope_id().with(("hatch_picture", &entry.name)),
            Sense::click(),
        )
        .on_hover_text(format!("{}\n{}", entry.name, entry.description));
    let enabled = ui.is_enabled();
    ui.painter().rect_filled(rect, 2.0, c.input_bg);
    let ink = if enabled { c.text } else { c.text_disabled };
    match (&entry.def, &entry.fill) {
        (_, FillChoice::Gradient(kind)) => {
            hatch_tab_gradient::paint(ui.painter(), rect.shrink(3.0), *kind, gradient)
        }
        (Some(def), _) => hatch_thumbs::paint_def(ui.painter(), rect.shrink(3.0), def, ink, false),
        (None, _) => hatch_thumbs::paint(ui.painter(), rect.shrink(3.0), &entry.fill, ink),
    }
    let border = if chosen {
        Stroke::new(2.0, c.accent)
    } else if response.hovered() && enabled {
        Stroke::new(1.0, c.border_strong)
    } else {
        Stroke::new(1.0, c.border)
    };
    ui.painter()
        .rect_stroke(rect, 2.0, border, egui::StrokeKind::Inside);
    response.clicked()
}

/// The row in the ribbon slot `ui.max_rect()`, and the list when it is open.
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    memory: &Memory,
    library: &LibraryHandle,
) -> Option<HatchTabEdit> {
    let (chosen, gradient) = (&memory.fill, &memory.gradient);
    let all = entries(library);
    let order = row_order(&all, chosen, gradient.kind);
    let rect = ui.max_rect();
    let room = ((rect.width() - MORE_W - GAP) / (SWATCH + GAP))
        .floor()
        .max(1.0) as usize;
    let top = rect.center().y - SWATCH / 2.0;
    let mut edit = None;
    for (slot, index) in shown(&all, &order, chosen, room).into_iter().enumerate() {
        let left = rect.left() + slot as f32 * (SWATCH + GAP);
        let place = Rect::from_min_size(pos2(left, top), vec2(SWATCH, SWATCH));
        let entry = &all[index];
        if picture(ui, theme, place, (entry, gradient), &entry.fill == chosen) {
            edit = Some(HatchTabEdit::Pattern(entry.name.clone()));
        }
    }
    let more = Rect::from_min_size(pos2(rect.right() - MORE_W, top), vec2(MORE_W, SWATCH));
    let open_id = id.with("open");
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));
    let response = ui
        .interact(more, id.with("more"), Sense::click())
        .on_hover_text(t!("All patterns"));
    let c = &theme.colors;
    if response.hovered() || open {
        ui.painter().rect_filled(more, 2.0, c.hover);
    }
    ui.painter().rect_stroke(
        more,
        2.0,
        Stroke::new(1.0, c.border),
        egui::StrokeKind::Inside,
    );
    loricad_ui::icon_set::paint(
        ui.painter(),
        more.center(),
        Align2::CENTER_CENTER,
        icons::DROPDOWN_ARROW,
        14.0,
        if ui.is_enabled() {
            c.text
        } else {
            c.text_disabled
        },
    );
    if response.clicked() {
        open = !open;
    }
    if open && ui.is_enabled() {
        let at = pos2(rect.left(), rect.bottom() + 6.0);
        let (picked, still_open) = list(ui, theme, id, at, &all, (chosen, gradient));
        open = still_open && picked.is_none();
        edit = picked.map(HatchTabEdit::Pattern).or(edit);
    } else {
        open = false;
    }
    ui.data_mut(|d| d.insert_temp(open_id, open));
    edit
}

/// The list of the patterns `all`, at `at`, under a heading per group, the
/// fill `chosen` outlined and the gradients drawn as `gradient` says.
/// Returns the name of the pattern picked and whether the list stays open.
pub fn list(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    at: egui::Pos2,
    all: &[Entry],
    (chosen, gradient): (&FillChoice, &GradientMemory),
) -> (Option<String>, bool) {
    let c = &theme.colors;
    let filter_id = id.with("filter");
    let mut filter = ui.data(|d| d.get_temp::<String>(filter_id).unwrap_or_default());
    let mut size = list_size(ui.ctx());
    let room = ui.ctx().content_rect().bottom() - at.y - 80.0;
    let height = size.y.min(room.max(MIN_SIZE.y));
    let per_row = ((size.x - 2.0 * GAP) / CELL_W).floor().max(1.0) as usize;
    let area = egui::Area::new(id.with("list"))
        .order(egui::Order::Foreground)
        .fixed_pos(at)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(c.ribbon_bg)
                .stroke(Stroke::new(1.0, c.border_strong))
                .inner_margin(8)
                .show(ui, |ui| {
                    ui.set_width(size.x);
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut filter)
                            .hint_text(t!("Filter patterns"))
                            .desired_width(f32::INFINITY),
                    );
                    if ui.memory(|m| m.focused().is_none()) {
                        field.request_focus();
                    }
                    ui.add_space(6.0);
                    let kept: Vec<&Entry> = all.iter().filter(|e| matches(e, &filter)).collect();
                    if kept.is_empty() {
                        ui.label(t!("No pattern has that name."));
                    }
                    let mut picked = None;
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .min_scrolled_height(height)
                        .max_height(height)
                        .show(ui, |ui| {
                            let grouped = all.iter().any(|e| e.group != all[0].group);
                            for group in kept.chunk_by(|a, b| a.group == b.group) {
                                if grouped && folded(ui, theme, &group[0].group, &filter) {
                                    continue;
                                }
                                for row in group.chunks(per_row) {
                                    ui.horizontal(|ui| {
                                        for entry in row {
                                            let is = &entry.fill == chosen;
                                            if cell(ui, theme, (entry, gradient), is) {
                                                picked = Some(entry.name.clone());
                                            }
                                        }
                                    });
                                    ui.add_space(GAP);
                                }
                            }
                        });
                    if let Some(moved) = grip(ui, theme, id) {
                        size = (size + moved).clamp(MIN_SIZE, MAX_SIZE);
                        ui.data_mut(|d| d.insert_persisted(size_key(), size));
                    }
                    picked
                })
                .inner
        });
    ui.data_mut(|d| d.insert_temp(filter_id, filter));
    let outside = ui.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !area.response.rect.contains(p))
    });
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    (area.inner, !outside && !escape)
}

/// The list's width and the height of its pictures, as the user last made
/// them with its grip: kept between sessions, the same for the ribbon's list
/// and the Properties panel's.
fn list_size(ctx: &egui::Context) -> egui::Vec2 {
    ctx.data_mut(|d| d.get_persisted::<egui::Vec2>(size_key()))
        .unwrap_or(DEFAULT_SIZE)
        .clamp(MIN_SIZE, MAX_SIZE)
}

fn size_key() -> Id {
    Id::unique("hatch_list_size")
}

/// The grip in the list's bottom right corner; returns how far it was
/// dragged this frame.
fn grip(ui: &mut Ui, theme: &Theme, id: Id) -> Option<egui::Vec2> {
    let corner = ui.min_rect().right_bottom() + vec2(6.0, 6.0);
    let rect = Rect::from_min_max(corner - vec2(12.0, 12.0), corner);
    let response = ui
        .interact(rect, id.with("grip"), Sense::drag())
        .on_hover_cursor(egui::CursorIcon::ResizeNwSe);
    let c = &theme.colors;
    let color = if response.hovered() || response.dragged() {
        c.text
    } else {
        c.text_weak
    };
    for k in [3.0, 7.0, 11.0] {
        ui.painter().line_segment(
            [corner - vec2(k, 0.0), corner - vec2(0.0, k)],
            Stroke::new(1.0, color),
        );
    }
    response.dragged().then(|| response.drag_delta())
}

/// The heading of a group of the list, with an arrow that folds or unfolds
/// it; returns whether it is folded. The ribbon's list and the Properties
/// panel's share what is folded; while filtering every group is open.
fn folded(ui: &mut Ui, theme: &Theme, group: &Group, filter: &str) -> bool {
    let key = Id::unique(("hatch_list_folded", group.heading()));
    let mut closed = ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
    let filtering = !filter.trim().is_empty();
    let size = vec2(ui.available_width(), 18.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() && !filtering {
        closed = !closed;
        ui.data_mut(|d| d.insert_temp(key, closed));
    }
    let shut = closed && !filtering;
    let c = &theme.colors;
    let color = if response.hovered() {
        c.text
    } else {
        c.text_weak
    };
    let mid = pos2(rect.left() + 6.0, rect.center().y);
    let tip = if shut {
        vec![
            mid + vec2(-2.5, -4.0),
            mid + vec2(3.0, 0.0),
            mid + vec2(-2.5, 4.0),
        ]
    } else {
        vec![
            mid + vec2(-4.0, -2.5),
            mid + vec2(4.0, -2.5),
            mid + vec2(0.0, 3.0),
        ]
    };
    ui.painter()
        .add(egui::Shape::convex_polygon(tip, color, Stroke::NONE));
    ui.painter().text(
        pos2(rect.left() + 16.0, rect.center().y),
        Align2::LEFT_CENTER,
        group.heading(),
        FontId::proportional(theme.font_size_body),
        color,
    );
    ui.add_space(2.0);
    shut
}

/// A picture of the list with its name under it, cut short with "…" when it
/// is wider than the picture (the tooltip gives it whole).
fn cell(ui: &mut Ui, theme: &Theme, shown: (&Entry, &GradientMemory), chosen: bool) -> bool {
    let entry = shown.0;
    let size = vec2(BIG + 3.0 * GAP, BIG + 18.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let picture_rect = Rect::from_min_size(rect.min + vec2(1.5 * GAP, 0.0), vec2(BIG, BIG));
    let clicked = picture(ui, theme, picture_rect, shown, chosen);
    let color = if chosen {
        theme.colors.accent_text
    } else {
        theme.colors.text
    };
    let mut job = egui::text::LayoutJob::simple_singleline(
        entry.name.clone(),
        FontId::proportional(11.0),
        color,
    );
    job.wrap = egui::text::TextWrapping {
        max_width: rect.width() - 2.0,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('\u{2026}'),
    };
    let galley = ui.painter().layout_job(job);
    let at = pos2(
        rect.center().x - galley.size().x / 2.0,
        picture_rect.bottom() + 9.0 - galley.size().y / 2.0,
    );
    ui.painter().galley(at, galley, color);
    clicked
}
