//! The Properties sections of pictures, as AutoCAD lays them out: Image
//! Adjust, Geometry, then Misc with the name and saved path of the picture's
//! definition, read only (the Image Manager changes them).

use eframe::egui::{Align2, FontId, Sense, Ui};
use loricad_core::{Document, Entity, Object, RasterImageDef};
use loricad_ui::i18n::tr;
use loricad_ui::Theme;
use rust_i18n::t;

use super::value_row::value_row;
use super::{row_frame, section, Edit};
use crate::attr_rows::VARIES;
use crate::object_group::Group;
use crate::properties::{is_level, Field, Row};
use crate::state::AppState;

/// Whether these sections are for `shown`: pictures and nothing else.
pub(super) fn apply(shown: &[&Object]) -> bool {
    !shown.is_empty() && shown.iter().all(|o| matches!(o.entity, Entity::Image(_)))
}

/// Draws the sections of the pictures `shown`, whose rows are `rows`.
pub(super) fn show(
    ui: &mut Ui,
    theme: &Theme,
    state: &AppState,
    shown: &[&Object],
    rows: &[Row],
    kind: Option<Group>,
) -> Option<Edit> {
    let document = state.session().document();
    let of = |ui: &mut Ui, wanted: fn(Field) -> bool| {
        let mut edit = None;
        for row in rows.iter().filter(|r| wanted(r.field)) {
            edit = value_row(ui, theme, state, shown, row, kind).or(edit);
        }
        edit
    };
    let adjust = section(ui, theme, &t!("Image Adjust"), |ui| of(ui, is_level));
    let geometry = section(ui, theme, &t!("Geometry"), |ui| {
        of(ui, |f| !is_level(f) && !is_display(f))
    });
    let misc = section(ui, theme, &t!("Misc"), |ui| {
        let name = shared(document, shown, |def| &def.name);
        read_only(ui, theme, &t!("Name"), name);
        let path = shared(document, shown, |def| &def.path);
        read_only(ui, theme, &t!("Saved Path"), path);
        of(ui, is_display)
    });
    misc.or(geometry).or(adjust)
}

/// What of a picture shows: the rows of the Misc section.
fn is_display(field: Field) -> bool {
    matches!(field, Field::Shown | Field::Clipped | Field::Transparency)
}

/// The text the definitions of `shown` share; `None` when they differ.
fn shared<'a>(
    document: &'a Document,
    shown: &[&Object],
    text: fn(&RasterImageDef) -> &String,
) -> Option<&'a str> {
    let mut texts = shown.iter().map(|o| match &o.entity {
        Entity::Image(i) => document.raster_def(i.def).map_or("", |def| text(def)),
        _ => "",
    });
    let first = texts.next()?;
    texts.all(|t| t == first).then_some(first)
}

/// A row that cannot be typed over. A path is often longer than the panel is
/// wide: all of it shows while the pointer is on it.
fn read_only(ui: &mut Ui, theme: &Theme, label: &str, text: Option<&str>) {
    let (_, cell) = row_frame(ui, theme, label);
    let varies = tr(VARIES);
    let font = FontId::proportional(theme.font_size_body);
    let drawn = ui.painter_at(cell).text(
        cell.left_center() + eframe::egui::vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        text.unwrap_or(&varies),
        font,
        theme.colors.text_weak,
    );
    if let Some(text) = text.filter(|_| drawn.right() > cell.right()) {
        let id = ui.scope_id().with(("image_definition", label));
        ui.interact(cell, id, Sense::hover()).on_hover_text(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{ImageEntity, Point, RasterImageDefId, RasterResolutionUnits};

    fn picture(def: u64) -> Entity {
        let (at, u, v) = (Point::default(), Point::new(1.0, 0.0), Point::new(0.0, 1.0));
        let image = ImageEntity::new(RasterImageDefId(def), at, u, v, (10, 10)).unwrap();
        Entity::Image(Box::new(image))
    }

    #[test]
    fn pictures_of_one_file_share_its_name_and_path_and_others_vary() {
        let def = |id: u64, name: &str| RasterImageDef {
            id: RasterImageDefId(id),
            name: name.to_owned(),
            path: "plan.png".to_owned(),
            size_px: (10, 10),
            pixel_size: (1.0, 1.0),
            loaded: true,
            resolution_units: RasterResolutionUnits::None,
        };
        let mut state = AppState::new();
        let defs = vec![def(1, "plan"), def(2, "logo")];
        state.perform(loricad_commands::SetRasterDefinitions::new(defs, 3));
        for entity in [picture(1), picture(1), picture(2)] {
            state.add_entity(entity);
        }
        let document = state.session().document();
        let all: Vec<&Object> = document.objects().iter().collect();
        assert!(apply(&all) && !apply(&[]));
        assert_eq!(shared(document, &all[..2], |d| &d.name), Some("plan"));
        assert_eq!(shared(document, &all, |d| &d.name), None);
        assert_eq!(shared(document, &all, |d| &d.path), Some("plan.png"));
    }
}
