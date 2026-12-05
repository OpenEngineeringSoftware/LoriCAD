//! The pop-up of the Properties panel's Name row: the blocks of the drawing
//! as thumbnails under a filter, to replace the selected block references
//! with one of them. One click picks a block and closes it; Esc or a click
//! elsewhere closes it with no change.

use eframe::egui::{self, Rect};
use loricad_core::{BlockId, Document, EntityKind};
use loricad_ui::Theme;
use rust_i18n::t;

use crate::blocks_palette::grid::{tile, Size};
use crate::blocks_palette::lists::{self, Tile};
use crate::content_manager::thumbnails::Thumbnails;
use crate::content_manager::Env;

/// Where the pop-up's state is kept between frames.
fn key() -> egui::Id {
    egui::Id::unique("block_pick")
}

/// The pop-up while it is open.
#[derive(Clone, Debug)]
struct Pick {
    /// The Name row it hangs from.
    anchor: Rect,
    /// The block every reference shown inserts, highlighted.
    current: Option<String>,
    /// The type filter of the panel when the row was drawn.
    kind: Option<EntityKind>,
    filter: String,
    /// The filter takes the keyboard on the first frame.
    focus: bool,
    /// The last pass the row was drawn in: a pop-up whose row is gone closes.
    seen: u64,
}

/// The highest a pop-up of thumbnails grows before it scrolls.
const MAX_HEIGHT: f32 = 320.0;
/// The narrowest it gets, so three small thumbnails fit side by side.
const MIN_WIDTH: f32 = 260.0;

/// Called by the row each frame it is drawn: keeps an open pop-up up to
/// date, and opens or closes it when `toggle`.
pub fn row_drawn(
    ctx: &egui::Context,
    anchor: Rect,
    current: Option<&str>,
    kind: Option<EntityKind>,
    toggle: bool,
) {
    let pass = ctx.cumulative_pass_nr();
    let open = ctx.data(|d| d.get_temp::<Pick>(key()));
    // A pop-up whose row was not drawn last frame belongs to another view.
    let open = open.filter(|p| p.seen + 1 >= pass);
    let next = match (open, toggle) {
        (Some(_), true) => None,
        (None, false) => None,
        (Some(p), false) => Some(Pick {
            anchor,
            current: current.map(str::to_owned),
            kind,
            seen: pass,
            ..p
        }),
        (None, true) => Some(Pick {
            anchor,
            current: current.map(str::to_owned),
            kind,
            filter: String::new(),
            focus: true,
            seen: pass,
        }),
    };
    ctx.data_mut(|d| match next {
        Some(p) => {
            d.insert_temp(key(), p);
        }
        None => d.remove::<Pick>(key()),
    });
}

/// Whether the pop-up is open.
pub fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Pick>(key())).is_some()
}

/// The blocks offered: the drawing's named blocks, less those that would
/// hold themselves (`editing`, the block open in the Block Editor, and any
/// block that holds it).
pub fn offered(doc: &Document, editing: Option<BlockId>) -> Vec<Tile> {
    lists::drawing_tiles(doc)
        .into_iter()
        .filter(|t| match (t, editing) {
            (Tile::Drawing { id, .. }, Some(e)) => {
                *id != e && doc.block(*id).is_none_or(|b| !b.holds(e))
            }
            _ => true,
        })
        .collect()
}

/// Draws the pop-up if it is open. Returns the block picked, with the type
/// filter the panel had.
pub fn show(
    ctx: &egui::Context,
    theme: &Theme,
    env: &Env,
    thumbs: &mut Thumbnails,
    editing: Option<BlockId>,
) -> Option<(BlockId, Option<EntityKind>)> {
    let mut pick = ctx.data(|d| d.get_temp::<Pick>(key()))?;
    if pick.seen + 1 < ctx.cumulative_pass_nr() {
        ctx.data_mut(|d| d.remove::<Pick>(key()));
        return None;
    }
    let tiles = lists::filtered(offered(env.document, editing), &pick.filter);
    let width = pick.anchor.width().max(MIN_WIDTH);
    let mut picked = None;
    let area = egui::Area::new(key().with("area"))
        .order(egui::Order::Foreground)
        .fixed_pos(pick.anchor.left_bottom())
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(width);
                let field =
                    loricad_ui::widgets::text_field(ui, theme, &mut pick.filter, &t!("Filter"));
                if pick.focus {
                    field.request_focus();
                    pick.focus = false;
                }
                ui.add_space(4.0);
                if tiles.is_empty() {
                    ui.weak(t!("No block matches the filter."));
                    return;
                }
                egui::ScrollArea::vertical()
                    .max_height(MAX_HEIGHT)
                    .show(ui, |ui| {
                        picked = thumbnails(ui, theme, env, thumbs, &tiles, &pick);
                    });
            });
        });
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let outside = ctx.input(|i| i.pointer.primary_clicked())
        && ctx
            .pointer_latest_pos()
            .is_some_and(|p| !area.response.rect.contains(p) && !pick.anchor.contains(p));
    let kind = pick.kind;
    ctx.data_mut(|d| {
        if picked.is_some() || escape || outside {
            d.remove::<Pick>(key());
        } else {
            d.insert_temp(key(), pick);
        }
    });
    picked.map(|id| (id, kind))
}

/// The thumbnails in rows that wrap; returns the one clicked.
fn thumbnails(
    ui: &mut egui::Ui,
    theme: &Theme,
    env: &Env,
    thumbs: &mut Thumbnails,
    tiles: &[Tile],
    pick: &Pick,
) -> Option<BlockId> {
    let size = Size::of(false);
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for t in tiles {
            let Tile::Drawing { id, name } = t else {
                continue;
            };
            let picture = thumbs.drawing_block(ui.ctx(), env, name, *id);
            let picture = picture.ok().flatten().map(|t| t.id());
            let response = tile(ui, theme, size, name, picture, false).on_hover_text(name.as_str());
            if pick.current.as_deref() == Some(name.as_str()) {
                ui.painter().rect_stroke(
                    response.rect,
                    4.0,
                    egui::Stroke::new(2.0_f32, theme.colors.accent),
                    egui::StrokeKind::Inside,
                );
            }
            if response.clicked() {
                picked = Some(*id);
            }
        }
    });
    picked
}

#[cfg(test)]
#[path = "block_pick_tests.rs"]
mod tests;
