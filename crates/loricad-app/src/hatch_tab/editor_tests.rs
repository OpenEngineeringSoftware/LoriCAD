use loricad_core::hatch::{HatchBoundary, HatchLoop, HatchLoopFlags, HatchPattern, HatchPolyline};
use loricad_core::Point;

use super::*;
use crate::commands::build_registry;
use crate::hatch_cmd::hatch_objects;
use crate::ribbon_def::{ribbon_for, tab_after_hatch, with_hatch_tab, RibbonContext};

fn square(min: f64, max: f64) -> Entity {
    Entity::Rectangle {
        min: Point::new(min, min),
        max: Point::new(max, max),
    }
}

/// Hatches the square from `min` to `max` with `fill`, following it, and
/// leaves nothing selected.
fn hatch_square(state: &mut AppState, min: f64, max: f64, fill: &str) -> EntityId {
    state.add_entity(square(min, max));
    let boundary = state.session().document().objects().last().unwrap().id;
    let before = state.defaults().hatch.get();
    let choice = Memory::choice_named(fill).expect("a fill");
    state.defaults().hatch.change(|m| m.set_fill(choice));
    state.select_ids([boundary], false);
    state.start_command("Hatch", hatch_objects);
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    state.click_select(None, false);
    state.defaults().hatch.change(|m| *m = before);
    let found = state.session().document().objects().iter();
    found
        .filter(|o| matches!(o.entity, Entity::Hatch(_)))
        .map(|o| o.id)
        .max()
        .expect("a hatch")
}

/// Two hatched squares, both hatches selected.
fn two(first: &str, second: &str) -> (AppState, [EntityId; 2]) {
    let mut state = AppState::new();
    let ids = [
        hatch_square(&mut state, 0.0, 10.0, first),
        hatch_square(&mut state, 20.0, 30.0, second),
    ];
    state.select_ids(ids, false);
    (state, ids)
}

/// A hatched square, its hatch selected.
fn one(fill: &str) -> (AppState, EntityId) {
    let mut state = AppState::new();
    let id = hatch_square(&mut state, 0.0, 10.0, fill);
    state.select_ids([id], false);
    (state, id)
}

fn hatch(state: &AppState, id: EntityId) -> HatchEntity {
    match state.session().document().get(id) {
        Some(Entity::Hatch(h)) => (**h).clone(),
        _ => panic!("a hatch"),
    }
}

fn pattern(state: &AppState, id: EntityId) -> HatchPattern {
    match hatch(state, id).fill {
        HatchFill::Pattern(p) => p,
        _ => panic!("a pattern"),
    }
}

fn area(state: &AppState, id: EntityId) -> f64 {
    hatch(state, id).area(1e-6).expect("an area")
}

#[test]
fn the_tab_is_wanted_while_hatches_and_nothing_else_are_selected() {
    let (mut state, ids) = two("ANSI31", "SOLID");
    assert_eq!(state.hatch_tab_wanted(None), Some(HatchTab::Editor));
    state.select_all();
    assert_eq!(state.hatch_tab_wanted(None), None, "squares too");
    state.click_select(None, false);
    assert_eq!(state.hatch_tab_wanted(None), None);
    assert!(state.hatch_shown().is_none());
    state.select_ids(ids, false);
    state.home = true;
    assert_eq!(state.hatch_tab_wanted(None), None, "the Home page");
}

#[test]
fn the_tab_stays_as_it_is_while_a_command_runs() {
    let (mut state, id) = one("ANSI31");
    state.hatch_tab(HatchTabEdit::Origin);
    state.settle_command();
    assert!(state.command_running());
    let editor = Some(HatchTab::Editor);
    assert_eq!(state.hatch_tab_wanted(editor), editor);
    assert_eq!(state.hatch_tab_wanted(None), None);
    assert!(!state.hatch_tab_ready());
    state.hatch_tab(HatchTabEdit::Scale(9.0));
    state.settle_command();
    assert!(state.command_running(), "greyed: nothing happens");
    assert_eq!(pattern(&state, id).scale_or_spacing, 1.0);
}

#[test]
fn a_change_is_made_at_once_on_every_hatch_in_one_undo_step() {
    let (mut state, ids) = two("ANSI31", "ANSI37");
    let remembered = state.defaults().hatch.get();
    state.hatch_tab(HatchTabEdit::Scale(3.0));
    for (id, name) in ids.into_iter().zip(["ANSI31", "ANSI37"]) {
        assert_eq!(pattern(&state, id).scale_or_spacing, 3.0);
        assert_eq!(pattern(&state, id).name, name, "still its own");
        assert!(hatch(&state, id).associative);
    }
    assert_eq!(state.selection().len(), 2, "still selected");
    assert_eq!(state.defaults().hatch.get(), remembered);
    state.undo();
    for id in ids {
        assert_eq!(pattern(&state, id).scale_or_spacing, 1.0);
    }
}

#[test]
fn the_other_settings_reach_the_hatch() {
    let (mut state, id) = one("ANSI31");
    state.hatch_tab(HatchTabEdit::Angle(30f64.to_radians()));
    state.hatch_tab(HatchTabEdit::Style(HatchStyle::Ignore));
    assert!((pattern(&state, id).angle - 30f64.to_radians()).abs() < 1e-12);
    assert_eq!(hatch(&state, id).style, HatchStyle::Ignore);
    state.hatch_tab(HatchTabEdit::Pattern("USER".into()));
    state.hatch_tab(HatchTabEdit::Spacing(2.5));
    state.hatch_tab(HatchTabEdit::Double(true));
    let p = pattern(&state, id);
    assert_eq!((p.scale_or_spacing, p.double), (2.5, true));
    assert!((p.angle - 30f64.to_radians()).abs() < 1e-12, "kept");
    let shown = state.hatch_shown().unwrap();
    assert_eq!(shown.memory.fill, FillChoice::UserDefined);
    assert_eq!(shown.memory.spacing, 2.5);
}

#[test]
fn a_pattern_picked_keeps_the_scale_angle_and_origin() {
    let (mut state, id) = one("ANSI31");
    state.hatch_tab(HatchTabEdit::Scale(2.0));
    state.hatch_tab(HatchTabEdit::Angle(1.0));
    state.hatch_tab(HatchTabEdit::Origin);
    state.settle_command();
    state.answer_point(Point::new(1.0, 2.0));
    state.settle_command();
    assert!(!state.command_running());
    assert_eq!(state.selection().len(), 1);
    state.hatch_tab(HatchTabEdit::Pattern("ANSI37".into()));
    let p = pattern(&state, id);
    assert_eq!((p.name.as_str(), p.scale_or_spacing), ("ANSI37", 2.0));
    assert!((p.angle - 1.0).abs() < 1e-12);
    assert_eq!(p.origin, Point::new(1.0, 2.0));
    state.hatch_tab(HatchTabEdit::Pattern("SOLID".into()));
    assert_eq!(hatch(&state, id).fill, HatchFill::Solid);
    assert!(!state.hatch_origin_applies());
}

#[test]
fn the_settings_hatches_do_not_share_are_not_shown() {
    let (mut state, ids) = two("ANSI31", "ANSI37");
    let shown = state.hatch_shown().unwrap();
    assert!(shown.fill_varies && !shown.mixed);
    assert_eq!(shown.memory.scale, 1.0);
    state.click_select(None, false);
    state.select_ids([ids[0]], false);
    state.hatch_tab(HatchTabEdit::Scale(3.0));
    state.hatch_tab(HatchTabEdit::Style(HatchStyle::Outer));
    state.select_ids([ids[1]], false);
    let shown = state.hatch_shown().unwrap();
    assert!(shown.memory.scale.is_nan());
    assert_eq!(shown.memory.angle, 0.0);
    assert_eq!(shown.style, None);
    // A pattern beside a solid fill: no field is of use to both.
    state.click_select(None, false);
    state.select_ids([ids[1]], false);
    state.hatch_tab(HatchTabEdit::Pattern("SOLID".into()));
    state.select_ids([ids[0]], false);
    assert!(state.hatch_shown().unwrap().mixed);
}

#[test]
fn a_pattern_no_catalogue_has_keeps_its_lines() {
    let (mut state, id) = one("ANSI31");
    let mut own = hatch(&state, id);
    if let HatchFill::Pattern(p) = &mut own.fill {
        p.name = "FROM_A_FILE".to_owned();
    }
    let lines = pattern(&state, id).lines.len();
    state.perform(ModifyEntities::new(
        "Name".to_owned(),
        vec![(id, Entity::Hatch(Box::new(own)))],
    ));
    state.hatch_tab(HatchTabEdit::Scale(2.0));
    let p = pattern(&state, id);
    assert_eq!((p.name.as_str(), p.scale_or_spacing), ("FROM_A_FILE", 2.0));
    assert_eq!(p.lines.len(), lines);
}

#[test]
fn only_the_colour_changed_changes_in_each_gradient() {
    let (mut state, ids) = two("GR_LINEAR", "GR_SPHER");
    let colors = |state: &AppState, id| match hatch(state, id).fill {
        HatchFill::Gradient(g) => (g.name, g.colors[0].1, g.colors[1].1),
        _ => panic!("a gradient"),
    };
    let set = |state: &mut AppState, i: usize, rgb: [u8; 3]| {
        let g = state.hatch_shown().unwrap().memory.gradient;
        let mut colors = g.colors;
        colors[i] = rgb;
        state.hatch_tab(HatchTabEdit::Colors {
            one: g.one_color,
            colors,
            tint: g.tint,
        });
    };
    let (red, green) = ([255, 0, 0], [0, 128, 0]);
    state.select_ids([ids[0]], true);
    set(&mut state, 1, green);
    state.select_ids([ids[0]], false);
    set(&mut state, 0, red);
    let yellow = [255, 255, 0];
    assert_eq!(colors(&state, ids[0]), ("LINEAR".into(), red, yellow));
    assert_eq!(colors(&state, ids[1]), ("SPHERICAL".into(), red, green));
}

#[test]
fn a_hatch_taken_off_its_boundary_cannot_be_put_back_on_it() {
    let (mut state, id) = one("ANSI31");
    assert!(state.hatch_shown().unwrap().associable);
    state.hatch_tab(HatchTabEdit::Associative(false));
    assert!(!hatch(&state, id).associative);
    let shown = state.hatch_shown().unwrap();
    assert!(!shown.associable && !shown.memory.associative);
    state.hatch_tab(HatchTabEdit::Associative(true));
    assert!(!hatch(&state, id).associative);
}

#[test]
fn areas_are_added_by_points_and_by_objects() {
    let (mut state, id) = one("ANSI31");
    state.add_entity(square(20.0, 30.0));
    state.add_entity(square(40.0, 50.0));
    let third = state.session().document().objects().last().unwrap().id;
    assert!(state.hatch_areas_ready());
    state.hatch_tab(HatchTabEdit::PickPoints);
    state.settle_command();
    assert_eq!(state.hatch_stage(), Stage::Picking);
    assert!(state.hatch_areas_ready() && !state.hatch_tab_ready());
    // Inside the hatch already: said, and not taken.
    state.answer_point(Point::new(5.0, 5.0));
    state.settle_command();
    state.answer_point(Point::new(25.0, 25.0));
    state.settle_command();
    state.hatch_tab(HatchTabEdit::SelectObjects);
    state.settle_command();
    assert_eq!(state.hatch_stage(), Stage::Selecting);
    state.answer_object(Point::new(40.0, 45.0), Some(third), false);
    state.settle_command();
    state.hatch_tab(HatchTabEdit::Close);
    state.settle_command();
    assert!(!state.command_running());
    assert!((area(&state, id) - 300.0).abs() < 1e-3);
    assert!(hatch(&state, id).associative, "follows the new squares too");
    state.undo();
    assert!((area(&state, id) - 100.0).abs() < 1e-3, "one undo step");
}

#[test]
fn nothing_added_changes_nothing() {
    let (mut state, id) = one("ANSI31");
    let (before, step) = (hatch(&state, id), state.session().history().undo_name());
    state.hatch_tab(HatchTabEdit::PickPoints);
    state.settle_command();
    state.hatch_tab(HatchTabEdit::Close);
    state.settle_command();
    assert_eq!(hatch(&state, id), before);
    let after = state.session().history().undo_name();
    assert_eq!(after, step);
}

#[test]
fn a_point_in_an_island_fills_it_even_when_the_hatch_names_no_objects() {
    let mut state = AppState::new();
    state.add_entity(square(0.0, 10.0));
    state.add_entity(square(4.0, 6.0));
    let edge = |min: f64, max: f64| HatchLoop {
        flags: HatchLoopFlags::default(),
        boundary: HatchBoundary::Polyline(HatchPolyline {
            vertices: vec![
                Point::new(min, min),
                Point::new(max, min),
                Point::new(max, max),
                Point::new(min, max),
            ],
            bulges: Vec::new(),
            closed: true,
        }),
        sources: Vec::new(),
    };
    // As a file gives it.
    let loops = vec![edge(0.0, 10.0), edge(4.0, 6.0)];
    let read = HatchEntity::new(loops, HatchFill::Solid);
    state.add_entity(Entity::Hatch(Box::new(read)));
    let id = state.session().document().objects().last().unwrap().id;
    state.select_ids([id], false);
    assert!((area(&state, id) - 96.0).abs() < 1e-3);
    state.hatch_tab(HatchTabEdit::PickPoints);
    state.settle_command();
    state.answer_point(Point::new(5.0, 5.0));
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    assert!((area(&state, id) - 100.0).abs() < 1e-3);
    assert!(!hatch(&state, id).associative);
}

#[test]
fn areas_are_added_to_one_hatch_only_and_finish_deselects() {
    let (mut state, _) = two("ANSI31", "ANSI31");
    assert!(!state.hatch_areas_ready());
    state.hatch_tab(HatchTabEdit::PickPoints);
    assert!(!state.command_running());
    state.hatch_tab(HatchTabEdit::Close);
    assert!(state.selection().is_empty());
}

#[test]
fn the_buttons_work_on_the_selected_hatch_and_enter_does_not_repeat_them() {
    let registry = build_registry();
    let (mut state, _) = one("ANSI31");
    for id in ["hatch.pick_points", "hatch.select", "hatch.set_origin"] {
        assert!(registry.is_enabled(id, &state), "{id}");
    }
    state.cmdline.note_run("draw.line", "Line", false);
    registry.execute("hatch.finish", &mut state).unwrap();
    state.cmdline.note_run("hatch.finish", "Finish", false);
    assert!(state.selection().is_empty());
    assert_eq!(state.cmdline.last_command, Some("draw.line"));
    assert!(!registry.is_enabled("hatch.finish", &state));
}

#[test]
fn hatch_started_from_the_editor_gives_back_the_tab_under_both() {
    let normal = ribbon_for(RibbonContext::Normal);
    let ribbon = |tab| with_hatch_tab(ribbon_for(RibbonContext::Normal), tab);
    let (editor, creation) = (ribbon(HatchTab::Editor), ribbon(HatchTab::Creation));
    let last = normal.tabs.len();
    let mut before = None;
    assert_eq!(tab_after_hatch(3, 3, &normal, &editor, &mut before), last);
    assert_eq!(
        tab_after_hatch(last, 0, &editor, &creation, &mut before),
        last
    );
    assert_eq!(tab_after_hatch(last, 0, &creation, &normal, &mut before), 3);
    // HATCH clicked on Home while the editor was there: back to Home.
    tab_after_hatch(3, 3, &normal, &editor, &mut before);
    assert_eq!(tab_after_hatch(0, 0, &editor, &creation, &mut before), last);
    assert_eq!(tab_after_hatch(last, 5, &creation, &normal, &mut before), 0);
}

#[test]
fn a_hatch_of_two_areas_is_taken_apart_in_its_place() {
    let mut state = AppState::new();
    state.add_entity(square(0.0, 10.0));
    state.add_entity(square(20.0, 30.0));
    state.select_all();
    state.start_command("Hatch", hatch_objects);
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    state.click_select(None, false);
    let id = state.session().document().objects()[0].id;
    state.select_ids([id], false);
    assert!((area(&state, id) - 200.0).abs() < 1e-6);
    let registry = build_registry();
    registry.execute("hatch.separate", &mut state).unwrap();
    state.settle_command();
    assert!(!state.command_running());
    let picked: Vec<EntityId> = state.selection().iter().copied().collect();
    assert_eq!(picked.len(), 2, "both selected");
    let objects = state.session().document().objects();
    for at in 0..2 {
        assert!(picked.contains(&objects[at].id), "behind the squares");
        assert_eq!(objects[at].attrs, objects[0].attrs);
    }
    for id in picked {
        assert!((area(&state, id) - 100.0).abs() < 1e-6);
        assert!(hatch(&state, id).associative);
    }
    assert!(!registry.is_enabled("hatch.separate", &state));
    state.undo();
    assert!((area(&state, id) - 200.0).abs() < 1e-6, "one undo step");
    assert_eq!(state.session().document().objects().len(), 3);
}
