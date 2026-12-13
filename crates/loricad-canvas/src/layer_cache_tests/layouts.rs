//! A sheet to try the tiles on (see `tiles.rs`): a viewport that shows the
//! model, and lines on the sheet itself.

use super::*;
use crate::Space;
use loricad_core::{Attributes, Layer, LayoutId};

/// A drawing with a sheet whose one viewport shows the model. Lines on the
/// layer called "Hidden" are frozen in that viewport; so are lines drawn on the
/// sheet itself.
pub(super) fn sheet_drawing() -> (Document, LayoutId) {
    let mut doc = drawing(400);
    let hidden = doc.allocate_layer_id();
    doc.push_layer(Layer::new(hidden, "Hidden"));
    for i in 0..30 {
        let at = f64::from(i) * 25.0;
        let line = Entity::Line {
            start: Point::new(at, 305.0),
            end: Point::new(at + 10.0, 290.0),
        };
        doc.add_with(line, Attributes::on_layer(hidden));
    }
    let (layout, mut viewport) = doc.new_layout("Sheet", 297.0, 210.0);
    viewport.set_frozen(&[hidden], true);
    let id = layout.id;
    doc.set_layouts(vec![layout]);
    doc.push_viewport(id, viewport);
    doc.set_active_layout(Some(id));
    for i in 0..40 {
        let at = f64::from(i) * 6.0;
        doc.add(Entity::Line {
            start: Point::new(at, 10.0),
            end: Point::new(at + 3.0, 25.0),
        });
    }
    doc.set_active_layout(None);
    (doc, id)
}

pub(super) fn on_sheet(mode: CacheMode, layout: LayoutId) -> Rig {
    let mut rig = Rig::new(mode, Some((1, 0)));
    rig.view.set_space(Space::Paper(layout));
    rig.pointer = -2000.0;
    rig
}
