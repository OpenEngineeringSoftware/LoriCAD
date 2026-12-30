//! The style rows of the Properties panel: the dimension style of selected
//! dimensions, and the text style and the justification of selected text
//! (single-line, multiline and attribute definitions alike), each chosen from
//! a list. Shown only when everything shown is of that one kind
//! (as in AutoCAD, which lists the properties the selection has in common).

use eframe::egui::Ui;
use loricad_core::block::attribute_draft::Justification;
use loricad_core::{table_style_key, Document, Entity, Object, TextAlignmentMode, TextStyleId};
use loricad_ui::i18n::{tr, tr_in};
use loricad_ui::key;
use loricad_ui::Theme;
use rust_i18n::t;

use crate::attr_rows::{cell_combo, shared, VARIES};
use crate::properties_ui::row_frame;

/// A style chosen in the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum StyleEdit {
    /// A dimension style, by name.
    Dimension(String),
    Text(TextStyleId),
    Justification(Justification),
    /// A table style, by name.
    Table(String),
}

/// Which style the shown objects have, when they are all of one kind that
/// has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dimension,
    Text,
    Table,
}

impl Kind {
    /// The section's title.
    pub fn title(self) -> &'static str {
        match self {
            Kind::Dimension => key!("Misc"),
            Kind::Text => key!("Text"),
            Kind::Table => key!("Table"),
        }
    }
}

pub fn kind(objects: &[&Object]) -> Option<Kind> {
    if objects.is_empty() {
        None
    } else if objects
        .iter()
        .all(|o| matches!(o.entity, Entity::Dimension(_)))
    {
        Some(Kind::Dimension)
    } else if objects.iter().all(|o| text_style(&o.entity).is_some()) {
        Some(Kind::Text)
    } else if objects.iter().all(|o| matches!(o.entity, Entity::Table(_))) {
        Some(Kind::Table)
    } else {
        None
    }
}

/// The style of a piece of text; `None` for anything else.
pub fn text_style(entity: &Entity) -> Option<TextStyleId> {
    match entity {
        Entity::MText(m) => Some(m.style),
        Entity::Text(t) => Some(t.style()),
        Entity::AttributeDefinition(d) => Some(d.text.style),
        _ => None,
    }
}

/// The justifications every one of `objects` can have.
fn justifications(objects: &[&Object]) -> &'static [Justification] {
    if objects.iter().any(|o| matches!(o.entity, Entity::MText(_))) {
        Justification::of_multiline_text()
    } else {
        &Justification::ALL
    }
}

/// How a piece of text is justified, or how it lies between its two points.
fn justified(entity: &Entity) -> Result<Justification, TextAlignmentMode> {
    match entity {
        Entity::Text(t) => match t.alignment {
            Some(between) => Err(between.mode),
            None => Ok(entity.justification().unwrap_or(Justification::Left)),
        },
        _ => Ok(entity.justification().unwrap_or(Justification::Left)),
    }
}

fn justification_row(ui: &mut Ui, theme: &Theme, objects: &[&Object]) -> Option<StyleEdit> {
    let (_, cell) = row_frame(ui, theme, &t!("Justification"));
    let choices = justifications(objects);
    let names: Vec<String> = choices.iter().map(|j| tr(j.label()).into_owned()).collect();
    let now = shared(objects.iter().map(|o| justified(&o.entity)));
    let current = match now {
        Some(Ok(j)) => choices.iter().position(|c| *c == j),
        _ => None,
    };
    let text = match now {
        // One that is not in the list still reads as what it is.
        Some(Ok(j)) => tr(j.label()),
        // These need a second point, so they are shown and not offered.
        Some(Err(TextAlignmentMode::Align)) => tr_in(key!("text: Aligned")),
        Some(Err(TextAlignmentMode::Fit)) => tr_in(key!("text: Fit")),
        None => tr(VARIES),
    };
    let id = ui.scope_id().with("text_justification");
    let picked = cell_combo(ui, theme, id, cell, &text, &names, current)?;
    Some(StyleEdit::Justification(choices[picked]))
}

/// The rows for `objects` (all of `kind`); returns what was picked.
pub fn rows(
    ui: &mut Ui,
    theme: &Theme,
    document: &Document,
    objects: &[&Object],
    kind: Kind,
) -> Option<StyleEdit> {
    match kind {
        Kind::Dimension => {
            let (_, cell) = row_frame(ui, theme, &t!("Dim style"));
            let names: Vec<String> = document
                .dim_styles()
                .iter()
                .map(|s| s.name.clone())
                .collect();
            let name = shared(objects.iter().filter_map(|o| match &o.entity {
                Entity::Dimension(d) => Some(d.style.name.to_ascii_lowercase()),
                _ => None,
            }));
            let current = name.and_then(|n| names.iter().position(|s| s.to_ascii_lowercase() == n));
            let varies = tr(VARIES);
            let text = current.map_or(&*varies, |i| names[i].as_str());
            let id = ui.scope_id().with("style_dimension");
            let picked = cell_combo(ui, theme, id, cell, text, &names, current)?;
            Some(StyleEdit::Dimension(names[picked].clone()))
        }
        Kind::Text => {
            let (_, cell) = row_frame(ui, theme, &t!("Style"));
            let styles = document.text_styles();
            let names: Vec<String> = styles.iter().map(|s| s.name.clone()).collect();
            let id_of = shared(objects.iter().filter_map(|o| text_style(&o.entity)));
            let current = id_of.and_then(|id| styles.iter().position(|s| s.id == id));
            let varies = tr(VARIES);
            let text = current.map_or(&*varies, |i| names[i].as_str());
            let id = ui.scope_id().with("style_text");
            let style = cell_combo(ui, theme, id, cell, text, &names, current)
                .map(|picked| StyleEdit::Text(styles[picked].id));
            justification_row(ui, theme, objects).or(style)
        }
        Kind::Table => {
            let (_, cell) = row_frame(ui, theme, &t!("Table style"));
            let names: Vec<String> = document
                .table_styles()
                .iter()
                .map(|s| s.name.clone())
                .collect();
            let name = shared(objects.iter().filter_map(|o| match &o.entity {
                Entity::Table(t) => Some(table_style_key(&t.style)),
                _ => None,
            }));
            let current = name.and_then(|n| names.iter().position(|s| table_style_key(s) == n));
            let varies = tr(VARIES);
            let text = current.map_or(&*varies, |i| names[i].as_str());
            let id = ui.scope_id().with("style_table");
            let picked = cell_combo(ui, theme, id, cell, text, &names, current)?;
            Some(StyleEdit::Table(names[picked].clone()))
        }
    }
}
