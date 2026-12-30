//! The Attribute section of the Properties panel, when everything shown is
//! an attribute definition: its tag, prompt and default, its modes and, for
//! several lines, the width they wrap at. What the definitions do not share
//! reads "Varies". References already inserted follow with ATTSYNC.

use eframe::egui::{self, Align2, FontId, Ui};
use loricad_commands::{ModifyEntities, Wording};
use loricad_core::block::definition_edit::{DefinitionEdit, DefinitionMode};
use loricad_core::block::AttributeDefinition;
use loricad_core::{Entity, Object, Units};
use loricad_ui::i18n::tr;
use loricad_ui::{key, Theme};

use crate::attr_rows::{shared, VARIES};
use crate::object_group::{takes, Group};
use crate::properties::{self, Unit};
use crate::properties_ui::{flag_cell, row_frame, text_cell};
use crate::state::AppState;

/// The definitions shown, when there is nothing else.
pub fn definitions<'a>(objects: &[&'a Object]) -> Option<Vec<&'a AttributeDefinition>> {
    let all: Option<Vec<_>> = objects
        .iter()
        .map(|o| match &o.entity {
            Entity::AttributeDefinition(d) => Some(&**d),
            _ => None,
        })
        .collect();
    all.filter(|all| !all.is_empty())
}

/// What a text row shows and whether it can be typed in.
#[derive(Debug, PartialEq)]
struct TextRow {
    label: &'static str,
    /// `None` when the definitions disagree.
    value: Option<String>,
    editable: bool,
}

/// The ones that are asked for: a constant has no prompt and is neither
/// verified nor preset. All of them when every one is constant.
fn asked<'a>(definitions: &[&'a AttributeDefinition]) -> (Vec<&'a AttributeDefinition>, bool) {
    let asked: Vec<_> = (definitions.iter().copied())
        .filter(|d| !d.flags.constant())
        .collect();
    if asked.is_empty() {
        (definitions.to_vec(), false)
    } else {
        (asked, true)
    }
}

/// The tag, the prompt and the default.
fn text_rows(definitions: &[&AttributeDefinition]) -> [TextRow; 3] {
    let (asked, any_asked) = asked(definitions);
    [
        TextRow {
            label: key!("Tag"),
            value: shared(definitions.iter().map(|d| d.tag.clone())),
            editable: true,
        },
        TextRow {
            label: key!("Prompt"),
            value: shared(asked.iter().map(|d| d.prompt.clone())),
            editable: any_asked,
        },
        TextRow {
            label: key!("Default value"),
            value: shared(definitions.iter().map(|d| d.shown_default())),
            // A data field is shown and not edited here.
            editable: !definitions.iter().any(|d| d.default_value.has_fields()),
        },
    ]
}

/// What the check box of `mode` shows, and whether it can be clicked.
fn mode_state(definitions: &[&AttributeDefinition], mode: DefinitionMode) -> (Option<bool>, bool) {
    if mode.is_about_asking() {
        let (asked, any_asked) = asked(definitions);
        (shared(asked.iter().map(|d| d.mode(mode))), any_asked)
    } else {
        (shared(definitions.iter().map(|d| d.mode(mode))), true)
    }
}

/// The width the definitions wrap at (`None` inside when they disagree), or
/// `None` unless each of them holds several lines.
fn width(definitions: &[&AttributeDefinition]) -> Option<Option<f64>> {
    let widths: Option<Vec<f64>> = definitions
        .iter()
        .map(|d| d.text.lines.map(|lines| lines.width))
        .collect();
    widths.map(|all| shared(all.into_iter()))
}

fn label_and_cell(ui: &mut Ui, theme: &Theme, label: &'static str) -> egui::Rect {
    let label = tr(label);
    let (label_cell, cell) = row_frame(ui, theme, &label);
    let id = ui.scope_id().with(("definition_label", &*label));
    ui.interact(label_cell, id, egui::Sense::hover())
        .on_hover_text(label);
    cell
}

/// The rows drawn; returns the change committed.
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    units: &Units,
    definitions: &[&AttributeDefinition],
) -> Option<DefinitionEdit> {
    let mut edit = None;
    let makers = [
        DefinitionEdit::Tag as fn(String) -> DefinitionEdit,
        DefinitionEdit::Prompt,
        DefinitionEdit::Default,
    ];
    for (row, make) in text_rows(definitions).iter().zip(makers) {
        let cell = label_and_cell(ui, theme, row.label);
        if row.editable {
            let id = egui::Id::unique(("property_definition", row.label));
            let shown = row.value.as_deref().unwrap_or_default();
            edit = text_cell(ui, theme, cell, id, shown).map(make).or(edit);
        } else {
            let varies = tr(VARIES);
            ui.painter().with_clip_rect(cell).text(
                cell.left_center() + egui::vec2(8.0, 0.0),
                Align2::LEFT_CENTER,
                row.value.as_deref().unwrap_or(&varies),
                FontId::proportional(theme.font_size_body),
                theme.colors.text_weak,
            );
        }
    }
    for mode in DefinitionMode::ALL {
        let cell = label_and_cell(ui, theme, mode.label());
        let (on, editable) = mode_state(definitions, mode);
        let id = egui::Id::unique(("property_definition_mode", mode));
        if let Some(on) = flag_cell(ui, theme, cell, id, on, editable) {
            edit = Some(DefinitionEdit::Mode(mode, on));
        }
    }
    if let Some(width) = width(definitions) {
        let cell = label_and_cell(ui, theme, key!("Boundary width"));
        let shown = width
            .map(|w| properties::format(units, Unit::Length, w))
            .unwrap_or_default();
        let id = egui::Id::unique("property_definition_width");
        let typed = text_cell(ui, theme, cell, id, &shown);
        if let Some(width) = typed.and_then(|t| properties::parse(units, Unit::Length, &t)) {
            edit = Some(DefinitionEdit::Width(width));
        }
    }
    edit
}

impl AppState {
    /// Make `edit` to every selected attribute definition (of `kind`, when
    /// the panel is narrowed to one): one undo step. One that cannot be made
    /// changes nothing and the message says why.
    pub fn edit_attribute_definitions(&mut self, edit: &DefinitionEdit, kind: Option<Group>) {
        self.interrupt_command();
        if let Some(why) = edit.problem() {
            self.set_message(why);
            return;
        }
        let catalogue = &self.automation.plugin_objects;
        let doc = &mut self.docs[self.active];
        let document = doc.session.document();
        let changes: Vec<_> = doc
            .selection
            .iter()
            .filter_map(|&id| {
                let object = document.object(id)?;
                if !takes(kind, catalogue, document, object) {
                    return None;
                }
                let Entity::AttributeDefinition(definition) = &object.entity else {
                    return None;
                };
                let next = definition.edited(edit)?;
                Some((id, Entity::AttributeDefinition(Box::new(next))))
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        let count = changes.len().to_string();
        doc.session
            .perform(ModifyEntities::new("Edit attribute definition", changes));
        self.set_message(Wording::new(
            key!("Changed %{count} attribute definitions"),
            &[("count", &count)],
        ));
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::block::attribute_draft::DefinitionDraft;
    use loricad_core::block::{
        AttributeDefinitionId, AttributeFlags, DataField, FieldRun, FieldText,
    };
    use loricad_core::{EntityKind, Point, TextStyleId};

    use super::*;

    fn definition(id: u64, tag: &str) -> AttributeDefinition {
        DefinitionDraft {
            tag: tag.into(),
            prompt: format!("{tag}?"),
            default_value: "dflt".into(),
            ..DefinitionDraft::new(AttributeFlags(0), false, 2.5, TextStyleId::STANDARD)
        }
        .definition(AttributeDefinitionId(id), Point::default())
    }

    /// Two definitions, A and B, and a line, all selected.
    fn state() -> AppState {
        let mut state = AppState::new();
        for (id, tag) in [(1, "A"), (2, "B")] {
            let d = definition(id, tag);
            state.add_entity(Entity::AttributeDefinition(Box::new(d)));
        }
        state.add_entity(Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
        });
        state.select_all();
        state
    }

    fn drawn(state: &AppState) -> Vec<AttributeDefinition> {
        let objects = state.session().document().objects();
        let found = objects.iter().filter_map(|o| match &o.entity {
            Entity::AttributeDefinition(d) => Some((**d).clone()),
            _ => None,
        });
        found.collect()
    }

    #[test]
    fn the_section_is_for_definitions_alone() {
        let state = state();
        let objects: Vec<&Object> = state.session().document().objects().iter().collect();
        assert!(definitions(&objects).is_none(), "a line is among them");
        assert_eq!(definitions(&objects[..2]).map(|d| d.len()), Some(2));
        assert!(definitions(&[]).is_none());
    }

    #[test]
    fn what_differs_varies_and_a_field_or_the_prompt_of_a_constant_is_not_typed_in() {
        let (a, mut b) = (definition(1, "A"), definition(2, "B"));
        let [tag, prompt, default] = text_rows(&[&a, &b]);
        assert_eq!((tag.value, prompt.value), (None, None), "Varies");
        assert_eq!(default.value.as_deref(), Some("dflt"));
        assert!(tag.editable && prompt.editable && default.editable);
        b.default_value =
            FieldText::Runs(vec![FieldRun::Field(DataField::new("AcVar", "x", None))]);
        assert!(!text_rows(&[&a, &b])[2].editable);
        let constant = a
            .edited(&DefinitionEdit::Mode(DefinitionMode::Constant, true))
            .unwrap();
        assert!(!text_rows(&[&constant])[1].editable);
        assert_eq!(
            mode_state(&[&constant], DefinitionMode::Verify),
            (Some(false), false)
        );
        // With one that is asked for, the rows are about that one.
        assert_eq!(text_rows(&[&constant, &b])[1].value.as_deref(), Some("B?"));
        assert_eq!(
            mode_state(&[&constant, &b], DefinitionMode::Constant),
            (None, true)
        );
        assert_eq!(
            mode_state(&[&constant, &b], DefinitionMode::Preset),
            (Some(false), true)
        );
    }

    #[test]
    fn the_width_is_shown_when_every_one_holds_several_lines() {
        let a = definition(1, "A");
        let lines = a
            .edited(&DefinitionEdit::Mode(DefinitionMode::Multiline, true))
            .unwrap();
        let wide = lines.edited(&DefinitionEdit::Width(5.0)).unwrap();
        assert_eq!(width(&[&a, &lines]), None);
        assert_eq!(width(&[&lines]), Some(Some(0.0)));
        assert_eq!(width(&[&lines, &wide]), Some(None), "Varies");
    }

    #[test]
    fn an_edit_changes_every_definition_in_one_undo_step() {
        let mut state = state();
        let before = drawn(&state);
        let edit = DefinitionEdit::Prompt("Which?".into());
        state.edit_attribute_definitions(&edit, Some(EntityKind::Line.into()));
        assert_eq!(drawn(&state), before, "the type filter leaves them out");
        state.edit_attribute_definitions(&edit, Some(EntityKind::AttributeDefinition.into()));
        assert!(drawn(&state).iter().all(|d| d.prompt == "Which?"));
        assert_eq!(state.session().document().validate(), Ok(()));
        let revision = state.session().revision();
        state.edit_attribute_definitions(&edit, None);
        assert_eq!(state.session().revision(), revision, "nothing to change");
        state.undo();
        assert_eq!(drawn(&state), before);
    }

    #[test]
    fn a_bad_tag_changes_nothing_and_says_why() {
        let mut state = state();
        let before = drawn(&state);
        state.edit_attribute_definitions(&DefinitionEdit::Tag("two words".into()), None);
        assert_eq!(drawn(&state), before);
        assert_eq!(state.message, "An attribute tag cannot contain spaces.");
    }
}
