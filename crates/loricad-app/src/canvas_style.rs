//! The colours the canvas paints with, from the theme and where the user is.
//!
//! Model space follows the palette unless the user picks a colour. A layout's sheet is
//! light paper with black lines unless the user chose dark paper
//! ([`LayoutPaper`]), as AutoCAD shows layouts: a preview of the printed
//! sheet. The paper is white unless the user chose another light preset
//! ([`PaperColour`]). The model seen through the sheet's viewports is on that
//! paper too. The area around the sheet stays dark either way.
//!
//! On light paper the marks drawn over the drawing change with it, each
//! readable on any paper offered (down to `paper_colour::FLOOR`): the
//! selection is the accent itself (not lightened), the snap marker and its
//! label the accent darkened, the crossing box a darker green, the grid dark, and the
//! crosshair dark over the sheet unless the user chose its colour (off the
//! sheet the canvas keeps it off-white).

use eframe::egui::Color32;
use loricad_canvas::{CanvasStyle, Crosshair, Space};
use loricad_commands::Command;
use loricad_ui::Colors;

use crate::paper_colour::luminance;
use crate::settings::{LayoutPaper, Settings};
use crate::state::AppState;
use loricad_ui::key;

const AXIS_X: Color32 = Color32::from_rgb(70, 190, 110);
const AXIS_Y: Color32 = Color32::from_rgb(220, 80, 80);
const CROSSING: Color32 = Color32::from_rgb(70, 190, 110);

/// The colour of lines on light paper, and the marks over it.
const INK: Color32 = Color32::BLACK;
/// How far the accent is lightened toward white for the snap marker on the dark canvas.
const SNAP_BRIGHTEN: f32 = 0.2;
/// How far the accent is darkened toward ink for the snap label on paper.
const SNAP_ON_PAPER_DARKEN: f32 = 0.2;
const CROSSING_ON_PAPER: Color32 = Color32::from_rgb(30, 135, 70);
const CROSSHAIR_ON_PAPER: Color32 = Color32::from_gray(40);

/// LAYOUTPAPER, the Layout tab's Light Paper button: light paper on or off.
/// It is a setting of the user's, not of the drawing, so it works mid-command
/// and from the Home page.
pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("view.layout_paper", "Light Paper", toggle_paper)
            .checked(|s| s.settings.layout_paper == LayoutPaper::Light)
            .transparent()
            .global(),
        Command::new(
            "view.lineweights",
            "Show Lineweights",
            |s: &mut AppState| {
                s.settings.show_lineweights = !s.settings.show_lineweights;
            },
        )
        .checked(|s| s.settings.show_lineweights)
        .transparent(),
    ]
}

fn toggle_paper(s: &mut AppState) {
    let (paper, said) = match s.settings.layout_paper {
        LayoutPaper::Light => (LayoutPaper::Dark, key!("Layouts are shown on dark paper")),
        LayoutPaper::Dark => (LayoutPaper::Light, key!("Layouts are shown on light paper")),
    };
    s.settings.layout_paper = paper;
    s.message = said.to_owned();
}

/// Whether `space` is shown on light paper.
pub fn light_paper(space: Space, paper: LayoutPaper) -> bool {
    space.layout().is_some() && paper == LayoutPaper::Light
}

pub fn canvas_style(colors: &Colors, space: Space, settings: &Settings) -> CanvasStyle {
    let mut style = base_style(colors, space, settings);
    let marks = match space {
        Space::Model => &settings.model_marks,
        _ => &settings.layout_marks,
    };
    marks.apply(&mut style);
    style
}

/// The derived colours, before any the user set for the marks.
fn base_style(colors: &Colors, space: Space, settings: &Settings) -> CanvasStyle {
    if light_paper(space, settings.layout_paper) {
        return light(colors, settings.layout_paper_colour.color32());
    }
    if let (Space::Model, Some([r, g, b])) = (space, settings.model_background) {
        return custom_model(colors, Color32::from_rgb(r, g, b));
    }
    dark(colors)
}

/// Custom backgrounds can be any colour. Start from the light or dark set,
/// then bring every mark to the contrast it needs against this background
/// (the floors the paper presets are tested to), so none can vanish on a
/// mid-tone.
fn custom_model(colors: &Colors, background: Color32) -> CanvasStyle {
    // At this luminance black and white have the same contrast ratio.
    const BLACK_WHITE_CROSSOVER: f64 = 0.179;
    let base = if luminance(background) > BLACK_WHITE_CROSSOVER {
        light(colors, background)
    } else {
        CanvasStyle {
            background,
            entity: Color32::WHITE,
            ..dark(colors)
        }
    };
    let legible = |mark, floor| legible(mark, background, floor);
    CanvasStyle {
        entity: legible(base.entity, TEXT_CONTRAST),
        selected: legible(base.selected, MARK_CONTRAST),
        window: legible(base.window, MARK_CONTRAST),
        crossing: legible(base.crossing, MARK_CONTRAST),
        snap: legible(base.snap, TEXT_CONTRAST),
        crosshair: legible(base.crosshair, MARK_CONTRAST),
        ..base
    }
}

/// The contrast ratio lines, selection, boxes and the crosshair keep against
/// the background, and the one the snap label (small text) and lines keep.
const MARK_CONTRAST: f64 = 3.0;
const TEXT_CONTRAST: f64 = 4.5;

/// WCAG contrast ratio between two colours.
pub fn contrast(a: Color32, b: Color32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `mark` if it already has `floor` contrast against `background`, otherwise
/// the nearest colour toward white or black (whichever contrasts more) that
/// does, so its hue is kept as far as the floor allows. A background where
/// even white or black falls short gets the better of the two.
pub fn legible(mark: Color32, background: Color32, floor: f64) -> Color32 {
    if contrast(mark, background) >= floor {
        return mark;
    }
    let target = if contrast(Color32::WHITE, background) >= contrast(Color32::BLACK, background) {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    if contrast(target, background) < floor {
        return target;
    }
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..16 {
        let mid = (lo + hi) / 2.0;
        if contrast(mark.lerp_to_gamma(target, mid), background) >= floor {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    mark.lerp_to_gamma(target, hi)
}

fn dark(c: &Colors) -> CanvasStyle {
    CanvasStyle {
        background: c.canvas_bg,
        surround: c.canvas_bg.lerp_to_gamma(Color32::BLACK, 0.4),
        grid_minor: c.text.gamma_multiply(0.03),
        grid_major: c.text.gamma_multiply(0.06),
        axis_x: AXIS_X.gamma_multiply(0.3),
        axis_y: AXIS_Y.gamma_multiply(0.3),
        entity: c.text,
        hover: c.accent.gamma_multiply(0.25),
        selected: c.accent.lerp_to_gamma(Color32::WHITE, 0.35),
        selected_glow: c.accent.gamma_multiply(0.5),
        snap: c.accent.lerp_to_gamma(Color32::WHITE, SNAP_BRIGHTEN),
        window: c.accent,
        crossing: CROSSING,
        crosshair: Crosshair::OFF_WHITE,
    }
}

fn light(c: &Colors, paper: Color32) -> CanvasStyle {
    CanvasStyle {
        background: paper,
        grid_minor: INK.gamma_multiply(0.05),
        grid_major: INK.gamma_multiply(0.1),
        axis_x: AXIS_X.gamma_multiply(0.6),
        axis_y: AXIS_Y.gamma_multiply(0.6),
        entity: INK,
        selected: c.accent,
        snap: c.accent.lerp_to_gamma(INK, SNAP_ON_PAPER_DARKEN),
        crossing: CROSSING_ON_PAPER,
        crosshair: CROSSHAIR_ON_PAPER,
        ..dark(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paper_colour::PaperColour;
    use loricad_core::{LayoutId, ViewportId};

    const MODEL: Space = Space::Model;
    const SHEET: Space = Space::Paper(LayoutId(1));
    const THROUGH: Space = Space::Viewport(LayoutId(1), ViewportId(2));

    const WHITE: PaperColour = PaperColour::White;

    fn layout_style(
        c: &Colors,
        space: Space,
        paper: LayoutPaper,
        colour: PaperColour,
    ) -> CanvasStyle {
        canvas_style(
            c,
            space,
            &Settings {
                layout_paper: paper,
                layout_paper_colour: colour,
                ..Settings::default()
            },
        )
    }

    #[test]
    fn custom_background_is_exact_and_limited_to_the_model_tab() {
        for c in [Colors::neutral(), Colors::slate()] {
            for rgb in [[0, 0, 0], [255, 255, 255], [61, 125, 184]] {
                for paper in [LayoutPaper::Light, LayoutPaper::Dark] {
                    let mut settings = Settings {
                        model_background: Some(rgb),
                        layout_paper: paper,
                        layout_paper_colour: PaperColour::Cream,
                        ..Settings::default()
                    };
                    let model = canvas_style(&c, MODEL, &settings);
                    let [r, g, b] = rgb;
                    assert_eq!(model.background, Color32::from_rgb(r, g, b));
                    assert!(contrast(model.entity, model.background) >= 4.5);
                    for space in [SHEET, THROUGH] {
                        let expected = layout_style(&c, space, paper, PaperColour::Cream);
                        let actual = canvas_style(&c, space, &settings);
                        assert_eq!(
                            (actual.background, actual.entity, actual.surround),
                            (expected.background, expected.entity, expected.surround)
                        );
                    }
                    settings.model_background = None;
                    assert_eq!(canvas_style(&c, MODEL, &settings).background, c.canvas_bg);
                }
            }
        }
    }

    /// Every mark keeps its contrast on any background the picker can give:
    /// a grey ramp and ramps of each hue, through the mid-tones where black
    /// and white are both barely enough.
    #[test]
    fn every_mark_can_be_seen_on_any_custom_background() {
        for c in [Colors::neutral(), Colors::slate()] {
            for v in (0..=255u8).step_by(5) {
                for rgb in [
                    [v, v, v],
                    [v / 4, v / 2, v],
                    [v / 3, v, v / 3],
                    [v, v / 4, v / 4],
                    [v, v, v / 4],
                ] {
                    let bg = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    let s = custom_model(&c, bg);
                    assert_eq!(s.background, bg);
                    let marks = [
                        ("lines", s.entity, 4.5),
                        ("selection", s.selected, 3.0),
                        ("window box", s.window, 3.0),
                        ("crossing box", s.crossing, 3.0),
                        ("snap", s.snap, 4.5),
                        ("crosshair", s.crosshair, 3.0),
                    ];
                    for (what, colour, floor) in marks {
                        let ratio = contrast(colour, bg);
                        assert!(ratio >= floor, "{rgb:?} {what}: {ratio:.2} < {floor}");
                    }
                }
            }
        }
    }

    /// Marks that already read are left alone, so the usual dark and pale
    /// looks do not change.
    #[test]
    fn a_background_that_already_works_keeps_the_stock_marks() {
        let c = Colors::neutral();
        let pale = Color32::from_gray(0xEE);
        let (custom, stock) = (custom_model(&c, pale), light(&c, pale));
        assert_eq!(
            (
                custom.selected,
                custom.snap,
                custom.crossing,
                custom.crosshair
            ),
            (stock.selected, stock.snap, stock.crossing, stock.crosshair)
        );
    }

    #[test]
    fn legible_goes_no_further_than_it_must() {
        let bg = Color32::from_gray(0x78);
        let accent = Color32::from_rgb(61, 125, 184);
        let fixed = legible(accent, bg, 3.0);
        assert!(contrast(fixed, bg) >= 3.0);
        assert!(
            contrast(fixed, bg) < 3.3,
            "nudged, not pushed to black or white"
        );
        assert_eq!(legible(Color32::WHITE, Color32::BLACK, 3.0), Color32::WHITE);
    }

    #[test]
    fn layouts_are_on_light_paper_unless_dark_is_chosen_and_the_model_never_is() {
        let grey = PaperColour::LightGrey;
        for c in [Colors::neutral(), Colors::slate()] {
            for paper in [LayoutPaper::Light, LayoutPaper::Dark] {
                assert_eq!(layout_style(&c, MODEL, paper, grey).background, c.canvas_bg);
            }
            for space in [SHEET, THROUGH] {
                let light = layout_style(&c, space, LayoutPaper::Light, WHITE);
                assert_eq!((light.background, light.entity), (Color32::WHITE, INK));
                let tinted = layout_style(&c, space, LayoutPaper::Light, grey);
                assert_eq!(tinted.background, Color32::from_gray(0xEE));
                let dark = layout_style(&c, space, LayoutPaper::Dark, grey);
                assert_eq!((dark.background, dark.entity), (c.canvas_bg, c.text));
                // Around the sheet it is dark on either paper.
                assert_eq!(light.surround, dark.surround);
                assert_eq!(light.crosshair, CROSSHAIR_ON_PAPER);
                assert_eq!(dark.crosshair, Crosshair::OFF_WHITE);
            }
        }
    }

    #[test]
    fn what_is_drawn_on_light_paper_can_be_seen_on_every_paper_offered() {
        for c in [Colors::neutral(), Colors::slate()] {
            for paper in PaperColour::ALL {
                let s = layout_style(&c, SHEET, LayoutPaper::Light, paper);
                let marks = [
                    ("lines", s.entity),
                    ("selection", s.selected),
                    ("window box", s.window),
                    ("crossing box", s.crossing),
                    ("crosshair", s.crosshair),
                ];
                for (what, colour) in marks {
                    let ratio = contrast(colour, s.background);
                    assert!(ratio >= 3.0, "{paper:?} {what}: {ratio:.2}");
                }
                // The snap label is small text.
                let ratio = contrast(s.snap, s.background);
                assert!(ratio >= 4.5, "{paper:?} snap: {ratio:.2}");
            }
        }
    }

    #[test]
    fn layoutpaper_flips_the_paper_and_its_button_shows_light() {
        let registry = crate::commands::build_registry();
        let mut state = AppState::new();
        assert!(
            registry.is_checked("view.layout_paper", &state),
            "light to begin with"
        );
        registry.execute("view.layout_paper", &mut state).unwrap();
        assert_eq!(state.settings.layout_paper, LayoutPaper::Dark);
        assert!(!registry.is_checked("view.layout_paper", &state));
        assert_eq!(state.message, "Layouts are shown on dark paper");
        registry.execute("view.layout_paper", &mut state).unwrap();
        assert_eq!(state.settings.layout_paper, LayoutPaper::Light);
        assert!(registry.is_checked("view.layout_paper", &state));
    }
}
