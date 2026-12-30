//! The Attach External Reference dialog XATTACH opens, laid out as AutoCAD's:
//! the name and path on top; the reference type and path type side by side;
//! the insertion point, scale and rotation below, each "specified on-screen"
//! or typed. The file chooser opens first, as AutoCAD's does. Anything left
//! on-screen is asked in the drawing after OK.

use eframe::egui;
use loricad_commands::{Reply, Wants};
use loricad_core::{Point, XrefAttachDraft, XrefKind, XrefPathType};
use loricad_ui::i18n::tr;
use loricad_ui::widgets;
use rust_i18n::t;

use super::LoriCADApp;
use crate::picker::Cleared;
use crate::xref_source::{source_problem, stem_of, DRAWINGS};

const WIDTH: f32 = 560.0;

impl LoriCADApp {
    pub(super) fn xref_attach_window(&mut self, ctx: &egui::Context) {
        let wanted = self
            .state
            .waiting()
            .filter(|ask| ask.wants == Wants::XrefAttachDialog)
            .map(|ask| ask.xref_attach.clone());
        let Some(start) = wanted else {
            self.state.command_dialogs.xref_attach = None;
            return;
        };
        let dir = self.state.xref_host_dir().map(std::path::PathBuf::from);
        if self.state.command_dialogs.xref_attach.is_none() {
            let Some(mut draft) = start.map(|draft| *draft) else {
                return;
            };
            // The file chooser opens first, as AutoCAD's does; cancelling it
            // ends the command.
            if draft.source_path.trim().is_empty() {
                let Some(pass) = Cleared::wait(ctx, "xref") else {
                    return;
                };
                match self.state.picker.with(pass).open_file(
                    &t!("Attach External Reference"),
                    dir.as_deref(),
                    DRAWINGS,
                ) {
                    Some(path) => choose(&mut draft, &path),
                    None => {
                        self.state.cancel_command();
                        return;
                    }
                }
            }
            self.state.command_dialogs.xref_attach = Some(draft);
        }
        let Some(mut draft) = self.state.command_dialogs.xref_attach.take() else {
            return;
        };
        let problem = draft
            .problem(self.state.session().document())
            .or_else(|| source_problem(&draft.source_path, self.state.xref_host_dir().as_deref()));
        let picker = &mut self.state.picker;
        let theme = &self.theme;
        let (mut open, mut accepted, mut cancel) = (true, false, false);

        widgets::dialog(
            ctx,
            theme,
            &t!("Attach External Reference"),
            &mut open,
            WIDTH,
            |ui| {
                name_and_path(ui, theme, &mut draft, picker.as_mut(), dir.as_deref());
                ui.add_space(8.0);
                // Columns give each group its share of the width; boxes laid
                // side by side in `horizontal_top` collapsed to a letter wide.
                ui.columns(2, |columns| {
                    widgets::group_box(&mut columns[0], theme, &t!("Reference Type"), |ui| {
                        ui.radio_value(&mut draft.kind, XrefKind::Attach, t!("Attachment"));
                        ui.radio_value(&mut draft.kind, XrefKind::Overlay, t!("Overlay"));
                    });
                    widgets::group_box(&mut columns[1], theme, &t!("Path Type"), |ui| {
                        ui.radio_value(&mut draft.path_type, XrefPathType::Full, t!("Full path"));
                        ui.radio_value(
                            &mut draft.path_type,
                            XrefPathType::Relative,
                            t!("Relative path"),
                        );
                        ui.radio_value(&mut draft.path_type, XrefPathType::NoPath, t!("No path"));
                    });
                });
                ui.add_space(8.0);
                ui.columns(3, |columns| {
                    widgets::group_box(&mut columns[0], theme, &t!("Insertion Point"), |ui| {
                        insertion(ui, theme, &mut draft.insertion);
                    });
                    widgets::group_box(&mut columns[1], theme, &t!("Scale"), |ui| {
                        scale(ui, theme, &mut draft.scale);
                    });
                    widgets::group_box(&mut columns[2], theme, &t!("Rotation"), |ui| {
                        rotation(ui, theme, &mut draft.rotation);
                    });
                });
                ui.add_space(6.0);
                if let Some(why) = problem.as_ref() {
                    ui.colored_label(ui.visuals().error_fg_color, tr(why));
                }
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(problem.is_none(), |ui| {
                            if widgets::primary_button(ui, theme, &t!("OK")).clicked() {
                                accepted = true;
                            }
                        });
                        cancel = widgets::secondary_button(ui, theme, &t!("Cancel")).clicked();
                    });
                });
            },
        );

        if accepted {
            // The label was drawn with last frame's draft; check the accepted
            // one, so a name or scale typed in this frame cannot slip through.
            if draft.problem(self.state.session().document()).is_some() {
                self.state.command_dialogs.xref_attach = Some(draft);
            } else {
                self.state.command_dialogs.xref_attach = None;
                self.state.reply(Reply::XrefAttach(Box::new(draft)));
            }
        } else if cancel || !open {
            self.state.command_dialogs.xref_attach = None;
            self.state.cancel_command();
        } else {
            self.state.command_dialogs.xref_attach = Some(draft);
        }
    }
}

fn name_and_path(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut XrefAttachDraft,
    picker: &mut dyn crate::picker::FilePicker,
    dir: Option<&std::path::Path>,
) {
    egui::Grid::new("xref_attach_source")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            ui.label(t!("Name:"));
            ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(f32::INFINITY));
            ui.end_row();
            ui.label(t!("Path:"));
            let mut browse = None;
            widgets::field_row(ui, &mut draft.source_path, |ui| {
                browse = Cleared::button(ui, theme, &t!("Browse..."));
            });
            if let Some(pass) = browse {
                if let Some(path) =
                    picker
                        .with(pass)
                        .open_file(&t!("Attach External Reference"), dir, DRAWINGS)
                {
                    choose(draft, &path);
                }
            }
            ui.end_row();
        });
}

/// A file was chosen: use it, and name the reference for it unless the name
/// was changed by hand.
fn choose(draft: &mut XrefAttachDraft, path: &std::path::Path) {
    let old_stem = stem_of(&draft.source_path);
    if draft.name.trim().is_empty() || draft.name == old_stem {
        draft.name = stem_of(&path.to_string_lossy());
    }
    draft.source_path = path.to_string_lossy().into_owned();
}

fn insertion(ui: &mut egui::Ui, theme: &loricad_ui::Theme, value: &mut Option<Point>) {
    specify_on_screen(ui, value.is_none(), value, || Some(Point::new(0.0, 0.0)));
    if let Some(point) = value.as_mut() {
        egui::Grid::new("xref_attach_point")
            .num_columns(2)
            .spacing([6.0, 4.0])
            .show(ui, |ui| {
                ui.label("X:");
                widgets::number_field(ui, theme, &mut point.x, "", 0.1);
                ui.end_row();
                ui.label("Y:");
                widgets::number_field(ui, theme, &mut point.y, "", 0.1);
                ui.end_row();
            });
    }
}

fn scale(ui: &mut egui::Ui, theme: &loricad_ui::Theme, value: &mut Option<(f64, f64)>) {
    specify_on_screen(ui, value.is_none(), value, || Some((1.0, 1.0)));
    if let Some((x, y)) = value.as_mut() {
        let mut factor = *x;
        if widgets::number_field(ui, theme, &mut factor, "", 0.1).changed() {
            *x = factor;
            *y = factor;
        }
    }
}

fn rotation(ui: &mut egui::Ui, theme: &loricad_ui::Theme, value: &mut Option<f64>) {
    specify_on_screen(ui, value.is_none(), value, || Some(0.0));
    if let Some(angle) = value.as_mut() {
        let mut degrees = angle.to_degrees();
        if widgets::number_field(ui, theme, &mut degrees, "\u{b0}", 1.0).changed() {
            *angle = degrees.to_radians();
        }
    }
}

/// The "Specify On-screen" switch for one group: an on-screen value is
/// `None`, and turning the switch off starts the typed value from `typed`.
fn specify_on_screen<T>(
    ui: &mut egui::Ui,
    on_screen: bool,
    value: &mut Option<T>,
    typed: impl FnOnce() -> Option<T>,
) {
    let mut on_screen = on_screen;
    if ui
        .checkbox(&mut on_screen, t!("Specify On-screen"))
        .changed()
    {
        *value = if on_screen { None } else { typed() };
    }
}
