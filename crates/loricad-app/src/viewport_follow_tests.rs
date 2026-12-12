//! A clipped viewport and its outline are one window to the user: the
//! outline is what is picked, MOVE, COPY, STRETCH and a grip's Move take the view
//! along, and reshaping the outline reframes the viewport with the drawing
//! staying on the sheet (`viewport_frames.rs`, `loricad_commands`'
//! `viewport_outlines`).

use loricad_canvas::Space;
use loricad_core::{Entity, EntityId, LayoutId, Point, Viewport, ViewportId};

use crate::modify::{copy_objects, move_objects};
use crate::properties::Field;
use crate::state::AppState;
use crate::stretch::stretch_objects;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

fn viewports(state: &AppState, layout: LayoutId) -> Vec<Viewport> {
    let document = state.session().document();
    (document.viewports(layout).into_iter())
        .map(|(_, v)| v.clone())
        .collect()
}

/// Record `vp` as the sheet's first viewport, one undo step.
fn replace_first(state: &mut AppState, layout: LayoutId, vp: Viewport) {
    let id = state.session().document().viewports(layout)[0].0;
    let entity = Entity::Viewport(Box::new(vp));
    state.perform(loricad_commands::ModifyEntities::new(
        "Change",
        vec![(id, entity)],
    ));
}

fn entity(state: &AppState, id: EntityId) -> Entity {
    state.session().document().get(id).unwrap().clone()
}

/// A layout entered, its one viewport clipped by `outline` drawn on the
/// sheet round the viewport's middle (as VPCLIP leaves it: the window is
/// the outline's box).
fn clipped_by(outline: impl FnOnce(Point) -> Entity) -> (AppState, LayoutId, ViewportId, EntityId) {
    let mut state = AppState::new();
    state.add_entity(Entity::Line {
        start: p(0.0, 0.0),
        end: p(10000.0, 5000.0),
    });
    state.new_layout();
    let Space::Paper(layout) = state.space() else {
        panic!("a new layout is entered");
    };
    let vp = viewports(&state, layout)[0].clone();
    state.add_entity(outline(vp.center));
    let document = state.session().document();
    let viewport = document.viewports(layout)[0].0;
    let id = *document.objects_of_layout(layout).last().unwrap();
    let clipped = (document.clipped_viewport(layout, Some(viewport), &vp, id)).unwrap();
    replace_first(&mut state, layout, clipped);
    (state, layout, viewport, id)
}

fn round(center: Point) -> Entity {
    Entity::Circle {
        center,
        radius: 30.0,
    }
}

/// A 60 × 40 square polyline centred on `center`.
fn square(center: Point) -> Entity {
    let (x, y) = (center.x, center.y);
    Entity::Polyline {
        points: vec![
            p(x - 30.0, y - 20.0),
            p(x + 30.0, y - 20.0),
            p(x + 30.0, y + 20.0),
            p(x - 30.0, y + 20.0),
        ],
        closed: true,
        bulges: Vec::new(),
        widths: Vec::new(),
    }
}

fn run(
    state: &mut AppState,
    command: fn(&mut loricad_commands::Editor) -> Result<(), loricad_commands::Cancelled>,
    points: &[Point],
) {
    state.start_command("Edit", command);
    state.settle_command();
    for at in points {
        state.answer_point(*at);
        state.settle_command();
    }
}

/// Where the model point `model` lies on the sheet through `vp`.
fn seen(vp: &Viewport) -> Point {
    vp.model_to_paper(p(2500.0, 1000.0))
}

#[test]
fn clicking_the_outline_picks_the_viewport_and_shift_drops_both() {
    let (mut state, _, id, outline) = clipped_by(round);
    state.click_select(Some(outline), false);
    assert_eq!(state.target_viewport().map(|(_, v)| v), Some(id));
    state.click_select(Some(outline), true);
    assert!(state.selection().is_empty());
    assert_eq!(state.target_viewport(), None);
}

#[test]
fn move_by_the_outline_takes_the_viewport_and_its_view_in_one_undo_step() {
    let (mut state, layout, _, outline) = clipped_by(round);
    let before = viewports(&state, layout)[0].clone();
    let circle = entity(&state, outline);
    state.click_select(Some(outline), false);
    run(&mut state, move_objects, &[p(0.0, 0.0), p(20.0, -5.0)]);
    let after = viewports(&state, layout)[0].clone();
    assert!(close(after.center, before.center.translated(20.0, -5.0)));
    assert!(close(seen(&after), seen(&before).translated(20.0, -5.0)));
    assert_eq!(after.clip, Some(outline));
    assert_eq!(entity(&state, outline), circle.translated(20.0, -5.0));
    state.undo();
    assert_eq!(viewports(&state, layout)[0], before);
    assert_eq!(entity(&state, outline), circle);
}

#[test]
fn copy_makes_a_clipped_viewport_with_its_own_outline() {
    let (mut state, layout, _, outline) = clipped_by(round);
    let before = viewports(&state, layout)[0].clone();
    let circle = entity(&state, outline);
    state.click_select(Some(outline), false);
    run(&mut state, copy_objects, &[p(0.0, 0.0), p(100.0, 0.0)]);
    state.cancel_command();
    let all = viewports(&state, layout);
    assert_eq!(all.len(), 2);
    assert_eq!(all[0], before);
    let copy = &all[1];
    let copied = copy.clip.expect("the copy is clipped");
    assert_ne!(copied, outline);
    assert_eq!(entity(&state, copied), circle.translated(100.0, 0.0));
    assert!(close(seen(copy), seen(&before).translated(100.0, 0.0)));
    assert_eq!(
        state.session().document().objects_of_layout(layout).len(),
        4,
        "two viewports and their outlines"
    );
    state.undo();
    assert_eq!(viewports(&state, layout).len(), 1);
    assert_eq!(
        state.session().document().objects_of_layout(layout).len(),
        2
    );
}

#[test]
fn erasing_the_picked_outline_erases_the_window() {
    let (mut state, layout, _, outline) = clipped_by(round);
    state.click_select(Some(outline), false);
    (crate::erase::command().run)(&mut state);
    state.settle_command();
    assert!(viewports(&state, layout).is_empty());
    assert!(state.session().document().get(outline).is_none());
    state.undo();
    assert_eq!(viewports(&state, layout)[0].clip, Some(outline));
}

#[test]
fn stretch_moves_a_window_caught_whole_and_reshapes_one_caught_in_part() {
    let (mut state, layout, _, outline) = clipped_by(square);
    let before = viewports(&state, layout)[0].clone();
    let c = before.center;
    // Whole: the view goes with it.
    let (a, b) = (c.translated(-40.0, -30.0), c.translated(40.0, 30.0));
    run(
        &mut state,
        stretch_objects,
        &[a, b, c, c.translated(5.0, 0.0)],
    );
    let moved = viewports(&state, layout)[0].clone();
    assert!(close(seen(&moved), seen(&before).translated(5.0, 0.0)));
    state.undo();
    // The right side only: wider, the drawing staying on the sheet.
    let (a, b) = (c.translated(10.0, -30.0), c.translated(40.0, 30.0));
    run(
        &mut state,
        stretch_objects,
        &[a, b, c, c.translated(10.0, 0.0)],
    );
    let wider = viewports(&state, layout)[0].clone();
    assert!((wider.width - 70.0).abs() < 1e-9, "{}", wider.width);
    assert!(close(seen(&wider), seen(&before)));
    assert!(matches!(entity(&state, outline), Entity::Polyline { .. }));
}

#[test]
fn properties_show_the_viewport_whose_shape_its_outline_gives() {
    let (mut state, layout, _, outline) = clipped_by(round);
    let before = viewports(&state, layout)[0].clone();
    let circle = entity(&state, outline);
    state.click_select(Some(outline), false);
    // The circle's radius is not a row of the viewport, and its size is
    // read only: neither changes anything.
    state.set_property(Field::Radius, "Radius", 50.0, None);
    state.set_property(Field::Width, "Width", 100.0, None);
    assert_eq!(viewports(&state, layout)[0], before);
    assert_eq!(entity(&state, outline), circle);
}

#[test]
fn a_locked_window_still_moves_with_its_view() {
    let (mut state, layout, _, outline) = clipped_by(round);
    let locked = Viewport {
        locked: true,
        ..viewports(&state, layout)[0].clone()
    };
    replace_first(&mut state, layout, locked);
    let before = viewports(&state, layout)[0].clone();
    state.click_select(Some(outline), false);
    run(&mut state, move_objects, &[p(0.0, 0.0), p(0.0, 15.0)]);
    let after = viewports(&state, layout)[0].clone();
    assert!(after.locked);
    assert!(close(seen(&after), seen(&before).translated(0.0, 15.0)));
}

#[test]
fn a_grip_s_move_mode_takes_the_view_along_and_stretch_mode_reshapes() {
    let (mut state, layout, _, outline) = clipped_by(square);
    let before = viewports(&state, layout)[0].clone();
    let corner = before.center.translated(-30.0, -20.0);
    let grip = vec![loricad_canvas::GripHit {
        id: outline,
        index: 0,
    }];
    state.click_select(Some(outline), false);
    state.start_grip_edit(grip.clone());
    state.settle_command();
    // Enter: from Stretch to Move.
    state.cmd_submit("");
    state.settle_command();
    state.answer_point(corner.translated(12.0, 0.0));
    state.settle_command();
    let moved = viewports(&state, layout)[0].clone();
    assert!(close(seen(&moved), seen(&before).translated(12.0, 0.0)));
    assert_eq!(
        state.session().document().objects_of_layout(layout).len(),
        2,
        "the viewport and its outline"
    );
    state.undo();
    // Stretch: the corner goes, the drawing stays.
    state.click_select(Some(outline), false);
    state.start_grip_edit(grip);
    state.settle_command();
    state.answer_point(corner.translated(-10.0, 0.0));
    state.settle_command();
    let wider = viewports(&state, layout)[0].clone();
    assert!((wider.width - 70.0).abs() < 1e-9, "{}", wider.width);
    assert!(close(seen(&wider), seen(&before)));
}

#[test]
fn a_clipped_viewport_s_properties_are_reached_through_its_outline() {
    let (mut state, layout, id, outline) = clipped_by(round);
    state.click_select(Some(outline), false);
    state.set_property(Field::ViewScale, "Scale", 0.01, None);
    assert_eq!(viewports(&state, layout)[0].scale, 0.01);
    let layer = state.new_layer();
    state.set_attrs(&crate::layers::AttrEdit::Layer(layer), None);
    let document = state.session().document();
    assert_eq!(document.object(id).unwrap().attrs.layer, layer);
    assert_eq!(
        document.object(outline).unwrap().attrs.layer,
        layer,
        "the outline follows"
    );
    state.undo();
    let document = state.session().document();
    assert_ne!(
        document.object(outline).unwrap().attrs.layer,
        layer,
        "one undo step"
    );
}

#[test]
fn dragging_the_circle_outline_by_its_centre_takes_the_view_along() {
    let (mut state, layout, _, outline) = clipped_by(round);
    let before = viewports(&state, layout)[0].clone();
    let circle = entity(&state, outline);
    let grip = vec![loricad_canvas::GripHit {
        id: outline,
        index: 0,
    }];
    state.click_select(Some(outline), false);
    state.start_grip_edit(grip);
    state.settle_command();
    // Stretch mode: the centre grip moves the whole circle.
    state.answer_point(before.center.translated(25.0, -10.0));
    state.settle_command();
    let after = viewports(&state, layout)[0].clone();
    assert!(close(after.center, before.center.translated(25.0, -10.0)));
    assert!(
        close(seen(&after), seen(&before).translated(25.0, -10.0)),
        "the view follows"
    );
    assert_eq!(entity(&state, outline), circle.translated(25.0, -10.0));
    state.undo();
    assert_eq!(viewports(&state, layout)[0], before);
}
