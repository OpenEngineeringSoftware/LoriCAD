//! The block's name at the top of the Properties panel's Geometry section,
//! read only, when every object shown is a block reference. References to
//! different blocks read "Varies".

use eframe::egui::{self, Align2, FontId, Rect, Ui};
use loricad_core::{Entity, EntityKind};
use loricad_ui::i18n::tr;
use loricad_ui::Theme;
use rust_i18n::t;

use crate::attr_rows::VARIES;
use crate::properties_ui::row_frame;

/// The name the references share: `None` when an entity is not a block
/// reference, `Some(None)` when the references insert different blocks.
pub fn shared_name<'a>(entities: &[&'a Entity]) -> Option<Option<&'a str>> {
    let mut names = entities.iter().map(|e| match e {
        Entity::Insert(i) => Some(i.block.name.as_str()),
        _ => None,
    });
    let first = names.next()??;
    let mut same = true;
    for name in names {
        same &= name? == first;
    }
    Some(same.then_some(first))
}

/// Whether an external reference is among `entities`: its block cannot be
/// replaced from here.
fn has_xref(entities: &[&Entity]) -> bool {
    entities
        .iter()
        .any(|e| matches!(e, Entity::Insert(i) if i.is_xref))
}

/// Draws the row when every entity shown is a block reference, with a "..."
/// button that opens the pop-up of blocks to replace them with (see
/// `block_pick`). `kind` is the panel's type filter.
pub fn show(ui: &mut Ui, theme: &Theme, entities: &[&Entity], kind: Option<EntityKind>) {
    let Some(name) = shared_name(entities) else {
        return;
    };
    let (label, cell) = row_frame(ui, theme, &t!("Name"));
    let button = (!has_xref(entities)).then(|| {
        let side = cell.height() - 4.0;
        Rect::from_min_size(
            egui::pos2(cell.max.x - side - 2.0, cell.min.y + 2.0),
            egui::vec2(side, side),
        )
    });
    let text_end = button.map_or(cell.max.x, |b| b.min.x - 2.0);
    let text_area = Rect::from_min_max(cell.min, egui::pos2(text_end, cell.max.y));
    let varies = tr(VARIES);
    ui.painter_at(text_area).text(
        cell.left_center() + egui::vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        name.unwrap_or(&varies),
        FontId::proportional(theme.font_size_body),
        theme.colors.text_weak,
    );
    let Some(button) = button else {
        return;
    };
    let open = crate::block_pick::is_open(ui.ctx());
    let clicked = dots_button(ui, theme, button, open)
        .on_hover_text(t!("Replace with another block"))
        .clicked();
    crate::block_pick::row_drawn(ui.ctx(), label.union(cell), name, kind, clicked);
}

/// The "..." button: three dots drawn in `rect`, so no font can wrap them,
/// lit while hovered or while its pop-up is `open`.
fn dots_button(ui: &mut Ui, theme: &Theme, rect: Rect, open: bool) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.scope_id().with("block_pick_button"),
        egui::Sense::click(),
    );
    let c = &theme.colors;
    let painter = ui.painter();
    if open || response.hovered() {
        painter.rect_filled(rect, 3.0, c.hover);
    }
    let colour = if open { c.accent } else { c.text };
    for step in [-1.0, 0.0, 1.0] {
        let at = rect.center() + egui::vec2(step * 4.0, 0.0);
        painter.circle_filled(at, 1.4, colour);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::block::BlockDef;
    use loricad_core::{BlockId, Insert, Point};
    use std::sync::Arc;

    fn insert(name: &str) -> Entity {
        let def = Arc::new(BlockDef {
            id: BlockId(1),
            name: name.to_owned(),
            base: Point::new(0.0, 0.0),
            description: String::new(),
            unit: Default::default(),
            entities: Vec::new(),
            dynamic: None,
        });
        Entity::Insert(Box::new(Insert::new(def, Point::new(0.0, 0.0))))
    }

    #[test]
    fn references_to_one_block_share_its_name() {
        let (a, b) = (insert("Door"), insert("Door"));
        assert_eq!(shared_name(&[&a, &b]), Some(Some("Door")));
    }

    #[test]
    fn references_to_different_blocks_vary() {
        let (a, b) = (insert("Door"), insert("Window"));
        assert_eq!(shared_name(&[&a, &b]), Some(None));
    }

    #[test]
    fn no_row_when_something_else_is_shown() {
        let a = insert("Door");
        let line = Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
        };
        assert_eq!(shared_name(&[&a, &line]), None);
        assert_eq!(shared_name(&[]), None);
    }
}
