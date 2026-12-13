//! Things under a pixel across are drawn faint, never left out (issue 550:
//! the leaves of a tree, 1,700 polylines of 0.04 units, vanished when zoomed
//! out because each was too small to draw on its own).

use std::sync::Arc;

use loricad_core::{Attributes, BlockDef, BlockEntity, BlockId, BlockObjectId, Insert, LayerId};

use super::*;

/// `n` polylines of four points, 0.04 units across, in a 13-unit patch.
fn leaves(n: usize) -> Vec<Entity> {
    (0..n)
        .map(|i| {
            let (x, y) = ((i % 40) as f64 * 0.3, (i / 40) as f64 * 0.3);
            Entity::Polyline {
                points: (0..4)
                    .map(|k| Point::new(x + f64::from(k) * 0.01, y + f64::from(k % 2) * 0.04))
                    .collect(),
                closed: false,
                bulges: Vec::new(),
                widths: Vec::new(),
            }
        })
        .collect()
}

/// The same leaves as the pieces of one block reference.
fn tree(n: usize) -> Document {
    let entities = leaves(n)
        .into_iter()
        .enumerate()
        .map(|(i, entity)| BlockEntity {
            id: BlockObjectId(i as u64),
            entity,
            attrs: Attributes::on_layer(LayerId::DEFAULT),
        })
        .collect();
    let block = BlockDef {
        unit: Default::default(),
        id: BlockId(1),
        name: "Tree".into(),
        base: Point::new(0.0, 0.0),
        description: String::new(),
        entities,
        dynamic: None,
    };
    let mut doc = Document::default();
    doc.add(Entity::Insert(Box::new(Insert::new(
        Arc::new(block),
        Point::new(0.0, 0.0),
    ))));
    doc
}

/// Triangles drawn for `doc` with each leaf 0.2 pixels across (zoom 5); the
/// leaves' patch is about 60 pixels wide, so it is on screen.
fn drawn(doc: &Document) -> usize {
    let mut rig = Rig::new(CacheMode::Off, Some((1, 0)));
    rig.view.camera = Camera {
        center: Point::new(6.0, 2.0),
        zoom: 5.0,
        twist: 0.0,
    };
    rig.frame(doc, &none()).len()
}

#[test]
fn polylines_each_under_a_pixel_still_show_together() {
    let blank = drawn(&Document::default());
    let with = drawn(&Document::from_entities(leaves(400)));
    assert!(
        with > blank,
        "{with} triangles with the leaves, {blank} without"
    );
}

#[test]
fn the_pieces_of_a_block_reference_each_under_a_pixel_still_show_together() {
    let blank = drawn(&Document::default());
    let with = drawn(&tree(400));
    assert!(
        with > blank,
        "{with} triangles with the tree, {blank} without"
    );
}
