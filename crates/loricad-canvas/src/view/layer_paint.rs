//! Painting a space: from tiles when the drawing is big enough, directly
//! otherwise, with the highlights of the selection live over it. Each place
//! the drawing is painted (the model tab, a viewport, the sheet) is a
//! [`Slot`] with tiles of its own. What is kept and why is in `layer_cache`.

use std::collections::BTreeSet;

use egui::Painter;

use super::*;
use crate::layer_cache::{Inputs, LayerKey, Slot, Tess};

/// What painting one tile reads, besides the view: where to paint, what to
/// show, and how triangles are made.
#[derive(Clone, Copy)]
pub(super) struct Frame<'a> {
    pub(super) painter: &'a Painter,
    /// The canvas the camera is laid on.
    pub(super) rect: Rect,
    pub(super) style: &'a CanvasStyle,
    pub(super) document: &'a Document,
    pub(super) space: Option<LayoutId>,
    pub(super) frozen: &'a [LayerId],
    /// How triangles are made (read from the drawing's context).
    pub(super) tess: &'a Tess,
}

impl View {
    /// The entities of the space being edited in the model tab, but those on
    /// layers frozen there (`Document::active_frozen`).
    pub(super) fn paint_model(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &CanvasStyle,
        document: &Document,
        selection: &BTreeSet<EntityId>,
        hover: Option<EntityId>,
    ) {
        let space = document.active_layout();
        let slot = Slot::Model;
        let args = (painter, rect, style, document);
        let frozen = document.active_frozen();
        self.paint_space(slot, args, space, frozen, selection, hover);
    }

    /// The lines of a space, from tiles or directly, with the highlights of
    /// the selection. The camera is the one to paint through now.
    pub(super) fn paint_space_lines(
        &self,
        slot: Slot,
        (painter, rect, style, document): (&Painter, Rect, &CanvasStyle, &Document),
        space: Option<LayoutId>,
        frozen: &[LayerId],
        selection: &BTreeSet<EntityId>,
        hover: Option<EntityId>,
    ) {
        let cfg = self.cache_config;
        let wanted = cfg.wants(document.objects().len());
        let Some(token) = self.document_token.filter(|_| wanted) else {
            self.clear_tiles();
            return self.paint_entities(
                painter, rect, style, document, space, frozen, selection, hover,
            );
        };
        let ctx = painter.ctx();
        let key = LayerKey::new(Inputs {
            token,
            space,
            frozen,
            canvas: rect,
            line: style.entity,
            point_style: self.point_style,
            lineweights: self.lineweights,
            hidden: self.hidden,
            hidden_cell: self.hidden_cell,
            pixels_per_point: ctx.pixels_per_point(),
            tessellation: ctx.tessellation_options(|o| *o),
        });
        let args = (painter, rect, style, document);
        let (flags, picked) = ((space, frozen), (selection, hover));
        self.paint_space_tiles(slot, args, flags, picked, &key);
    }
}
