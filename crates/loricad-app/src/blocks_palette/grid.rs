//! The palette's thumbnails: a picture over a name, small or large. One
//! click inserts; the right-click menu offers the rest.

use eframe::egui;
use loricad_ui::Theme;
use rust_i18n::t;

use loricad_content::library::BlockInfo;
use loricad_core::BlockId;

use super::lists::Tile;
use super::{Palette, Renaming, Request};
use crate::block_export::Exported;
use crate::content_manager::thumbnails::Thumbnails;
use crate::content_manager::Env as LibraryEnv;

/// A tile's size and the picture's within it.
#[derive(Clone, Copy)]
pub struct Size {
    tile: egui::Vec2,
    picture: egui::Vec2,
}

impl Size {
    pub fn of(large: bool) -> Size {
        let side = if large { 104.0 } else { 60.0 };
        Size {
            tile: egui::vec2(side + 12.0, side + 28.0),
            picture: egui::vec2(side, side),
        }
    }
}

/// The tiles, in rows that wrap.
#[allow(clippy::too_many_arguments)]
pub fn tiles(
    ui: &mut egui::Ui,
    theme: &Theme,
    env: &LibraryEnv,
    thumbs: &mut Thumbnails,
    tiles: &[Tile],
    size: Size,
    palette: &mut Palette,
    requests: &mut Vec<Request>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for t in tiles {
            match t {
                Tile::Drawing { id, name } => {
                    let picture = thumbs.drawing_block(ui.ctx(), env, name, *id);
                    let picture = picture.ok().flatten().map(|t| t.id());
                    let response = tile(ui, theme, size, name, picture, false);
                    let response = response.on_hover_text(name.as_str());
                    let editing = palette.renaming.as_ref().is_some_and(|r| r.id == *id);
                    if editing {
                        name_field(ui, size, response.rect, palette, requests);
                    } else if response.clicked() {
                        requests.push(Request::Insert(name.clone()));
                    }
                    response.context_menu(|ui| drawing_menu(ui, *id, name, palette, requests));
                }
                Tile::Library { info, in_drawing } => {
                    let picture = thumbs.library_block(ui.ctx(), env, info.id);
                    let picture = picture.ok().flatten().map(|t| t.id());
                    let response = tile(ui, theme, size, &info.name, picture, *in_drawing);
                    let mut tip = vec![info.name.clone()];
                    if !info.description.trim().is_empty() {
                        tip.push(info.description.trim().to_owned());
                    }
                    if *in_drawing {
                        tip.push(t!("In the library and in the drawing").into_owned());
                    }
                    let tip = tip.join(NEWLINE);
                    let response = response.on_hover_text(tip);
                    if response.clicked() {
                        requests.push(Request::InsertLibrary(info.id));
                    }
                    response.context_menu(|ui| library_menu(ui, info, requests));
                }
            }
        }
    });
}

/// The right-click menu of a library block.
fn library_menu(ui: &mut egui::Ui, info: &BlockInfo, requests: &mut Vec<Request>) {
    if ui.button(t!("Insert")).clicked() {
        requests.push(Request::InsertLibrary(info.id));
        ui.close();
    }
    let favourite = if info.favourite {
        t!("Remove from favourites")
    } else {
        t!("Add to favourites")
    };
    if ui.button(favourite).clicked() {
        requests.push(Request::Favourite(info.id, !info.favourite));
        ui.close();
    }
    if ui.button(t!("Show in the Content Manager")).clicked() {
        requests.push(Request::ShowInManager(info.id));
        ui.close();
    }
    if ui.button(t!("Export...")).clicked() {
        requests.push(Request::Export(Exported::Library(info.id)));
        ui.close();
    }
}

/// The right-click menu of a block of the drawing.
fn drawing_menu(
    ui: &mut egui::Ui,
    id: BlockId,
    name: &str,
    palette: &mut Palette,
    requests: &mut Vec<Request>,
) {
    if ui.button(t!("Insert")).clicked() {
        requests.push(Request::Insert(name.to_owned()));
        ui.close();
    }
    if ui.button(t!("Rename")).clicked() {
        palette.status.clear();
        palette.renaming = Some(Renaming {
            id,
            text: name.to_owned(),
            focused: false,
        });
        ui.close();
    }
    if ui.button(t!("Edit Block")).clicked() {
        requests.push(Request::Edit(id));
        ui.close();
    }
    if ui.button(t!("Add to library")).clicked() {
        requests.push(Request::AddToLibrary(name.to_owned()));
        ui.close();
    }
    if ui.button(t!("Export...")).clicked() {
        requests.push(Request::Export(Exported::Drawing(name.to_owned())));
        ui.close();
    }
}

/// The name being typed, over the tile's label. Enter renames; Escape or a
/// click elsewhere leaves the name as it was.
fn name_field(
    ui: &mut egui::Ui,
    size: Size,
    tile: egui::Rect,
    palette: &mut Palette,
    requests: &mut Vec<Request>,
) {
    let Some(renaming) = palette.renaming.as_mut() else {
        return;
    };
    let rect = egui::Rect::from_min_size(
        egui::pos2(tile.min.x, tile.max.y - 22.0),
        egui::vec2(size.tile.x, 22.0),
    );
    let field = ui.put(rect, egui::TextEdit::singleline(&mut renaming.text));
    if !renaming.focused {
        field.request_focus();
        renaming.focused = true;
    } else if field.lost_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            requests.push(Request::Rename(renaming.id, renaming.text.clone()));
            // Kept open until the app answers: a refusal leaves it to fix.
            renaming.focused = false;
        } else {
            palette.renaming = None;
            palette.status.clear();
        }
    }
}

/// One block: its picture over its name, lit when the pointer is on it.
pub(crate) fn tile(
    ui: &mut egui::Ui,
    theme: &Theme,
    size: Size,
    name: &str,
    picture: Option<egui::TextureId>,
    in_drawing: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size.tile, egui::Sense::click());
    let c = &theme.colors;
    let painter = ui.painter();
    let fill = if response.hovered() {
        c.hover
    } else {
        c.panel_raised
    };
    painter.rect_filled(rect, 4.0, fill);
    let area = egui::Rect::from_min_size(
        rect.min + egui::vec2((size.tile.x - size.picture.x) / 2.0, 6.0),
        size.picture,
    );
    match picture {
        Some(texture) => {
            let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(texture, area, whole, egui::Color32::WHITE);
        }
        None => {
            painter.rect_filled(area, 2.0, c.canvas_bg);
        }
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.to_owned(),
        egui::FontId::proportional(theme.font_size_small),
        c.text,
    );
    job.wrap = egui::text::TextWrapping {
        max_width: size.tile.x - 8.0,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('\u{2026}'),
    };
    let galley = painter.layout_job(job);
    let at = egui::pos2(
        rect.center().x - galley.size().x / 2.0,
        rect.max.y - galley.size().y - 5.0,
    );
    painter.galley(at, galley, c.text);
    if in_drawing {
        // A green dot in the corner: the drawing has this block already.
        let dot = egui::pos2(rect.max.x - 8.0, rect.min.y + 8.0);
        painter.circle_filled(dot, 4.0, IN_DRAWING);
        painter.circle_stroke(dot, 4.0, egui::Stroke::new(1.0_f32, c.panel_bg));
    }
    response
}

/// Between the lines of a tooltip.
const NEWLINE: &str = "\n";

/// The dot on a library block the drawing has already.
const IN_DRAWING: egui::Color32 = egui::Color32::from_rgb(60, 190, 90);
