//! Selection outlines for groups. These are viewport overlays, never objects.

use std::collections::BTreeSet;

use egui::{Painter, Rect, Shape, Stroke};
use loricad_core::{Bounds, Document, EntityId, Point};

use super::{CanvasStyle, Space, View};

pub(super) struct Frames {
    token: Option<(u64, u64)>,
    space: Space,
    selection: BTreeSet<EntityId>,
    bounds: Vec<Bounds>,
}

impl View {
    pub fn set_show_group_frames(&mut self, show: bool) {
        self.show_group_frames = show;
        if !show {
            self.group_frames = None;
        }
    }

    pub(super) fn paint_group_frames(
        &mut self,
        painter: &Painter,
        rect: Rect,
        style: &CanvasStyle,
        document: &Document,
        selection: &BTreeSet<EntityId>,
    ) {
        if !self.show_group_frames || selection.is_empty() || document.groups().is_empty() {
            self.group_frames = None;
            return;
        }

        let token = self.document_token;
        let valid = self.group_frames.as_ref().is_some_and(|cached| {
            token.is_some()
                && cached.token == token
                && cached.space == self.space
                && &cached.selection == selection
        });
        if !valid {
            self.group_frames = Some(Frames {
                token,
                space: self.space,
                selection: selection.clone(),
                bounds: document.selected_group_bounds(selection),
            });
        }

        let Some(frames) = &self.group_frames else {
            return;
        };
        for Bounds { min, max } in &frames.bounds {
            // Keep a little clearance even for a group of points or collinear lines.
            let minimum = 3.0 / self.camera.zoom;
            let x = ((max.x - min.x) * 0.025).max(minimum);
            let y = ((max.y - min.y) * 0.025).max(minimum);
            let corners = [
                Point::new(min.x - x, min.y - y),
                Point::new(max.x + x, min.y - y),
                Point::new(max.x + x, max.y + y),
                Point::new(min.x - x, max.y + y),
            ]
            .map(|point| self.camera.world_to_screen(point, rect));
            if corners
                .iter()
                .all(|point| point.x.is_finite() && point.y.is_finite())
            {
                painter.add(Shape::closed_line(
                    corners.to_vec(),
                    Stroke::new(1.5_f32, style.selected),
                ));
            }
        }
    }
}
