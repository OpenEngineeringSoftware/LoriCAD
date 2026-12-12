//! VPCLIP: give a layout viewport the shape of a closed object on the sheet
//! (polyline, circle, ellipse, closed spline, rectangle) or of a polygon drawn
//! there, or make it rectangular again (Delete). And MVIEW's Object and
//! Polygonal options, which make a new viewport of that shape.
//!
//! The viewport keeps only the outline's id (`Viewport::clip`); which objects
//! may clip and the window that results are `Document::viewport_clip_frame` and its
//! neighbours in `loricad_core::layout::clip`. Each command is one undo step,
//! the drawn polygon included. An outline replaced or deleted is erased with
//! it, as AutoCAD does. The commands are registered in `vpclip_commands.rs`.

use loricad_commands::{Answer, Cancelled, Editor, Options, Picked, PointOptions, RemoveEntities};
use loricad_core::layout::clip::{closed_outline, OutlineProblem};
use loricad_core::{Entity, EntityId, LayoutId, Point, Viewport, ViewportId};
use loricad_ui::key;

use crate::polyline_cmd::ask_path;

/// How far from a viewport's edge a click still designates it, as a share
/// of the sheet's longer side.
const EDGE_MARGIN: f64 = 0.01;

/// VPCLIP on `layout`; `picked` is the viewport chosen before the command
/// started, if any.
pub(crate) fn vpclip(
    ed: &mut Editor,
    layout: LayoutId,
    picked: Option<ViewportId>,
) -> Result<(), Cancelled> {
    let viewport = match picked {
        Some(viewport) => viewport,
        None => match ask_viewport(ed, layout, false)? {
            Some(viewport) => viewport,
            None => return Ok(()),
        },
    };
    let clipped = ed.read(move |doc| {
        let vp = doc.viewport_on(layout, viewport)?;
        Some(vp.clip.is_some())
    })?;
    let Some(clipped) = clipped else {
        return Ok(());
    };
    loop {
        let mut options =
            Options::<Picked>::new(key!("Select clipping object")).keyword("Polygonal", "P");
        if clipped {
            options = options.keyword("Delete", "D");
        }
        let outline = match ed.ask_object_or_default(options, "Polygonal")? {
            Answer::Keyword(k) if k == "Delete" => return unclip(ed, layout, viewport),
            Answer::Value(picked) => Outline::Object(picked.id),
            _ => match ask_outline(ed)? {
                Some(drawn) => Outline::Drawn(drawn),
                None => continue,
            },
        };
        match record(ed, "VPCLIP", layout, Some(viewport), outline)? {
            None => {
                ed.say(key!("Viewport clipped."));
                return Ok(());
            }
            Some(problem) => ed.say(refusal(problem)),
        }
    }
}

/// MVIEW's Object (`polygonal` false) and Polygonal options: a new viewport
/// of that shape, showing the whole drawing.
pub(crate) fn mview_shaped(
    ed: &mut Editor,
    layout: LayoutId,
    polygonal: bool,
) -> Result<(), Cancelled> {
    loop {
        let outline = if polygonal {
            match ask_outline(ed)? {
                Some(drawn) => Outline::Drawn(drawn),
                None => continue,
            }
        } else {
            match ed.ask_object(Options::<Picked>::new(key!(
                "Select object to clip viewport"
            )))? {
                Answer::Value(picked) => Outline::Object(picked.id),
                _ => return Ok(()),
            }
        };
        match record(ed, "MVIEW", layout, None, outline)? {
            None => return Ok(()),
            Some(problem) => ed.say(refusal(problem)),
        }
    }
}

/// The ribbon's Remove Clipping button: VPCLIP's Delete on a clipped
/// viewport, `picked` before the command or asked for.
pub(crate) fn vpclip_delete(
    ed: &mut Editor,
    layout: LayoutId,
    picked: Option<ViewportId>,
) -> Result<(), Cancelled> {
    let viewport = match picked {
        Some(viewport) => viewport,
        None => match ask_viewport(ed, layout, true)? {
            Some(viewport) => viewport,
            None => return Ok(()),
        },
    };
    if !is_clipped(ed, layout, viewport)? {
        ed.say(key!("That viewport is not clipped."));
        return Ok(());
    }
    unclip(ed, layout, viewport)
}

fn is_clipped(ed: &Editor, layout: LayoutId, viewport: ViewportId) -> Result<bool, Cancelled> {
    ed.read(move |doc| {
        doc.viewport_on(layout, viewport)
            .is_some_and(|vp| vp.clip.is_some())
    })
}

/// Ask for the viewport to clip (`clipped`: whose clipping to remove): a
/// click inside it or near its edge.
fn ask_viewport(
    ed: &Editor,
    layout: LayoutId,
    clipped: bool,
) -> Result<Option<ViewportId>, Cancelled> {
    let any = ed.read(move |doc| {
        (doc.viewports(layout).iter()).any(|(_, v)| !clipped || v.clip.is_some())
    })?;
    if !any {
        ed.say(if clipped {
            key!("This layout has no clipped viewport.")
        } else {
            key!("This layout has no viewport to clip.")
        });
        return Ok(None);
    }
    let prompt = if clipped {
        key!("Select clipped viewport")
    } else {
        key!("Select viewport to clip")
    };
    loop {
        let at = ed.get_point(PointOptions::new(prompt))?;
        let found = ed.read(move |doc| {
            let sheet = doc.layout(layout)?;
            let margin = sheet.width.max(sheet.height) * EDGE_MARGIN;
            doc.viewport_designated(layout, at, margin)
        })?;
        match found {
            Some(viewport) if clipped && !is_clipped(ed, layout, viewport)? => {
                ed.say(key!("That viewport is not clipped."))
            }
            Some(viewport) => return Ok(Some(viewport)),
            None => ed.say(key!("There is no viewport there.")),
        }
    }
}

/// A polygon drawn as PLINE draws, without widths; Enter closes it. `None`
/// (said) when it has too few points or crosses itself; Esc cancels.
fn ask_outline(ed: &Editor) -> Result<Option<Entity>, Cancelled> {
    let first = ed.get_point(PointOptions::new(key!("Specify start point")))?;
    let path = ask_path(ed, first, false);
    if path.escaped {
        return Err(Cancelled);
    }
    if path.points() < 3 {
        ed.say(key!("An outline needs at least three points."));
        return Ok(None);
    }
    let drawn = path.polyline(true);
    if closed_outline(&drawn, 0.01).is_none() {
        ed.say(refusal(OutlineProblem::Crossing));
        return Ok(None);
    }
    Ok(Some(drawn))
}

/// What a viewport takes its shape from.
enum Outline {
    /// An object already on the sheet.
    Object(EntityId),
    /// A polyline drawn for it, added on the current layer.
    Drawn(Entity),
}

/// Clip `viewport` of `layout` (a new viewport framing the drawing when
/// `None`) by `outline`, as one undo step named `name`. The outline it
/// replaces is erased. A refusal changes nothing.
fn record(
    ed: &Editor,
    name: &'static str,
    layout: LayoutId,
    viewport: Option<ViewportId>,
    outline: Outline,
) -> Result<Option<OutlineProblem>, Cancelled> {
    ed.transaction(name, move |tx| {
        let drawn = matches!(outline, Outline::Drawn(_));
        let object = match outline {
            Outline::Object(id) => id,
            Outline::Drawn(entity) => {
                tx.add(entity);
                tx.document()
                    .objects()
                    .last()
                    .map(|o| o.id)
                    .ok_or(Cancelled)?
            }
        };
        let doc = tx.document();
        doc.layout(layout).ok_or(Cancelled)?;
        // The viewport reshaped (or made), and the outline it had.
        let shaped = match viewport {
            Some(id) => {
                let vp = doc.viewport_on(layout, id).ok_or(Cancelled)?;
                doc.clipped_viewport(layout, Some(id), vp, object)
                    .map(|new| (Some(id), new, vp.clip.filter(|old| *old != object)))
            }
            None => doc.viewport_clip_frame(layout, object, None).map(|frame| {
                let center = Point::new(
                    (frame.min.x + frame.max.x) / 2.0,
                    (frame.min.y + frame.max.y) / 2.0,
                );
                let (width, height) = (frame.max.x - frame.min.x, frame.max.y - frame.min.y);
                let mut vp = Viewport::framing(center, width, height, doc.model_bounds());
                vp.clip = Some(object);
                (None, vp, None)
            }),
        };
        let (id, vp, old) = match shaped {
            Ok((id, vp, old)) => (id, vp, old.filter(|old| on_sheet(doc, layout, *old))),
            // A drawn polygon was checked before; were it refused here, it
            // would stay behind, so nothing is kept.
            Err(_) if drawn => return Err(Cancelled),
            Err(problem) => return Ok(Some(problem)),
        };
        match id {
            Some(id) => tx.modify(id, move |_| Entity::Viewport(Box::new(vp))),
            None => crate::layout_cmd::add_viewport(tx, name, layout, vp),
        }
        if let Some(old) = old {
            tx.perform(RemoveEntities::new(vec![old]));
        }
        Ok(None)
    })
}

/// VPCLIP Delete: the viewport is the rectangle round its outline again,
/// and the outline is erased.
fn unclip(ed: &Editor, layout: LayoutId, viewport: ViewportId) -> Result<(), Cancelled> {
    ed.transaction("VPCLIP", move |tx| {
        let doc = tx.document();
        let vp = doc.viewport_on(layout, viewport).ok_or(Cancelled)?;
        let old = vp.clip.filter(|id| on_sheet(doc, layout, *id));
        let vp = doc.unclipped_viewport(layout, viewport, vp);
        tx.modify(viewport, move |_| Entity::Viewport(Box::new(vp)));
        if let Some(old) = old {
            tx.perform(RemoveEntities::new(vec![old]));
        }
        Ok(())
    })?;
    ed.say(key!("Viewport clipping removed."));
    Ok(())
}

/// Whether object `id` is on the sheet of `layout` (an outline elsewhere is
/// never erased with the viewport).
fn on_sheet(doc: &loricad_core::Document, layout: LayoutId, id: EntityId) -> bool {
    doc.object(id).is_some_and(|o| o.layout == Some(layout))
}

/// Why an object cannot clip a viewport, as the command says it.
fn refusal(problem: OutlineProblem) -> &'static str {
    match problem {
        OutlineProblem::NotClosed => {
            key!("Select a closed object: polyline, circle, ellipse, spline or rectangle.")
        }
        OutlineProblem::Crossing => key!("That outline crosses itself or encloses no area."),
        OutlineProblem::NotOnSheet => key!("That object is not on this layout's sheet."),
        OutlineProblem::InUse => key!("That object already clips another viewport."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_cmd::mview;
    use crate::state::AppState;
    use loricad_canvas::Space;
    use loricad_core::Layout;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// A drawing with a line in model space and a new layout entered, whose
    /// one viewport shows it.
    fn sheet() -> (AppState, LayoutId) {
        let mut state = AppState::new();
        state.add_entity(Entity::Line {
            start: p(0.0, 0.0),
            end: p(1000.0, 500.0),
        });
        state.new_layout();
        let Space::Paper(id) = state.space() else {
            panic!("new layout is entered");
        };
        (state, id)
    }

    fn sheet_of(state: &AppState) -> Layout {
        state.session().document().layouts()[0].clone()
    }

    /// The sheet's viewports, bottom first.
    fn viewports(state: &AppState) -> Vec<Viewport> {
        let doc = state.session().document();
        let sheet = doc.layouts()[0].id;
        doc.viewports(sheet)
            .into_iter()
            .map(|(_, v)| v.clone())
            .collect()
    }

    /// The id of the sheet's first viewport.
    fn first_id(state: &AppState) -> ViewportId {
        let doc = state.session().document();
        doc.viewports(doc.layouts()[0].id)[0].0
    }

    /// Add `entity` on the sheet and return its id.
    fn on_sheet(state: &mut AppState, entity: Entity) -> EntityId {
        state.add_entity(entity);
        let object = state.session().document().objects().last().unwrap();
        assert!(object.layout.is_some(), "drawn on the sheet");
        object.id
    }

    fn circle(state: &mut AppState, center: Point, radius: f64) -> EntityId {
        on_sheet(state, Entity::Circle { center, radius })
    }

    fn exists(state: &AppState, id: EntityId) -> bool {
        state.session().document().object(id).is_some()
    }

    fn said(state: &AppState, text: &str) -> bool {
        state.cmdline.log.iter().any(|l| l.contains(text))
    }

    fn start_vpclip(state: &mut AppState, layout: LayoutId, picked: Option<ViewportId>) {
        state.start_command("VPCLIP", move |ed| vpclip(ed, layout, picked));
        state.settle_command();
    }

    fn answer_point(state: &mut AppState, at: Point) {
        state.answer_point(at);
        state.settle_command();
    }

    fn keyword(state: &mut AppState, label: &str) {
        state.answer_keyword(label);
        state.settle_command();
    }

    fn pick(state: &mut AppState, id: EntityId, at: Point) {
        state.answer_object(at, Some(id), false);
        state.settle_command();
    }

    #[test]
    fn mview_object_makes_a_clipped_viewport_in_one_undo_step() {
        let (mut state, id) = sheet();
        let round = circle(&mut state, p(200.0, 100.0), 30.0);
        state.start_command("MVIEW", move |ed| mview(ed, id));
        state.settle_command();
        keyword(&mut state, "Object");
        pick(&mut state, round, p(230.0, 100.0));
        assert!(!state.command_running());
        let made = viewports(&state)[1].clone();
        assert_eq!(made.clip, Some(round));
        assert_eq!(
            (made.center, made.width, made.height),
            (p(200.0, 100.0), 60.0, 60.0)
        );
        // Framed like a new rectangular viewport: the whole line shows.
        let middle = made.model_to_paper(p(500.0, 250.0));
        assert!((middle.x - 200.0).abs() < 1e-6 && (middle.y - 100.0).abs() < 1e-6);
        state.undo();
        assert_eq!(viewports(&state).len(), 1);
        assert!(exists(&state, round));
        state.redo();
        assert_eq!(viewports(&state)[1].clip, Some(round));
    }

    #[test]
    fn mview_polygonal_draws_an_outline_with_an_arc_closed_by_enter() {
        let (mut state, id) = sheet();
        let before = state.session().document().len();
        state.start_command("MVIEW", move |ed| mview(ed, id));
        state.settle_command();
        keyword(&mut state, "Polygonal");
        answer_point(&mut state, p(150.0, 20.0));
        answer_point(&mut state, p(250.0, 20.0));
        keyword(&mut state, "Arc");
        answer_point(&mut state, p(250.0, 80.0));
        keyword(&mut state, "Line");
        answer_point(&mut state, p(150.0, 80.0));
        state.answer_enter();
        state.settle_command();
        assert!(!state.command_running());
        let doc = state.session().document();
        assert_eq!(doc.len(), before + 2, "the outline and the viewport");
        let polyline = |o: &&loricad_core::Object| matches!(o.entity, Entity::Polyline { .. });
        let outline = doc.objects().iter().rev().find(polyline).unwrap();
        let Entity::Polyline {
            points,
            closed,
            bulges,
            ..
        } = &outline.entity
        else {
            panic!("a polyline");
        };
        assert!(*closed && points.len() == 4);
        assert!(bulges[1].abs() > 0.5, "the second segment is an arc");
        let made = viewports(&state)[1].clone();
        assert_eq!(made.clip, Some(outline.id));
        // The arc bulges 30 past x = 250.
        assert!((made.width - 130.0).abs() < 0.1, "{}", made.width);
        // One step takes back the outline and the viewport.
        state.undo();
        assert_eq!(state.session().document().len(), before);
        assert_eq!(viewports(&state).len(), 1);
    }

    #[test]
    fn a_polygon_with_two_points_is_refused_and_asked_again() {
        let (mut state, id) = sheet();
        state.start_command("MVIEW", move |ed| mview(ed, id));
        state.settle_command();
        keyword(&mut state, "Polygonal");
        answer_point(&mut state, p(150.0, 20.0));
        answer_point(&mut state, p(250.0, 20.0));
        state.answer_enter();
        state.settle_command();
        assert!(said(&state, "An outline needs at least three points."));
        assert!(state.command_running());
        assert_eq!(viewports(&state).len(), 1);
        // Undo and Close too.
        answer_point(&mut state, p(150.0, 20.0));
        answer_point(&mut state, p(250.0, 20.0));
        answer_point(&mut state, p(999.0, 999.0));
        keyword(&mut state, "Undo");
        answer_point(&mut state, p(200.0, 90.0));
        keyword(&mut state, "Close");
        assert!(!state.command_running());
        let made = viewports(&state)[1].clone();
        assert!((made.height - 70.0).abs() < 1e-9);
    }

    #[test]
    fn vpclip_by_a_click_inside_then_an_object_keeps_the_view() {
        let (mut state, id) = sheet();
        let before = viewports(&state)[0].clone();
        let round = circle(&mut state, before.center, 40.0);
        start_vpclip(&mut state, id, None);
        answer_point(&mut state, before.center);
        pick(
            &mut state,
            round,
            p(before.center.x + 40.0, before.center.y),
        );
        assert!(!state.command_running());
        assert!(said(&state, "Viewport clipped."));
        let after = viewports(&state)[0].clone();
        assert_eq!(after.clip, Some(round));
        assert!((after.width - 80.0).abs() < 1e-6);
        let model = p(321.0, 123.0);
        let (a, b) = (before.model_to_paper(model), after.model_to_paper(model));
        assert!((a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9);
        state.undo();
        assert_eq!(viewports(&state)[0], before);
        state.redo();
        assert_eq!(viewports(&state)[0].clip, Some(round));
    }

    #[test]
    fn vpclip_refuses_an_open_object_and_asks_again() {
        let (mut state, id) = sheet();
        let vp = viewports(&state)[0].clone();
        let vp_id = first_id(&state);
        let line = on_sheet(
            &mut state,
            Entity::Line {
                start: p(0.0, 0.0),
                end: p(10.0, 10.0),
            },
        );
        start_vpclip(&mut state, id, Some(vp_id));
        pick(&mut state, line, p(5.0, 5.0));
        assert!(said(&state, "Select a closed object"));
        assert!(state.command_running());
        assert_eq!(viewports(&state)[0], vp);
        state.cancel_command();
    }

    #[test]
    fn a_new_outline_or_delete_erases_the_old_one() {
        let (mut state, id) = sheet();
        let vp = viewports(&state)[0].clone();
        let vp_id = first_id(&state);
        let round = circle(&mut state, vp.center, 40.0);
        start_vpclip(&mut state, id, Some(vp_id));
        pick(&mut state, round, p(vp.center.x + 40.0, vp.center.y));
        // Clipped already: Delete is offered, and Enter draws a polygon.
        start_vpclip(&mut state, id, Some(vp_id));
        let offered: Vec<String> = state
            .waiting()
            .unwrap()
            .keywords
            .iter()
            .map(|k| k.label.clone())
            .collect();
        assert_eq!(offered, ["Polygonal", "Delete"]);
        state.answer_enter();
        state.settle_command();
        let c = vp.center;
        answer_point(&mut state, p(c.x - 20.0, c.y - 10.0));
        answer_point(&mut state, p(c.x + 20.0, c.y - 10.0));
        answer_point(&mut state, p(c.x, c.y + 20.0));
        keyword(&mut state, "Close");
        let drawn = state.session().document().objects().last().unwrap().id;
        assert_eq!(viewports(&state)[0].clip, Some(drawn));
        assert!(!exists(&state, round));
        state.undo();
        assert!(exists(&state, round) && !exists(&state, drawn));
        assert_eq!(viewports(&state)[0].clip, Some(round));
        // Delete: the circle's box, and the circle erased.
        start_vpclip(&mut state, id, Some(vp_id));
        keyword(&mut state, "Delete");
        let flat = viewports(&state)[0].clone();
        assert_eq!(flat.clip, None);
        assert!((flat.width - 80.0).abs() < 1e-6 && (flat.height - 80.0).abs() < 1e-6);
        assert!(!exists(&state, round));
        assert!(said(&state, "Viewport clipping removed."));
        state.undo();
        assert!(exists(&state, round));
        assert_eq!(viewports(&state)[0].clip, Some(round));
    }

    #[test]
    fn a_viewport_clipped_by_a_drawn_polygon_survives_a_dxf_round_trip() {
        let (mut state, id) = sheet();
        let vp = viewports(&state)[0].clone();
        let vp_id = first_id(&state);
        start_vpclip(&mut state, id, Some(vp_id));
        state.answer_enter();
        state.settle_command();
        let c = vp.center;
        answer_point(&mut state, p(c.x - 30.0, c.y - 20.0));
        answer_point(&mut state, p(c.x + 30.0, c.y - 20.0));
        keyword(&mut state, "Arc");
        answer_point(&mut state, p(c.x + 30.0, c.y + 20.0));
        keyword(&mut state, "Line");
        answer_point(&mut state, p(c.x - 30.0, c.y + 20.0));
        state.answer_enter();
        state.settle_command();
        let doc = state.session().document();
        let clipped = viewports(&state)[0].clone();
        let outline = doc.viewport_outline(id, &clipped).expect("clipped");
        let name = format!("loricad-vpclip-{}.dxf", std::process::id());
        let path = std::env::temp_dir().join(name);
        loricad_files::save(&path, doc).unwrap();
        let loaded = loricad_files::load(&path);
        let _ = std::fs::remove_file(&path);
        let loaded = loaded.unwrap().document;
        let sheet = loaded
            .layouts()
            .iter()
            .find(|l| l.name == sheet_of(&state).name)
            .unwrap();
        let back = loaded.viewports(sheet.id)[0].1;
        let again = loaded
            .viewport_outline(sheet.id, back)
            .expect("still clipped");
        assert_eq!(again.len(), outline.len());
        let model = p(321.0, 123.0);
        let (a, b) = (clipped.model_to_paper(model), back.model_to_paper(model));
        assert!((a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6);
    }

    #[test]
    fn a_click_away_from_any_viewport_is_asked_again() {
        let (mut state, id) = sheet();
        let vp = viewports(&state)[0].clone();
        start_vpclip(&mut state, id, None);
        let far = p(vp.center.x + vp.width, vp.center.y + vp.height);
        answer_point(&mut state, far);
        assert!(said(&state, "There is no viewport there."));
        assert!(state.command_running());
        state.cancel_command();
    }

    #[test]
    fn remove_clipping_asks_for_a_clipped_viewport() {
        let (mut state, id) = sheet();
        let vp = viewports(&state)[0].clone();
        let vp_id = first_id(&state);
        state.start_command("VPCLIP", move |ed| vpclip_delete(ed, id, None));
        state.settle_command();
        assert!(said(&state, "This layout has no clipped viewport."));
        assert!(!state.command_running());
        let round = circle(&mut state, vp.center, 40.0);
        start_vpclip(&mut state, id, Some(vp_id));
        pick(&mut state, round, p(vp.center.x + 40.0, vp.center.y));
        state.start_command("VPCLIP", move |ed| vpclip_delete(ed, id, None));
        state.settle_command();
        answer_point(&mut state, vp.center);
        assert!(!state.command_running());
        assert_eq!(viewports(&state)[0].clip, None);
        assert!(!exists(&state, round));
        assert!(said(&state, "Viewport clipping removed."));
    }

    #[test]
    fn erasing_a_clipped_viewport_s_outline_erases_both() {
        let (mut state, id) = sheet();
        let vp = viewports(&state)[0].clone();
        let vp_id = first_id(&state);
        let round = circle(&mut state, vp.center, 40.0);
        start_vpclip(&mut state, id, Some(vp_id));
        pick(&mut state, round, p(vp.center.x + 40.0, vp.center.y));
        // The outline selected and erased: the viewport goes.
        state.select_ids(vec![round], false);
        (crate::erase::command().run)(&mut state);
        state.settle_command();
        assert!(viewports(&state).is_empty());
        assert!(!exists(&state, round));
        state.undo();
        assert_eq!(viewports(&state)[0].clip, Some(round));
        assert!(exists(&state, round));
        // The outline, picked at ERASE's prompt: the viewport goes too.
        let registry = crate::commands::build_registry();
        registry.execute("modify.erase", &mut state).unwrap();
        state.settle_command();
        state.select_ids(vec![round], false);
        state.answer_enter();
        state.settle_command();
        assert!(!exists(&state, round));
        assert!(viewports(&state).is_empty());
        state.undo();
        assert_eq!(viewports(&state)[0].clip, Some(round));
    }

    #[test]
    fn vpclip_and_mview_work_in_paper_space_only() {
        let mut state = AppState::new();
        let registry = crate::commands::build_registry();
        let ids = [
            "layout.vpclip",
            "layout.vpclip_delete",
            "layout.mview_object",
            "layout.mview",
        ];
        for id in ids {
            registry.execute(id, &mut state).unwrap();
            assert!(!state.command_running());
            assert!(state.message.ends_with("works in a layout's paper space"));
        }
    }
}
