//! The Model and layout tabs under the drawing.

use eframe::egui;

use super::PanelViewer;

impl PanelViewer<'_> {
    /// The Model and layout tabs along the bottom of the drawing.
    pub(super) fn layout_tabs(&mut self, ui: &mut egui::Ui) {
        let doc = &self.state.docs[self.state.active];
        let (document, space) = (&doc.session.document(), doc.view.space());
        let mut action = None;
        let bar = egui::Panel::bottom("layout_tabs")
            .frame(
                egui::Frame::NONE
                    .fill(crate::layout_tabs::bar_fill(self.theme))
                    .inner_margin(egui::Margin::symmetric(6, 2)),
            )
            .show(ui, |ui| {
                action = crate::layout_tabs::show(ui, self.theme, document, space);
            });
        crate::layout_tabs::paint_bar_line(ui.painter(), self.theme, bar.response.rect);
        if let Some(action) = action {
            crate::layout_tabs::apply(self.state, action);
        }
    }
}
