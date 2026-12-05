//! The File menu behind the badge button, in the style of OpenCalc's.
//!
//! Two columns. The left lists the file commands, with the application
//! commands (Units, Settings, Crash log, Exit) at its foot. The right is a
//! pane: the recent drawings, or the choices under New, Save As, Export and
//! Print, each with a line saying what it does. The left row whose pane is
//! showing takes the pane's tone and joins it, as the active ribbon tab joins
//! the ribbon.
//!
//! It reads the app and says what was picked ([`Pick`]); the caller runs it.
//! Whether it is open is `LoriCADApp::file_menu_open`; which row the cursor
//! is on and which pane shows is view state, kept in egui's memory while it is
//! open.
//!
//! Keys while it is open: Up and Down move, Right enters the pane, Left leaves
//! it, Enter or Space runs, 1 to 9 and 0 open a recent drawing, Escape closes.
//! Alt+F opens it. Typing does not reach the command line while it is open.

use eframe::egui::{self, vec2, CornerRadius, Id, Key, Modifiers, Order, Rect, Stroke};
use loricad_commands::Registry;
use loricad_ui::{icons, key, Theme};

use super::home_page::TemplateList;
use super::LoriCADApp;
use crate::state::AppState;
use crate::templates::Template;

use entries::*;
use keys::icon_of;

mod entries;
mod keys;
mod left;
mod pane;
#[cfg(test)]
mod tests;

/// What the menu asks the app to do.
#[derive(Clone)]
pub(super) enum Pick {
    Command(&'static str),
    /// The index of a recent drawing.
    Recent(usize),
    /// A new drawing from a starter or the user's template.
    Template(Template),
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Col {
    Left,
    Pane,
}

/// What the menu remembers between frames while it is open.
#[derive(Clone, Debug)]
struct View {
    /// The left row whose pane is showing.
    pane: usize,
    /// The highlighted row.
    cursor: Option<(Col, usize)>,
    /// The cursor was last moved by a key, so it shows the focus ring.
    keyboard: bool,
    /// A row the pointer is resting on, and since when.
    dwell: Option<(usize, f64)>,
}

impl Default for View {
    fn default() -> View {
        View {
            pane: OPEN_ROW,
            cursor: None,
            keyboard: false,
            dwell: None,
        }
    }
}

fn view_id() -> Id {
    Id::unique("file-menu-view")
}

/// One row of a pane that runs something.
struct Item {
    icon: char,
    label: String,
    detail: String,
    shortcut: Option<&'static str>,
    enabled: bool,
    pick: Pick,
}

/// What the menu reads while it is drawn.
struct Menu<'a> {
    state: &'a AppState,
    registry: &'a Registry<AppState>,
    templates: &'a TemplateList,
    theme: &'a Theme,
}

impl LoriCADApp {
    /// Open or close the menu: Alt+F, and the badge button. Opening reads the
    /// user's templates folder again.
    pub(super) fn toggle_file_menu(&mut self, ctx: &egui::Context) {
        self.file_menu_open = !self.file_menu_open;
        if self.file_menu_open {
            self.templates
                .refresh(ctx, self.state.templates_dir.clone());
        }
    }

    /// Alt+F opens or closes the menu. Taken before typing is routed to the
    /// command line, which would otherwise be given the F.
    pub(super) fn file_menu_shortcut(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::F)) {
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_))));
            self.toggle_file_menu(ctx);
        }
    }

    /// Draw the menu under `anchor` if it is open, and run what it picked.
    pub(super) fn file_menu(&mut self, ctx: &egui::Context, anchor: Rect) {
        if !self.file_menu_open {
            ctx.data_mut(|d| d.remove::<View>(view_id()));
            return;
        }
        self.templates.collect();
        let mut view: View = ctx.data(|d| d.get_temp(view_id())).unwrap_or_default();
        let m = Menu {
            state: &self.state,
            registry: &self.registry,
            templates: &self.templates,
            theme: &self.theme,
        };
        let mut picks = Vec::new();
        m.keys(ctx, &mut view, &mut picks);

        let radius = m.theme.radius + 2;
        let frame = egui::Frame::new()
            .fill(m.theme.colors.surface)
            .stroke(Stroke::new(1.0_f32, m.theme.colors.border))
            .corner_radius(CornerRadius::same(radius))
            .shadow(ctx.global_style().visuals.popup_shadow)
            .inner_margin(1);
        let area = egui::Area::new(Id::unique("file-menu"))
            .order(Order::Foreground)
            .fixed_pos(anchor.left_bottom() + vec2(0.0, 3.0))
            .constrain(true)
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let height = m.body_height();
                    ui.horizontal_top(|ui| {
                        m.left(ui, &mut view, &mut picks, height);
                        m.pane(ui, &mut view, &mut picks, height, radius);
                    });
                });
            });

        let menu = area.response.rect;
        let outside = ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !menu.contains(p) && !anchor.contains(p))
        });
        if outside {
            picks.push(Pick::Close);
        }
        ctx.data_mut(|d| d.insert_temp(view_id(), view));
        // Typing while it is open is for the menu, not the command line.
        ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_))));
        if let Some(pick) = picks.into_iter().next() {
            self.file_menu_open = false;
            match pick {
                Pick::Command(id) => self.run(id),
                Pick::Recent(i) => self.state.open_recent(i),
                Pick::Template(t) => self.state.new_from_template(&t),
                Pick::Close => {}
            }
        }
    }
}

impl Menu<'_> {
    fn recent(&self) -> Vec<std::path::PathBuf> {
        self.state.recent.paths()
    }

    fn command_enabled(&self, id: &str) -> bool {
        self.registry.is_enabled(id, self.state)
    }

    fn label_of(&self, entry: &Entry) -> String {
        loricad_ui::i18n::tr(entry.label).into_owned()
    }

    fn entry_enabled(&self, e: &Entry) -> bool {
        match (e.run, e.pane) {
            (Some(id), _) => self.command_enabled(id),
            (None, Pane::Choices(choices)) => choices.iter().any(|c| self.command_enabled(c.id)),
            (None, _) => true,
        }
    }

    fn command_item(&self, id: &'static str, detail: &str) -> Item {
        let command = self.registry.get(id);
        Item {
            icon: icon_of(id),
            label: loricad_ui::i18n::tr(command.map_or(id, |c| c.label)).into_owned(),
            detail: loricad_ui::i18n::tr(detail).into_owned(),
            shortcut: command.and_then(|c| c.shortcut),
            enabled: self.command_enabled(id),
            pick: Pick::Command(id),
        }
    }

    /// The rows of the pane of left row `i` that run something.
    fn items(&self, i: usize) -> Vec<Item> {
        match ENTRIES[i].pane {
            Pane::Choices(choices) => choices
                .iter()
                .map(|c| self.command_item(c.id, c.detail))
                .collect(),
            Pane::New => {
                let mut items = vec![self.command_item("file.new", key!("A blank drawing"))];
                items.extend(self.templates.all().map(|t| Item {
                    icon: icons::HOME_TEMPLATE,
                    label: t.name.clone(),
                    detail: match &t.summary {
                        Ok(s) | Err(s) => s.clone(),
                    },
                    shortcut: None,
                    enabled: t.summary.is_ok(),
                    pick: Pick::Template(t.clone()),
                }));
                items
            }
            Pane::Recent | Pane::Keep => Vec::new(),
        }
    }

    /// Whether each row of a column can take the cursor.
    fn enabled(&self, col: Col, pane: usize) -> Vec<bool> {
        match col {
            Col::Left => ENTRIES.iter().map(|e| self.entry_enabled(e)).collect(),
            Col::Pane if ENTRIES[pane].pane == Pane::Recent => vec![true; self.recent().len()],
            Col::Pane => self.items(pane).iter().map(|i| i.enabled).collect(),
        }
    }

    /// Tall enough for the left column and for the recent files, so the menu
    /// keeps its size as the pane changes.
    fn body_height(&self) -> f32 {
        let left = PAD * 2.0 + ROW_H * ENTRIES.len() as f32 + DIVIDER_H;
        let recent = HEAD_H + RECENT_H * self.recent().len().clamp(3, RECENT_SHOWN) as f32 + PAD;
        left.max(recent)
    }
}
