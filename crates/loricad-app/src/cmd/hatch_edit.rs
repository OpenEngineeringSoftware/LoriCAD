//! HATCHEDIT: change the pattern, scale, angle, spacing, island style,
//! origin or gradient of a hatch with the options HATCH has, seeing the result as a
//! preview; Enter or a click applies it as one undo step. Its boundary and
//! its association with the objects it follows are left alone (the
//! boundary is edited through those objects).
//!
//! The options work on HATCH's remembered settings, which this command
//! fills from the hatch and puts back afterwards, so editing a hatch does
//! not change what the next HATCH starts with.

use crate::content_library::LibraryHandle;
use loricad_commands::{Answer, Cancelled, Editor, Options, Picked, PointOptions};
use loricad_core::hatch::{HatchEntity, HatchFill, HatchLimits, PatternType};
use loricad_core::{Ccs, Entity, EntityId};
use loricad_ui::key;

use crate::defaults::{CommandDefaults, EditorDefaults};
use crate::hatch_cmd::{adjust, check_tolerance, summary, with_keywords};
use crate::hatch_gradient::GradientMemory;
use crate::hatch_memory::{note_used, FillChoice, Memory};

/// Puts HATCH's settings back when the command ends, however it ends.
struct Restore(std::sync::Arc<CommandDefaults>, Memory);

impl Drop for Restore {
    fn drop(&mut self) {
        let saved = self.1.clone();
        self.0.hatch.change(|m| *m = saved);
    }
}

/// `m` with the settings that describe `h` in the coordinate system `ccs`; its
/// pattern may be one no catalogue has.
pub(crate) fn read_settings(h: &HatchEntity, mut m: Memory, ccs: Ccs) -> Memory {
    m.style = h.style;
    match &h.fill {
        HatchFill::Solid => m.fill = FillChoice::Solid,
        HatchFill::Gradient(g) => {
            m.gradient = GradientMemory::of(g);
            m.gradient.angle = ccs.angle_from_world(g.angle);
            m.fill = FillChoice::Gradient(m.gradient.kind);
        }
        HatchFill::Pattern(p) => {
            m.angle = ccs.angle_from_world(p.angle);
            m.origin = ccs.from_world(p.origin);
            if p.pattern_type == PatternType::UserDefined {
                m.fill = FillChoice::UserDefined;
                m.spacing = p.scale_or_spacing;
                m.double = p.double;
            } else {
                m.fill = FillChoice::Named(p.name.trim().to_uppercase());
                m.scale = p.scale_or_spacing;
            }
        }
    }
    m
}

/// The settings that describe `h`, or why they cannot (a pattern that is not
/// in the catalog cannot be rebuilt from its name).
fn settings_of(
    h: &HatchEntity,
    m: Memory,
    ccs: Ccs,
    library: &LibraryHandle,
) -> Result<Memory, String> {
    let m = read_settings(h, m, ccs);
    if let FillChoice::Named(name) = &m.fill {
        Memory::choice_named_in(name, library)
            .filter(|c| matches!(c, FillChoice::Named(_)))
            .ok_or_else(|| {
                format!("The pattern {name} is not in the catalog; change it in Properties.")
            })?;
    }
    Ok(m)
}

/// `h` with the fill and style the settings now describe in `ccs`.
pub(crate) fn edited(
    h: &HatchEntity,
    settings: &Memory,
    ccs: Ccs,
    metric: bool,
    library: &LibraryHandle,
) -> Result<HatchEntity, String> {
    let fresh = settings.hatch(h.loops.clone(), ccs, metric, library)?;
    Ok(HatchEntity {
        elevation: h.elevation,
        associative: h.associative,
        seed_points: h.seed_points.clone(),
        source_pixel_size: h.source_pixel_size,
        ..fresh
    })
}

/// The hatch to edit: the one selected, or one the user picks.
fn choose(ed: &Editor) -> Result<(EntityId, HatchEntity), Cancelled> {
    let selected = ed.pickset().to_vec();
    let find =
        move |doc: &loricad_core::Document, ids: &[EntityId]| -> Vec<(EntityId, HatchEntity)> {
            ids.iter()
                .filter_map(|id| match doc.get(*id) {
                    Some(Entity::Hatch(h)) => Some((*id, (**h).clone())),
                    _ => None,
                })
                .collect()
        };
    let wanted = selected.clone();
    let mut hatches = ed.read(move |doc| find(doc, &wanted))?;
    if let (1, Some(only)) = (hatches.len(), hatches.pop()) {
        return Ok(only);
    }
    loop {
        let Picked { id, .. } =
            match ed.ask_object(Options::<Picked>::new(key!("Select hatch object")))? {
                Answer::Value(p) => p,
                Answer::Enter | Answer::Keyword(_) => return Err(Cancelled),
            };
        let mut found = ed.read(move |doc| find(doc, &[id]))?;
        match found.pop() {
            Some(hatch) => return Ok(hatch),
            None => ed.say(key!("That is not a hatch.")),
        }
    }
}

/// HATCHEDIT. See the module notes.
pub fn hatch_edit(ed: &mut Editor) -> Result<(), Cancelled> {
    let (id, hatch) = choose(ed)?;
    let _restore = Restore(ed.defaults(), ed.defaults().hatch.get());
    let (ccs, metric) = ed.read(|doc| (doc.ccs(), doc.units().metric()))?;
    let defaults = ed.defaults();
    let before = match settings_of(&hatch, defaults.hatch.get(), ccs, &defaults.library) {
        Ok(m) => {
            let fill = m.fill.clone();
            ed.defaults().hatch.change(|now| *now = m);
            fill
        }
        Err(why) => {
            ed.say(why);
            return Ok(());
        }
    };
    loop {
        let settings = ed.defaults().hatch.get();
        let new = match edited(&hatch, &settings, ccs, metric, &defaults.library) {
            Ok(h) => h,
            Err(why) => {
                ed.say(crate::message_language::because(
                    key!("Unable to hatch: %{why}"),
                    why,
                ));
                adjust(ed, "Pattern")?;
                continue;
            }
        };
        let problem = new
            .evaluate(check_tolerance(&new), &HatchLimits::default())
            .err();
        if let Some(why) = &problem {
            ed.say(crate::message_language::because(
                key!("The hatch cannot be drawn: %{why}."),
                why,
            ));
        }
        ed.say(summary(&ed.defaults().hatch.get()));
        let shown = new.clone();
        let options = with_keywords(
            PointOptions::new(key!("Press Enter or click to apply the change"))
                .ghost_existing(move |_| vec![Entity::Hatch(Box::new(shown.clone()))]),
            &settings.fill,
            false,
        );
        match ed.ask_point(options)? {
            Answer::Keyword(k) => adjust(ed, &k)?,
            Answer::Value(_) | Answer::Enter if problem.is_some() => {
                ed.say(key!("Change the scale or spacing first."));
            }
            Answer::Value(_) | Answer::Enter => {
                ed.transaction("Hatch edit", move |tx| {
                    tx.modify(id, |_| Entity::Hatch(Box::new(new)));
                    Ok(())
                })?;
                ed.say(key!("Hatch changed."));
                if settings.fill != before {
                    note_used(&defaults.library, &settings.fill);
                }
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::hatch::HatchStyle;
    use loricad_core::Point;

    use super::*;
    use crate::hatch_cmd::hatch_objects;
    use crate::state::AppState;

    fn hatched() -> AppState {
        let mut state = AppState::new();
        state.add_entity(Entity::Rectangle {
            min: Point::new(0.0, 0.0),
            max: Point::new(10.0, 10.0),
        });
        state.select_all();
        state.start_command("Hatch", hatch_objects);
        state.settle_command();
        state.answer_enter();
        state.settle_command();
        state.click_select(None, false);
        state
    }

    fn the_hatch(state: &AppState) -> (EntityId, HatchEntity) {
        state
            .session()
            .document()
            .objects()
            .iter()
            .find_map(|o| match &o.entity {
                Entity::Hatch(h) => Some((o.id, (**h).clone())),
                _ => None,
            })
            .expect("a hatch")
    }

    #[test]
    fn a_hatch_is_edited_in_place_keeping_its_boundary_and_association() {
        let mut state = hatched();
        let (id, before) = the_hatch(&state);
        assert!(before.associative);
        state.select_ids([id], false);
        state.start_command("HatchEdit", hatch_edit);
        state.settle_command();
        state.answer_keyword("Style");
        state.settle_command();
        state.answer_keyword("Ignore");
        state.settle_command();
        state.answer_keyword("Scale");
        state.settle_command();
        assert!(state.answer_typed("3"));
        state.settle_command();
        state.answer_enter();
        state.settle_command();
        let (same, after) = the_hatch(&state);
        assert_eq!(same, id, "edited in place");
        assert_eq!(after.style, HatchStyle::Ignore);
        assert!(after.associative);
        assert_eq!(after.loops, before.loops);
        let HatchFill::Pattern(p) = &after.fill else {
            panic!("pattern");
        };
        assert_eq!(p.scale_or_spacing, 3.0);
        // HATCH's own settings are what they were.
        assert_eq!(state.defaults().hatch.get().scale, 1.0);
        assert_eq!(state.defaults().hatch.get().style, HatchStyle::Normal);
        state.undo();
        assert_eq!(the_hatch(&state).1, before);
    }
}
