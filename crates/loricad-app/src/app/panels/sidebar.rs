//! Quick access to the dockable tools around the drawing.

use eframe::egui::{self, vec2, Align2, Rect, Sense, Ui};
use loricad_ui::{i18n::tr, icon_set, icons, menu, widgets, Theme};
use rust_i18n::t;

use super::LoriCADApp;
use crate::dock::{self, DockEdge, LayoutRequest, PanelTab, PluginTab};

const WIDTH: f32 = 34.0;
const AVAILABLE: [PanelTab; 7] = [
    PanelTab::Properties,
    PanelTab::Layers,
    PanelTab::Blocks,
    PanelTab::Xrefs,
    PanelTab::CommandLine,
    PanelTab::Assistant,
    PanelTab::PluginPanels,
];

fn panel_icon(panel: PanelTab) -> char {
    match panel {
        PanelTab::Properties => icons::SIDEBAR_PROPERTIES,
        PanelTab::Layers => icons::SIDEBAR_LAYERS,
        PanelTab::Blocks => icons::SIDEBAR_BLOCKS,
        PanelTab::Xrefs => icons::SIDEBAR_XREFS,
        PanelTab::CommandLine => icons::SIDEBAR_COMMAND,
        PanelTab::Assistant => icons::SIDEBAR_ASSISTANT,
        _ => icons::SIDEBAR_PLUGIN,
    }
}

impl LoriCADApp {
    pub(super) fn panel_sidebar(&mut self, root: &mut Ui) {
        let plugins = self.state.automation.plugin_hub.panels();
        let available = AVAILABLE
            .into_iter()
            .map(|panel| (panel, tr(panel.title()).into_owned()))
            .chain(plugins.iter().filter(|panel| panel.tab).map(|panel| {
                (
                    PanelTab::Plugin(PluginTab::new(&panel.port.id, &panel.id)),
                    panel.title.clone(),
                )
            }))
            .collect::<Vec<_>>();

        let hidden_id = egui::Id::unique("sidebar_hidden_panels");
        let ctx = root.ctx().clone();
        let mut hidden = ctx.data(|data| {
            data.get_temp::<Vec<(usize, PanelTab)>>(hidden_id)
                .unwrap_or_default()
        });
        hidden.retain(|(_, panel)| !self.panel_open(*panel));

        let mut items = dock::edge_tabs(&self.dock, DockEdge::Left)
            .map(|(path, panel)| {
                let active = self.dock[path.surface][path.node]
                    .get_leaf()
                    .is_some_and(|leaf| leaf.active == path.tab);
                (panel, Some(active))
            })
            .collect::<Vec<_>>();
        for &(index, panel) in &hidden {
            items.insert(index.min(items.len()), (panel, None));
        }
        let choices = available
            .iter()
            .filter(|(panel, _)| !items.iter().any(|(tab, _)| tab == panel))
            .collect::<Vec<_>>();
        let c = &self.theme.colors;
        let response = egui::Panel::left("left_panel_sidebar")
            .exact_size(WIDTH)
            .resizable(false)
            .show_separator_line(true)
            .frame(egui::Frame::NONE.fill(c.sidebar_bg))
            .show(root, |ui| {
                ui.set_min_size(vec2(WIDTH, ui.available_height()));
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add_space(4.0);

                let list_height = (ui.available_height() - 34.0).max(0.0);
                let mut requested = egui::ScrollArea::vertical()
                    .max_height(list_height)
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        let mut requested = None;
                        for (index, (panel, visible)) in items.iter().copied().enumerate() {
                            let label =
                                available.iter().find(|(tab, _)| *tab == panel).map_or_else(
                                    || tr(panel.title()),
                                    |(_, title)| title.as_str().into(),
                                );
                            if sidebar_button(
                                ui,
                                &self.theme,
                                panel_icon(panel),
                                visible == Some(true),
                                &label,
                                visible.map(|_| panel),
                            )
                            .clicked()
                            {
                                requested = Some(match visible {
                                    Some(true) => {
                                        hidden.push((index, panel));
                                        hidden.sort_by_key(|(index, _)| *index);
                                        LayoutRequest::Toggle(panel)
                                    }
                                    Some(false) => LayoutRequest::Show(panel),
                                    None => {
                                        hidden.retain(|(_, tab)| *tab != panel);
                                        LayoutRequest::DockAtEdge(panel, DockEdge::Left)
                                    }
                                });
                            }
                        }
                        requested
                    })
                    .inner;

                let more = ui
                    .add_enabled_ui(!choices.is_empty(), |ui| {
                        sidebar_button(
                            ui,
                            &self.theme,
                            icons::ASSISTANT_ADD,
                            false,
                            &t!("Add panel"),
                            None,
                        )
                    })
                    .inner;
                let menu_id = ui.scope_id().with("add_panel");
                let menu_width = choices
                    .iter()
                    .map(|(_, title)| {
                        ui.painter()
                            .layout_no_wrap(
                                title.clone(),
                                egui::FontId::proportional(self.theme.font_size_body),
                                c.text,
                            )
                            .size()
                            .x
                    })
                    .fold(156.0_f32, f32::max)
                    + 24.0;
                if let Some(panel) = menu::popup(
                    ui,
                    &self.theme,
                    menu_id,
                    &more,
                    menu_width.min(380.0),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(264.0)
                            .show(ui, |ui| {
                                choices.iter().find_map(|(panel, label)| {
                                    menu::menu_row(ui, &self.theme, label, false).then_some(*panel)
                                })
                            })
                            .inner
                    },
                ) {
                    requested = Some(LayoutRequest::DockAtEdge(panel, DockEdge::Left));
                }
                requested
            });
        dock::set_sidebar_rect(&ctx, response.response.rect);
        if let Some(request) = response.inner {
            self.state.layout_request = Some(request);
            self.apply_layout_request(&ctx);
            if let LayoutRequest::Show(active) | LayoutRequest::DockAtEdge(active, _) = request {
                // Open the destination before hiding the previous panel so
                // the switch can reuse its group and width.
                let to_hide = dock::edge_tabs(&self.dock, DockEdge::Left)
                    .filter_map(|(_, panel)| (panel != active).then_some(panel))
                    .collect::<Vec<_>>();
                for panel in to_hide {
                    let index = items
                        .iter()
                        .position(|(tab, _)| *tab == panel)
                        .unwrap_or(items.len());
                    dock::apply(
                        &mut self.dock,
                        &mut self.places,
                        LayoutRequest::Toggle(panel),
                    );
                    hidden.push((index, panel));
                }
                hidden.sort_by_key(|(index, _)| *index);
            }
            ctx.request_repaint();
        }
        ctx.data_mut(|data| data.insert_temp(hidden_id, hidden));
    }
}

fn sidebar_button(
    ui: &mut Ui,
    theme: &Theme,
    icon: char,
    active: bool,
    label: &str,
    panel: Option<PanelTab>,
) -> egui::Response {
    let rect = ui.allocate_exact_size(vec2(WIDTH, 29.0), Sense::hover()).0;
    let response = if let Some(panel) = panel {
        ui.interact(
            rect,
            dock::sidebar_drag_id(panel).with("icon"),
            Sense::click_and_drag(),
        )
    } else {
        ui.interact(rect, ui.scope_id().with("add_panel_button"), Sense::click())
    };
    let c = &theme.colors;
    let painter = ui.painter();
    if active || response.hovered() {
        let fill = if response.hovered() {
            c.hover
        } else {
            c.panel_raised
        };
        painter.rect_filled(rect.shrink2(vec2(2.0, 0.0)), 3.0, fill);
    }
    if active {
        let marker = Rect::from_min_size(
            rect.left_top() + vec2(0.0, 4.0),
            vec2(2.0, rect.height() - 8.0),
        );
        painter.rect_filled(marker, 1.0, c.accent);
    }
    let ink = if active { c.accent_text } else { c.text };
    icon_set::paint(
        painter,
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        18.0,
        ink,
    );
    widgets::focus_ring(ui, theme, &response, rect);
    response
        .on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}
