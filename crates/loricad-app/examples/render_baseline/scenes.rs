//! The drawings the baseline measures, made by hand so runs are comparable.

use eframe::egui::Color32;
use loricad_canvas::CanvasStyle;
use loricad_core::{Entity, Point};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }
}

pub fn mixed(n: usize) -> Vec<Entity> {
    let mut rng = Lcg(42);
    (0..n)
        .map(|i| {
            let (x, y) = (rng.next() * 10_000.0, rng.next() * 6_000.0);
            let size = 20.0 + rng.next() * 180.0;
            match i % 3 {
                0 => Entity::Line {
                    start: Point::new(x, y),
                    end: Point::new(x + size, y + rng.next() * size - size / 2.0),
                },
                1 => Entity::Circle {
                    center: Point::new(x, y),
                    radius: size / 2.0,
                },
                _ => Entity::Rectangle {
                    min: Point::new(x, y),
                    max: Point::new(x + size, y + size * 0.6),
                },
            }
        })
        .collect()
}

fn polyline(points: Vec<Point>) -> Entity {
    Entity::Polyline {
        points,
        closed: false,
        bulges: Vec::new(),
        widths: Vec::new(),
    }
}

/// Issue 550: `n` tiny polylines (0.04 units) in a 13-unit patch, like the
/// leaves of the "magic tree".
pub fn foliage(n: usize) -> Vec<Entity> {
    let mut rng = Lcg(5);
    (0..n)
        .map(|_| {
            let (x, y) = (92.0 + rng.next() * 13.0, 151.0 + rng.next() * 13.0);
            polyline(
                (0..4)
                    .map(|_| Point::new(x + rng.next() * 0.04, y + rng.next() * 0.04))
                    .collect(),
            )
        })
        .collect()
}

/// `n` polylines of `vertices` points each, random walks about a spot.
pub fn long_polylines(n: usize, vertices: usize) -> Vec<Entity> {
    let mut rng = Lcg(9);
    (0..n)
        .map(|_| {
            let mut at = Point::new(rng.next() * 10_000.0, rng.next() * 6_000.0);
            polyline(
                (0..vertices)
                    .map(|_| {
                        at = Point::new(at.x + rng.next() * 0.4, at.y + (rng.next() - 0.5) * 0.8);
                        at
                    })
                    .collect(),
            )
        })
        .collect()
}

pub fn style() -> CanvasStyle {
    CanvasStyle {
        background: Color32::from_rgb(0x25, 0x25, 0x25),
        surround: Color32::from_rgb(0x16, 0x16, 0x16),
        crosshair: Color32::from_gray(215),
        grid_minor: Color32::from_white_alpha(18),
        grid_major: Color32::from_white_alpha(36),
        axis_x: Color32::GRAY,
        axis_y: Color32::GRAY,
        entity: Color32::WHITE,
        hover: Color32::from_rgba_unmultiplied(20, 115, 230, 60),
        selected: Color32::LIGHT_BLUE,
        selected_glow: Color32::from_rgba_unmultiplied(20, 115, 230, 120),
        snap: Color32::YELLOW,
        window: Color32::LIGHT_BLUE,
        crossing: Color32::LIGHT_GREEN,
    }
}
