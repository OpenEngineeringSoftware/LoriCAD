//! Apply the selected objects' XY projection as one edit.

use loricad_commands::{Cancelled, Command, Editor, ModifyEntities, Wording};
use loricad_core::flatten;
use loricad_ui::key;

use crate::state::AppState;

pub(crate) fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("modify.flatten", "Flatten", |s: &mut AppState| {
            s.start_command("FLATTEN", flatten_objects);
        })
        .checked(|s| s.is_running("FLATTEN"))
        .transparent(),
    ]
}

fn flatten_objects(ed: &mut Editor) -> Result<(), Cancelled> {
    let mut chosen = ed.pickset_or_select(key!("Select objects"))?;
    chosen.sort_unstable();
    chosen.dedup();
    let (changed, skipped) = ed.transaction("Flatten", move |tx| {
        let doc = tx.document();
        let mut changes = Vec::new();
        let mut skipped = 0;
        for id in chosen {
            let Some(object) = doc.object(id) else {
                continue;
            };
            if object.layout != doc.active_layout() || !doc.is_selectable(object) {
                skipped += 1;
                continue;
            }
            if let Some(entity) = flatten::to_xy(&object.entity) {
                changes.push((id, entity));
            }
        }
        let changed = changes.len();
        if changed != 0 {
            tx.perform(ModifyEntities::new("Flatten", changes));
        }
        Ok((changed, skipped))
    })?;
    if changed == 0 {
        ed.say(key!("No selected objects needed flattening."));
    } else {
        ed.say(
            Wording::new(key!("Set Z to zero for %{objects}."), &[])
                .part("objects", crate::text::objects(changed)),
        );
    }
    if skipped != 0 {
        ed.say(Wording::count(
            skipped,
            key!("%{count} unavailable object skipped."),
            key!("%{count} unavailable objects skipped."),
        ));
    }
    Ok(())
}
