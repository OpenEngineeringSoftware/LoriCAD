//! -FIELD and UPDATEFIELD: put a data field into an attribute or a new
//! multiline or single-line text, and bring the fields of block references up to date.
//! -FIELD asks on the command line (FIELD, in `field_dialog_cmd.rs`, is the
//! dialog); it offers the fields of `field_kinds::KINDS`, as the dialog does,
//! with their formats.

use loricad_commands::{Answer, Cancelled, Editor, Options, Picked};
use loricad_core::block::{update_fields, FieldContext, FieldRun, FieldText};
use loricad_core::{Entity, EntityId};
use loricad_ui::key;

use crate::field_dialog_cmd::place_field_mtext;
use crate::field_prompt::ask_field;
use crate::single_line_text_cmd::place_field_text;
use loricad_commands::Wording;

/// What the drawing knows about itself that a field may show, as the command
/// was started with it.
pub(crate) fn field_context(ed: &Editor) -> FieldContext {
    ed.context()
        .get::<FieldContext>()
        .map(|c| (*c).clone())
        .unwrap_or_default()
}

/// UPDATEFIELD: evaluate every data field in the attributes of the selected
/// block references, those of their blocks' constant attributes included.
/// One undo step.
pub fn update_field(ed: &mut Editor) -> Result<(), Cancelled> {
    let ids = ed.pickset_or_select(key!("Select objects"))?;
    let context = field_context(ed);
    let update = ed.read(move |doc| update_fields(doc, &ids, &context))?;
    if update.found == 0 {
        ed.say(key!("No data fields in the selected objects."));
        return Ok(());
    }
    let fields = Wording::count(
        update.found,
        key!("%{count} field"),
        key!("%{count} fields"),
    );
    let changed = update.changed.to_string();
    let report = if update.failed > 0 {
        let failed = update.failed.to_string();
        Wording::new(
            key!("%{fields} found, %{changed} updated, %{failed} could not be evaluated and keep their last value."),
            &[("changed", &changed), ("failed", &failed)],
        )
    } else {
        Wording::new(
            key!("%{fields} found, %{changed} updated."),
            &[("changed", &changed)],
        )
    };
    ed.say(report.part("fields", fields));
    if update.is_empty() {
        return Ok(());
    }
    ed.transaction(crate::field_refresh::STEP, move |tx| {
        crate::field_refresh::apply(tx, update);
        Ok(())
    })
}

/// The attribute of `tags` the user means: the first on Enter.
fn ask_tag(ed: &Editor, tags: &[String]) -> Result<usize, Cancelled> {
    let [first, rest @ ..] = tags else {
        return Err(Cancelled);
    };
    if rest.is_empty() {
        return Ok(0);
    }
    loop {
        let options = Options::<String>::worded(
            key!("Enter tag of the attribute that will show the field <%{first}>"),
            &[("first", first)],
        );
        let Answer::Value(typed) = ed.ask_string(options)? else {
            return Ok(0);
        };
        match tags
            .iter()
            .position(|t| t.eq_ignore_ascii_case(typed.trim()))
        {
            Some(at) => return Ok(at),
            None => ed.say(key!("No attribute has that tag.")),
        }
    }
}

/// Where -FIELD puts the field.
enum Target {
    /// An attribute of this block reference.
    Insert(EntityId),
    /// A new multiline text.
    MText,
    /// A new single-line text.
    Text,
}

/// A block reference with attributes, picked (or the one selected), or the
/// Mtext or Text option.
fn pick_target(ed: &mut Editor) -> Result<Target, Cancelled> {
    let attributed = |ed: &Editor, id| {
        ed.read(move |doc| match doc.get(id) {
            Some(Entity::Insert(i)) => Some(!i.attributes.is_empty()),
            _ => None,
        })
    };
    if let [id] = ed.pickset() {
        let id = *id;
        if attributed(ed, id)? == Some(true) {
            return Ok(Target::Insert(id));
        }
    }
    loop {
        let options = Options::<Picked>::new(key!("Select block reference"))
            .keyword("Mtext", "M")
            .keyword("Text", "T");
        let picked = match ed.ask_object(options)? {
            Answer::Value(picked) => picked,
            Answer::Keyword(word) if word == "Text" => return Ok(Target::Text),
            Answer::Keyword(_) => return Ok(Target::MText),
            Answer::Enter => return Err(Cancelled),
        };
        match attributed(ed, picked.id)? {
            Some(true) => return Ok(Target::Insert(picked.id)),
            Some(false) => ed.say(key!("That block reference has no attributes.")),
            None => ed.say(key!("That is not a block reference.")),
        }
    }
}

/// -FIELD: make an attribute of a block reference show a data field, or
/// place a new multiline (Mtext) or single-line (Text) text that holds one.
pub fn insert_field(ed: &mut Editor) -> Result<(), Cancelled> {
    let id = match pick_target(ed)? {
        Target::Insert(id) => id,
        Target::MText => {
            let field = ask_field(ed)?;
            return place_field_mtext(ed, field);
        }
        Target::Text => {
            let field = ask_field(ed)?;
            return place_field_text(ed, field);
        }
    };
    let Some(mut insert) = ed.read(move |doc| match doc.get(id) {
        Some(Entity::Insert(i)) => Some((**i).clone()),
        _ => None,
    })?
    else {
        return Err(Cancelled);
    };
    let tags: Vec<String> = insert.attributes.iter().map(|r| r.tag.clone()).collect();
    let at = ask_tag(ed, &tags)?;
    let field = ask_field(ed)?;
    let context = field_context(ed);
    let field = ed.read(move |doc| field.evaluated(doc, &context))?;
    let shown = field.display();
    insert.attributes[at].value = FieldText::Runs(vec![FieldRun::Field(field)]);
    let tag = tags[at].clone();
    ed.transaction("Insert field", move |tx| {
        tx.modify(id, |_| Entity::Insert(Box::new(insert.clone())));
        Ok(())
    })?;
    ed.say(Wording::new(
        key!("%{tag} now shows %{shown}."),
        &[("tag", &tag), ("shown", &shown)],
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use loricad_core::units::format_length;
    use loricad_core::{Entity, EntityId, Point};

    use super::*;
    use crate::attribute_test_util::{attributed_insert, values};
    use crate::state::AppState;

    fn submit_all(state: &mut AppState, answers: &[&str]) {
        for answer in answers {
            state.cmd_submit(answer);
            state.settle_command();
        }
    }

    fn circle(state: &mut AppState, radius: f64) -> EntityId {
        state.add_entity(Entity::Circle {
            center: Point::new(0.0, 0.0),
            radius,
        });
        state
            .session()
            .document()
            .objects()
            .last()
            .map(|o| o.id)
            .unwrap_or(EntityId(0))
    }

    fn length(state: &AppState, v: f64) -> String {
        format_length(state.session().document().units(), v)
    }

    /// FIELD on the insert `id`, choosing attribute B and the radius of `of`.
    fn put_radius_field(state: &mut AppState, id: EntityId, of: EntityId) {
        state.select_ids([id], false);
        state.start_command("FIELD", insert_field);
        state.settle_command();
        submit_all(state, &["B", ""]);
        state.answer_object(Point::new(0.0, 0.0), Some(of), false);
        state.settle_command();
        submit_all(state, &["Radius"]);
        assert!(!state.command_running());
    }

    #[test]
    fn a_field_shows_its_value_at_once_and_is_one_undo_step() {
        let (mut state, id) = attributed_insert();
        let c = circle(&mut state, 2.0);
        put_radius_field(&mut state, id, c);
        assert_eq!(values(&state, id), ["dflt".to_owned(), length(&state, 2.0)]);
        assert_eq!(state.session().document().validate(), Ok(()));
        state.undo();
        assert_eq!(values(&state, id), ["dflt", "dflt"]);
    }

    #[test]
    fn updatefield_follows_the_object_and_undoes_in_one_step() {
        let (mut state, id) = attributed_insert();
        let c = circle(&mut state, 2.0);
        put_radius_field(&mut state, id, c);
        state.perform(loricad_commands::ModifyEntities::new(
            "Resize",
            vec![(
                c,
                Entity::Circle {
                    center: Point::new(0.0, 0.0),
                    radius: 5.0,
                },
            )],
        ));
        assert_eq!(
            values(&state, id)[1],
            length(&state, 2.0),
            "stale until updated"
        );
        state.select_ids([id], false);
        state.start_command("UPDATEFIELD", update_field);
        state.settle_command();
        assert!(!state.command_running());
        assert_eq!(values(&state, id)[1], length(&state, 5.0));
        state.undo();
        assert_eq!(values(&state, id)[1], length(&state, 2.0));
    }

    #[test]
    fn updating_when_nothing_changed_makes_no_undo_step() {
        let (mut state, id) = attributed_insert();
        let c = circle(&mut state, 2.0);
        put_radius_field(&mut state, id, c);
        state.select_ids([id], false);
        let before = state.session().revision();
        state.start_command("UPDATEFIELD", update_field);
        state.settle_command();
        assert_eq!(state.session().revision(), before);
    }

    #[test]
    fn an_insert_without_fields_is_passed_over() {
        let (mut state, id) = attributed_insert();
        state.select_ids([id], false);
        let before = state.session().revision();
        state.start_command("UPDATEFIELD", update_field);
        state.settle_command();
        assert!(!state.command_running());
        assert_eq!(state.session().revision(), before);
    }

    #[test]
    fn the_file_name_field_shows_the_name_of_the_saved_drawing() {
        let (mut state, id) = attributed_insert();
        let active = state.active;
        state.docs[active].path = Some(std::path::PathBuf::from("c:/work/plan.lcad"));
        state.select_ids([id], false);
        state.start_command("FIELD", insert_field);
        state.settle_command();
        submit_all(&mut state, &["A", "Filename", ""]);
        assert!(!state.command_running());
        assert_eq!(values(&state, id)[0], "plan.lcad");
    }

    /// -FIELD's Mtext option answered with `answers`: the texts it made.
    fn mtext_field(answers: &[&str]) -> (AppState, Vec<loricad_core::MText>) {
        let mut state = AppState::new();
        let active = state.active;
        state.docs[active].path = Some(std::path::PathBuf::from("c:/work/plan.lcad"));
        state.start_command("-FIELD", insert_field);
        state.settle_command();
        submit_all(&mut state, answers);
        assert!(!state.command_running());
        let texts = state
            .session()
            .document()
            .objects()
            .iter()
            .filter_map(|o| match &o.entity {
                Entity::MText(t) => Some((**t).clone()),
                _ => None,
            })
            .collect();
        (state, texts)
    }

    #[test]
    fn every_field_of_the_dialog_is_offered_with_its_format() {
        let (_, texts) = mtext_field(&["M", "D", "yyyy", "0,0"]);
        assert_eq!(texts[0].fields[0].format_code(), Some("yyyy"));
        let (_, texts) = mtext_field(&["M", "Filename", "Uppercase", "0,0"]);
        assert_eq!(texts[0].field_values(), ["PLAN.LCAD"]);
    }

    #[test]
    fn the_mtext_option_places_a_new_text_holding_the_field_in_one_undo_step() {
        let (mut state, texts) = mtext_field(&["M", "Filename", "", "5,5"]);
        assert_eq!(texts.len(), 1);
        assert_eq!(texts[0].field_values(), ["plan.lcad"]);
        assert_eq!(texts[0].insertion, Point::new(5.0, 5.0));
        state.undo();
        assert!(state.session().document().objects().is_empty());
    }

    #[test]
    fn the_text_option_places_a_single_line_text_holding_the_field_in_one_undo_step() {
        let mut state = AppState::new();
        let active = state.active;
        state.docs[active].path = Some(std::path::PathBuf::from("c:/work/plan.lcad"));
        state.start_command("-FIELD", insert_field);
        state.settle_command();
        submit_all(&mut state, &["T", "Filename", "Uppercase", "5,5", "3", "0"]);
        assert!(!state.command_running());
        let texts: Vec<_> = state
            .session()
            .document()
            .objects()
            .iter()
            .filter_map(|o| match &o.entity {
                Entity::Text(t) => Some((**t).clone()),
                _ => None,
            })
            .collect();
        assert_eq!(texts.len(), 1);
        assert_eq!(texts[0].field_values(), ["PLAN.LCAD"]);
        assert_eq!(texts[0].flattened_contents(), "PLAN.LCAD");
        assert_eq!(texts[0].position(), Point::new(5.0, 5.0));
        assert_eq!(texts[0].placement.height, 3.0);
        assert_eq!(state.session().document().validate(), Ok(()));
        state.undo();
        assert!(state.session().document().objects().is_empty());
    }

    #[test]
    fn a_wrong_tag_is_asked_again() {
        let (mut state, id) = attributed_insert();
        state.select_ids([id], false);
        state.start_command("FIELD", insert_field);
        state.settle_command();
        submit_all(&mut state, &["nope"]);
        assert!(state.command_running(), "still waiting for a tag");
    }
}
