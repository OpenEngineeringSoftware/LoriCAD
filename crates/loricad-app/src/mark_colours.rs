//! Colours the user may set for what the canvas draws over the drawing: the
//! selection, the selection boxes, the snap marker, the grid and the axes.
//! Each is optional; one that is not set keeps the colour derived from the
//! theme and the background, which is always readable. A set colour is used
//! as chosen, never adjusted, so [`MarkColours::hard_to_see`] only says so.
//! One set is kept for the Model tab and one for layouts.

use std::borrow::Cow;

use eframe::egui::Color32;
use loricad_canvas::CanvasStyle;
use rust_i18n::t;
use serde::{Deserialize, Serialize};

use crate::canvas_style::{contrast, legible};

/// A part of the canvas whose colour can be set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Selection,
    SelectionGlow,
    Hover,
    Window,
    Crossing,
    Snap,
    GridMinor,
    GridMajor,
    AxisX,
    AxisY,
}

impl Mark {
    pub const ALL: [Mark; 10] = [
        Self::Selection,
        Self::SelectionGlow,
        Self::Hover,
        Self::Window,
        Self::Crossing,
        Self::Snap,
        Self::GridMinor,
        Self::GridMajor,
        Self::AxisX,
        Self::AxisY,
    ];

    pub fn label(self) -> Cow<'static, str> {
        match self {
            Self::Selection => t!("Selection"),
            Self::SelectionGlow => t!("Selection glow"),
            Self::Hover => t!("Hover highlight"),
            Self::Window => t!("Window box"),
            Self::Crossing => t!("Crossing box"),
            Self::Snap => t!("Snap marker"),
            Self::GridMinor => t!("Grid, minor lines"),
            Self::GridMajor => t!("Grid, major lines"),
            Self::AxisX => t!("X axis"),
            Self::AxisY => t!("Y axis"),
        }
    }

    /// The contrast against the background below which the mark is hard to
    /// see: the floors the derived colours keep. None for what is faint or
    /// translucent on purpose.
    fn floor(self) -> Option<f64> {
        match self {
            Self::Selection | Self::Window | Self::Crossing => Some(3.0),
            Self::Snap => Some(4.5),
            _ => None,
        }
    }

    fn colour(self, s: &CanvasStyle) -> Color32 {
        match self {
            Self::Selection => s.selected,
            Self::SelectionGlow => s.selected_glow,
            Self::Hover => s.hover,
            Self::Window => s.window,
            Self::Crossing => s.crossing,
            Self::Snap => s.snap,
            Self::GridMinor => s.grid_minor,
            Self::GridMajor => s.grid_major,
            Self::AxisX => s.axis_x,
            Self::AxisY => s.axis_y,
        }
    }

    fn slot(self, s: &mut CanvasStyle) -> &mut Color32 {
        match self {
            Self::Selection => &mut s.selected,
            Self::SelectionGlow => &mut s.selected_glow,
            Self::Hover => &mut s.hover,
            Self::Window => &mut s.window,
            Self::Crossing => &mut s.crossing,
            Self::Snap => &mut s.snap,
            Self::GridMinor => &mut s.grid_minor,
            Self::GridMajor => &mut s.grid_major,
            Self::AxisX => &mut s.axis_x,
            Self::AxisY => &mut s.axis_y,
        }
    }
}

/// The colours set for one kind of space; `None` is the derived colour.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarkColours {
    pub selection: Option<[u8; 3]>,
    pub selection_glow: Option<[u8; 3]>,
    pub hover: Option<[u8; 3]>,
    pub window: Option<[u8; 3]>,
    pub crossing: Option<[u8; 3]>,
    pub snap: Option<[u8; 3]>,
    pub grid_minor: Option<[u8; 3]>,
    pub grid_major: Option<[u8; 3]>,
    pub axis_x: Option<[u8; 3]>,
    pub axis_y: Option<[u8; 3]>,
}

impl MarkColours {
    pub fn get(&self, mark: Mark) -> Option<[u8; 3]> {
        match mark {
            Mark::Selection => self.selection,
            Mark::SelectionGlow => self.selection_glow,
            Mark::Hover => self.hover,
            Mark::Window => self.window,
            Mark::Crossing => self.crossing,
            Mark::Snap => self.snap,
            Mark::GridMinor => self.grid_minor,
            Mark::GridMajor => self.grid_major,
            Mark::AxisX => self.axis_x,
            Mark::AxisY => self.axis_y,
        }
    }

    pub fn get_mut(&mut self, mark: Mark) -> &mut Option<[u8; 3]> {
        match mark {
            Mark::Selection => &mut self.selection,
            Mark::SelectionGlow => &mut self.selection_glow,
            Mark::Hover => &mut self.hover,
            Mark::Window => &mut self.window,
            Mark::Crossing => &mut self.crossing,
            Mark::Snap => &mut self.snap,
            Mark::GridMinor => &mut self.grid_minor,
            Mark::GridMajor => &mut self.grid_major,
            Mark::AxisX => &mut self.axis_x,
            Mark::AxisY => &mut self.axis_y,
        }
    }

    /// Put the colours that are set into `style`. A derived colour that is
    /// translucent (the glow, the hover, the grid) stays as translucent as it
    /// was: the user chooses the hue.
    pub fn apply(&self, style: &mut CanvasStyle) {
        for mark in Mark::ALL {
            if let Some([r, g, b]) = self.get(mark) {
                let slot = mark.slot(style);
                *slot = Color32::from_rgba_unmultiplied(r, g, b, slot.a());
            }
        }
    }

    /// Whether `mark`, as `style` (which already has these colours) paints
    /// it, is set by the user and too faint against the background.
    pub fn hard_to_see(&self, mark: Mark, style: &CanvasStyle) -> bool {
        self.get(mark).is_some()
            && mark
                .floor()
                .is_some_and(|floor| contrast(mark.colour(style), style.background) < floor)
    }

    /// Bring the colour set for `mark` to the contrast it needs against
    /// `background`, moving it no further than that.
    pub fn adjust(&mut self, mark: Mark, background: Color32) {
        let Some(floor) = mark.floor() else { return };
        if let Some([r, g, b]) = self.get(mark) {
            let fixed = legible(Color32::from_rgb(r, g, b), background, floor);
            *self.get_mut(mark) = Some([fixed.r(), fixed.g(), fixed.b()]);
        }
    }

    /// The derived colour of `mark` in `style`, for the row's default.
    pub fn default_of(mark: Mark, derived: &CanvasStyle) -> [u8; 3] {
        let [r, g, b, _] = mark.colour(derived).to_srgba_unmultiplied();
        [r, g, b]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use loricad_canvas::Space;
    use loricad_ui::Colors;

    fn style(settings: &Settings) -> CanvasStyle {
        crate::canvas_style::canvas_style(&Colors::neutral(), Space::Model, settings)
    }

    #[test]
    fn a_colour_set_is_used_as_chosen_and_the_rest_stay_derived() {
        let plain = style(&Settings::default());
        let mut settings = Settings::default();
        settings.model_marks.selection = Some([255, 0, 0]);
        let styled = style(&settings);
        assert_eq!(styled.selected, Color32::from_rgb(255, 0, 0));
        assert_eq!(styled.window, plain.window);
        assert_eq!(styled.grid_major, plain.grid_major);
    }

    #[test]
    fn a_translucent_colour_keeps_its_alpha() {
        let plain = style(&Settings::default());
        let mut settings = Settings::default();
        settings.model_marks.grid_major = Some([255, 0, 0]);
        let styled = style(&settings);
        assert_eq!(styled.grid_major.a(), plain.grid_major.a());
        let [r, ..] = styled.grid_major.to_srgba_unmultiplied();
        assert_eq!(r, 255);
    }

    #[test]
    fn model_and_layout_colours_are_separate() {
        let mut settings = Settings::default();
        settings.layout_marks.snap = Some([0, 0, 255]);
        let layout = crate::canvas_style::canvas_style(
            &Colors::neutral(),
            Space::Paper(loricad_core::LayoutId(1)),
            &settings,
        );
        assert_eq!(layout.snap, Color32::from_rgb(0, 0, 255));
        assert_ne!(style(&settings).snap, Color32::from_rgb(0, 0, 255));
    }

    #[test]
    fn adjusting_a_faint_colour_makes_it_visible_and_keeps_it_close() {
        let mut settings = Settings::default();
        let bg = style(&settings).background;
        settings.model_marks.window = Some([60, 70, 200]);
        let styled = style(&settings);
        assert!(settings.model_marks.hard_to_see(Mark::Window, &styled));
        settings.model_marks.adjust(Mark::Window, bg);
        let styled = style(&settings);
        assert!(!settings.model_marks.hard_to_see(Mark::Window, &styled));
        let [r, g, b] = settings.model_marks.window.unwrap();
        assert!(b > r && b > g, "still bluish: {r} {g} {b}");
        // A colour that is fine, or not set, is left alone.
        let before = settings.model_marks.clone();
        settings.model_marks.adjust(Mark::Window, bg);
        settings.model_marks.adjust(Mark::Snap, bg);
        assert_eq!(settings.model_marks, before);
    }

    #[test]
    fn only_a_colour_the_user_set_and_that_is_faint_is_flagged() {
        let mut settings = Settings::default();
        let bg = style(&settings).background;
        let [r, g, b, _] = bg.to_array();
        let near = [
            r.saturating_add(4),
            g.saturating_add(4),
            b.saturating_add(4),
        ];
        // Derived colours are never flagged.
        let marks = settings.model_marks.clone();
        assert!(!marks.hard_to_see(Mark::Selection, &style(&settings)));
        settings.model_marks.selection = Some(near);
        let styled = style(&settings);
        assert!(settings.model_marks.hard_to_see(Mark::Selection, &styled));
        // Faint on purpose: the grid is never flagged.
        settings.model_marks.grid_major = Some(near);
        assert!(!settings
            .model_marks
            .hard_to_see(Mark::GridMajor, &style(&settings)));
        settings.model_marks.selection = Some([255, 255, 255]);
        assert!(!settings
            .model_marks
            .hard_to_see(Mark::Selection, &style(&settings)));
    }
}
