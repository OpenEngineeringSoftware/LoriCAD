//! A hatch of several areas taken apart into one hatch per area.

use super::{topology, HatchEntity};

impl HatchEntity {
    /// One hatch for each outer boundary, with the islands inside it, in the
    /// order of the outer boundaries, which come first in their hatches. Each
    /// keeps the fill, the style, the objects of its loops and the seed points
    /// inside it. A hatch whose boundary cannot be followed is left whole.
    pub fn separated(&self, tolerance: f64) -> Vec<HatchEntity> {
        let whole = || vec![self.clone()];
        let Ok(contours) = self.contours(tolerance) else {
            return whole();
        };
        if contours.len() > topology::MAX_NESTED_LOOPS {
            return whole();
        }
        let holders = topology::holders(&contours);
        let outer: Vec<usize> = (0..contours.len())
            .filter(|&i| holders[i].is_empty() && topology::has_area(&contours[i]))
            .collect();
        if outer.is_empty() {
            return whole();
        }
        // An island where two outer boundaries overlap goes with the first.
        let inside = |i: usize| outer.iter().position(|o| holders[i].contains(o));
        let homes: Vec<Option<usize>> = (0..contours.len()).map(inside).collect();
        let seed_home = |p| {
            let has = |&o: &usize| topology::contains(&contours[o], p);
            outer.iter().position(has)
        };
        let mut parts: Vec<HatchEntity> = outer
            .iter()
            .map(|&o| HatchEntity {
                loops: vec![self.loops[o].clone()],
                seed_points: Vec::new(),
                ..self.clone()
            })
            .collect();
        for (l, home) in self.loops.iter().zip(homes) {
            if let Some(home) = home {
                parts[home].loops.push(l.clone());
            }
        }
        for seed in &self.seed_points {
            if let Some(home) = seed_home(*seed) {
                parts[home].seed_points.push(*seed);
            }
        }
        parts
    }
}

#[cfg(test)]
mod tests {
    use crate::hatch::testing::*;

    #[test]
    fn each_outer_boundary_takes_its_islands_and_seeds() {
        let loops = vec![
            square(2.0, 2.0, 2.0),
            square(0.0, 0.0, 10.0),
            square(20.0, 0.0, 10.0),
            square(22.0, 2.0, 6.0),
            square(24.0, 4.0, 2.0),
        ];
        let mut h = solid(loops.clone(), HatchStyle::Normal);
        h.seed_points = vec![p(21.0, 1.0), p(1.0, 1.0)];
        let whole = h.area(TOL).unwrap();
        let parts = h.separated(TOL);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].loops, [loops[1].clone(), loops[0].clone()]);
        assert_eq!(parts[1].loops, loops[2..]);
        assert_eq!(parts[0].seed_points, [p(1.0, 1.0)]);
        assert_eq!(parts[1].seed_points, [p(21.0, 1.0)]);
        let sum: f64 = parts.iter().map(|h| h.area(TOL).unwrap()).sum();
        assert!((sum - whole).abs() < 1e-9);
    }

    #[test]
    fn a_hatch_of_one_area_stays_one() {
        let h = solid(nested(4), HatchStyle::Outer);
        assert_eq!(h.separated(TOL), std::slice::from_ref(&h));
        let none = solid(Vec::new(), HatchStyle::Normal);
        assert_eq!(none.separated(TOL), std::slice::from_ref(&none));
    }

    #[test]
    fn boundaries_that_overlap_are_each_filled_whole() {
        let h = solid(
            vec![square(0.0, 0.0, 10.0), square(5.0, 5.0, 10.0)],
            HatchStyle::Normal,
        );
        let parts = h.separated(TOL);
        assert_eq!(parts.len(), 2);
        assert!(parts
            .iter()
            .all(|h| (h.area(TOL).unwrap() - 100.0).abs() < 1e-9));
    }
}
