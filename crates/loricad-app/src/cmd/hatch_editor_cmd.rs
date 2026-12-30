//! What the Hatch Editor tab's buttons ask on the drawing for the hatches
//! selected (`hatch_tab/editor.rs`): more areas for one hatch, chosen as HATCH's
//! are, and a new origin for the patterns of all of them. Both run under
//! HATCHEDIT's name, and Enter (or the point) makes one undo step.

use loricad_commands::{Cancelled, Editor, PointOptions};
use loricad_core::hatch::{HatchFill, HatchLoop};
use loricad_core::{Entity, EntityId, HatchEntity, Point};
use loricad_ui::key;

use crate::hatch_areas::{from_point, Area, Areas};
use crate::hatch_cmd::{add_objects, ask, check_tolerance, Got, Mode, PICK, SELECT, UNDO};

/// The undo step of a change to hatches, as HATCHEDIT's.
pub(crate) const STEP: &str = "Hatch edit";

/// Whether `a` and `b` are the same boundary in the same place, whatever
/// they were made from: a hatch read from a file names no objects.
fn same_place(a: &HatchLoop, b: &HatchLoop) -> bool {
    let (Some(p), Some(q)) = (a.bounds(), b.bounds()) else {
        return false;
    };
    let size = (p.max.x - p.min.x).hypot(p.max.y - p.min.y);
    let near = |u: Point, v: Point| (u.x - v.x).hypot(u.y - v.y) <= size * 1e-6 + 1e-9;
    let area = |l: &HatchLoop| {
        HatchEntity::new(vec![l.clone()], HatchFill::Solid)
            .area((size * 1e-5).max(1e-9))
            .unwrap_or(f64::NAN)
    };
    near(p.min, q.min) && near(p.max, q.max) && (area(a) - area(b)).abs() <= size * size * 1e-4
}

/// `hatch` with the areas added: an island of it that is now an area of its
/// own is filled. It follows the new objects if it followed its own.
fn with_areas(hatch: &HatchEntity, areas: &Areas) -> HatchEntity {
    let mut new = hatch.clone();
    for added in areas.loops() {
        match new.loops.iter().position(|l| same_place(l, &added)) {
            Some(at) => {
                new.loops.remove(at);
            }
            None => new.loops.push(added),
        }
    }
    new.seed_points.extend(areas.seeds());
    if hatch.associative {
        new
    } else {
        new.detached()
    }
}

/// Add areas to the hatch `id`, by points picked inside them or (`objects`)
/// by the objects around them.
pub fn add_areas(ed: &mut Editor, id: EntityId, objects: bool) -> Result<(), Cancelled> {
    let found = ed.read(move |doc| match doc.get(id) {
        Some(Entity::Hatch(h)) => Some((**h).clone()),
        _ => None,
    })?;
    let Some(hatch) = found else { return Ok(()) };
    let mut areas = Areas::default();
    // The objects the hatch has already, which are not taken twice.
    areas.push(Area {
        loops: Vec::new(),
        sources: Vec::new(),
        selected: hatch.source_ids().collect(),
        seed: None,
    });
    let mut mode = if objects { Mode::Objects } else { Mode::Points };
    loop {
        let added = areas.len() > 1;
        let new = with_areas(&hatch, &areas);
        match ask(ed, mode, Some(&new), false, added, None)? {
            Got::Point(at) => {
                if new.contains(at, check_tolerance(&new)) {
                    ed.say(key!("That area is already part of the hatch."));
                } else if let Some(area) = from_point(ed, at)? {
                    areas.push(area);
                }
            }
            Got::Objects(ids) => add_objects(ed, &mut areas, ids)?,
            Got::Keyword(k) if k == SELECT => mode = Mode::Objects,
            Got::Keyword(k) if k == PICK => mode = Mode::Points,
            Got::Keyword(k) if k == UNDO && added => {
                areas.undo();
            }
            Got::Keyword(_) => {}
            Got::Enter => {
                if added {
                    ed.transaction(STEP, move |tx| {
                        tx.modify(id, |_| Entity::Hatch(Box::new(new)));
                        Ok(())
                    })?;
                    ed.say(key!("Hatch changed."));
                }
                return Ok(());
            }
        }
    }
}

/// The hatch `entity` with its pattern starting at `origin`; as it is when
/// it has no pattern.
fn starting_at(entity: &Entity, origin: Point) -> Entity {
    let mut out = entity.clone();
    if let Entity::Hatch(h) = &mut out {
        if let HatchFill::Pattern(p) = &h.fill {
            if let Ok(moved) = p.with_origin(origin) {
                h.fill = HatchFill::Pattern(moved);
            }
        }
    }
    out
}

/// Ask where the patterns of the hatches `ids` start.
pub fn set_origin(ed: &mut Editor, ids: Vec<EntityId>) -> Result<(), Cancelled> {
    let origin = ed.get_point(PointOptions::new(key!("Specify an origin point")))?;
    ed.transaction(STEP, move |tx| {
        for id in ids {
            tx.modify(id, |e| starting_at(e, origin));
        }
        Ok(())
    })?;
    ed.say(key!("Hatch changed."));
    Ok(())
}
