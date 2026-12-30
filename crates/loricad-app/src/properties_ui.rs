//! The Properties panel body: a dense AutoCAD-style table. A type bar on top,
//! then collapsible sections of `label | value` rows separated by hairlines.
//! Values look like plain text until hovered or focused.

use std::collections::BTreeMap;

use eframe::egui::{self, Align2, FontId, Rect, Sense, Stroke, Ui};
use loricad_core::{Entity, Object};
use loricad_ui::i18n::tr;
use loricad_ui::{icons, menu, Theme};
use rust_i18n::t;

use crate::attr_rows;
use crate::attribute_rows;
use crate::object_group::Group;
use crate::properties;
use crate::state::AppState;
use crate::style_rows;

pub use crate::property_edit::Edit;
pub(crate) use flag_cell::flag_cell;
pub(crate) use text_cell::text_cell;
use value_row::{total_row, value_row};

mod definition_rows;
mod flag_cell;
mod text_cell;
mod value_row;

const ROW_HEIGHT: f32 = 22.0;
const HEADER_HEIGHT: f32 = 20.0;
const ROW_INSET: f32 = 6.0;
const VALUE_INSET: f32 = 5.0;
const PROPERTY_FONT_SIZE: f32 = 11.0;
/// Share of the table width taken by the label column.
const LABEL_SHARE: f32 = 0.46;
/// The label column never gets narrower than this, so "Circumference" fits.
const LABEL_MIN: f32 = 92.0;

pub fn show(ui: &mut Ui, theme: &Theme, state: &AppState) -> Option<Edit> {
    let mut property_theme = theme.clone();
    property_theme.font_size_body = PROPERTY_FONT_SIZE;
    let theme = &property_theme;
    let mut edit = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let doc = &state.docs[state.active];
                    let document = &doc.session.document();
                    let selected: Vec<&Object> = crate::selected_objects::of(ui.ctx(), doc);
                    edit = match state.schema_pick() {
                        Some(item) => crate::schema_rows::body(ui, theme, document, item),
                        None => body(ui, theme, state, &selected),
                    };
                });
        });
    edit
}

/// An entry in the selector: `None` is "All".
type Choice = Option<Group>;

/// How many times each of `of` occurs, in the selector's order.
pub(crate) fn counts<K: Ord>(of: impl IntoIterator<Item = K>) -> BTreeMap<K, usize> {
    let mut counts = BTreeMap::new();
    for k in of {
        *counts.entry(k).or_insert(0) += 1;
    }
    counts
}

fn body(ui: &mut Ui, theme: &Theme, state: &AppState, selected: &[&Object]) -> Option<Edit> {
    let document = state.docs[state.active].session.document();
    if selected.is_empty() {
        type_bar(ui, theme, &t!("No selection"), &[], None);
        return None;
    }
    if let Some(array) = crate::array_rows::body(ui, theme, state, selected) {
        return array;
    }
    let (filter, shown) = selector(ui, theme, state, selected);
    let entities: Vec<&Entity> = shown.iter().map(|o| &o.entity).collect();

    // What a plugin says of its objects comes before what they are made of.
    let own = crate::plugin_rows::show(ui, theme, state, &shown, filter);
    let mut edit = own.map(|edit| Edit::PluginField { edit, kind: filter });
    if let Some(attr) = section(ui, theme, &t!("General"), |ui| {
        attr_rows::rows(ui, theme, document, &shown)
    }) {
        edit = Some(Edit::Attr {
            edit: attr,
            kind: filter,
        });
    }

    // Geometry rows: the ones every shown entity has, so a rectangle's sides
    // only when every polyline shown traces one.
    // How text looks goes with its style, further down.
    let styled_kind = style_rows::kind(&shown);
    let is_text = styled_kind == Some(style_rows::Kind::Text);
    let (rows, text_rows): (Vec<_>, Vec<_>) = properties::object_rows(&shown)
        .into_iter()
        .partition(|row| !is_text || properties::places_text(row.field));
    let mut pattern = None;
    let mut reveal = None;
    if !rows.is_empty() {
        let geometry = section(ui, theme, &t!("Geometry"), |ui| {
            reveal = crate::block_name_row::show(ui, theme, document, &entities, filter);
            pattern = crate::hatch_pattern_row::show(ui, theme, &entities, state, filter);
            let mut edit = None;
            for row in &rows {
                edit = value_row(ui, theme, state, &shown, row, filter).or(edit);
                if entities.len() > 1 {
                    total_row(ui, theme, document.units(), &entities, row);
                }
            }
            edit
        });
        edit = geometry.or(edit);
    }
    edit = pattern.or(edit);
    if let Some(block) = reveal {
        edit = Some(Edit::ShowXref(block));
    }
    // The attributes of block references, when that is all that is shown.
    let inserts: Vec<&loricad_core::Insert> = shown
        .iter()
        .filter_map(|o| match &o.entity {
            Entity::Insert(i) => Some(&**i),
            _ => None,
        })
        .collect();
    if inserts.len() == shown.len() {
        let rows = attribute_rows::rows(&inserts);
        if !rows.is_empty() {
            let changed = section(ui, theme, &t!("Attributes"), |ui| {
                attribute_rows::show(ui, theme, &rows)
            });
            if let Some((tag, value)) = changed {
                edit = Some(Edit::Attribute {
                    tag,
                    value,
                    kind: filter,
                });
            }
        }
        let custom = crate::dynamic_rows::rows(&inserts);
        if !custom.is_empty() {
            let units = document.units();
            let changed = section(ui, theme, &t!("Custom"), |ui| {
                crate::dynamic_rows::show(ui, theme, units, &custom)
            });
            if let Some((parameter, part, value)) = changed {
                edit = Some(Edit::Dynamic {
                    parameter,
                    part,
                    value,
                    kind: filter,
                });
            }
        }
    }
    if let Some(definitions) = definition_rows::definitions(&shown) {
        let changed = section(ui, theme, &t!("Attribute"), |ui| {
            definition_rows::show(ui, theme, document.units(), &definitions)
        });
        if let Some(change) = changed {
            edit = Some(Edit::Definition {
                edit: change,
                kind: filter,
            });
        }
    }
    // The style of dimensions or of text, when that is all that is shown.
    if let Some(kind) = styled_kind {
        let styled = section(ui, theme, &tr(kind.title()), |ui| {
            let mut edit = style_rows::rows(ui, theme, document, &shown, kind)
                .map(|edit| Edit::Style { edit, kind: filter });
            for row in &text_rows {
                edit = value_row(ui, theme, state, &shown, row, filter).or(edit);
            }
            edit
        });
        edit = styled.or(edit);
    }
    edit
}

/// The selector at the top of the panel: what is selected, by kind and by the
/// types plugins declare. Returns the group picked and its objects.
fn selector<'a>(
    ui: &mut Ui,
    theme: &Theme,
    state: &AppState,
    selected: &[&'a Object],
) -> (Choice, Vec<&'a Object>) {
    let doc = &state.docs[state.active];
    let catalogue = &state.automation.plugin_objects;
    let groups = crate::plugin_rows::groups(ui.ctx(), doc, catalogue, selected);
    let counts = counts(groups.iter().copied());

    // The selector narrows the panel to one kind, as in AutoCAD. A filter
    // whose kind is no longer selected falls away.
    let filter_id = ui.make_persistent_id("property_type_filter");
    let stored = ui.data(|d| d.get_temp::<Group>(filter_id));
    let filter: Choice = stored.filter(|k| counts.contains_key(k) && counts.len() > 1);
    let mixed = counts.len() > 1;

    let all: Vec<&Entity> = selected.iter().map(|o| &o.entity).collect();
    let name = |group: Group| match group {
        Group::Kind(k) => tr(properties::title(k, &all)),
        Group::Type(id) => catalogue.get(id).map_or(id, |k| &k.decl.name).into(),
    };
    let title = |kind: Choice| match kind {
        Some(k) => format!("{} ({})", name(k), counts[&k]),
        None if mixed => t!("All (%{count})", count = selected.len()).into_owned(),
        None => match selected.len() {
            1 => name(groups[0]).into_owned(),
            n => format!("{} ({n})", name(groups[0])),
        },
    };
    let options: Vec<(Choice, String)> = if mixed {
        std::iter::once((None, title(None)))
            .chain(counts.keys().map(|&k| (Some(k), title(Some(k)))))
            .collect()
    } else {
        Vec::new()
    };
    if let Some(choice) = type_bar(ui, theme, &title(filter), &options, filter) {
        ui.data_mut(|d| match choice {
            Some(k) => drop(d.insert_temp(filter_id, k)),
            None => d.remove::<Group>(filter_id),
        });
    }

    let shown: Vec<&Object> = match filter {
        Some(g) => (selected.iter().zip(groups.iter()))
            .filter(|(_, of)| **of == g)
            .map(|(o, _)| *o)
            .collect(),
        None => selected.to_vec(),
    };
    (filter, shown)
}

/// The selection summary at the top, drawn like AutoCAD's object selector.
/// With `options` it opens a menu; returns the entry picked.
pub(crate) fn type_bar(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    options: &[(Choice, String)],
    current: Choice,
) -> Option<Choice> {
    let id = ui.make_persistent_id("property_type_menu");
    let entries: Vec<String> = options.iter().map(|(_, label)| label.clone()).collect();
    let current = options.iter().position(|(choice, _)| *choice == current);
    let size = egui::vec2(ui.available_width(), 23.0);
    let picked = menu::combo(ui, theme, id, size, title, &entries, current);
    ui.add_space(4.0);
    picked.map(|i| options[i].0)
}

/// A collapsible group: a full-width header bar, then its rows.
pub(crate) fn section<R>(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    add_rows: impl FnOnce(&mut Ui) -> Option<R>,
) -> Option<R> {
    let c = &theme.colors;
    let id = ui.make_persistent_id(("property_section", title));
    let open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(true);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), HEADER_HEIGHT),
        Sense::click(),
    );
    let fill = if response.hovered() {
        c.hover
    } else {
        c.panel_raised
    };
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(rect, 0.0, fill);
    ui.painter().text(
        rect.left_center() + egui::vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(theme.font_size_body),
        c.text,
    );
    let icon = if open {
        icons::PANEL_SECTION_OPEN
    } else {
        icons::PANEL_SECTION_CLOSED
    };
    loricad_ui::icon_set::paint(
        ui.painter(),
        rect.right_center() - egui::vec2(8.0, 0.0),
        Align2::RIGHT_CENTER,
        icon,
        10.0,
        c.text_weak,
    );
    if response.clicked() {
        ui.data_mut(|d| d.insert_temp(id, !open));
    }
    let edit = if open { add_rows(ui) } else { None };
    ui.add_space(4.0);
    edit
}

/// Paints the row background, hairlines and label; returns the label and
/// value cells.
pub(crate) fn row_frame(ui: &mut Ui, theme: &Theme, label: &str) -> (Rect, Rect) {
    let c = &theme.colors;
    let (mut rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    rect.min.x += ROW_INSET.min(rect.width());
    let split = rect.left()
        + (rect.width() * LABEL_SHARE)
            .max(LABEL_MIN)
            .min(rect.width() * 0.62);
    let label_cell = Rect::from_min_max(rect.min, egui::pos2(split, rect.max.y));
    let value_cell = Rect::from_min_max(egui::pos2(split, rect.min.y), rect.max);
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, c.panel_bg);
    let line = Stroke::new(1.0_f32, c.panel_raised);
    // Inside the row: on its edge the next row's background would hide half.
    painter.hline(rect.x_range(), rect.max.y - 0.5, line);
    painter.vline(rect.min.x + 0.5, rect.y_range(), line);
    painter.vline(split, rect.y_range(), line);
    painter.vline(rect.max.x - 0.5, rect.y_range(), line);
    painter
        .with_clip_rect(painter.clip_rect().intersect(label_cell))
        .text(
            label_cell.left_center() + egui::vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(theme.font_size_body),
            c.text,
        );
    let value_padding = VALUE_INSET.min(value_cell.width() * 0.25);
    (
        label_cell,
        value_cell.shrink2(egui::vec2(value_padding, 1.0)),
    )
}
