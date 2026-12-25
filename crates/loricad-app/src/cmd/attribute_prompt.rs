//! Asking for the values of a block's attributes when it is inserted, once
//! it is placed. `ATTREQ` off, a constant or a preset attribute uses the
//! default without asking. With `ATTDIA` on, the values are typed in a dialog
//! (Cancel keeps the defaults; a verify attribute is seen there, not asked
//! again; each row can take a data field from the Field dialog); otherwise
//! they are asked at the command line in the order the definitions are in,
//! and a verify attribute is confirmed. A default that holds data fields is
//! evaluated first, whichever way it is used.
//!
//! An attribute whose definition numbers itself ("+1") starts from the next
//! number of its series instead of the default, wherever it is asked (or
//! not asked); the dialog's "+1" ticks are written into the drawing's block
//! by [`save_numbering`], in the insert's own transaction.

use std::collections::HashMap;
use std::sync::Arc;

use loricad_commands::{
    Answer, Cancelled, Editor, ModifyEntities, Options, SetBlocks, Transaction, ValuesButton,
};
use loricad_core::block::numbering::offered_value;
use loricad_core::block::values_draft::ValuesDraft;
use loricad_core::block::{prompt_value, typed_value};
use loricad_core::block::{AttributeReference, FieldText};
use loricad_core::{BlockDef, Entity};

use crate::defaults::EditorDefaults;
use loricad_ui::key;

/// What the user gave a new insert: its references, and the "+1" ticks
/// they changed (by tag), for [`save_numbering`].
pub(crate) struct Values {
    pub references: Vec<AttributeReference>,
    pub numbering: Vec<(String, bool)>,
}

/// Per tag, whether "+1" is ticked and the value it offers.
type Numbering = HashMap<String, (bool, Option<String>)>;

/// `block` with the data fields in its attributes' defaults evaluated now: a
/// date or a file name is that of the insert, not of the definition.
pub(crate) fn with_fresh_defaults(
    ed: &Editor,
    block: &Arc<BlockDef>,
) -> Result<Arc<BlockDef>, Cancelled> {
    let (block, context) = (block.clone(), crate::field_cmd::field_context(ed));
    ed.read(move |doc| block.with_fresh_defaults(doc, &context))
}

/// The values for a new insert of `block`, placed at `scale` and
/// `rotation` (which the dialog's preview shows).
pub(crate) fn ask_values(
    ed: &mut Editor,
    block: &Arc<BlockDef>,
    scale: (f64, f64),
    rotation: f64,
) -> Result<Values, Cancelled> {
    let memory = ed.defaults().attribute.get();
    let asks = memory.prompt_on_insert;
    let numbering = numbering(ed, block)?;
    let block = &with_fresh_defaults(ed, block)?;
    if asks && memory.dialog_on_insert {
        let mut draft = ValuesDraft::new(block.clone(), scale, rotation);
        draft.number_with(
            |tag| numbering.get(tag).is_some_and(|n| n.0),
            |tag| numbering.get(tag).and_then(|n| n.1.clone()),
        );
        if draft.asks_anything() {
            return in_dialog(ed, draft);
        }
    }
    let mut out = Vec::new();
    for (_, d) in block
        .attribute_definitions()
        .filter(|(_, d)| !d.flags.constant())
    {
        let mut value = match numbering.get(&d.tag) {
            Some((true, Some(offered))) => FieldText::Literal(offered.clone()),
            _ => d.default_value.clone(),
        };
        if asks && !d.flags.preset() {
            loop {
                value = ask_value(ed, d, &value)?;
                if !d.flags.verify() || confirmed(ed, &value, d.text.lines.is_some())? {
                    break;
                }
            }
        }
        out.push(d.reference(value));
    }
    Ok(Values {
        references: out,
        numbering: Vec::new(),
    })
}

/// "+1" for each attribute of `block`, as the drawing's block of that name
/// has it (a block from a library not yet in the drawing: as its own
/// definitions say, with nothing to count).
fn numbering(ed: &Editor, block: &Arc<BlockDef>) -> Result<Numbering, Cancelled> {
    let block = block.clone();
    ed.read(move |doc| {
        let ours = doc.block_named(&block.name).cloned();
        let source = ours.as_ref().unwrap_or(&block);
        source
            .attribute_definitions()
            .filter(|(_, d)| !d.flags.constant())
            .map(|(_, d)| {
                let offer = ours.as_ref().and_then(|b| offered_value(doc, b.id, d.id));
                (d.tag.clone(), (d.numbered, offer))
            })
            .collect()
    })
}

/// In `tx`, after the insert is added: write the "+1" ticks `changes` (by
/// tag) into the drawing's block `name`, every insert of it repointed to
/// the new record, so one undo takes back both.
pub(crate) fn save_numbering(tx: &mut Transaction, name: &str, changes: &[(String, bool)]) {
    if changes.is_empty() {
        return;
    }
    let doc = tx.document();
    let Some(mut block) = doc.block_named(name).map(|b| (**b).clone()) else {
        return;
    };
    for e in &mut block.entities {
        if let Entity::AttributeDefinition(d) = &mut e.entity {
            if let Some((_, on)) = changes.iter().find(|(tag, _)| *tag == d.tag) {
                d.numbered = *on && !d.flags.constant();
            }
        }
    }
    let Ok(change) = doc.redefined_blocks(block) else {
        return;
    };
    tx.perform(SetBlocks::new("Block", change.blocks));
    if !change.objects.is_empty() {
        tx.perform(ModifyEntities::new("Number attributes", change.objects));
    }
}

/// The values typed in the dialog: OK takes them and the "+1" ticks,
/// Cancel the defaults (a numbered row's offer) and changes no tick. A
/// row's field button opens the Field dialog and comes back to the form
/// with the field as that row's value (cancelling it changes nothing).
fn in_dialog(ed: &mut Editor, mut draft: ValuesDraft) -> Result<Values, Cancelled> {
    loop {
        let (mut back, button) = ed.ask_attribute_values(draft)?;
        match button {
            ValuesButton::Ok => {
                return Ok(Values {
                    references: back.references(),
                    numbering: back.numbering_changes(),
                })
            }
            ValuesButton::Cancel => {
                return Ok(Values {
                    references: back.defaults(),
                    numbering: Vec::new(),
                })
            }
            ValuesButton::Field(row) => {
                if let Ok(field) = crate::field_dialog_cmd::choose_field(ed) {
                    let context = crate::field_cmd::field_context(ed);
                    let field = ed.read(move |doc| field.evaluated(doc, &context))?;
                    back.set_field(row, field);
                }
                back.resume_at = Some(row);
                draft = back;
            }
        }
    }
}

fn ask_value(
    ed: &Editor,
    d: &loricad_core::block::AttributeDefinition,
    current: &FieldText,
) -> Result<FieldText, Cancelled> {
    let name = if d.prompt.is_empty() {
        &d.tag
    } else {
        &d.prompt
    };
    let multiline = d.text.lines.is_some();
    let shown = prompt_value(current, multiline);
    let options = if shown.is_empty() {
        Options::<String>::worded(key!("Enter attribute value %{name}"), &[("name", name)])
    } else {
        Options::<String>::worded(
            key!("Enter attribute value %{name} <%{value}>"),
            &[("name", name), ("value", &shown)],
        )
    };
    Ok(match ed.ask_string(options)? {
        Answer::Value(text) => typed_value(&text, multiline),
        Answer::Enter | Answer::Keyword(_) => current.clone(),
    })
}

fn confirmed(ed: &Editor, value: &FieldText, multiline: bool) -> Result<bool, Cancelled> {
    let question = Options::<String>::worded(
        key!("Verify attribute value \"%{value}\": is it correct?"),
        &[("value", &prompt_value(value, multiline))],
    )
    .keyword("Yes", "Y")
    .keyword("No", "N")
    .default("Yes".to_owned());
    Ok(ed.get_keyword(question)? == "Yes")
}
