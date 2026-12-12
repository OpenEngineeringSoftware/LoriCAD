"""The geometry of an involute spur gear: plain maths, no LoriCAD in it.

Keeping the maths apart from the commands means it can be tested on its own
(`python -m unittest` in this folder) and reused by anything else.

A gear is described by its module (millimetres of pitch diameter per tooth), its
tooth count and its pressure angle. Everything else follows from those three.
"""

import math

MIN_TEETH = 8  # fewer than this and the tooth tips come to a point or cross


def inv(angle):
    """The involute function: tan(a) - a."""
    return math.tan(angle) - angle


class Gear:
    def __init__(self, module, teeth, pressure_angle_deg=20.0):
        if module <= 0:
            raise ValueError("The module must be above zero.")
        if teeth < MIN_TEETH:
            raise ValueError(f"A gear needs at least {MIN_TEETH} teeth.")
        self.module = module
        self.teeth = int(teeth)
        self.alpha = math.radians(pressure_angle_deg)
        self.pitch_radius = module * self.teeth / 2
        self.base_radius = self.pitch_radius * math.cos(self.alpha)
        self.tip_radius = self.pitch_radius + module
        self.root_radius = self.pitch_radius - 1.25 * module
        if self.half_tooth(self.tip_radius) <= 0:
            raise ValueError("The teeth come to a point: use more teeth or a smaller pressure angle.")

    def half_tooth(self, radius):
        """Half the angular width of a tooth at `radius` (radians)."""
        phi = math.acos(min(1.0, self.base_radius / radius))
        return math.pi / (2 * self.teeth) + inv(self.alpha) - inv(phi)

    def outline(self, rotation=0.0, flank_steps=8, arc_steps=3):
        """The outline as a list of (x, y) around (0, 0), to be closed.

        Tooth 0 is centred on the angle `rotation` (radians). Flanks are
        involute curves sampled `flank_steps` times; below the base circle the
        flank runs straight down to the root. The tip and root are sampled
        `arc_steps` times along their circles. Straight segments only, so the
        outline is one ordinary polyline.
        """
        pitch = 2 * math.pi / self.teeth
        start = max(self.base_radius, self.root_radius)
        radii = [start + (self.tip_radius - start) * i / flank_steps for i in range(flank_steps + 1)]
        half_start = self.half_tooth(start)
        half_tip = self.half_tooth(self.tip_radius)
        polar = []
        for k in range(self.teeth):
            centre = rotation + k * pitch
            if self.root_radius < start:  # a straight run down to the root circle
                polar.append((self.root_radius, centre - half_start))
            polar.extend((r, centre - self.half_tooth(r)) for r in radii)
            polar.extend((self.tip_radius, centre - half_tip * (1 - 2 * i / (arc_steps + 1))) for i in range(1, arc_steps + 1))
            polar.extend((r, centre + self.half_tooth(r)) for r in reversed(radii))
            if self.root_radius < start:
                polar.append((self.root_radius, centre + half_start))
            # Along the root circle to the next tooth.
            gap = pitch - 2 * half_start
            polar.extend(
                (self.root_radius, centre + half_start + gap * i / (arc_steps + 1))
                for i in range(1, arc_steps + 1)
            )
        return [(r * math.cos(a), r * math.sin(a)) for r, a in polar]


def centre_distance(first, second):
    """Distance between the centres of two meshing gears of the same module."""
    return first.pitch_radius + second.pitch_radius


def mating_rotation(second_teeth):
    """The rotation of the second gear (placed on the +x side of the first,
    whose tooth 0 points at it) so a tooth of one falls in a space of the other."""
    return math.pi + math.pi / second_teeth
