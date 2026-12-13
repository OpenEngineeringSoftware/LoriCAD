//! Making the next zoom's tiles while the view stands still (see
//! `layer_cache/ahead.rs`): a wheel notch is a fixed factor about the pointer,
//! so the camera of the next notch, in and out, can be told from the pointer
//! and the factor of the last one.

use egui::{Pos2, Rect};
use loricad_core::{EntityId, LayerId, LayoutId};
use std::collections::BTreeSet;
use std::sync::Arc;

use super::tile_pool::{TileJob, TilePool};
use super::{CanvasStyle, View};
use crate::camera::Camera;
use crate::layer_cache::{LayerKey, Place, Slot, Tess};

/// What is known of the wheel: where the pointer is and how far a notch zooms.
#[derive(Default)]
pub(super) struct Guess {
    pointer: Option<Pos2>,
    notch: Option<f64>,
}

impl Guess {
    pub fn point_at(&mut self, pointer: Option<Pos2>) {
        self.pointer = pointer;
    }

    /// A zoom of `factor` was made: a notch is as far as that.
    pub fn learn(&mut self, factor: f64) {
        let size = factor.max(1.0 / factor);
        if size.is_finite() && size > 1.0 && size < 4.0 {
            self.notch = Some(size);
        }
    }

    /// The cameras of the next notch in and out from `camera`, if both are
    /// known and differ from it.
    fn cameras(&self, camera: &Camera, rect: Rect) -> Vec<Camera> {
        let (Some(pointer), Some(notch)) = (self.pointer, self.notch) else {
            return Vec::new();
        };
        if !rect.contains(pointer) {
            return Vec::new();
        }
        [notch, 1.0 / notch]
            .into_iter()
            .filter_map(|factor| {
                let mut next = *camera;
                next.zoom_at(pointer, rect, factor);
                (next.zoom.to_bits() != camera.zoom.to_bits()).then_some(next)
            })
            .collect()
    }
}

/// What a job reads that does not change from tile to tile.
pub(super) struct Shared<'a> {
    pub place: Place,
    pub token: (u64, u64),
    pub scale: f32,
    pub style: &'a CanvasStyle,
    pub space: Option<LayoutId>,
    pub frozen: &'a [LayerId],
    pub tess: &'a Tess,
    pub document: Arc<loricad_core::Document>,
}

impl View {
    /// Ask the threads, if they have nothing else to do, for the tiles on
    /// screen at the next zoom in and out.
    pub(super) fn make_ahead(
        &self,
        pool: &TilePool,
        store: &mut crate::layer_cache::TileStore,
        (rect, shown): (Rect, Rect),
        key: &LayerKey,
        shared: &Shared<'_>,
    ) {
        if shared.place.slot != Slot::Model || shared.place.selected.is_some() {
            return;
        }
        let cameras = self.zoom_guess.cameras(&self.camera, rect);
        if cameras.is_empty() {
            return;
        }
        store.plan_ahead(&cameras, key, rect, shared.scale);
        let mut jobs = Vec::new();
        for g in store.ahead() {
            for c in g.wanted(&g.camera, rect, shown).visible {
                if g.entry(c).is_some_and(|e| e.token == shared.token) {
                    continue;
                }
                jobs.push(TileJob {
                    place: shared.place,
                    only: None::<Arc<BTreeSet<EntityId>>>,
                    generation: g.id,
                    token: shared.token,
                    coord: c,
                    document: shared.document.clone(),
                    camera: g.camera,
                    rect: g.rect,
                    tile: g.rect_of(c),
                    scale: shared.scale,
                    hidden: self.hidden,
                    hidden_cell: self.hidden_cell,
                    point_style: self.point_style,
                    lineweights: self.lineweights,
                    style: shared.style.clone(),
                    space: shared.space,
                    frozen: shared.frozen.to_vec(),
                    tess: shared.tess.clone(),
                });
            }
        }
        if !jobs.is_empty() {
            pool.ask(jobs);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::Point;

    fn camera() -> Camera {
        Camera {
            center: Point::new(0.0, 0.0),
            zoom: 2.0,
            twist: 0.0,
        }
    }

    #[test]
    fn the_next_notch_in_and_out_is_told_from_the_pointer_and_the_last_notch() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut guess = Guess::default();
        assert!(
            guess.cameras(&camera(), rect).is_empty(),
            "no notch seen yet"
        );
        guess.learn(1.0 / 1.2);
        guess.point_at(Some(Pos2::new(400.0, 300.0)));
        let next = guess.cameras(&camera(), rect);
        assert_eq!(next.len(), 2);
        assert!((next[0].zoom - 2.4).abs() < 1e-9 && (next[1].zoom - 2.0 / 1.2).abs() < 1e-9);
        guess.point_at(Some(Pos2::new(-5.0, 300.0)));
        assert!(
            guess.cameras(&camera(), rect).is_empty(),
            "pointer off the canvas"
        );
    }
}
