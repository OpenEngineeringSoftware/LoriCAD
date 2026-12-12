//! Editing objects by their grips. A press on a grip starts this as a command,
//! so everything a command point prompt gives comes with it: snapping, typed
//! coordinates (relative to the base point), a live preview and Esc.
//! `Entity::grips` and `with_grip_moved` in `loricad_core` do the stretching.
//!
//! The first edit is a stretch of the pressed grip (or of every grip picked
//! with Shift, together). Enter cycles the edit through Move, Rotate, Scale
//! and Mirror of the whole objects, as in AutoCAD. The options are Base point,
//! Copy (leave the original and add an edited copy, again and again), Undo
//! (take back the last copy) and eXit. A single grip on the end of a line, an
//! arc or an open polyline can also Lengthen (Ctrl, or the keyword, switches
//! between Stretch and Lengthen): the end slides along the object to the
//! pointer instead of leaving it. A single vertex or segment-middle grip of a
//! polyline also offers Add vertex (a point on the segment) and, for a vertex,
//! Remove vertex; the middle of a straight segment offers Convert to arc (a
//! point on the arc) and that of an arc Convert to line. Ctrl switches between
//! Stretch and Add vertex too, and Delete removes the vertex or straightens
//! the arc (see `keys.rs`).

use loricad_canvas::GripHit;
use loricad_commands::{Answer, Cancelled, Editor, NumberOptions, PointOptions};
use loricad_core::{Attributes, Entity, EntityId, Point, VertexGrip};
use loricad_ui::key;

use crate::state::AppState;

mod dimensions;
mod keys;
mod prompt;
use dimensions::{has_dimension, point_dimensions};
use prompt::{message, tip};

/// Scale factors at or below this are refused.
const MIN_FACTOR: f64 = 1e-9;

impl AppState {
    /// Start editing the grips that were pressed on the canvas, the first one
    /// being the base point. The turning grips of a construction line sit a
    /// fixed number of pixels from its base, so the command takes the view's
    /// pixel size now, as the press saw it, to find the grip that was drawn.
    pub fn start_grip_edit(&mut self, hits: Vec<GripHit>) {
        if hits.is_empty() {
            return;
        }
        let units_per_pixel = 1.0 / self.docs[self.active].view.camera.zoom;
        self.start_command("Stretch", move |ed| edit_grips(ed, &hits, units_per_pixel));
    }

    /// Esc with grips picked but not used: forget them.
    pub(crate) fn clear_warm_grips(&mut self) -> bool {
        let view = &mut self.docs[self.active].view;
        let had = view.has_warm_grips();
        view.clear_warm_grips();
        had
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Stretch,
    /// An end grip slides its end along the object (`Entity::lengthened_to`).
    Lengthen,
    /// A polyline grip adds a vertex where the pointer is.
    AddVertex,
    /// The middle grip of a straight segment bends it through the pointer.
    ToArc,
    Move,
    Rotate,
    Scale,
    Mirror,
}

impl Mode {
    fn next(self) -> Mode {
        match self {
            Mode::Stretch | Mode::Lengthen | Mode::AddVertex | Mode::ToArc => Mode::Move,
            Mode::Move => Mode::Rotate,
            Mode::Rotate => Mode::Scale,
            Mode::Scale => Mode::Mirror,
            Mode::Mirror => Mode::Stretch,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Mode::Stretch => "Stretch",
            Mode::Lengthen => "Lengthen",
            Mode::AddVertex => "Add Vertex",
            Mode::ToArc => "Convert to Arc",
            Mode::Move => "Move",
            Mode::Rotate => "Rotate",
            Mode::Scale => "Scale",
            Mode::Mirror => "Mirror",
        }
    }
}

/// An object being edited and the grips of it that are hot.
#[derive(Clone)]
struct Hot {
    id: EntityId,
    entity: Entity,
    attrs: Attributes,
    grips: Vec<usize>,
    /// The view's screen pixel in drawing units, to place the grips as drawn.
    units_per_pixel: f64,
}

/// What the user gave for the current mode.
#[derive(Clone, Copy)]
enum Given {
    /// A point: the stretch point, move point or second mirror point.
    At(Point),
    /// A rotation angle in radians.
    Angle(f64),
    /// A scale factor.
    Factor(f64),
}

/// What `hot` becomes in `mode` for what was given, measured from `base`.
fn result(mode: Mode, hot: &Hot, base: Point, given: Given) -> Option<Entity> {
    match (mode, given) {
        (Mode::Stretch, Given::At(at)) => {
            let (dx, dy) = (at.x - base.x, at.y - base.y);
            let original = hot.entity.grips_at(hot.units_per_pixel);
            let mut made = hot.entity.clone();
            for &index in &hot.grips {
                let from = original.get(index)?.at;
                made = made.with_grip_moved(index, Point::new(from.x + dx, from.y + dy))?;
            }
            Some(made)
        }
        (Mode::Lengthen, Given::At(at)) => {
            let end = hot.entity.end_grip(*single(hot)?)?;
            hot.entity.lengthened_to(end, at)
        }
        (Mode::AddVertex, Given::At(at)) => hot.entity.with_vertex_added(*single(hot)?, at),
        (Mode::ToArc, Given::At(at)) => match hot.entity.vertex_grip(*single(hot)?)? {
            VertexGrip::Segment { index, .. } => hot.entity.with_segment_arc(index, at),
            VertexGrip::Vertex(_) => None,
        },
        (Mode::Move, Given::At(at)) => Some(hot.entity.translated(at.x - base.x, at.y - base.y)),
        (Mode::Rotate, Given::Angle(angle)) => Some(hot.entity.rotated(base, angle)),
        (Mode::Scale, Given::Factor(factor)) => {
            (factor.is_finite() && factor > MIN_FACTOR && hot.entity.scale_refusal().is_none())
                .then(|| hot.entity.scaled(base, factor))
        }
        (Mode::Mirror, Given::At(at)) => ((at.x - base.x).hypot(at.y - base.y) > MIN_FACTOR
            && hot.entity.mirror_refusal().is_none())
        .then(|| hot.entity.mirrored(base, at)),
        _ => None,
    }
}

/// The grip of `hot`, when it has just the one.
fn single(hot: &Hot) -> Option<&usize> {
    match hot.grips.as_slice() {
        [one] => Some(one),
        _ => None,
    }
}

/// Whether the grips being edited are one end grip of one object, which can
/// be lengthened.
fn lengthenable(hot: &[Hot]) -> bool {
    matches!(hot, [h] if single(h).is_some_and(|i| h.entity.end_grip(*i).is_some()))
}

/// The polyline grip being edited, when it is one grip of one polyline.
fn polyline_grip(hot: &[Hot]) -> Option<VertexGrip> {
    match hot {
        [h] => h.entity.vertex_grip(*single(h)?),
        _ => None,
    }
}

/// What the pointer at `at` stands for in `mode`; an angle counts from
/// `zero`, the coordinate system's X axis.
fn from_pointer(mode: Mode, base: Point, at: Point, zero: f64) -> Given {
    match mode {
        Mode::Rotate => Given::Angle((at.y - base.y).atan2(at.x - base.x) - zero),
        Mode::Scale => Given::Factor((at.x - base.x).hypot(at.y - base.y)),
        _ => Given::At(at),
    }
}

/// The answer to one prompt.
enum Reply {
    Given(Given),
    Keyword(String),
    Enter,
}

fn ask(
    ed: &Editor,
    mode: Mode,
    base: Point,
    hot: &[Hot],
    copy: bool,
    copies: usize,
) -> Result<Reply, Cancelled> {
    let ghosts = hot.to_vec();
    let zero = ed.read(|doc| doc.ccs().angle)?;
    let ghost = move |at: Point| -> Vec<Entity> {
        ghosts
            .iter()
            .filter_map(|h| result(mode, h, base, from_pointer(mode, base, at, zero)))
            .collect()
    };
    let message = message(mode, copy);
    macro_rules! options {
        ($options:expr) => {{
            let mut options = $options
                .base(base)
                .ghost_existing(ghost)
                .keyword("Base point", "B");
            if !copy {
                options = options.keyword("Copy", "C");
            }
            if copies > 0 {
                options = options.keyword("Undo", "U");
            }
            if has_dimension(hot) {
                options = options.no_dynamic_input();
            }
            if let Some(tip) = tip(mode, &hot) {
                options = options.tip(tip);
            }
            // Ctrl answers this one (see `AppState::cycle_grip_option`).
            if lengthenable(&hot) {
                options = match mode {
                    Mode::Stretch => options.keyword("Lengthen", "L"),
                    Mode::Lengthen => options.keyword("Stretch", "S"),
                    _ => options,
                };
            }
            // Vertex edits of a polyline's grip.
            if let Some(vertex) = polyline_grip(&hot) {
                options = match (mode, vertex) {
                    (Mode::Stretch | Mode::Lengthen, VertexGrip::Vertex(_)) => options
                        .keyword("Add vertex", "A")
                        .keyword("Remove vertex", "R"),
                    (Mode::Stretch | Mode::Lengthen, VertexGrip::Segment { arc: false, .. }) => {
                        options
                            .keyword("Add vertex", "A")
                            .keyword("Convert to arc", "V")
                    }
                    (Mode::Stretch | Mode::Lengthen, VertexGrip::Segment { arc: true, .. }) => {
                        options
                            .keyword("Add vertex", "A")
                            .keyword("Convert to line", "V")
                    }
                    (Mode::AddVertex | Mode::ToArc, _) => options.keyword("Stretch", "S"),
                    _ => options,
                };
            }
            options.keyword("eXit", "X")
        }};
    }
    Ok(match mode {
        Mode::Rotate => match ed.ask_angle(options!(NumberOptions::new(message).turn()))? {
            Answer::Value(angle) => Reply::Given(Given::Angle(angle)),
            Answer::Keyword(k) => Reply::Keyword(k),
            Answer::Enter => Reply::Enter,
        },
        Mode::Scale => match ed.ask_distance(options!(NumberOptions::new(message)))? {
            Answer::Value(factor) => Reply::Given(Given::Factor(factor)),
            Answer::Keyword(k) => Reply::Keyword(k),
            Answer::Enter => Reply::Enter,
        },
        _ => {
            let dimensions = point_dimensions(mode, base, hot);
            let mut options = PointOptions::new(message).dimensions(dimensions);
            // A circle's dimensions run from its centre, a lengthened line's
            // or arc's from its other end: no line from the grip.
            options.rubber_band = !dimensions.from_fixed_point();
            match ed.ask_point(options!(options))? {
                Answer::Value(at) => Reply::Given(Given::At(at)),
                Answer::Keyword(k) => Reply::Keyword(k),
                Answer::Enter => Reply::Enter,
            }
        }
    })
}

/// Read the objects the hot grips belong to, one entry per object.
fn read_hot(ed: &Editor, hits: &[GripHit], units_per_pixel: f64) -> Result<Vec<Hot>, Cancelled> {
    let hits = hits.to_vec();
    ed.read(move |doc| {
        let mut found: Vec<Hot> = Vec::new();
        for hit in &hits {
            if let Some(known) = found.iter_mut().find(|h| h.id == hit.id) {
                known.grips.push(hit.index);
            } else if let Some(object) = doc.object(hit.id) {
                found.push(Hot {
                    id: hit.id,
                    entity: object.entity.clone(),
                    attrs: object.attrs.clone(),
                    grips: vec![hit.index],
                    units_per_pixel,
                });
            }
        }
        found
    })
}

/// Remove the vertex of a grip, or straighten the arc of one, as one undo
/// step; the command is done.
fn remove_or_straighten(ed: &Editor, hot: &[Hot]) -> Result<(), Cancelled> {
    let [h] = hot else { return Ok(()) };
    let made = match polyline_grip(hot) {
        Some(VertexGrip::Vertex(i)) => ("Remove Vertex", h.entity.with_vertex_removed(i)),
        Some(VertexGrip::Segment { index, .. }) => {
            ("Convert to Line", h.entity.with_segment_straight(index))
        }
        None => return Ok(()),
    };
    let (name, Some(entity)) = made else {
        ed.say(key!("The objects cannot be changed that way."));
        return Ok(());
    };
    let id = h.id;
    ed.transaction(name, move |tx| {
        tx.modify(id, move |_| entity);
        Ok(())
    })
}

/// Whether `made` is `hot` moved by `d`: every grip of it moved by `d`.
fn moved_whole(hot: &Hot, made: &Entity, (dx, dy): (f64, f64)) -> bool {
    let (before, after) = (
        hot.entity.grips_at(hot.units_per_pixel),
        made.grips_at(hot.units_per_pixel),
    );
    let near = |a: Point, b: Point| (a.x + dx - b.x).abs() < 1e-9 && (a.y + dy - b.y).abs() < 1e-9;
    before.len() == after.len()
        && !before.is_empty()
        && before.iter().zip(&after).all(|(a, b)| near(a.at, b.at))
}

/// The command: edit the hot grips until the user places the result, or, in
/// Copy mode, until they exit.
fn edit_grips(ed: &mut Editor, hits: &[GripHit], units_per_pixel: f64) -> Result<(), Cancelled> {
    let hot = read_hot(ed, hits, units_per_pixel)?;
    let Some(base_grip) = hits.first().and_then(|h| {
        hot.iter()
            .find(|o| o.id == h.id)?
            .entity
            .grips_at(units_per_pixel)
            .get(h.index)
            .copied()
    }) else {
        return Ok(());
    };
    let mut mode = Mode::Stretch;
    let mut base = base_grip.at;
    let (mut copy, mut copies) = (false, 0_usize);
    loop {
        let given = match ask(ed, mode, base, &hot, copy, copies)? {
            Reply::Enter => {
                mode = mode.next();
                continue;
            }
            Reply::Keyword(k) => {
                match k.as_str() {
                    "Base point" => {
                        let mut options = PointOptions::new(key!("Specify base point")).base(base);
                        if has_dimension(&hot) {
                            options = options.no_dynamic_input();
                        }
                        base = ed.get_point(options)?;
                    }
                    "Copy" => copy = true,
                    "Lengthen" => mode = Mode::Lengthen,
                    "Stretch" => mode = Mode::Stretch,
                    "Add vertex" => mode = Mode::AddVertex,
                    "Convert to arc" => mode = Mode::ToArc,
                    "Remove vertex" | "Convert to line" => {
                        return remove_or_straighten(ed, &hot);
                    }
                    "Undo" => {
                        ed.undo()?;
                        copies = copies.saturating_sub(1);
                    }
                    _ => return Ok(()),
                }
                continue;
            }
            Reply::Given(given) => given,
        };
        let changes: Vec<(Hot, Entity)> = hot
            .iter()
            .filter_map(|h| Some((h.clone(), result(mode, h, base, given)?)))
            .collect();
        if changes.is_empty() {
            ed.say(key!("The objects cannot be changed that way."));
            if copy {
                continue;
            }
            return Ok(());
        }
        let name = mode.name();
        let shift = match (mode, given) {
            (Mode::Move | Mode::Stretch, Given::At(at)) => Some((at.x - base.x, at.y - base.y)),
            _ => None,
        };
        // What the edit moves whole (all of it in Move; in Stretch, an object
        // whose grip moves it, as a circle's centre does).
        let moved: Vec<EntityId> = (changes.iter())
            .filter(|(h, made)| {
                mode == Mode::Move || shift.is_some_and(|d| moved_whole(h, made, d))
            })
            .map(|(h, _)| h.id)
            .collect();
        ed.transaction(name, move |tx| {
            // A clipped viewport's outline moved whole takes its viewport
            // and view along.
            let ids = moved;
            let frames = crate::viewport_frames::record_shift(tx, name, &ids, shift, copy);
            for (h, made) in changes {
                if frames.contains(&h.id) {
                    continue;
                }
                if copy {
                    tx.add_with(vec![(made, h.attrs)]);
                } else {
                    tx.modify(h.id, move |_| made);
                }
            }
            Ok(())
        })?;
        if !copy {
            return Ok(());
        }
        copies += 1;
    }
}

#[cfg(test)]
mod tests {
    use loricad_commands::DynamicDimensions;
    use loricad_core::Point;

    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn line(a: Point, b: Point) -> Entity {
        Entity::Line { start: a, end: b }
    }

    fn begin(objects: &[Entity], hits: &[(usize, usize)]) -> AppState {
        let mut state = AppState::new();
        for e in objects {
            state.add_entity(e.clone());
        }
        let ids: Vec<EntityId> = state
            .session()
            .document()
            .objects()
            .iter()
            .map(|o| o.id)
            .collect();
        state.select_ids(ids.clone(), false);
        let hits = hits
            .iter()
            .map(|&(object, index)| GripHit {
                id: ids[object],
                index,
            })
            .collect();
        state.start_grip_edit(hits);
        state.settle_command();
        state
    }

    fn submit(state: &mut AppState, text: &str) {
        state.cmd_submit(text);
        state.settle_command();
    }

    fn entities(state: &AppState) -> Vec<Entity> {
        let objects = state.session().document().objects();
        objects.iter().map(|o| o.entity.clone()).collect()
    }

    fn entity(state: &AppState) -> Entity {
        entities(state)[0].clone()
    }

    #[test]
    fn dragging_an_end_grip_stretches_the_line_in_one_undo_step() {
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        assert!(state.command_running());
        assert!(state.cmd_prompt().text.starts_with("Specify stretch point"));
        state.answer_point(p(7.0, 3.0));
        state.settle_command();
        assert!(!state.command_running());
        assert_eq!(entity(&state), line(p(0.0, 0.0), p(7.0, 3.0)));
        state.undo();
        assert_eq!(entity(&state), line(p(0.0, 0.0), p(10.0, 0.0)));
    }

    #[test]
    fn a_dimension_s_grips_are_edited_without_dynamic_input() {
        let dim = Entity::Dimension(Box::new(loricad_core::Dimension::diameter(
            p(0.0, 0.0),
            p(30.0, 0.0),
            &loricad_core::DimStyle::default(),
        )));
        // The text grip comes after the centre and the chord point.
        let mut state = begin(&[dim], &[(0, 2)]);
        assert!(state.waiting().is_some_and(|ask| ask.no_dynamic_input));
        assert!(state.dynamic_ask().is_none());
        // Base point asks without it too.
        submit(&mut state, "B");
        assert!(state.dynamic_ask().is_none());
        // A line keeps it.
        let state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        assert!(state.dynamic_ask().is_some());
    }

    #[test]
    fn typed_coordinates_are_relative_to_the_grip() {
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        state.cmd_submit("@0,5");
        state.settle_command();
        assert_eq!(entity(&state), line(p(0.0, 0.0), p(10.0, 5.0)));
    }

    #[test]
    fn the_middle_grip_moves_the_whole_object_and_a_quadrant_resizes_a_circle() {
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 2)]);
        state.answer_point(p(5.0, 4.0));
        state.settle_command();
        assert_eq!(entity(&state), line(p(0.0, 4.0), p(10.0, 4.0)));
        let circle = Entity::Circle {
            center: p(0.0, 0.0),
            radius: 2.0,
        };
        let mut state = begin(&[circle], &[(0, 1)]);
        state.answer_point(p(0.0, 6.0));
        state.settle_command();
        assert_eq!(
            entity(&state),
            Entity::Circle {
                center: p(0.0, 0.0),
                radius: 6.0
            }
        );
    }

    #[test]
    fn a_circle_s_quadrant_takes_its_radius_or_how_far_its_edge_moves() {
        use crate::dynamic_input::Field;
        use loricad_core::Units;
        let circle = Entity::Circle {
            center: p(0.0, 0.0),
            radius: 2.0,
        };
        // Typed in either field, the new edge lies toward the pointer.
        for (field, typed, radius) in [(Field::Distance, "10", 10.0), (Field::Stretch, "1", 3.0)] {
            let mut state = begin(std::slice::from_ref(&circle), &[(0, 1)]);
            let ask = state.waiting().unwrap().clone();
            let settings = state.settings.dynamic_input.clone();
            let input = &mut state.docs[0].dynamic_input;
            input.cursor = Some(p(3.0, 4.0));
            assert_eq!(
                input.fields(&ask, &settings),
                [Field::Distance, Field::Stretch]
            );
            assert!(!ask.rubber_band, "no line from the grip");
            let units = Units::default();
            assert_eq!(
                input.value(Field::Distance, &ask, &settings, &units),
                Some(5.0)
            );
            assert_eq!(
                input.value(Field::Stretch, &ask, &settings, &units),
                Some(3.0)
            );
            input.begin(field);
            input.draft = typed.into();
            let text = input.submission(&ask, &settings, &units).unwrap();
            state.answer_dynamic(&text).unwrap();
            state.settle_command();
            let Entity::Circle { center, radius: r } = entity(&state) else {
                panic!("still a circle")
            };
            assert_eq!(center, p(0.0, 0.0));
            assert!((r - radius).abs() < 1e-9, "{field:?}: {r}");
        }
        // The centre grip still moves it by a distance and an angle.
        let state = begin(&[circle], &[(0, 0)]);
        let ask = state.waiting().unwrap();
        assert_eq!(ask.dynamic_dimensions, DynamicDimensions::Polar);
        assert!(ask.rubber_band);
    }

    /// The end a grip edit of the line (0,0)-(10,0) from its end grip ends
    /// at when `typed` goes into `field`, the pointer at `cursor` and the
    /// fields in `locks` locked; `lengthen` switches to Lengthen first.
    fn line_end_typed(
        lengthen: bool,
        cursor: Point,
        locks: &[(crate::dynamic_input::Field, f64)],
        field: crate::dynamic_input::Field,
        typed: &str,
    ) -> (Vec<crate::dynamic_input::Field>, Point) {
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        if lengthen {
            submit(&mut state, "L");
        }
        let ask = state.waiting().unwrap().clone();
        let settings = state.settings.dynamic_input.clone();
        let input = &mut state.docs[0].dynamic_input;
        input.cursor = Some(cursor);
        input.locks.extend(locks.iter().copied());
        input.begin(field);
        input.draft = typed.into();
        let fields = input.fields(&ask, &settings);
        let text = input
            .submission(&ask, &settings, &loricad_core::Units::default())
            .unwrap();
        state.answer_dynamic(&text).unwrap();
        state.settle_command();
        let Entity::Line { start, end } = entity(&state) else {
            panic!("still a line")
        };
        assert_eq!(start, p(0.0, 0.0), "the other end stays");
        (fields, end)
    }

    fn near(a: Point, b: Point) -> bool {
        (a.x - b.x).hypot(a.y - b.y) < 1e-9
    }

    #[test]
    fn a_stretched_line_end_also_takes_the_line_s_new_length() {
        use crate::dynamic_input::Field::{Angle, Distance, Total};
        let state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        let ask = state.waiting().unwrap().clone();
        let settings = state.settings.dynamic_input.clone();
        let mut input = state.docs[0].dynamic_input.clone();
        input.cursor = Some(p(30.0, 40.0));
        let units = loricad_core::Units::default();
        let read = |input: &crate::dynamic_input::DynamicInputState, f| {
            input.value(f, &ask, &settings, &units).unwrap()
        };
        // The new length counts from the other end, the rest from the grip.
        assert_eq!(read(&input, Total), 50.0);
        assert!((read(&input, Distance) - 20f64.hypot(40.0)).abs() < 1e-9);
        assert!(ask.rubber_band);
        // Typed, it lies toward the pointer from the other end, and the
        // grip's fields follow the end it gives.
        input.begin(Total);
        input.draft = "10".into();
        assert!((read(&input, Distance) - 8f64.hypot(4.0)).abs() < 1e-9);
        let (fields, end) = line_end_typed(false, p(30.0, 40.0), &[], Total, "10");
        assert_eq!(fields, [Distance, Angle, Total]);
        assert!(near(end, p(6.0, 8.0)), "{end:?}");
        // With an angle locked from the grip, it lies on that direction.
        let (_, end) = line_end_typed(false, p(30.0, 40.0), &[(Angle, 90.0)], Total, "20");
        assert!(near(end, p(10.0, 300f64.sqrt())), "{end:?}");
        // A distance from the grip still works as before, and wins.
        let (_, end) = line_end_typed(false, p(10.0, 5.0), &[(Total, 99.0)], Distance, "3");
        assert!(near(end, p(10.0, 3.0)), "{end:?}");
    }

    #[test]
    fn a_lengthened_line_end_shows_no_angle() {
        use crate::dynamic_input::Field::{Distance, Stretch};
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        submit(&mut state, "L");
        let ask = state.waiting().unwrap().clone();
        assert!(!ask.rubber_band, "no line from the grip");
        let settings = state.settings.dynamic_input.clone();
        let mut input = state.docs[0].dynamic_input.clone();
        // Off the line, the pointer counts by how far along it it lies.
        input.cursor = Some(p(14.0, 6.0));
        let units = loricad_core::Units::default();
        assert_eq!(input.value(Distance, &ask, &settings, &units), Some(14.0));
        assert_eq!(input.value(Stretch, &ask, &settings, &units), Some(4.0));
        // Either field keeps the line's direction, wherever the pointer is.
        for (field, typed, x) in [
            (Stretch, "5", 15.0),
            (Stretch, "-4", 6.0),
            (Distance, "12", 12.0),
        ] {
            let (fields, end) = line_end_typed(true, p(14.0, 6.0), &[], field, typed);
            assert_eq!(fields, [Stretch, Distance]);
            assert!(near(end, p(x, 0.0)), "{field:?} {typed}: {end:?}");
        }
        // The middle grip still moves the line by a distance and an angle.
        let state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 2)]);
        let ask = state.waiting().unwrap();
        assert_eq!(ask.dynamic_dimensions, DynamicDimensions::Polar);
    }

    #[test]
    fn escape_leaves_the_object_and_keeps_it_selected() {
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 0)]);
        state.cancel();
        assert!(!state.command_running());
        assert_eq!(entity(&state), line(p(0.0, 0.0), p(10.0, 0.0)));
        assert_eq!(
            state.selection().len(),
            1,
            "the first Esc only ends the edit"
        );
    }

    #[test]
    fn a_drag_that_leaves_nothing_sensible_is_refused_and_changes_nothing() {
        let circle = Entity::Circle {
            center: p(0.0, 0.0),
            radius: 2.0,
        };
        let mut state = begin(std::slice::from_ref(&circle), &[(0, 1)]);
        state.answer_point(p(0.0, 0.0));
        state.settle_command();
        assert_eq!(entity(&state), circle);
        assert!(state
            .cmdline
            .log
            .last()
            .unwrap()
            .contains("cannot be changed"));
    }

    #[test]
    fn several_grips_stretch_together_by_the_same_amount() {
        // Two vertices of a polyline, hot together, move as one.
        let poly = Entity::Polyline {
            points: vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)],
            closed: false,
            bulges: Vec::new(),
            widths: Vec::new(),
        };
        let mut state = begin(&[poly], &[(0, 1), (0, 2)]);
        // The first hit (vertex 1, at (10, 0)) is the base point.
        state.answer_point(p(14.0, 0.0));
        state.settle_command();
        let Entity::Polyline { points, .. } = entity(&state) else {
            panic!()
        };
        assert_eq!(
            points,
            vec![p(0.0, 0.0), p(14.0, 0.0), p(14.0, 10.0), p(0.0, 10.0)]
        );
        // Grips on two different objects move together too.
        let two = [
            line(p(0.0, 0.0), p(10.0, 0.0)),
            line(p(0.0, 5.0), p(10.0, 5.0)),
        ];
        let mut state = begin(&two, &[(0, 1), (1, 1)]);
        state.cmd_submit("@3,2");
        state.settle_command();
        assert_eq!(
            entities(&state),
            vec![
                line(p(0.0, 0.0), p(13.0, 2.0)),
                line(p(0.0, 5.0), p(13.0, 7.0))
            ]
        );
    }

    #[test]
    fn copy_leaves_the_original_and_adds_a_stretched_copy_each_time() {
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        state.cmd_submit("c");
        state.settle_command();
        assert!(state.cmd_prompt().text.contains("(copy)"));
        state.cmd_submit("10,5");
        state.settle_command();
        state.cmd_submit("10,8");
        state.settle_command();
        assert!(state.command_running(), "Copy keeps asking");
        let all = entities(&state);
        assert_eq!(all.len(), 3);
        assert_eq!(
            all[0],
            line(p(0.0, 0.0), p(10.0, 0.0)),
            "the original stays"
        );
        assert_eq!(all[1], line(p(0.0, 0.0), p(10.0, 5.0)));
        assert_eq!(all[2], line(p(0.0, 0.0), p(10.0, 8.0)));
        // Undo takes back the last copy.
        state.cmd_submit("u");
        state.settle_command();
        assert_eq!(entities(&state).len(), 2);
        state.cmd_submit("x");
        state.settle_command();
        assert!(!state.command_running());
    }

    #[test]
    fn base_point_changes_what_the_displacement_is_measured_from() {
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        state.cmd_submit("b");
        state.settle_command();
        state.cmd_submit("100,100");
        state.settle_command();
        // From the new base (100, 100) to (103, 104): a shift of (3, 4).
        state.cmd_submit("103,104");
        state.settle_command();
        assert_eq!(entity(&state), line(p(0.0, 0.0), p(13.0, 4.0)));
    }

    #[test]
    fn enter_cycles_through_move_rotate_scale_and_mirror() {
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        let prompt = |s: &mut AppState| s.cmd_prompt().text.to_string();
        state.cmd_submit("");
        state.settle_command();
        assert!(prompt(&mut state).starts_with("Specify move point"));
        state.cmd_submit("");
        state.settle_command();
        assert!(prompt(&mut state).starts_with("Specify rotation angle"));
        state.cmd_submit("");
        state.settle_command();
        assert!(prompt(&mut state).starts_with("Specify scale factor"));
        state.cmd_submit("");
        state.settle_command();
        assert!(prompt(&mut state).starts_with("Specify second point of mirror line"));
        state.cmd_submit("");
        state.settle_command();
        assert!(
            prompt(&mut state).starts_with("Specify stretch point"),
            "round again"
        );
    }

    #[test]
    fn move_rotate_scale_and_mirror_edit_the_whole_object_about_the_base_point() {
        // Base point: the grip at the end, (10, 0).
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        submit(&mut state, "");
        submit(&mut state, "3,4");
        assert_eq!(
            entity(&state),
            line(p(-7.0, 4.0), p(3.0, 4.0)),
            "moved by the base point's displacement"
        );

        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        submit(&mut state, "");
        submit(&mut state, "");
        submit(&mut state, "90");
        let Entity::Line { start, end } = entity(&state) else {
            panic!()
        };
        // Turned a quarter about (10, 0): the start lands at (10, -10).
        assert!((start.x - 10.0).abs() < 1e-9 && (start.y + 10.0).abs() < 1e-9);
        assert!((end.x - 10.0).abs() < 1e-9 && end.y.abs() < 1e-9);

        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        for _ in 0..3 {
            submit(&mut state, "");
        }
        submit(&mut state, "2");
        assert_eq!(
            entity(&state),
            line(p(-10.0, 0.0), p(10.0, 0.0)),
            "doubled about (10, 0)"
        );

        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        for _ in 0..4 {
            submit(&mut state, "");
        }
        // Mirror in the vertical line through the base point.
        submit(&mut state, "10,5");
        assert_eq!(entity(&state), line(p(20.0, 0.0), p(10.0, 0.0)));
    }

    #[test]
    fn ctrl_switches_an_end_grip_between_stretch_and_lengthen() {
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        assert!(state.cmd_prompt().text.starts_with("Specify stretch point"));
        state.cycle_grip_option();
        state.settle_command();
        assert!(state.cmd_prompt().text.starts_with("Specify new end point"));
        submit(&mut state, "14,5");
        // The end slides along the line instead of moving off it.
        assert_eq!(entities(&state), [line(p(0.0, 0.0), p(14.0, 0.0))]);
        state.undo();
        assert_eq!(entities(&state), [line(p(0.0, 0.0), p(10.0, 0.0))]);

        // And back again.
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 0)]);
        state.cycle_grip_option();
        state.settle_command();
        state.cycle_grip_option();
        state.settle_command();
        assert!(state.cmd_prompt().text.starts_with("Specify stretch point"));
        submit(&mut state, "-3,4");
        assert_eq!(entities(&state), [line(p(-3.0, 4.0), p(10.0, 0.0))]);
    }

    #[test]
    fn the_prompt_says_what_a_tap_of_ctrl_leads_to() {
        let hinted = |state: &mut AppState, hint: &str| {
            let text = state.cmd_prompt().text.to_string();
            assert!(text.contains(hint), "{text}");
        };
        let cycle = |state: &mut AppState| {
            state.cycle_grip_option();
            state.settle_command();
        };
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        hinted(&mut state, "(Ctrl: lengthen)");
        cycle(&mut state);
        hinted(&mut state, "(Ctrl: stretch)");
        submit(&mut state, "c");
        hinted(&mut state, "(copy) (Ctrl: stretch)");
        cycle(&mut state);
        hinted(&mut state, "(copy) (Ctrl: lengthen)");

        // The end of an open polyline lengthens; its middle vertex adds one.
        // Delete removes either; after a tap it still removes the end.
        let mut state = begin(&[zigzag()], &[(0, 0)]);
        hinted(&mut state, "(Ctrl/Del: lengthen/remove vertex)");
        cycle(&mut state);
        hinted(&mut state, "(Ctrl/Del: stretch/remove vertex)");
        let mut state = begin(&[zigzag()], &[(0, 1)]);
        hinted(&mut state, "(Ctrl/Del: add/remove vertex)");
        cycle(&mut state);
        hinted(&mut state, "(Ctrl: stretch)");
        // The middle of a straight segment, then of an arc one.
        let mut state = begin(&[zigzag()], &[(0, 3)]);
        hinted(&mut state, "(Ctrl: add vertex)");
        let mut bent = zigzag();
        if let Entity::Polyline { bulges, .. } = &mut bent {
            *bulges = vec![0.5, 0.0, 0.0];
        }
        let mut state = begin(&[bent], &[(0, 3)]);
        hinted(&mut state, "(Ctrl/Del: add vertex/straighten)");

        // Nothing to say where Ctrl does nothing.
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 2)]);
        assert!(!state.cmd_prompt().text.contains("Ctrl"));
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        submit(&mut state, "");
        assert!(!state.cmd_prompt().text.contains("Ctrl"), "moving");
    }

    #[test]
    fn lengthen_is_for_one_end_grip_only() {
        // The middle grip of a line, and two grips together, offer nothing.
        for hits in [vec![(0, 2)], vec![(0, 0), (0, 1)]] {
            let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &hits);
            state.cycle_grip_option();
            state.settle_command();
            assert!(state.cmd_prompt().text.starts_with("Specify stretch point"));
        }
        let circle = Entity::Circle {
            center: p(0.0, 0.0),
            radius: 1.0,
        };
        let mut state = begin(&[circle], &[(0, 1)]);
        state.cycle_grip_option();
        state.settle_command();
        assert!(state.cmd_prompt().text.starts_with("Specify stretch point"));
    }

    #[test]
    fn an_arc_end_grip_lengthens_round_its_circle() {
        let arc = Entity::Arc {
            center: p(0.0, 0.0),
            radius: 2.0,
            start: 0.0,
            end: std::f64::consts::FRAC_PI_2,
        };
        let mut state = begin(&[arc], &[(0, 1)]);
        state.cycle_grip_option();
        state.settle_command();
        submit(&mut state, "-5,5");
        let Entity::Arc { radius, end, .. } = entities(&state)[0] else {
            panic!("an arc")
        };
        assert!((radius - 2.0).abs() < 1e-9);
        assert!((end - 0.75 * std::f64::consts::PI).abs() < 1e-9, "{end}");
    }

    /// `object` lengthened from its grip `grip`, `typed` into `field` with
    /// the pointer at (0, -30): the fields offered and the object made.
    fn lengthened_typed(
        object: Entity,
        grip: usize,
        field: crate::dynamic_input::Field,
        typed: &str,
    ) -> (Vec<crate::dynamic_input::Field>, Entity) {
        let mut state = begin(&[object], &[(0, grip)]);
        submit(&mut state, "L");
        let ask = state.waiting().unwrap().clone();
        assert!(!ask.rubber_band, "no line from the grip");
        let settings = state.settings.dynamic_input.clone();
        let input = &mut state.docs[0].dynamic_input;
        input.cursor = Some(p(0.0, -30.0));
        input.begin(field);
        input.draft = typed.into();
        let fields = input.fields(&ask, &settings);
        let text = input
            .submission(&ask, &settings, &loricad_core::Units::default())
            .unwrap();
        state.answer_dynamic(&text).unwrap();
        state.settle_command();
        (fields, entity(&state))
    }

    #[test]
    fn a_lengthened_arc_end_takes_a_length_or_an_included_angle() {
        use crate::dynamic_input::Field::{Distance, Stretch, Sweep};
        use std::f64::consts::{FRAC_PI_2, PI};
        // A quarter of a circle of radius 10, from (10, 0) to (0, 10).
        let quarter = Entity::Arc {
            center: p(0.0, 0.0),
            radius: 10.0,
            start: 0.0,
            end: FRAC_PI_2,
        };
        let quarter_length = (5.0 * PI).to_string();
        // From the end grip each field turns the end on to (-10, 0); from
        // the start grip the arc grows the other way, round to (0, -10).
        for (grip, field, typed, start, end) in [
            (1, Sweep, "180", 0.0, PI),
            (1, Stretch, quarter_length.as_str(), 0.0, PI),
            (1, Distance, &(10.0 * PI).to_string(), 0.0, PI),
            (0, Sweep, "180", -FRAC_PI_2, FRAC_PI_2),
            (
                0,
                Stretch,
                &(-2.5 * PI).to_string(),
                FRAC_PI_2 / 2.0,
                FRAC_PI_2,
            ),
        ] {
            let (fields, made) = lengthened_typed(quarter.clone(), grip, field, typed);
            assert_eq!(fields, [Stretch, Distance, Sweep]);
            let Entity::Arc {
                start: s,
                end: e,
                radius,
                ..
            } = made
            else {
                panic!("an arc")
            };
            let same = |a: f64, b: f64| {
                (a - b)
                    .rem_euclid(2.0 * PI)
                    .min((b - a).rem_euclid(2.0 * PI))
                    < 1e-9
            };
            assert!((radius - 10.0).abs() < 1e-9);
            assert!(
                same(s, start) && same(e, end),
                "{grip} {field:?} {typed}: {s} {e}"
            );
        }
    }

    #[test]
    fn a_lengthened_polyline_end_reads_as_its_end_segment() {
        use crate::dynamic_input::Field::{Distance, Stretch, Sweep};
        // A straight segment, then half a circle below (10, 0)..(20, 0).
        let path = Entity::Polyline {
            points: vec![p(0.0, 0.0), p(10.0, 0.0), p(20.0, 0.0)],
            closed: false,
            bulges: vec![0.0, 1.0, 0.0],
            widths: Vec::new(),
        };
        // The arc's end, turned back to a quarter: its lowest point.
        let (fields, made) = lengthened_typed(path.clone(), 2, Sweep, "90");
        assert_eq!(fields, [Stretch, Distance, Sweep]);
        let Entity::Polyline { points, .. } = made else {
            panic!("a polyline")
        };
        assert!(near(points[2], p(15.0, -5.0)), "{points:?}");
        // The straight first segment lengthens as a line, its length its own.
        let (fields, made) = lengthened_typed(path, 0, Distance, "12");
        assert_eq!(fields, [Stretch, Distance]);
        let Entity::Polyline { points, .. } = made else {
            panic!("a polyline")
        };
        assert!(near(points[0], p(-2.0, 0.0)), "{points:?}");
    }

    fn zigzag() -> Entity {
        Entity::Polyline {
            points: vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)],
            closed: false,
            bulges: Vec::new(),
            widths: Vec::new(),
        }
    }

    fn offers(state: &mut AppState, label: &str) -> bool {
        state.cmd_prompt().options.iter().any(|o| o.value == label)
    }

    #[test]
    fn a_vertex_grip_offers_add_and_remove_vertex_and_removing_is_one_undo_step() {
        let mut state = begin(&[zigzag()], &[(0, 1)]);
        assert!(offers(&mut state, "Add vertex") && offers(&mut state, "Remove vertex"));
        assert!(!offers(&mut state, "Convert to arc"));
        submit(&mut state, "r");
        assert!(!state.command_running());
        let Entity::Polyline { points, .. } = entity(&state) else {
            panic!()
        };
        assert_eq!(points, [p(0.0, 0.0), p(10.0, 10.0)]);
        state.undo();
        let Entity::Polyline { points, .. } = entity(&state) else {
            panic!()
        };
        assert_eq!(points.len(), 3);
    }

    #[test]
    fn add_vertex_puts_one_where_the_pointer_is_on_the_segment() {
        // The middle grip of the first segment is grip 3.
        let mut state = begin(&[zigzag()], &[(0, 3)]);
        submit(&mut state, "a");
        assert!(state.cmd_prompt().text.starts_with("Specify new vertex"));
        assert!(offers(&mut state, "Stretch"));
        submit(&mut state, "4,-2");
        let Entity::Polyline { points, .. } = entity(&state) else {
            panic!()
        };
        assert_eq!(
            points,
            [p(0.0, 0.0), p(4.0, -2.0), p(10.0, 0.0), p(10.0, 10.0)]
        );
    }

    #[test]
    fn ctrl_switches_a_polyline_grip_between_stretch_and_add_vertex() {
        let mut state = begin(&[zigzag()], &[(0, 1)]);
        state.cycle_grip_option();
        state.settle_command();
        assert!(state.cmd_prompt().text.starts_with("Specify new vertex"));
        state.cycle_grip_option();
        state.settle_command();
        assert!(state.cmd_prompt().text.starts_with("Specify stretch point"));
    }

    #[test]
    fn a_straight_segment_converts_to_an_arc_and_an_arc_back_to_a_line() {
        let mut state = begin(&[zigzag()], &[(0, 3)]);
        assert!(offers(&mut state, "Convert to arc"));
        submit(&mut state, "v");
        assert!(state
            .cmd_prompt()
            .text
            .starts_with("Specify a point on the arc"));
        submit(&mut state, "5,-5");
        let Entity::Polyline { bulges, .. } = entity(&state) else {
            panic!()
        };
        assert!(bulges[0].abs() > 0.1, "{bulges:?}");
        // Its middle grip now offers the way back.
        let mut state = begin(&[entity(&state)], &[(0, 3)]);
        assert!(offers(&mut state, "Convert to line"));
        submit(&mut state, "v");
        assert!(!state.command_running());
        let Entity::Polyline { bulges, .. } = entity(&state) else {
            panic!()
        };
        assert!(bulges.is_empty());
    }

    #[test]
    fn delete_removes_a_vertex_or_straightens_an_arc_unless_typing() {
        let mut state = begin(&[zigzag()], &[(0, 1)]);
        state.cmdline.input = "1".into();
        assert!(!state.delete_grip_vertex(), "Delete edits the typed text");
        state.cmdline.input.clear();
        assert!(state.delete_grip_vertex());
        state.settle_command();
        assert!(!state.command_running());
        let Entity::Polyline { points, .. } = entity(&state) else {
            panic!()
        };
        assert_eq!(points, [p(0.0, 0.0), p(10.0, 10.0)]);

        let mut bent = zigzag();
        if let Entity::Polyline { bulges, .. } = &mut bent {
            *bulges = vec![0.5, 0.0, 0.0];
        }
        let mut state = begin(&[bent], &[(0, 3)]);
        assert!(state.delete_grip_vertex());
        state.settle_command();
        let Entity::Polyline { bulges, .. } = entity(&state) else {
            panic!()
        };
        assert!(bulges.iter().all(|b| *b == 0.0), "{bulges:?}");

        // Nothing for a line's end or a straight segment's middle.
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        assert!(!state.delete_grip_vertex());
        let mut state = begin(&[zigzag()], &[(0, 3)]);
        assert!(!state.delete_grip_vertex());
        assert!(state.command_running());
    }

    #[test]
    fn other_objects_and_several_grips_offer_no_vertex_edits() {
        let mut state = begin(&[line(p(0.0, 0.0), p(10.0, 0.0))], &[(0, 1)]);
        assert!(!offers(&mut state, "Add vertex"));
        let mut state = begin(&[zigzag()], &[(0, 0), (0, 1)]);
        assert!(!offers(&mut state, "Add vertex"));
    }
}
