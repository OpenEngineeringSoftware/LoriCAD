use loricad_core::{
    Entity, ImageClip, ImageClipBoundary, Point, RasterImageDef, RasterImageDefId,
    RasterResolutionUnits,
};

use super::*;
use crate::properties::{shared_object_value, with_object_value};
use crate::state::AppState;

/// 300 x 200 pixels at (10, 20), two drawing units a pixel.
fn picture() -> ImageEntity {
    ImageEntity::new(
        RasterImageDefId(1),
        Point::new(10.0, 20.0),
        Point::new(2.0, 0.0),
        Point::new(0.0, 2.0),
        (300, 200),
    )
    .unwrap()
}

fn clipped() -> ImageEntity {
    ImageEntity {
        clipping: true,
        clip: Some(ImageClip {
            boundary: ImageClipBoundary::Rectangle {
                first: Point::new(10.0, 10.0),
                second: Point::new(50.0, 50.0),
            },
            inside: false,
        }),
        ..picture()
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// A drawing holding `pictures`, all selected, of a definition whose pixel
/// measures `pixel`, in a file with no resolution. The file does not exist.
fn drawing(pictures: Vec<ImageEntity>, pixel: f64) -> AppState {
    sized(pictures, pixel, RasterResolutionUnits::None)
}

fn sized(pictures: Vec<ImageEntity>, pixel: f64, units: RasterResolutionUnits) -> AppState {
    let mut state = AppState::new();
    let def = RasterImageDef {
        id: RasterImageDefId(1),
        name: "plan".to_owned(),
        path: "no such folder/plan.png".to_owned(),
        size_px: (300, 200),
        pixel_size: (pixel, pixel),
        loaded: true,
        resolution_units: units,
    };
    state.perform(loricad_commands::SetRasterDefinitions::new(vec![def], 2));
    for picture in pictures {
        state.add_entity(Entity::Image(Box::new(picture)));
    }
    state.select_all();
    state
}

fn first(state: &AppState) -> ImageEntity {
    match &state.session().document().objects()[0].entity {
        Entity::Image(image) => (**image).clone(),
        _ => panic!("a picture"),
    }
}

#[test]
fn a_new_size_keeps_the_proportions_and_the_insertion_point() {
    let i = picture();
    assert_eq!(value(&i, Field::Width), 600.0);
    assert_eq!(value(&i, Field::Height), 400.0);
    let wider = with_value(&i, Field::Width, 300.0).unwrap();
    assert!(near(value(&wider, Field::Height), 200.0));
    assert_eq!(wider.insertion, i.insertion);
    let taller = with_value(&i, Field::Height, 800.0).unwrap();
    assert!(near(value(&taller, Field::Width), 1200.0));
    assert!(with_value(&i, Field::Width, 0.0).is_none());
    assert!(with_value(&i, Field::Height, -5.0).is_none());
}

#[test]
fn a_picture_turns_about_its_insertion_point_even_when_mirrored() {
    let turned = with_value(&picture(), Field::Angle, 30.0).unwrap();
    assert!(near(value(&turned, Field::Angle), 30.0));
    assert_eq!(turned.insertion, picture().insertion);
    assert!(near(value(&turned, Field::Width), 600.0));
    let mirrored = picture().mirrored(Point::new(0.0, 0.0), Point::new(0.0, 1.0));
    let turned = with_value(&mirrored, Field::Angle, 45.0).unwrap();
    assert!(near(value(&turned, Field::Angle), 45.0));
    let side = |i: &ImageEntity| i.u.x * i.v.y - i.u.y * i.v.x;
    assert!(side(&turned) < 0.0, "still mirrored");
}

#[test]
fn the_levels_stop_at_0_and_100() {
    let i = picture();
    let faded = with_value(&i, Field::Fade, 40.4).unwrap();
    assert_eq!(faded.fade, 40);
    assert_eq!(value(&i, Field::Brightness), 50.0);
    for bad in [-1.0, 100.5] {
        assert!(with_value(&i, Field::Contrast, bad).is_none());
    }
}

#[test]
fn the_clip_is_switched_only_when_there_is_a_boundary() {
    let editable = |i: &ImageEntity| {
        (rows(i).iter())
            .find(|r| r.field == Field::Clipped)
            .unwrap()
            .editable
    };
    assert!(!editable(&picture()));
    assert!(with_value(&picture(), Field::Clipped, 1.0).is_none());
    let i = clipped();
    assert!(editable(&i) && value(&i, Field::Clipped) == 1.0);
    let whole = with_value(&i, Field::Clipped, 0.0).unwrap();
    assert!(!whole.clipping && whole.clip == i.clip, "boundary kept");
}

#[test]
fn with_no_resolution_the_scale_is_the_units_a_pixel_measures() {
    // The pixel as AutoCAD, LoriCAD and a file that does not say write it.
    for pixel in [1.0 / 300.0, 1.0, 0.0] {
        let state = drawing(vec![picture()], pixel);
        assert!(near(scale(state.session().document(), &picture()), 2.0));
    }
    let state = drawing(vec![picture()], 1.0);
    let document = state.session().document();
    let object = &document.objects()[0];
    let shown = shared_object_value(document, &[object], Field::Scale).unwrap();
    assert!(near(shown, 2.0));
    let Some(Entity::Image(half)) = with_object_value(document, object, Field::Scale, 1.0) else {
        panic!("the scale is editable");
    };
    assert!(near(half.width_units(), 300.0) && near(half.height_units(), 200.0));
    assert!(with_object_value(document, object, Field::Scale, 0.0).is_none());
}

#[test]
fn a_picture_with_a_real_size_has_its_scale_from_it() {
    let at = |pixel: f64| {
        let state = sized(vec![picture()], pixel, RasterResolutionUnits::Inch);
        scale(state.session().document(), &picture())
    };
    // Half a unit a pixel, shown at two.
    assert!(near(at(0.5), 4.0));
    // Attached to a drawing with no unit: a pixel is a unit there.
    assert!(near(at(1.0), 2.0));
}

#[test]
fn the_panel_changes_every_picture_in_one_step() {
    let mut state = drawing(vec![picture(), clipped()], 1.0);
    state.set_property(Field::Scale, "Scale", 1.0, None);
    assert!(near(first(&state).width_units(), 300.0));
    state.set_property(Field::Shown, "Show image", 0.0, None);
    assert!(!first(&state).show);
    state.undo();
    assert!(first(&state).show);
    // A file that cannot be read is not known to be in colour.
    state.set_property(Field::Transparency, "Background transparency", 1.0, None);
    assert!(first(&state).transparency);
    assert_eq!(state.session().document().validate(), Ok(()));
}

#[test]
fn a_level_out_of_range_says_which_are_allowed() {
    let mut state = drawing(vec![picture()], 1.0);
    state.set_property(Field::Fade, "Fade", 150.0, None);
    assert_eq!(first(&state).fade, 0);
    assert_eq!(
        state.message,
        "Brightness, contrast and fade must be between 0 and 100."
    );
}

#[test]
fn list_and_power_select_read_the_scale_too() {
    let mut state = drawing(vec![picture()], 1.0);
    state.start_command("LIST", crate::list_cmd::list_objects);
    state.settle_command();
    let said: Vec<String> = state.cmdline.shown_log().collect();
    assert!(
        said.iter().any(|l| l.trim().starts_with("Scale: 2")),
        "{said:?}"
    );
}
