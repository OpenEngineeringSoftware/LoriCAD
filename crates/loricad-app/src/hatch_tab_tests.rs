use loricad_core::hatch::{HatchFill, HatchStyle};
use loricad_core::{Entity, Point};

use super::*;
use crate::hatch_cmd::hatch_objects;
use crate::ribbon_def::{
    hatch_tab, ribbon_for, tab_after_hatch, with_hatch_tab, HatchTab, RibbonContext,
};

fn square(min: f64, max: f64) -> Entity {
    Entity::Rectangle {
        min: Point::new(min, min),
        max: Point::new(max, max),
    }
}

/// HATCH started on a selected square: its area is chosen, the hatch shown.
fn previewing() -> AppState {
    let mut state = AppState::new();
    state.add_entity(square(0.0, 10.0));
    state.select_all();
    state.start_command(HATCH, hatch_objects);
    state.settle_command();
    assert_eq!(state.hatch_stage(), Stage::Picking);
    state
}

/// HATCH started with nothing selected: it waits for a point.
fn picking() -> AppState {
    let mut state = AppState::new();
    state.add_entity(square(0.0, 10.0));
    state.start_command(HATCH, hatch_objects);
    state.settle_command();
    assert_eq!(state.hatch_stage(), Stage::Picking);
    state
}

/// Make `edit` and let HATCH take every answer, as frames would.
fn make(state: &mut AppState, edit: HatchTabEdit) {
    state.hatch_tab(edit);
    for _ in 0..20 {
        state.settle_command();
        state.feed_hatch_steps();
        if state.cmdline.hatch_steps.0.is_empty() && state.cmdline.hatch_steps.1.is_none() {
            break;
        }
    }
    state.settle_command();
    assert!(
        state.cmdline.hatch_steps.0.is_empty(),
        "every answer was given"
    );
}

fn the_hatch(state: &AppState) -> loricad_core::HatchEntity {
    let objects = state.session().document().objects();
    objects
        .iter()
        .find_map(|o| match &o.entity {
            Entity::Hatch(h) => Some((**h).clone()),
            _ => None,
        })
        .expect("a hatch")
}

#[test]
fn the_settings_made_in_the_tab_reach_the_hatch() {
    let mut state = previewing();
    make(&mut state, HatchTabEdit::Pattern("ANSI37".into()));
    make(&mut state, HatchTabEdit::Scale(4.0));
    make(&mut state, HatchTabEdit::Angle(90f64.to_radians()));
    make(&mut state, HatchTabEdit::Style(HatchStyle::Ignore));
    make(&mut state, HatchTabEdit::Associative(false));
    assert_eq!(state.hatch_stage(), Stage::Picking, "still showing it");
    let m = state.defaults().hatch.get();
    assert_eq!(
        m.fill,
        crate::hatch_memory::FillChoice::Named("ANSI37".into())
    );
    assert_eq!(m.scale, 4.0);
    assert_eq!(m.angle, 90f64.to_radians(), "exactly, as a number");
    make(&mut state, HatchTabEdit::Close);
    assert!(!state.hatching());
    let h = the_hatch(&state);
    assert_eq!(h.style, HatchStyle::Ignore);
    assert!(!h.associative);
    let HatchFill::Pattern(p) = &h.fill else {
        panic!("a pattern");
    };
    assert_eq!(p.name, "ANSI37");
    assert_eq!(p.scale_or_spacing, 4.0);
}

#[test]
fn changes_made_quickly_end_on_the_last_one() {
    let mut state = previewing();
    // As a turn of the wheel: each change before the last is taken.
    for scale in [2.0, 3.0, 4.0, 5.0] {
        state.hatch_tab(HatchTabEdit::Scale(scale));
    }
    assert!(state.hatch_tab_ready(), "not greyed while it takes them");
    make(&mut state, HatchTabEdit::Angle(0.0));
    assert_eq!(state.defaults().hatch.get().scale, 5.0);
}

#[test]
fn user_defined_lines_take_a_spacing_and_double() {
    let mut state = previewing();
    make(&mut state, HatchTabEdit::Pattern("USER".into()));
    make(&mut state, HatchTabEdit::Spacing(2.5));
    make(&mut state, HatchTabEdit::Double(true));
    make(&mut state, HatchTabEdit::Close);
    let HatchFill::Pattern(p) = the_hatch(&state).fill else {
        panic!("a pattern");
    };
    assert_eq!(p.scale_or_spacing, 2.5);
    assert!(p.double);
}

#[test]
fn a_gradient_takes_its_colours_angle_and_centring_from_the_tab() {
    let mut state = previewing();
    make(&mut state, HatchTabEdit::Pattern("GR_SPHER".into()));
    assert!(!state.hatch_origin_applies(), "a gradient has no origin");
    let (red, green) = ([255, 0, 0], [0, 128, 0]);
    let two = HatchTabEdit::Colors {
        one: false,
        colors: [red, green],
        tint: 1.0,
    };
    make(&mut state, two);
    make(&mut state, HatchTabEdit::Angle(30f64.to_radians()));
    make(&mut state, HatchTabEdit::Centered(false));
    let m = state.defaults().hatch.get();
    assert_eq!(m.gradient.angle, 30f64.to_radians());
    assert_eq!(m.angle, 0.0, "the patterns' angle is left alone");
    make(&mut state, HatchTabEdit::Close);
    let HatchFill::Gradient(g) = the_hatch(&state).fill else {
        panic!("a gradient");
    };
    assert_eq!(g.name, "SPHERICAL");
    assert_eq!(g.colors, vec![(0.0, red), (1.0, green)]);
    assert!((g.angle - 30f64.to_radians()).abs() < 1e-12);
    assert_eq!(g.shift, 1.0);

    // One colour and a tint.
    let mut state = previewing();
    make(&mut state, HatchTabEdit::Pattern("GR_LINEAR".into()));
    let one = HatchTabEdit::Colors {
        one: true,
        colors: [red, green],
        tint: 0.25,
    };
    make(&mut state, one);
    make(&mut state, HatchTabEdit::Close);
    let HatchFill::Gradient(g) = the_hatch(&state).fill else {
        panic!("a gradient");
    };
    assert!(g.one_color);
    assert_eq!(g.tint, 0.25);
    let last = loricad_core::hatch::tinted(red, 0.25);
    assert_eq!(g.colors, vec![(0.0, red), (1.0, last)]);
}

#[test]
fn a_solid_fill_has_no_origin_to_set() {
    let mut state = previewing();
    assert!(state.hatch_origin_applies());
    make(&mut state, HatchTabEdit::Pattern("SOLID".into()));
    assert!(!state.hatch_origin_applies());
    make(&mut state, HatchTabEdit::Close);
    assert_eq!(the_hatch(&state).fill, HatchFill::Solid);
}

#[test]
fn while_hatch_asks_something_else_the_tab_waits() {
    let mut state = previewing();
    make(&mut state, HatchTabEdit::Origin);
    assert_eq!(state.hatch_stage(), Stage::Other, "asking for the origin");
    assert!(!state.hatch_tab_ready());
    let before = state.defaults().hatch.get().scale;
    state.hatch_tab(HatchTabEdit::Scale(7.0));
    assert!(state.cmdline.hatch_steps.0.is_empty(), "nothing queued");
    state.settle_command();
    assert_eq!(state.defaults().hatch.get().scale, before);
    // The origin, then back at the points.
    state.answer_point(Point::new(1.0, 2.0));
    state.settle_command();
    assert_eq!(state.hatch_stage(), Stage::Picking);
}

#[test]
fn an_answer_for_a_prompt_that_is_no_longer_there_is_dropped() {
    let mut state = previewing();
    state
        .cmdline
        .hatch_steps
        .0
        .push_back(Step::Value(SCALE, Reply::Number(3.0)));
    state.feed_hatch_steps();
    assert!(state.cmdline.hatch_steps.0.is_empty());
    assert_eq!(state.hatch_stage(), Stage::Picking);
    assert_ne!(state.defaults().hatch.get().scale, 3.0);
}

#[test]
fn the_boundary_buttons_move_between_picking_and_selecting() {
    let mut state = previewing();
    make(&mut state, HatchTabEdit::PickPoints);
    assert_eq!(state.hatch_stage(), Stage::Picking);
    make(&mut state, HatchTabEdit::SelectObjects);
    assert_eq!(state.hatch_stage(), Stage::Selecting);
    assert!(state.hatch_tab_ready(), "the settings still apply");
    make(&mut state, HatchTabEdit::PickPoints);
    assert_eq!(state.hatch_stage(), Stage::Picking);
    make(&mut state, HatchTabEdit::SelectObjects);
    // Finish while selecting: the hatch of the areas chosen.
    make(&mut state, HatchTabEdit::Close);
    assert!(!state.hatching());
    the_hatch(&state);
}

#[test]
fn finish_with_no_boundary_ends_hatch_with_nothing_made() {
    let mut state = picking();
    make(&mut state, HatchTabEdit::Close);
    assert!(!state.hatching());
    assert_eq!(state.session().document().objects().len(), 1);
}

#[test]
fn the_tab_opens_on_itself_and_gives_back_the_tab_it_covered() {
    let normal = ribbon_for(RibbonContext::Normal);
    let hatching = with_hatch_tab(ribbon_for(RibbonContext::Normal), HatchTab::Creation);
    assert_eq!(hatch_tab(&hatching), Some(HatchTab::Creation));
    assert_eq!(hatch_tab(&normal), None);
    assert_eq!(
        hatching.tabs.last().map(|t| t.title),
        Some("Hatch Creation")
    );
    assert_eq!(RibbonContext::shown(&hatching), RibbonContext::Normal);
    let mut before = None;
    let on = tab_after_hatch(4, 4, &normal, &hatching, &mut before);
    assert_eq!(on, hatching.tabs.len() - 1);
    assert_eq!(before, Some(normal.tabs[4].title));
    assert_eq!(tab_after_hatch(on, 0, &hatching, &normal, &mut before), 4);
    assert_eq!(before, None);
    // Moved to another tab meanwhile: that one stays.
    tab_after_hatch(4, 4, &normal, &hatching, &mut before);
    assert_eq!(tab_after_hatch(2, 2, &hatching, &normal, &mut before), 2);
    // In the Block Editor, its tab is still there under the hatch tab.
    let block = ribbon_for(RibbonContext::BlockEditor);
    let editing = with_hatch_tab(block, HatchTab::Creation);
    assert_eq!(RibbonContext::shown(&editing), RibbonContext::BlockEditor);
}

#[test]
fn the_tab_is_wanted_while_hatch_runs() {
    let mut state = picking();
    assert!(state.hatching());
    state.cancel();
    assert!(!state.hatching());
}

/// The hatches of the drawing, with their places in the drawing order.
fn hatches(state: &AppState) -> Vec<(usize, loricad_core::HatchEntity)> {
    let objects = state.session().document().objects().iter().enumerate();
    objects
        .filter_map(|(at, o)| match &o.entity {
            Entity::Hatch(h) => Some((at, (**h).clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn separate_hatches_make_one_for_each_boundary_in_one_undo_step() {
    let mut state = AppState::new();
    for (min, max) in [(0.0, 10.0), (4.0, 6.0), (20.0, 30.0)] {
        state.add_entity(square(min, max));
    }
    state.select_all();
    state.start_command(HATCH, hatch_objects);
    state.settle_command();
    make(&mut state, HatchTabEdit::Separate(true));
    assert_eq!(state.hatch_shown().unwrap().separate, Some(true));
    make(&mut state, HatchTabEdit::Close);
    let made = hatches(&state);
    let areas: Vec<f64> = made.iter().map(|(_, h)| h.area(1e-6).unwrap()).collect();
    assert_eq!(areas, [96.0, 100.0], "the small square is an island");
    assert!(made.iter().all(|(_, h)| h.associative));
    // Each just behind its own boundary: hatch, two squares, hatch, square.
    assert_eq!([made[0].0, made[1].0], [0, 3]);
    state.undo();
    assert!(hatches(&state).is_empty());
}

#[test]
fn an_island_picked_after_the_area_around_it_is_a_hatch_beside_it() {
    let mut state = AppState::new();
    state.add_entity(square(0.0, 10.0));
    state.add_entity(square(4.0, 6.0));
    state.defaults().hatch.change(|m| m.separate = true);
    state.start_command(HATCH, hatch_objects);
    state.settle_command();
    for at in [1.0, 5.0] {
        state.answer_point(Point::new(at, at));
        state.settle_command();
    }
    make(&mut state, HatchTabEdit::Close);
    let mut areas: Vec<f64> = hatches(&state)
        .iter()
        .map(|(_, h)| h.area(1e-6).unwrap())
        .collect();
    areas.sort_by(f64::total_cmp);
    assert_eq!(areas, [4.0, 96.0]);
}
