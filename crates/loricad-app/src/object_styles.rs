//! Changing the style of the selected objects from the Properties panel:
//! the dimension style of dimensions, the text style and the justification of
//! text and the table style of tables, as one undo step.

use loricad_commands::ModifyEntities;
use loricad_core::{Document, Entity, TextStyle, TextStyleId};

use crate::object_group::{takes, Group};
use crate::state::AppState;
use crate::style_rows::{text_style, StyleEdit};
use loricad_commands::Wording;
use loricad_ui::key;

/// The text `entity` in the style `id`, or `None` when it is not text or
/// already is. Single-line text keeps its own width factor and slant, so it
/// takes those of the style, as new text does; the others follow their style.
/// Text aligned or fitted is fitted again between its two points.
fn with_text_style(document: &Document, entity: &Entity, id: TextStyleId) -> Option<Entity> {
    let style = document.text_style(id)?;
    if text_style(entity)? == id {
        return None;
    }
    let mut out = entity.clone();
    match &mut out {
        Entity::MText(m) => m.style = id,
        Entity::AttributeDefinition(d) => d.text.style = id,
        Entity::Text(t) => {
            t.placement.style = id;
            // The saved baseline was that of the other font.
            t.baseline_offset = None;
            t.placement.width_factor = style.width_factor;
            t.placement.oblique = style.oblique_radians;
            if let Some(between) = t.alignment {
                t.resolve_alignment(between.mode, between.second, style)
                    .ok()?;
            }
        }
        _ => return None,
    }
    Some(out)
}

impl AppState {
    /// Give every selected dimension the dimension style called `name`, or
    /// every selected piece of text the text style `id` or a justification.
    /// Objects of the other kinds are left alone, those outside `group` (the
    /// panel's type filter) too, and so are those already as asked.
    pub fn set_object_style(&mut self, edit: &StyleEdit, group: Option<Group>) {
        self.interrupt_command();
        let catalogue = &self.automation.plugin_objects;
        let doc = &mut self.docs[self.active];
        let document = doc.session.document();
        let (label, text) = match edit {
            StyleEdit::Dimension(_) => (
                "dimension style",
                key!("Changed the dimension style of %{count} objects"),
            ),
            StyleEdit::Text(_) => (
                "text style",
                key!("Changed the text style of %{count} objects"),
            ),
            StyleEdit::Justification(_) => (
                "justification",
                key!("Changed the justification of %{count} objects"),
            ),
            StyleEdit::Table(_) => (
                "table style",
                key!("Changed the table style of %{count} objects"),
            ),
        };
        let mut changes = Vec::new();
        for &id in &doc.selection {
            let object = document.object(id);
            let Some(object) = object.filter(|o| takes(group, catalogue, document, o)) else {
                continue;
            };
            let next = match (&object.entity, edit) {
                (Entity::Dimension(d), StyleEdit::Dimension(name)) => {
                    let Some(style) = document.dim_style_named(name) else {
                        continue;
                    };
                    if d.style == *style {
                        continue;
                    }
                    let mut changed = (**d).clone();
                    changed.style = style.clone();
                    Entity::Dimension(Box::new(changed))
                }
                (text, StyleEdit::Text(style)) => {
                    let Some(next) = with_text_style(document, text, *style) else {
                        continue;
                    };
                    next
                }
                (text, StyleEdit::Justification(to)) => {
                    if text.justification() == Some(*to) {
                        continue;
                    }
                    let standard = TextStyle::standard();
                    let style = text_style(text).and_then(|id| document.text_style(id));
                    let Some(next) = text.rejustified(*to, style.unwrap_or(&standard)) else {
                        continue;
                    };
                    next
                }
                (Entity::Table(t), StyleEdit::Table(name)) => {
                    let Some(style) = document.table_style(name) else {
                        continue;
                    };
                    let next = style.applied_to(t);
                    if next == **t {
                        continue;
                    }
                    Entity::Table(Box::new(next))
                }
                _ => continue,
            };
            changes.push((id, next));
        }
        if changes.is_empty() {
            return;
        }
        let count = changes.len().to_string();
        doc.session
            .perform(ModifyEntities::new(format!("Change {label}"), changes));
        self.set_message(Wording::new(text, &[("count", &count)]));
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::block::attribute_draft::{DefinitionDraft, Justification};
    use loricad_core::block::{AttributeDefinitionId, AttributeFlags};
    use loricad_core::{DimStyle, Dimension, EntityKind, MText, Point, SingleLineText};

    use super::*;

    fn dimension() -> Entity {
        Entity::Dimension(Box::new(Dimension::aligned(
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(0.0, 5.0),
            &DimStyle::default(),
        )))
    }

    #[test]
    fn selected_dimensions_take_the_chosen_style_and_undo_restores_them() {
        let mut state = AppState::new();
        state
            .add_dim_style(DimStyle {
                name: "Metric".to_owned(),
                text_height: 4.0,
                ..DimStyle::default()
            })
            .unwrap();
        state.add_entity(dimension());
        state.add_entity(Entity::MText(Box::new(MText::new(
            Point::new(0.0, 0.0),
            2.5,
            "x",
            TextStyleId::STANDARD,
        ))));
        state.select_all();
        state.set_object_style(&StyleEdit::Dimension("metric".to_owned()), None);
        let heights = |s: &AppState| -> Vec<f64> {
            s.session()
                .document()
                .objects()
                .iter()
                .filter_map(|o| match &o.entity {
                    Entity::Dimension(d) => Some(d.style.text_height),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(heights(&state), [4.0]);
        state.undo();
        assert_eq!(heights(&state), [2.5]);
    }

    #[test]
    fn selected_tables_take_the_chosen_table_style_but_keep_their_sizes() {
        use loricad_core::{Table, TableStyle};
        let mut state = AppState::new();
        state
            .table_style_new(TableStyle {
                name: "Parts".into(),
                text_height: 4.0,
                row_height: 20.0,
                ..TableStyle::standard()
            })
            .unwrap();
        state.add_entity(Entity::Table(Box::new(Table::new(
            Point::new(0.0, 0.0),
            1,
            1,
            8.0,
            30.0,
            2.5,
            TextStyleId::STANDARD,
        ))));
        state.select_all();
        state.set_object_style(&StyleEdit::Table("parts".to_owned()), None);
        let table = |s: &AppState| match &s.session().document().objects()[0].entity {
            Entity::Table(t) => (t.style.clone(), t.text_height, t.rows[0]),
            _ => panic!("table expected"),
        };
        assert_eq!(table(&state), ("Parts".to_owned(), 4.0, 8.0));
        state.undo();
        assert_eq!(table(&state), ("Standard".to_owned(), 2.5, 8.0));
        // A style that is not there changes nothing.
        state.set_object_style(&StyleEdit::Table("Nope".to_owned()), None);
        assert_eq!(table(&state).0, "Standard");
    }

    #[test]
    fn selected_text_takes_the_chosen_text_style() {
        let mut state = AppState::new();
        let id = {
            let doc = state.session().document();
            doc.next_text_style_id()
        };
        let mut draft = crate::text_style_draft::Draft::from_document(state.session().document());
        draft.add("Notes").unwrap();
        state.set_text_styles(&draft);
        let notes = state.session().document().text_styles()[1].id;
        assert_eq!(notes.0, id);
        state.add_entity(Entity::MText(Box::new(MText::new(
            Point::new(0.0, 0.0),
            2.5,
            "x",
            TextStyleId::STANDARD,
        ))));
        state.select_all();
        state.set_object_style(&StyleEdit::Text(notes), None);
        let Some(Entity::MText(m)) = state
            .session()
            .document()
            .objects()
            .first()
            .map(|o| &o.entity)
        else {
            panic!("text expected");
        };
        assert_eq!(m.style, notes);
        // A style that is not there changes nothing.
        state.set_object_style(&StyleEdit::Text(TextStyleId(99)), None);
        let _ = TextStyle::standard();
        assert!(state.session().document().validate().is_ok());
    }

    fn state_with_texts() -> (AppState, TextStyleId) {
        let mut state = AppState::new();
        let mut draft = crate::text_style_draft::Draft::from_document(state.session().document());
        draft.add("Narrow").unwrap();
        state.set_text_styles(&draft);
        let mut style = state.session().document().text_styles()[1].clone();
        style.width_factor = 0.5;
        let narrow = style.id;
        let mut draft = crate::text_style_draft::Draft::from_document(state.session().document());
        draft.styles[1] = style;
        state.set_text_styles(&draft);
        let at = Point::new(1.0, 2.0);
        state.add_entity(Entity::Text(Box::new(SingleLineText::new(
            at,
            2.5,
            "x",
            TextStyleId::STANDARD,
        ))));
        state.add_entity(Entity::MText(Box::new(MText::new(
            at,
            2.5,
            "x",
            TextStyleId::STANDARD,
        ))));
        let definition = DefinitionDraft {
            tag: "X".into(),
            ..DefinitionDraft::new(AttributeFlags(0), false, 2.5, TextStyleId::STANDARD)
        };
        state.add_entity(Entity::AttributeDefinition(Box::new(
            definition.definition(AttributeDefinitionId(1), at),
        )));
        state.select_all();
        (state, narrow)
    }

    fn entities(state: &AppState) -> Vec<Entity> {
        let objects = state.session().document().objects();
        objects.iter().map(|o| o.entity.clone()).collect()
    }

    #[test]
    fn every_kind_of_text_takes_a_style_and_a_justification() {
        let (mut state, narrow) = state_with_texts();
        state.set_object_style(&StyleEdit::Text(narrow), None);
        assert!(entities(&state)
            .iter()
            .all(|e| text_style(e) == Some(narrow)));
        let Entity::Text(line) = &entities(&state)[0] else {
            panic!("text expected");
        };
        assert_eq!(line.placement.width_factor, 0.5, "the style's own");
        let to = Justification::MiddleCenter;
        state.set_object_style(&StyleEdit::Justification(to), None);
        assert!(entities(&state)
            .iter()
            .all(|e| e.justification() == Some(to)));
        state.undo();
        assert!(entities(&state)
            .iter()
            .all(|e| e.justification() != Some(to)));
    }

    #[test]
    fn the_type_filter_leaves_other_text_alone() {
        let (mut state, narrow) = state_with_texts();
        let kind = Some(EntityKind::MText.into());
        state.set_object_style(&StyleEdit::Text(narrow), kind);
        let styles: Vec<_> = entities(&state).iter().map(text_style).collect();
        let standard = Some(TextStyleId::STANDARD);
        assert_eq!(styles, [standard, Some(narrow), standard]);
    }
}
