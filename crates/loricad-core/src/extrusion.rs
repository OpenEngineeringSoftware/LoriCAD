//! Circles and arcs drawn in an object coordinate system (OCS), seen from
//! above.
//!
//! A DXF or DWG circle or arc stores its centre in an OCS whose Z axis is the
//! entity's extrusion vector (the "arbitrary axis algorithm" gives the other
//! two). With the extrusion along +Z the OCS is the drawing's own system;
//! along -Z it is mirrored in X; anything else is a tilted plane. LoriCAD
//! is 2D, so what it keeps is the plan view: the entity projected straight
//! down onto the drawing plane. A circle in a tilted plane projects to an
//! ellipse, and an arc to an elliptical arc. A plane standing on edge
//! projects to a line and has no plan shape.

use std::f64::consts::TAU;

use crate::{arc, Ellipse, Entity, Point};

/// How much an extrusion may differ from the Z axis and still count as along it.
const AXIS_TOLERANCE: f64 = 1e-9;

/// The two OCS axes in world coordinates, from the arbitrary axis algorithm.
/// `None` for a zero or non-finite extrusion.
fn axes(normal: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
    let length = normal.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !length.is_finite() || length == 0.0 {
        return None;
    }
    let n = normal.map(|v| v / length);
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let unit = |v: [f64; 3]| {
        let l = v.iter().map(|c| c * c).sum::<f64>().sqrt();
        v.map(|c| c / l)
    };
    let x = if n[0].abs() < 1.0 / 64.0 && n[1].abs() < 1.0 / 64.0 {
        unit(cross([0.0, 1.0, 0.0], n))
    } else {
        unit(cross([0.0, 0.0, 1.0], n))
    };
    Some((x, cross(n, x)))
}

/// An OCS point's position in the drawing plane (its X and Y once the OCS is
/// turned into the world system). `None` for an unusable extrusion.
pub fn plan_point(normal: [f64; 3], ocs: [f64; 3]) -> Option<Point> {
    let (x, y) = axes(normal)?;
    let n = [
        x[1] * y[2] - x[2] * y[1],
        x[2] * y[0] - x[0] * y[2],
        x[0] * y[1] - x[1] * y[0],
    ];
    Some(Point::new(
        ocs[0] * x[0] + ocs[1] * y[0] + ocs[2] * n[0],
        ocs[0] * x[1] + ocs[1] * y[1] + ocs[2] * n[1],
    ))
}

/// What a circle or arc looks like from above.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// The entity, in LoriCAD's own kinds (a circle or arc whose plane is
    /// flat, possibly mirrored), or an ellipse when its plane is tilted.
    Shape(Entity),
    /// The plane stands on edge, so there is nothing to draw but a line.
    EdgeOn,
    /// The numbers are unusable.
    Invalid,
}

/// The plan view of a circle (`sweep` is `None`) or a counter-clockwise arc
/// (`sweep` is its start and end angles in radians, in the OCS) of the given
/// radius about `center` (an OCS point), in the plane with this extrusion.
pub fn plan_of_arc(
    normal: [f64; 3],
    center: [f64; 3],
    radius: f64,
    sweep: Option<(f64, f64)>,
) -> Plan {
    let (Some((ax, ay)), true) = (axes(normal), radius.is_finite() && radius > 0.0) else {
        return Plan::Invalid;
    };
    let Some(c) = plan_point(normal, center) else {
        return Plan::Invalid;
    };
    // The curve is P(t) = c + r (cos t * a + sin t * b) with a and b the OCS
    // axes seen from above.
    let (a, b) = (
        [ax[0] * radius, ax[1] * radius],
        [ay[0] * radius, ay[1] * radius],
    );
    let (aa, bb, ab) = (
        a[0] * a[0] + a[1] * a[1],
        b[0] * b[0] + b[1] * b[1],
        a[0] * b[0] + a[1] * b[1],
    );
    let scale = aa.max(bb).sqrt();
    // Along Z both axes stay in the plane, so the plan view is again a circle.
    if (aa - bb).abs() <= AXIS_TOLERANCE * scale * scale
        && ab.abs() <= AXIS_TOLERANCE * scale * scale
    {
        let mirrored = a[0] * b[1] - a[1] * b[0] < 0.0;
        let shape = match sweep {
            None => Entity::Circle { center: c, radius },
            Some((start, end)) => {
                // Taking the plan axes a and b to the drawing's X and Y turns
                // the angle t into t + the angle of a; a mirrored system also
                // reverses the direction, so the two ends swap.
                let turn = a[1].atan2(a[0]);
                let (s, e) = if mirrored {
                    (turn - end, turn - start)
                } else {
                    (turn + start, turn + end)
                };
                Entity::Arc {
                    center: c,
                    radius,
                    start: arc::normalize(s),
                    end: arc::normalize(e),
                }
            }
        };
        return Plan::Shape(shape);
    }
    conjugate_ellipse(c, a, b, sweep)
}

/// The ellipse `c + cos t * a + sin t * b` for `t` over `sweep` (the whole
/// curve for `None`), where `a` and `b` are conjugate semi-diameters: any two
/// vectors, not necessarily at right angles. The parameter `t0` puts the
/// major axis where the curve's derivative is longest, and the minor axis is
/// then at right angles to it.
fn conjugate_ellipse(c: Point, a: [f64; 2], b: [f64; 2], sweep: Option<(f64, f64)>) -> Plan {
    let (aa, bb, ab) = (
        a[0] * a[0] + a[1] * a[1],
        b[0] * b[0] + b[1] * b[1],
        a[0] * b[0] + a[1] * b[1],
    );
    let t0 = 0.5 * (2.0 * ab).atan2(aa - bb);
    let (sin, cos) = t0.sin_cos();
    let major = [cos * a[0] + sin * b[0], cos * a[1] + sin * b[1]];
    let minor = [-sin * a[0] + cos * b[0], -sin * a[1] + cos * b[1]];
    let (long, short) = (major[0].hypot(major[1]), minor[0].hypot(minor[1]));
    if !(long.is_finite() && short.is_finite()) || long == 0.0 {
        return Plan::Invalid;
    }
    // Thinner than an ellipse may be: for the drawing it is a line.
    if short < crate::ellipse::MIN_RATIO * long {
        return Plan::EdgeOn;
    }
    // The ellipse type runs counter-clockwise from its major axis; when the
    // minor axis lies on the other side the parameter runs backwards.
    let flipped = major[0] * minor[1] - major[1] * minor[0] < 0.0;
    let (start, end) = match sweep {
        None => (0.0, TAU),
        Some((s, e)) if flipped => (t0 - e, t0 - s),
        Some((s, e)) => (s - t0, e - t0),
    };
    match Ellipse::new(c, Point::new(major[0], major[1]), short / long, start, end) {
        Ok(e) => Plan::Shape(Entity::Ellipse(e)),
        Err(_) => Plan::Invalid,
    }
}

/// The plan view of an ellipse given as DXF stores it: `center` and `major`
/// (the vector from the centre to the end of the major axis) in world
/// coordinates, the radius `ratio`, the parameter range `sweep` (`None` for
/// the whole curve) and the extrusion `normal`, which fixes the side the
/// minor axis lies on (`normal x major`) and the direction the parameter runs.
pub fn plan_of_ellipse(
    normal: [f64; 3],
    center: [f64; 3],
    major: [f64; 3],
    ratio: f64,
    sweep: Option<(f64, f64)>,
) -> Plan {
    let Some((_, _)) = axes(normal) else {
        return Plan::Invalid;
    };
    let length = normal.iter().map(|v| v * v).sum::<f64>().sqrt();
    let n = normal.map(|v| v / length);
    // The minor semi-axis is `ratio` times the major one turned a quarter
    // about the extrusion.
    let minor = [
        ratio * (n[1] * major[2] - n[2] * major[1]),
        ratio * (n[2] * major[0] - n[0] * major[2]),
    ];
    let finite = center.iter().chain(&major).all(|v| v.is_finite()) && ratio.is_finite();
    // A ratio over 1 is a major axis that is not the longer one: not an ellipse.
    if !finite || ratio <= 0.0 || ratio > 1.0 + 1e-9 {
        return Plan::Invalid;
    }
    conjugate_ellipse(
        Point::new(center[0], center[1]),
        [major[0], major[1]],
        minor,
        sweep,
    )
}

/// For an extrusion along the Z axis, whether it points down (so the entity's
/// own X axis is the drawing's mirrored); `None` for a tilted one.
pub fn mirrored(normal: [f64; 3]) -> Option<bool> {
    let length = normal.iter().map(|v| v * v).sum::<f64>().sqrt();
    let along = length > 0.0
        && normal[0].abs() <= AXIS_TOLERANCE * length
        && normal[1].abs() <= AXIS_TOLERANCE * length;
    along.then_some(normal[2] < 0.0)
}

/// Whether an entity with this extrusion and height lies in the drawing
/// plane, so that seeing it from above changes nothing but, for a downward
/// extrusion, its mirroring.
pub fn is_flat(normal: [f64; 3], height: f64, scale: f64) -> bool {
    let length = normal.iter().map(|v| v * v).sum::<f64>().sqrt();
    length > 0.0
        && normal[0].abs() <= AXIS_TOLERANCE * length
        && normal[1].abs() <= AXIS_TOLERANCE * length
        && height.abs() <= AXIS_TOLERANCE * scale.abs().max(1.0)
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};

    use super::*;

    const UP: [f64; 3] = [0.0, 0.0, 1.0];
    const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
    const TILT: [f64; 3] = [0.0, -FRAC_1_SQRT_2, FRAC_1_SQRT_2];

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn an_upright_circle_is_unchanged() {
        let plan = plan_of_arc(UP, [3.0, 4.0, 9.0], 2.0, None);
        assert_eq!(
            plan,
            Plan::Shape(Entity::Circle {
                center: Point::new(3.0, 4.0),
                radius: 2.0
            })
        );
    }

    #[test]
    fn a_downward_circle_is_mirrored_in_x() {
        let Plan::Shape(Entity::Circle { center, .. }) =
            plan_of_arc(DOWN, [3.0, 4.0, 0.0], 2.0, None)
        else {
            panic!("expected a circle");
        };
        assert!(close(center.x, -3.0) && close(center.y, 4.0));
    }

    #[test]
    fn a_downward_arc_swaps_its_ends() {
        // A quarter from 0 to 90 degrees mirrored in X is 90 to 180.
        let plan = plan_of_arc(DOWN, [0.0; 3], 1.0, Some((0.0, FRAC_PI_2)));
        let Plan::Shape(Entity::Arc { start, end, .. }) = plan else {
            panic!("expected an arc, got {plan:?}");
        };
        assert!(close(start, FRAC_PI_2) && close(end, PI), "{start} {end}");
    }

    #[test]
    fn a_tilted_circle_is_an_ellipse_in_plan() {
        let Plan::Shape(Entity::Ellipse(e)) = plan_of_arc(TILT, [0.0; 3], 10.0, None) else {
            panic!("expected an ellipse");
        };
        let (major, ratio) = (e.major_axis, e.radius_ratio);
        assert!(close(major.x.hypot(major.y), 10.0));
        assert!(close(ratio, FRAC_1_SQRT_2), "{ratio}");
    }

    #[test]
    fn a_tilted_arc_ends_where_the_circle_point_does() {
        // The point at angle 90 degrees in the OCS, seen from above.
        let ocs = [0.0, 5.0, 0.0];
        let want = plan_point(TILT, ocs).unwrap();
        let Plan::Shape(Entity::Ellipse(e)) =
            plan_of_arc(TILT, [0.0; 3], 5.0, Some((FRAC_PI_2, PI)))
        else {
            panic!("expected an elliptical arc");
        };
        let start = e.start_point();
        assert!(
            close(start.x, want.x) && close(start.y, want.y),
            "{start:?} {want:?}"
        );
    }

    #[test]
    fn a_plane_on_edge_has_no_plan_shape() {
        assert_eq!(
            plan_of_arc([0.0, 1.0, 0.0], [0.0; 3], 1.0, None),
            Plan::EdgeOn
        );
    }

    #[test]
    fn a_zero_extrusion_is_invalid() {
        assert_eq!(plan_of_arc([0.0; 3], [0.0; 3], 1.0, None), Plan::Invalid);
    }

    /// A small deterministic generator, so the tests need no crate and a
    /// failure can be repeated.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }

        fn between(&mut self, low: f64, high: f64) -> f64 {
            low + (high - low) * self.next()
        }

        /// A unit vector no closer than `margin` to the drawing plane's edge-on
        /// or flat extremes: its Z is between `margin` and `1 - margin`.
        fn normal(&mut self, margin: f64) -> [f64; 3] {
            let z = self.between(margin, 1.0 - margin) * if self.next() < 0.5 { -1.0 } else { 1.0 };
            let turn = self.between(0.0, TAU);
            let r = (1.0 - z * z).sqrt();
            [r * turn.cos(), r * turn.sin(), z]
        }
    }

    /// Whether `ends` are the two points `a` and `b`, in either order: an arc
    /// always runs counter-clockwise, so seen mirrored its start is the
    /// original's end.
    fn same_ends(ends: (Point, Point), a: Point, b: Point, scale: f64) -> bool {
        (near(ends.0, a, scale) && near(ends.1, b, scale))
            || (near(ends.0, b, scale) && near(ends.1, a, scale))
    }

    fn near(a: Point, b: Point, scale: f64) -> bool {
        (a.x - b.x).hypot(a.y - b.y) <= 1e-9 * scale.max(1.0)
    }

    #[test]
    fn a_tilted_arc_is_the_plan_view_of_the_3d_arc_for_many_planes() {
        let mut rng = Lcg(0x5eed);
        for case in 0..2000 {
            let normal = rng.normal(0.02);
            let center = [
                rng.between(-50.0, 50.0),
                rng.between(-50.0, 50.0),
                rng.between(-5.0, 5.0),
            ];
            let radius = rng.between(0.1, 40.0);
            let start = rng.between(0.0, TAU);
            let end = start + rng.between(0.1, TAU - 0.1);
            let full = case % 5 == 0;
            let sweep = (!full).then_some((start, end));
            // The same circle point, from the OCS, seen from above.
            let seen = |t: f64| {
                let p = [
                    center[0] + radius * t.cos(),
                    center[1] + radius * t.sin(),
                    center[2],
                ];
                plan_point(normal, p).unwrap()
            };
            let scale = radius + 100.0;
            let Plan::Shape(Entity::Ellipse(e)) = plan_of_arc(normal, center, radius, sweep) else {
                panic!("case {case}: {normal:?} gave no ellipse");
            };
            if full {
                // Every point of the circle lies on the ellipse.
                for k in 0..16 {
                    let p = seen(k as f64 * TAU / 16.0);
                    let found = (0..4000)
                        .map(|j| e.point_at(j as f64 * TAU / 4000.0))
                        .any(|q| near(p, q, scale * 1e3));
                    assert!(found, "case {case}: {p:?} is off the ellipse");
                }
            } else {
                let ends = (e.start_point(), e.end_point());
                assert!(
                    same_ends(ends, seen(start), seen(end), scale),
                    "case {case}: ends"
                );
                assert!(
                    near(e.mid_point(), seen((start + end) / 2.0), scale),
                    "case {case}: the arc runs the wrong way round"
                );
            }
        }
    }

    #[test]
    fn a_tilted_ellipse_is_the_plan_view_of_the_3d_ellipse_for_many_planes() {
        let mut rng = Lcg(0xe11);
        for case in 0..2000 {
            let normal = rng.normal(0.02);
            // A major axis at right angles to the extrusion.
            let side = {
                let across = if normal[2].abs() < 0.9 {
                    [0.0, 0.0, 1.0]
                } else {
                    [1.0, 0.0, 0.0]
                };
                let c = [
                    normal[1] * across[2] - normal[2] * across[1],
                    normal[2] * across[0] - normal[0] * across[2],
                    normal[0] * across[1] - normal[1] * across[0],
                ];
                let l = c.iter().map(|v| v * v).sum::<f64>().sqrt();
                c.map(|v| v / l)
            };
            let other = [
                normal[1] * side[2] - normal[2] * side[1],
                normal[2] * side[0] - normal[0] * side[2],
                normal[0] * side[1] - normal[1] * side[0],
            ];
            let turn = rng.between(0.0, TAU);
            let length = rng.between(0.5, 30.0);
            let major: [f64; 3] =
                std::array::from_fn(|k| length * (turn.cos() * side[k] + turn.sin() * other[k]));
            let ratio = rng.between(0.05, 1.0);
            let center = [
                rng.between(-50.0, 50.0),
                rng.between(-50.0, 50.0),
                rng.between(-5.0, 5.0),
            ];
            let start = rng.between(0.0, TAU);
            let end = start + rng.between(0.1, TAU - 0.1);
            // DXF's minor axis is `ratio` times the extrusion crossed with the major.
            let minor = [
                ratio * (normal[1] * major[2] - normal[2] * major[1]),
                ratio * (normal[2] * major[0] - normal[0] * major[2]),
            ];
            let seen = |t: f64| {
                Point::new(
                    center[0] + t.cos() * major[0] + t.sin() * minor[0],
                    center[1] + t.cos() * major[1] + t.sin() * minor[1],
                )
            };
            let Plan::Shape(Entity::Ellipse(e)) =
                plan_of_ellipse(normal, center, major, ratio, Some((start, end)))
            else {
                panic!("case {case}: {normal:?} gave no ellipse");
            };
            let scale = length + 100.0;
            let ends = (e.start_point(), e.end_point());
            assert!(
                same_ends(ends, seen(start), seen(end), scale),
                "case {case}: ends"
            );
            assert!(
                near(e.mid_point(), seen((start + end) / 2.0), scale),
                "case {case}: the arc runs the wrong way round"
            );
        }
    }

    #[test]
    fn a_flat_arc_is_the_plan_view_of_the_3d_arc_up_or_down() {
        let mut rng = Lcg(0xf1a7);
        for case in 0..500 {
            let normal = if case % 2 == 0 { UP } else { DOWN };
            let center = [rng.between(-50.0, 50.0), rng.between(-50.0, 50.0), 0.0];
            let radius = rng.between(0.1, 40.0);
            let start = rng.between(0.0, TAU);
            let end = start + rng.between(0.1, TAU - 0.1);
            let seen = |t: f64| {
                plan_point(
                    normal,
                    [
                        center[0] + radius * t.cos(),
                        center[1] + radius * t.sin(),
                        0.0,
                    ],
                )
                .unwrap()
            };
            let Plan::Shape(Entity::Arc {
                center: c,
                radius: r,
                start: s,
                end: e,
            }) = plan_of_arc(normal, center, radius, Some((start, end)))
            else {
                panic!("case {case}: an arc");
            };
            let point = |t: f64| Point::new(c.x + r * t.cos(), c.y + r * t.sin());
            let ends = (point(s), point(e));
            assert!(
                same_ends(ends, seen(start), seen(end), 100.0),
                "case {case}: ends"
            );
            let mid = s + (e - s).rem_euclid(TAU) / 2.0;
            assert!(
                near(point(mid), seen((start + end) / 2.0), 100.0),
                "case {case}: direction"
            );
        }
    }

    #[test]
    fn a_plane_almost_edge_on_is_seen_edge_on_not_damaged() {
        // Tilted so far that the plan view is thinner than an ellipse may be.
        for z in [1e-3, 1e-5, 1e-6, 1e-7, 1e-8, 1e-10] {
            let normal = [1.0, 0.0, z];
            let plan = plan_of_arc(normal, [0.0; 3], 5.0, None);
            assert!(
                matches!(plan, Plan::Shape(_) | Plan::EdgeOn),
                "z {z}: {plan:?}"
            );
        }
    }
}
