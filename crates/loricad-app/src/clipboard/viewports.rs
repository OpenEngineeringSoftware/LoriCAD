//! What of a copy can be pasted where. Only a sheet takes layout viewports,
//! as separate objects (`loricad-core/src/document/transplant/viewports.rs`).

use loricad_ui::key;

use super::{Clipboard, Paste};

impl Clipboard {
    /// How many of the viewports copied are clipped by an outline.
    pub(super) fn clipped_viewports(&self) -> usize {
        (self.drawing.all_viewports())
            .filter(|(_, _, v)| v.clip.is_some())
            .count()
    }

    /// What of this can be pasted `how`, on a layout's sheet or not, and why
    /// the rest was left out. Nothing may remain.
    pub(super) fn fitting(mut self, how: Paste, sheet: bool) -> (Clipboard, Vec<&'static str>) {
        let mut left_out = Vec::new();
        let why = match (how, sheet) {
            (Paste::Block, _) => key!("Viewports not pasted: a block cannot hold them."),
            (_, false) => key!("Viewports not pasted: only a layout's sheet can hold them."),
            _ => return (self, left_out),
        };
        if let Some(drawing) = self.drawing.without_viewports() {
            self.drawing = drawing;
            left_out.push(why);
        }
        (self, left_out)
    }
}

#[cfg(test)]
mod tests {
    use loricad_canvas::Space;
    use loricad_core::{Document, Entity, EntityId, LayoutId, Point, Viewport};
    use loricad_files::{DxfFormat, FileFormat};

    use super::*;
    use crate::state::AppState;

    /// Two sheets, the first entered, its viewport clipped by a circle.
    fn two_sheets() -> (AppState, LayoutId, LayoutId, EntityId) {
        let mut state = AppState::new();
        state.add_entity(Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(10000.0, 5000.0),
        });
        state.new_layout();
        state.new_layout();
        let ids: Vec<LayoutId> = (document(&state).layouts().iter()).map(|l| l.id).collect();
        let (first, second) = (ids[0], ids[1]);
        state.enter_layout(first);
        let (id, vp) = {
            let (id, vp) = document(&state).viewports(first)[0];
            (id, vp.clone())
        };
        state.add_entity(Entity::Circle {
            center: vp.center,
            radius: 30.0,
        });
        let document = document(&state);
        let outline = *document.objects_of_layout(first).last().unwrap();
        let clipped = (document.clipped_viewport(first, Some(id), &vp, outline)).unwrap();
        state.perform(loricad_commands::ModifyEntities::new(
            "Clip",
            vec![(id, Entity::Viewport(Box::new(clipped)))],
        ));
        (state, first, second, outline)
    }

    fn document(state: &AppState) -> &Document {
        state.session().document()
    }

    fn viewports(document: &Document, layout: LayoutId) -> Vec<Viewport> {
        (document.viewports(layout).into_iter())
            .map(|(_, v)| v.clone())
            .collect()
    }

    #[test]
    fn a_clipped_viewport_pastes_on_another_sheet_in_one_step_and_survives_dxf() {
        let (mut state, first, second, outline) = two_sheets();
        let source = viewports(document(&state), first)[0].clone();
        assert!(state.copy_to_clipboard(&[outline], None));
        assert_eq!(state.message, "Copied 1 object");
        state.enter_layout(second);
        state.paste_clipboard(Paste::At);
        state.settle_command();
        state.answer_point(Point::new(60.0, 50.0));
        state.settle_command();
        let all = viewports(document(&state), second);
        assert_eq!(all.len(), 2);
        let pasted = all[1].clone();
        // The lower left corner of the window lands on the point.
        assert!((pasted.center.x - 90.0).abs() < 0.1, "{:?}", pasted.center);
        assert!((pasted.center.y - 80.0).abs() < 0.1, "{:?}", pasted.center);
        assert_eq!(pasted.scale, source.scale);
        assert_eq!(pasted.view_center, source.view_center);
        assert_ne!(pasted.clip, Some(outline));
        assert!(document(&state).viewport_outline(second, &pasted).is_some());

        let bytes = DxfFormat.write(document(&state)).unwrap().bytes;
        let back = DxfFormat.read(&bytes).unwrap().document;
        let sheet = back.layouts()[1].id;
        let clipped: Vec<_> = (viewports(&back, sheet).into_iter())
            .filter(|v| back.viewport_outline(sheet, v).is_some())
            .collect();
        assert_eq!(clipped.len(), 1);
        assert!((clipped[0].scale - source.scale).abs() < 1e-9);

        state.undo();
        assert_eq!(viewports(document(&state), second).len(), 1);
        assert_eq!(document(&state).objects_of_layout(second).len(), 1);
    }

    #[test]
    fn a_viewport_copied_in_another_window_pastes_here() {
        let (mut state, first, ..) = two_sheets();
        let id = document(&state).viewports(first)[0].0;
        assert!(state.copy_to_clipboard(&[id], None));
        let mut other = AppState::new();
        other.new_layout();
        let Space::Paper(sheet) = other.space() else {
            panic!("a new layout is entered");
        };
        other.paste_clipboard(Paste::Original);
        assert_eq!(viewports(document(&other), sheet).len(), 2);
    }

    #[test]
    fn cut_takes_the_window_and_paste_brings_it_back() {
        let (mut state, first, _, outline) = two_sheets();
        let before = viewports(document(&state), first)[0].clone();
        state.click_select(Some(outline), false);
        state.cut_to_clipboard();
        assert!(document(&state).objects_of_layout(first).is_empty());
        state.paste_clipboard(Paste::Original);
        let after = viewports(document(&state), first);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].center, before.center);
        assert!(document(&state)
            .viewport_outline(first, &after[0])
            .is_some());
    }

    #[test]
    fn the_model_tab_and_a_block_take_the_rest_and_say_so() {
        let (mut state, first, _, outline) = two_sheets();
        state.copy_to_clipboard(&[outline], None);
        state.paste_clipboard(Paste::Block);
        state.settle_command();
        assert!(!state.command_running(), "nothing left to place");
        assert_eq!(
            state.message,
            "Viewports not pasted: a block cannot hold them."
        );
        state.enter_layout(first);
        let line = Entity::Line {
            start: Point::new(1.0, 1.0),
            end: Point::new(2.0, 2.0),
        };
        state.add_entity(line.clone());
        let id = *document(&state).objects_of_layout(first).last().unwrap();
        state.copy_to_clipboard(&[outline, id], None);
        assert_eq!(state.message, "Copied 2 objects");
        state.docs[state.active].set_space(Space::Model);
        let count = document(&state).model_objects().count();
        state.paste_clipboard(Paste::Original);
        assert_eq!(document(&state).model_objects().count(), count + 1);
        assert_eq!(
            document(&state).model_objects().last().unwrap().entity,
            line
        );
        assert!((state.cmdline.log.iter())
            .any(|l| l == "Viewports not pasted: only a layout's sheet can hold them."));
    }
}
