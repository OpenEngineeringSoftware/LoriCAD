//! The drawing's layouts. They are replaced as a list (`set_layouts`), which
//! is what one undo step swaps; the helpers here only read and allocate. A
//! layout's viewports are objects of its sheet (`viewports.rs`).

use crate::document::after;
use crate::layout::{Layout, LayoutId, Viewport};
use crate::{Document, Point};

/// Gap between the edge of a new sheet and its first viewport, in millimetres.
const SHEET_MARGIN: f64 = 10.0;

impl Document {
    /// Layouts in tab order.
    pub fn layouts(&self) -> &[Layout] {
        &self.layouts
    }

    pub fn layout(&self, id: LayoutId) -> Option<&Layout> {
        self.layouts.iter().find(|l| l.id == id)
    }

    /// Replace every layout, keeping the id counter ahead of the new ones.
    /// Returns the old list.
    pub fn set_layouts(&mut self, layouts: Vec<Layout>) -> Vec<Layout> {
        for layout in &layouts {
            self.next_layout_id = self.next_layout_id.max(after(layout.id.0));
        }
        std::mem::replace(&mut self.layouts, layouts)
    }

    /// How the Model tab plots.
    pub fn model_plot(&self) -> &crate::PlotSettings {
        &self.model_plot
    }

    /// Replace the Model tab's plot settings. Returns the old ones.
    pub fn set_model_plot(&mut self, settings: crate::PlotSettings) -> crate::PlotSettings {
        std::mem::replace(&mut self.model_plot, settings)
    }

    pub fn allocate_layout_id(&mut self) -> LayoutId {
        let id = LayoutId(self.next_layout_id);
        self.next_layout_id = after(self.next_layout_id);
        id
    }

    /// The next layout id that would be handed out.
    pub fn next_layout_id(&self) -> u64 {
        self.next_layout_id
    }

    /// Raise the layout counter so ids of deleted layouts are never reused.
    pub fn reserve_layout_id(&mut self, next_layout: u64) {
        self.next_layout_id = self.next_layout_id.max(next_layout);
    }

    /// A new sheet, numbered from the counter, and a viewport framing the
    /// drawing on it. Nothing is changed until `set_layouts` is given the
    /// sheet and the viewport is added to it as an object.
    pub fn new_layout(
        &self,
        name: impl Into<String>,
        width: f64,
        height: f64,
    ) -> (Layout, Viewport) {
        let (w, h) = (
            (width - 2.0 * SHEET_MARGIN).max(1.0),
            (height - 2.0 * SHEET_MARGIN).max(1.0),
        );
        let layout = Layout {
            id: LayoutId(self.next_layout_id),
            name: name.into(),
            width,
            height,
            plot: crate::PlotSettings::for_layout(width, height),
            paper_frozen: Vec::new(),
        };
        let viewport = Viewport::framing(
            Point::new(width / 2.0, height / 2.0),
            w,
            h,
            self.model_bounds(),
        );
        (layout, viewport)
    }

    /// A new sheet with a viewport framing the drawing, added at the end of
    /// the tabs at once (no undo step): for files being built and tests.
    pub fn add_new_layout(
        &mut self,
        name: impl Into<String>,
        width: f64,
        height: f64,
    ) -> (LayoutId, crate::ViewportId) {
        let (layout, viewport) = self.new_layout(name, width, height);
        let id = layout.id;
        let mut layouts = self.layouts.clone();
        layouts.push(layout);
        self.set_layouts(layouts);
        (id, self.push_viewport(id, viewport))
    }

    /// A copy of a layout's sheet under a new name and a fresh id. What is
    /// drawn on it, viewports included, is `copied_sheet_objects`.
    pub fn copied_layout(&self, source: LayoutId, name: impl Into<String>) -> Option<Layout> {
        let mut copy = self.layout(source)?.clone();
        copy.id = LayoutId(self.next_layout_id);
        copy.name = name.into();
        Some(copy)
    }

    /// What is drawn on a layout's sheet, viewports included, as copies
    /// ready for another sheet.
    pub fn copied_sheet_objects(
        &self,
        layout: LayoutId,
    ) -> Vec<(crate::Entity, crate::Attributes)> {
        self.objects()
            .iter()
            .filter(|o| o.layout == Some(layout))
            .map(|o| (o.entity.clone(), o.attrs.clone()))
            .collect()
    }

    /// Whether a layout is already called `name` (ignoring case), other than `except`.
    pub fn layout_name_taken(&self, name: &str, except: Option<LayoutId>) -> bool {
        self.layouts
            .iter()
            .any(|l| Some(l.id) != except && l.name.eq_ignore_ascii_case(name))
    }

    /// A name no layout has: "Layout1", "Layout2", ...
    pub fn unused_layout_name(&self) -> String {
        (1..)
            .map(|n| format!("Layout{n}"))
            .find(|name| !self.layout_name_taken(name, None))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_names_are_unique_ignoring_case() {
        let mut doc = Document::default();
        assert_eq!(doc.unused_layout_name(), "Layout1");
        let (id, _) = doc.add_new_layout("Layout1", 297.0, 210.0);
        assert!(doc.layout_name_taken("LAYOUT1", None));
        assert!(!doc.layout_name_taken("layout1", Some(id)));
        assert_eq!(doc.unused_layout_name(), "Layout2");
    }

    #[test]
    fn new_and_copied_layouts_take_fresh_ids_and_stay_valid() {
        let mut doc = Document::default();
        let (first, vp) = doc.add_new_layout("Layout1", 297.0, 210.0);
        let viewport = doc.viewport(vp).unwrap().clone();
        assert_eq!(viewport.paper_bounds().min, Point::new(10.0, 10.0));
        let copy = doc.copied_layout(first, "Layout2").unwrap();
        assert_ne!(copy.id, first);
        let copies = doc.copied_sheet_objects(first);
        assert_eq!(copies.len(), 1, "the viewport is drawn on the sheet");
        let mut layouts = doc.layouts().to_vec();
        let copy_id = copy.id;
        layouts.push(copy);
        doc.set_layouts(layouts);
        for (entity, attrs) in copies {
            let id = doc.allocate_id();
            doc.push(crate::Object::new(id, entity, attrs, Some(copy_id)));
        }
        let copied = doc.viewports(copy_id);
        assert_eq!(copied.len(), 1);
        assert_ne!(copied[0].0, vp);
        assert_eq!(copied[0].1, &viewport);
        assert_eq!(doc.validate(), Ok(()));
        assert!(doc.copied_layout(LayoutId(99), "x").is_none());
    }

    #[test]
    fn set_layouts_swaps_and_keeps_the_counter_ahead() {
        let mut doc = Document::default();
        let (a, _) = doc.new_layout("A", 297.0, 210.0);
        let lid = a.id;
        assert!(doc.set_layouts(vec![a.clone()]).is_empty());
        assert_eq!(doc.layout(lid), Some(&a));
        assert_eq!(doc.set_layouts(Vec::new()), vec![a]);
        assert!(
            doc.allocate_layout_id() > lid,
            "ids of removed layouts stay retired"
        );
    }
}
