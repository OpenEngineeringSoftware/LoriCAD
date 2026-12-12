//! The rows of the Properties panel for the picked parameter or action, and
//! the edit a typed row asks for (see `schema_pick.rs`).

use eframe::egui::{self, Ui};
use loricad_core::block::{
    ActionEdit, DynamicActionKind, DynamicBlock, DynamicItem, DynamicParameterKind, Handle,
    ParameterEdit,
};
use loricad_core::{Document, Point, Units};
use loricad_ui::i18n::tr;
use loricad_ui::key;
use loricad_ui::Theme;
use rust_i18n::t;

use crate::attr_rows::cell_combo;
use crate::properties::{self, Unit};
use crate::properties_ui::{flag_cell, row_frame, section, text_cell, type_bar, Edit};
use crate::schema_pick::SchemaEdit;

/// How a row's value is entered.
enum Cell {
    /// Shown, not changed here.
    Fixed(String),
    Text(String),
    /// One of a few, by position.
    Choice(Vec<String>, usize),
    /// Yes or no, as a check box; its edit is the choice 0 (no) or 1 (yes).
    Flag(bool),
}

struct Row {
    label: &'static str,
    cell: Cell,
}

fn kind_name(kind: &DynamicParameterKind) -> &'static str {
    match kind {
        DynamicParameterKind::Linear { .. } => key!("Linear"),
        DynamicParameterKind::Rotation { .. } => key!("Rotation"),
        DynamicParameterKind::Flip { .. } => key!("Flip"),
        DynamicParameterKind::Polar { .. } => key!("Polar"),
        DynamicParameterKind::Xy { .. } => key!("XY"),
        DynamicParameterKind::Point { .. } => key!("Point"),
        DynamicParameterKind::Visibility { .. } => key!("Visibility"),
        DynamicParameterKind::Lookup { .. } => key!("Lookup"),
    }
}

fn action_kind_name(kind: &DynamicActionKind) -> &'static str {
    match kind {
        DynamicActionKind::Move { .. } => key!("Move"),
        DynamicActionKind::Stretch { .. } => key!("Stretch"),
        DynamicActionKind::Rotate { .. } => key!("Rotate"),
        DynamicActionKind::Flip { .. } => key!("Flip"),
        DynamicActionKind::Scale { .. } => key!("Scale"),
    }
}

/// The rows of `item`, with the title of the section.
fn rows(
    schema: &DynamicBlock,
    item: DynamicItem,
    units: &Units,
) -> Option<(&'static str, Vec<Row>)> {
    match item {
        DynamicItem::Parameter(id) => {
            let p = schema.parameter(id)?;
            let rows = vec![
                Row {
                    label: key!("Name"),
                    cell: Cell::Text(p.name.clone()),
                },
                Row {
                    label: key!("Label"),
                    cell: Cell::Text(p.label.clone()),
                },
                Row {
                    label: key!("Description"),
                    cell: Cell::Text(p.description.clone()),
                },
                Row {
                    label: key!("Show in Properties"),
                    cell: Cell::Flag(p.show),
                },
                Row {
                    label: key!("Number of grips"),
                    cell: Cell::Choice(vec!["0".into(), "1".into()], usize::from(p.grips.min(1))),
                },
                Row {
                    label: key!("Type"),
                    cell: Cell::Fixed(tr(kind_name(&p.kind)).into_owned()),
                },
            ];
            let mut rows = rows;
            if has_set(&p.kind) {
                let shown = crate::schema_value_set::format(p.value_set(), set_scale(p));
                rows.push(Row {
                    label: key!("Value set"),
                    cell: Cell::Text(shown),
                });
            }
            rows.extend(point_rows(schema, item, units));
            Some((key!("Parameter"), rows))
        }
        DynamicItem::Action(id) => {
            let a = schema.action(id)?;
            let mut rows = vec![
                Row {
                    label: key!("Name"),
                    cell: Cell::Text(a.name.clone()),
                },
                Row {
                    label: key!("Type"),
                    cell: Cell::Fixed(tr(action_kind_name(&a.kind)).into_owned()),
                },
                Row {
                    label: key!("Parameter"),
                    cell: Cell::Fixed(
                        schema
                            .parameter(a.parameter)
                            .map_or_else(String::new, |p| p.name.clone()),
                    ),
                },
            ];
            if let DynamicActionKind::Move {
                multiplier,
                angle_offset,
                ..
            }
            | DynamicActionKind::Stretch {
                multiplier,
                angle_offset,
                ..
            } = &a.kind
            {
                rows.push(Row {
                    label: key!("Distance multiplier"),
                    cell: Cell::Text(properties::format(units, Unit::Factor, *multiplier)),
                });
                rows.push(Row {
                    label: key!("Angle offset"),
                    cell: Cell::Text(properties::format(
                        units,
                        Unit::Angle,
                        angle_offset.to_degrees(),
                    )),
                });
            }
            let (DynamicActionKind::Move { objects, .. }
            | DynamicActionKind::Stretch { objects, .. }
            | DynamicActionKind::Rotate { objects }
            | DynamicActionKind::Flip { objects }
            | DynamicActionKind::Scale { objects }) = &a.kind;
            // Which objects it acts on is changed with BACTIONSET.
            rows.push(Row {
                label: key!("Objects"),
                cell: Cell::Fixed(objects.len().to_string()),
            });
            rows.extend(point_rows(schema, item, units));
            Some((key!("Action"), rows))
        }
    }
}

/// Whether the kind has a value set to edit in a row (see
/// `ParameterEdit::ValueSet`).
fn has_set(kind: &DynamicParameterKind) -> bool {
    matches!(
        kind,
        DynamicParameterKind::Linear { .. }
            | DynamicParameterKind::Rotation { .. }
            | DynamicParameterKind::Polar { .. }
            | DynamicParameterKind::Xy { .. }
    )
}

/// Shown values per stored one: an angle is shown in degrees.
fn set_scale(p: &loricad_core::block::DynamicParameter) -> f64 {
    if p.is_angle() {
        180.0 / std::f64::consts::PI
    } else {
        1.0
    }
}

fn at_handle(schema: &DynamicBlock, item: DynamicItem, handle: Handle) -> Option<Point> {
    schema
        .handles(item)
        .into_iter()
        .find(|(h, _)| *h == handle)
        .map(|(_, p)| p)
}

/// The rows for the points of `item`, in drawing units: a line's start and
/// end, a rotation's base and radius, a location, a frame's two corners.
fn point_rows(schema: &DynamicBlock, item: DynamicItem, units: &Units) -> Vec<Row> {
    let handles = schema.handles(item);
    let show = |v: f64| Cell::Text(properties::format(units, Unit::Length, v));
    let rotation = matches!(
        item,
        DynamicItem::Parameter(id)
            if matches!(schema.parameter(id).map(|p| &p.kind), Some(DynamicParameterKind::Rotation { .. }))
    );
    let mut rows = Vec::new();
    for (handle, at) in &handles {
        let labels = match (handle, handles.len()) {
            (Handle::Start, 1) => [key!("Position X"), key!("Position Y")],
            (Handle::Start, _) => [key!("Start X"), key!("Start Y")],
            (Handle::End, _) if rotation => {
                let base = handles[0].1;
                rows.push(Row {
                    label: key!("Radius"),
                    cell: show(at.x - base.x),
                });
                continue;
            }
            (Handle::End, _) => [key!("End X"), key!("End Y")],
            (Handle::Corner(0), _) => [key!("Lower left X"), key!("Lower left Y")],
            (Handle::Corner(2), _) => [key!("Upper right X"), key!("Upper right Y")],
            (Handle::Corner(_), _) => continue,
        };
        rows.push(Row {
            label: labels[0],
            cell: show(at.x),
        });
        rows.push(Row {
            label: labels[1],
            cell: show(at.y),
        });
    }
    rows
}

/// The handle and axis (`true` for Y) a point row's label stands for.
fn point_label(label: &str) -> Option<(Handle, bool)> {
    Some(match label {
        key!("Position X") | key!("Start X") => (Handle::Start, false),
        key!("Position Y") | key!("Start Y") => (Handle::Start, true),
        key!("End X") => (Handle::End, false),
        key!("End Y") => (Handle::End, true),
        key!("Lower left X") => (Handle::Corner(0), false),
        key!("Lower left Y") => (Handle::Corner(0), true),
        key!("Upper right X") => (Handle::Corner(2), false),
        key!("Upper right Y") => (Handle::Corner(2), true),
        _ => return None,
    })
}

/// The edit a row's new text or choice asks for, `None` when it does not
/// read.
fn edit_of(
    schema: &DynamicBlock,
    item: DynamicItem,
    row: &str,
    text: &str,
    choice: usize,
    units: &Units,
) -> Option<SchemaEdit> {
    let parameter = |edit| match item {
        DynamicItem::Parameter(id) => Some(SchemaEdit::Parameter(id, edit)),
        DynamicItem::Action(_) => None,
    };
    let action = |edit| match item {
        DynamicItem::Action(id) => Some(SchemaEdit::Action(id, edit)),
        DynamicItem::Parameter(_) => None,
    };
    match row {
        key!("Name") => match item {
            DynamicItem::Parameter(_) => parameter(ParameterEdit::Name(text.to_owned())),
            DynamicItem::Action(_) => action(ActionEdit::Name(text.to_owned())),
        },
        key!("Label") => parameter(ParameterEdit::Label(text.to_owned())),
        key!("Description") => parameter(ParameterEdit::Description(text.to_owned())),
        key!("Show in Properties") => parameter(ParameterEdit::Show(choice == 1)),
        key!("Number of grips") => parameter(ParameterEdit::Grips(u8::from(choice == 1))),
        key!("Value set") => match item {
            DynamicItem::Parameter(id) => {
                let scale = set_scale(schema.parameter(id)?);
                let set = crate::schema_value_set::parse(text, scale)?;
                parameter(ParameterEdit::ValueSet(set))
            }
            DynamicItem::Action(_) => None,
        },
        key!("Radius") => {
            let base = at_handle(schema, item, Handle::Start)?;
            let radius = properties::parse(units, Unit::Length, text)?;
            Some(SchemaEdit::Move(
                item,
                Handle::End,
                Point::new(base.x + radius, base.y),
            ))
        }
        key!("Distance multiplier") => action(ActionEdit::Multiplier(properties::parse(
            units,
            Unit::Factor,
            text,
        )?)),
        key!("Angle offset") => action(ActionEdit::AngleOffset(
            properties::parse(units, Unit::Angle, text)?.to_radians(),
        )),
        _ => {
            let (handle, y) = point_label(row)?;
            let at = at_handle(schema, item, handle)?;
            let v = properties::parse(units, Unit::Length, text)?;
            let to = if y {
                Point::new(at.x, v)
            } else {
                Point::new(v, at.y)
            };
            Some(SchemaEdit::Move(item, handle, to))
        }
    }
}

/// The section for the picked item, with its rows editable. Returns what the
/// user changed.
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    schema: &DynamicBlock,
    item: DynamicItem,
    units: &Units,
) -> Option<SchemaEdit> {
    let (_, rows) = rows(schema, item, units)?;
    let mut edit = None;
    for row in &rows {
        let label = tr(row.label);
        let (label_cell, cell) = row_frame(ui, theme, &label);
        let id = egui::Id::unique(("property_schema", row.label));
        ui.interact(label_cell, id.with("label"), egui::Sense::hover())
            .on_hover_text(label.as_ref());
        match &row.cell {
            Cell::Fixed(text) => {
                ui.painter().text(
                    cell.left_center() + egui::vec2(8.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    text,
                    egui::FontId::proportional(theme.font_size_body),
                    theme.colors.text_weak,
                );
            }
            Cell::Text(text) => {
                if let Some(typed) = text_cell(ui, theme, cell, id, text) {
                    edit = edit_of(schema, item, row.label, &typed, 0, units).or(edit);
                }
            }
            Cell::Choice(entries, current) => {
                if let Some(i) = cell_combo(
                    ui,
                    theme,
                    id,
                    cell,
                    &entries[*current],
                    entries,
                    Some(*current),
                ) {
                    edit = edit_of(schema, item, row.label, "", i, units).or(edit);
                }
            }
            Cell::Flag(on) => {
                if let Some(on) = flag_cell(ui, theme, cell, id, Some(*on), true) {
                    let i = usize::from(on);
                    edit = edit_of(schema, item, row.label, "", i, units).or(edit);
                }
            }
        }
    }
    edit
}

/// The Properties of the parameter or action picked in the Block Editor.
pub fn body(ui: &mut Ui, theme: &Theme, document: &Document, item: DynamicItem) -> Option<Edit> {
    let schema = document.block_editor_dynamic()?;
    let title = match item {
        DynamicItem::Parameter(_) => t!("Parameter"),
        DynamicItem::Action(_) => t!("Action"),
    };
    type_bar(ui, theme, &title, &[], None);
    let units = document.units();
    section(ui, theme, &title, |ui| show(ui, theme, schema, item, units)).map(Edit::Schema)
}
