//! The middle of the window: the blocks of the chosen place, as thumbnails or
//! a list, with the bar for typing a name above them.

use eframe::egui::{self, Align2};
use loricad_content::blocks_payload::folder;
use loricad_content::library::BlockInfo;
use loricad_ui::{icon_set, icons, Theme};

use super::actions::Action;
use super::block_menu::library_menu;
use super::list::{empty_state, list_header, list_row, list_widths, shown_folder};
use super::snapshot::Snapshot;
use super::tree::drop_target;
use super::{Editing, Env, Place, Selected, View, Window};
use loricad_ui::i18n::tr;
use loricad_ui::key;
use rust_i18n::t;

const TILE: egui::Vec2 = egui::vec2(128.0, 106.0);
const PICTURE: egui::Vec2 = egui::vec2(112.0, 70.0);

impl Window {
    pub(super) fn contents_pane(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        env: &Env,
        snap: &Snapshot,
        actions: &mut Vec<Action>,
    ) {
        if let Some(problem) = &snap.problem {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(problem);
                ui.weak(t!(
                    "Choose the folder on Settings > Files > Block library folder."
                ));
            });
            return;
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(self.title(snap))
                    .size(theme.font_size_heading)
                    .color(theme.colors.text),
            );
        });
        self.edit_bar(ui, actions);
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if snap.searching || !matches!(self.place, Place::Drawing | Place::Trash) {
                    self.library_items(ui, theme, env, snap, actions);
                } else if self.place == Place::Drawing {
                    self.drawing_items(ui, theme, env, snap, actions);
                } else {
                    self.trash_items(ui, theme, snap, actions);
                }
            });
    }

    fn title(&self, snap: &Snapshot) -> String {
        if snap.searching {
            return match self.search.trim() {
                "" => t!("Blocks that match the filters").into_owned(),
                words => t!("Search results for \"%{words}\"", words = words).into_owned(),
            };
        }
        match &self.place {
            Place::Mine(path) if path.is_empty() => t!("My blocks").into_owned(),
            Place::Mine(path) => format!("My blocks / {}", path.replace('/', " / ")),
            Place::Drawing => t!("Blocks in this drawing").into_owned(),
            Place::Favourites => t!("Favourites").into_owned(),
            Place::Recent => t!("Recent").into_owned(),
            Place::Trash => t!("Trash (kept for 30 days)").into_owned(),
            Place::Patterns(_) | Place::Linetypes(_) => String::new(),
        }
    }

    /// The row for typing a folder or block name.
    fn edit_bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let Some(editing) = &mut self.editing else {
            return;
        };
        // A block is renamed in its details, where its name is.
        let (label, text) = match editing {
            Editing::NewFolder { text, .. } => (key!("New folder name"), text),
            Editing::RenameFolder { text, .. } => (key!("Folder name"), text),
            Editing::RenameBlock { .. } | Editing::RenameDrawingBlock { .. } => return,
        };
        let (mut accept, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            ui.label(tr(label));
            // Read before the field: on Enter it gives up the focus it is
            // given again below, so it never reports having lost it.
            let id = egui::Id::unique("content_manager_folder_name");
            let typing_here = ui.memory(|m| m.has_focus(id));
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add(egui::TextEdit::singleline(text).id(id).desired_width(200.0))
                .request_focus();
            accept = ui.button(t!("OK")).clicked() || (typing_here && enter);
            cancel =
                ui.button(t!("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
        if cancel {
            actions.push(Action::Edit(None));
        } else if accept {
            let name = text.trim().to_owned();
            actions.push(match editing {
                Editing::NewFolder { parent, .. } => Action::NewFolder(folder::join(parent, &name)),
                Editing::RenameFolder { path, .. } => {
                    Action::RenameFolder(path.clone(), folder::join(folder::parent(path), &name))
                }
                Editing::RenameBlock { .. } | Editing::RenameDrawingBlock { .. } => return,
            });
        }
    }

    fn library_items(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        env: &Env,
        snap: &Snapshot,
        actions: &mut Vec<Action>,
    ) {
        let folders: &[String] = if snap.searching {
            &[]
        } else {
            &snap.subfolders
        };
        if folders.is_empty() && snap.shown.is_empty() {
            let text = match &self.place {
                Place::Favourites => key!("No favourites yet: pick a block and choose Favourite."),
                Place::Recent => key!("Blocks you insert are listed here."),
                _ => key!("Nothing here yet. Add blocks with Add to library."),
            };
            empty_state(ui, theme, snap.narrowed, text);
            return;
        }
        match self.view {
            View::Grid => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    for path in folders {
                        let go = tile(ui, theme, folder::name(path), false, Picture::Folder);
                        drop_target(ui, theme, &go, path, actions);
                        if go.double_clicked() {
                            actions.push(Action::Go(Place::Mine(path.clone())));
                        }
                    }
                    for block in &snap.shown {
                        self.block_tile(ui, theme, env, block, actions);
                    }
                });
            }
            View::List => {
                let widths = list_widths(ui);
                list_header(
                    ui,
                    theme,
                    widths,
                    [key!("Name"), key!("Folder"), key!("Tags")],
                );
                for path in folders {
                    let kind = t!("Folder");
                    let row = list_row(
                        ui,
                        theme,
                        widths,
                        false,
                        [folder::name(path), &kind, ""],
                        Some(icons::CONTENT_FOLDER),
                    );
                    drop_target(ui, theme, &row, path, actions);
                    if row.double_clicked() {
                        actions.push(Action::Go(Place::Mine(path.clone())));
                    }
                }
                for block in &snap.shown {
                    self.block_row(ui, theme, widths, block, actions);
                }
            }
        }
    }

    fn block_tile(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        env: &Env,
        block: &BlockInfo,
        actions: &mut Vec<Action>,
    ) {
        let selected = self.selected == Selected::Block(block.id);
        let texture = self.thumbs.library_block(ui.ctx(), env, block.id);
        let picture = match &texture {
            Ok(Some(t)) => Picture::Texture(t),
            Ok(None) => Picture::Empty,
            Err(()) => Picture::Pending,
        };
        let label = if block.favourite {
            format!("\u{2605} {}", block.name)
        } else {
            block.name.clone()
        };
        let response = tile(ui, theme, &label, selected, picture);
        self.block_interactions(&response, block, actions);
    }

    fn block_row(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        widths: [f32; 2],
        block: &BlockInfo,
        actions: &mut Vec<Action>,
    ) {
        let selected = self.selected == Selected::Block(block.id);
        let folder = shown_folder(&block.folder);
        let icon = block.favourite.then_some(icons::CONTENT_FAVOURITE);
        let tags = block.tags.join(", ");
        let response = list_row(
            ui,
            theme,
            widths,
            selected,
            [&block.name, &folder, &tags],
            icon,
        );
        self.block_interactions(&response, block, actions);
    }

    /// Click to choose, double-click to insert, drag to a folder, right-click
    /// for the menu.
    fn block_interactions(
        &self,
        response: &egui::Response,
        block: &BlockInfo,
        actions: &mut Vec<Action>,
    ) {
        if response.clicked() {
            actions.push(Action::Select(Selected::Block(block.id)));
        }
        if response.double_clicked() {
            actions.push(Action::Insert(block.id));
        }
        if response.drag_started() {
            response.dnd_set_drag_payload(block.id);
        }
        let (id, name, favourite) = (block.id, block.name.clone(), block.favourite);
        response.context_menu(|ui| library_menu(ui, id, &name, favourite, actions));
    }

    fn trash_items(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        snap: &Snapshot,
        actions: &mut Vec<Action>,
    ) {
        if snap.trash.is_empty() {
            empty_state(ui, theme, snap.narrowed, key!("The Trash is empty."));
            return;
        }
        if ui.button(t!("Empty Trash")).clicked() {
            actions.push(Action::EmptyTrash);
        }
        ui.add_space(4.0);
        let widths = list_widths(ui);
        list_header(ui, theme, widths, [key!("Name"), key!("Deleted from"), ""]);
        for item in &snap.trash {
            let selected = self.selected == Selected::Trashed(item.id);
            let from = shown_folder(&item.folder);
            let response = list_row(ui, theme, widths, selected, [&item.name, &from, ""], None);
            if response.clicked() {
                actions.push(Action::Select(Selected::Trashed(item.id)));
            }
            if response.double_clicked() {
                actions.push(Action::Restore(item.id));
            }
        }
    }
}

/// What a tile shows above its name.
pub(super) enum Picture<'a> {
    Texture(&'a egui::TextureHandle),
    /// Nothing to draw (an empty block, or one too detailed).
    Empty,
    /// Not made yet this frame.
    Pending,
    Folder,
    /// A hatch pattern, drawn from its definition.
    /// At its real size when the flag is set (see `hatch_thumbs::paint_def`).
    Hatch(&'a loricad_core::hatch::PatternDef, bool),
    /// Drawn by the kind it shows, in the area given, in the colour given.
    Painted(&'a dyn Fn(&egui::Painter, egui::Rect, egui::Color32)),
}

/// One block or folder: a picture over a name, highlighted when chosen.
pub(super) fn tile(
    ui: &mut egui::Ui,
    theme: &Theme,
    label: &str,
    selected: bool,
    picture: Picture,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(TILE, egui::Sense::click_and_drag());
    let c = &theme.colors;
    let fill = if selected {
        c.accent.gamma_multiply(0.45)
    } else if response.hovered() {
        c.hover
    } else {
        c.panel_raised
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, fill);
    if selected {
        painter.rect_stroke(
            rect,
            4.0,
            egui::Stroke::new(1.0_f32, c.accent),
            egui::StrokeKind::Inside,
        );
    }
    let area = egui::Rect::from_min_size(
        rect.min + egui::vec2((TILE.x - PICTURE.x) / 2.0, 6.0),
        PICTURE,
    );
    match picture {
        Picture::Texture(texture) => {
            painter.image(
                texture.id(),
                area,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        Picture::Hatch(def, true_size) => {
            painter.rect_filled(area, 2.0, c.canvas_bg);
            let square =
                egui::Rect::from_center_size(area.center(), egui::Vec2::splat(area.height() - 6.0));
            crate::hatch_thumbs::paint_def(painter, square, def, c.text, true_size);
        }
        Picture::Painted(paint) => {
            painter.rect_filled(area, 2.0, c.canvas_bg);
            paint(painter, area.shrink(3.0), c.text);
        }
        Picture::Folder => {
            let (at, icon, weak) = (area.center(), icons::CONTENT_FOLDER, c.text_weak);
            icon_set::paint(painter, at, Align2::CENTER_CENTER, icon, 40.0, weak);
        }
        Picture::Empty | Picture::Pending => {
            painter.rect_filled(area, 2.0, c.canvas_bg);
            let note = if matches!(picture, Picture::Empty) {
                t!("no preview")
            } else {
                "".into()
            };
            painter.text(
                area.center(),
                egui::Align2::CENTER_CENTER,
                note,
                egui::FontId::proportional(theme.font_size_small),
                c.text_weak,
            );
        }
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_owned(),
        egui::FontId::proportional(theme.font_size_small + 1.0),
        c.text,
    );
    job.wrap = egui::text::TextWrapping {
        max_width: TILE.x - 10.0,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('\u{2026}'),
    };
    let galley = painter.layout_job(job);
    let at = egui::pos2(
        rect.center().x - galley.size().x / 2.0,
        rect.max.y - galley.size().y - 6.0,
    );
    painter.galley(at, galley, c.text);
    response.on_hover_text(label)
}
