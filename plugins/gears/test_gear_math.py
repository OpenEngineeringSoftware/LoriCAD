"""Tests for gear_math.py. Run with `python -m unittest` in this folder."""

import math
import unittest

from gear_math import Gear, centre_distance, mating_rotation


class GearTests(unittest.TestCase):
    def test_standard_radii(self):
        g = Gear(2.0, 20, 20.0)
        self.assertAlmostEqual(g.pitch_radius, 20.0)
        self.assertAlmostEqual(g.tip_radius, 22.0)
        self.assertAlmostEqual(g.root_radius, 17.5)
        self.assertAlmostEqual(g.base_radius, 20 * math.cos(math.radians(20)))

    def test_outline_stays_between_root_and_tip(self):
        g = Gear(2.0, 20)
        radii = [math.hypot(x, y) for x, y in g.outline()]
        self.assertAlmostEqual(min(radii), g.root_radius, places=6)
        self.assertAlmostEqual(max(radii), g.tip_radius, places=6)

    def test_tooth_is_half_the_pitch_at_the_pitch_circle(self):
        g = Gear(3.0, 30)
        self.assertAlmostEqual(g.half_tooth(g.pitch_radius), math.pi / 60)

    def test_point_count(self):
        g = Gear(1.0, 12)
        per_tooth = len(g.outline()) / 12
        self.assertEqual(per_tooth, int(per_tooth))

    def test_small_root_circle_below_base(self):
        # 12 teeth at 20 degrees: the root circle is under the base circle.
        g = Gear(1.0, 12)
        self.assertLess(g.root_radius, g.base_radius)
        self.assertEqual(len(g.outline()), 12 * (1 + 9 + 3 + 9 + 1 + 3))

    def test_refuses_too_few_teeth_and_bad_module(self):
        with self.assertRaises(ValueError):
            Gear(2.0, 5)
        with self.assertRaises(ValueError):
            Gear(0.0, 20)

    def test_pair_meshes(self):
        a, b = Gear(2.0, 20), Gear(2.0, 30)
        self.assertAlmostEqual(centre_distance(a, b), 50.0)
        # Tooth 0 of `a` points at `b`; `b` must have a space there, so its
        # tooth 0 sits half a pitch away from the line between the centres.
        self.assertAlmostEqual(mating_rotation(30) - math.pi, math.pi / 30)


if __name__ == "__main__":
    unittest.main()
