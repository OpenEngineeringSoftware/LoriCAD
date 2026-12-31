//! `TRANSPARENCY`: whether the light background of a black-and-white picture
//! is clear, so the drawing shows through it. A colour or grey picture has no
//! background to clear (its own transparency, in a PNG's alpha, always
//! shows), so those are left as they are and the command says so.

use std::path::Path;

use loricad_commands::{Cancelled, Command, Editor, Options, Wording};
use loricad_core::{Document, Entity, EntityId, ImageEntity};
use loricad_ui::key;

use crate::image_clip_cmd::{change, select_pictures};
use crate::state::AppState;

/// The commands, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("raster.transparency", "TRANSPARENCY", |s: &mut AppState| {
            s.start_command("TRANSPARENCY", image_transparency)
        })
        .checked(|s| s.is_running("TRANSPARENCY"))
        .transparent(),
    ]
}

pub(crate) fn image_transparency(ed: &mut Editor) -> Result<(), Cancelled> {
    let pictures = select_pictures(ed, key!("Select image to change"))?;
    let first = pictures.first().copied();
    let current = ed.read(move |doc| match doc.object(first?)?.entity {
        Entity::Image(ref image) => Some(image.transparency),
        _ => None,
    })?;
    let Some(current) = current else {
        ed.say(key!("Select an image: only a picture has transparency."));
        return Ok(());
    };
    let options = Options::<String>::new(key!("Enter transparency mode"))
        .keyword("ON", "ON")
        .keyword("OFF", "OF")
        .default(if current { "ON" } else { "OFF" }.to_owned());
    let on = ed.get_keyword(options)? == "ON";
    let allowed = if on {
        let (allowed, left) = bitonal_only(ed, &pictures)?;
        if left > 0 {
            ed.say(left_in_colour(left));
        }
        allowed
    } else {
        pictures
    };
    let done = change(ed, "Image transparency", &allowed, move |image| {
        (image.transparency != on).then(|| ImageEntity {
            transparency: on,
            ..image.clone()
        })
    })?;
    if done > 0 {
        ed.say(Wording::count(
            done,
            key!("Changed %{count} image."),
            key!("Changed %{count} images."),
        ));
    }
    Ok(())
}

/// What is said of `count` pictures left as they are.
pub(crate) fn left_in_colour(count: usize) -> Wording {
    Wording::count(
        count,
        key!("Transparency applies only to black and white pictures: %{count} picture was left as it is."),
        key!("Transparency applies only to black and white pictures: %{count} pictures were left as they are."),
    )
}

/// Whether `entity` is a picture known to be in colour or grey, which has no
/// background to clear.
pub(crate) fn in_colour(document: &Document, entity: &Entity, host: Option<&str>) -> bool {
    match entity {
        Entity::Image(image) => {
            (document.raster_def(image.def)).is_some_and(|def| colour_file(&def.path, host))
        }
        _ => false,
    }
}

/// Whether the file at `path` is known to be a colour or grey picture.
fn colour_file(path: &str, host: Option<&str>) -> bool {
    loricad_files::resolve(path, host.map(Path::new))
        .ok()
        .and_then(|file| loricad_raster::probe(&file).ok())
        .is_some_and(|probe| !probe.bitonal)
}

/// The pictures whose files are not known to be colour or grey, and how many
/// that leaves out. A file that cannot be read is allowed: it is not known.
fn bitonal_only(
    ed: &mut Editor,
    pictures: &[EntityId],
) -> Result<(Vec<EntityId>, usize), Cancelled> {
    let ids = pictures.to_vec();
    let files: Vec<(EntityId, String)> = ed.read(move |doc| {
        ids.iter()
            .filter_map(|id| match &doc.object(*id)?.entity {
                Entity::Image(image) => Some((*id, doc.raster_def(image.def)?.path.clone())),
                _ => None,
            })
            .collect()
    })?;
    let host = crate::xref_cmd::host_dir(ed);
    let mut allowed = Vec::new();
    for (id, path) in files {
        if !colour_file(&path, host.as_deref()) {
            allowed.push(id);
        }
    }
    let left = pictures.len() - allowed.len();
    Ok((allowed, left))
}

#[cfg(test)]
#[path = "image_transparency_cmd_tests.rs"]
mod tests;
