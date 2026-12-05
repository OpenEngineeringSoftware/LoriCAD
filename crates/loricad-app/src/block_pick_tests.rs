use std::sync::Arc;

use loricad_commands::SetBlocks;
use loricad_core::{Attributes, BlockDef, BlockEntity, BlockId, Entity, Insert, LayerId, Point};

use super::*;
use crate::state::AppState;

fn def(id: u64, name: &str, entities: Vec<BlockEntity>) -> Arc<BlockDef> {
    Arc::new(BlockDef {
        unit: Default::default(),
        id: BlockId(id),
        name: name.into(),
        base: Point::default(),
        description: String::new(),
        entities,
        dynamic: None,
    })
}

fn names(tiles: &[Tile]) -> Vec<&str> {
    tiles.iter().map(Tile::name).collect()
}

#[test]
fn the_blocks_offered_leave_out_any_that_would_hold_itself() {
    let door = def(1, "Door", Vec::new());
    let wall = def(
        2,
        "Wall",
        vec![BlockEntity {
            id: loricad_core::BlockObjectId(1),
            entity: Entity::Insert(Box::new(Insert::new(door.clone(), Point::default()))),
            attrs: Attributes::on_layer(LayerId::DEFAULT),
        }],
    );
    let blocks = vec![door, wall, def(4, "Bed", Vec::new())];
    let mut state = AppState::new();
    state.perform(SetBlocks::new("Block", blocks));
    let doc = state.session().document();
    assert_eq!(names(&offered(doc, None)), ["Bed", "Door", "Wall"]);
    // Editing Door: neither Door nor Wall (which holds it) may go inside it.
    assert_eq!(names(&offered(doc, Some(BlockId(1)))), ["Bed"]);
}

#[test]
fn the_button_opens_and_closes_and_a_row_no_longer_drawn_closes_it() {
    let ctx = egui::Context::default();
    let anchor = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 20.0));
    let frame = |f: &mut dyn FnMut(&egui::Context)| {
        ctx.run_pass(egui::RawInput::default(), |c| f(c))
            .drop_without_applying_deltas();
    };
    frame(&mut |c| row_drawn(c, anchor, Some("Door"), None, true));
    assert!(is_open(&ctx));
    frame(&mut |c| row_drawn(c, anchor, Some("Door"), None, false));
    assert!(is_open(&ctx));
    frame(&mut |c| row_drawn(c, anchor, Some("Door"), None, true));
    assert!(!is_open(&ctx));
    // Opened, then two frames without the row: the next draw does not reopen.
    frame(&mut |c| row_drawn(c, anchor, None, None, true));
    frame(&mut |_| {});
    frame(&mut |_| {});
    frame(&mut |c| row_drawn(c, anchor, None, None, false));
    assert!(!is_open(&ctx));
}
