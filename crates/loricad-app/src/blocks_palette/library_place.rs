//! Placing a library block chosen in the Blocks palette. The block is
//! settled as LIBINSERT settles it (nothing asked when the drawing has the
//! same block; otherwise add as new, use the drawing's or replace), then
//! placed with the palette's options. The first block placed brings the
//! definition with it, in one undo step; with Repeat placement the next ones
//! are inserts of the block now in the drawing, one undo step each. A block
//! read from a file is placed the same way (see `from_file`).

use loricad_commands::{Cancelled, Editor, InsertFromLibrary, LibraryInsertSink};
use loricad_content::blocks_payload::BlockUuid;
use loricad_core::block::FieldText;
use loricad_core::{BlockId, Document, LibraryPlacement};
use loricad_ui::key;

use super::library_layer::{layer_in, of_block, say_if_hidden};
use super::place::{again, ask_placement, place, units_of, wanted_layer, LiveOptions};
use super::recent::{note, RecentBlock};
use crate::attribute_prompt::ask_values;
use crate::defaults::EditorDefaults;
use crate::library_insert_cmd::settle_all;

/// Places library block `id` with the palette's options.
pub fn place_from_library(
    ed: &mut Editor,
    id: BlockUuid,
    live: LiveOptions,
) -> Result<(), Cancelled> {
    let found = ed.defaults().library.with(|lib| {
        let (doc, block) = lib.source(id)?;
        Some((doc.clone(), block))
    });
    let Ok(Some((source, root))) = found else {
        ed.say(key!("That block is no longer in the library."));
        return Ok(());
    };
    place_source(ed, source, root, live, Origin::Library(id))
}

/// Where a block placed from another drawing comes from.
#[derive(Clone, Copy, Debug)]
pub enum Origin {
    Library(BlockUuid),
    /// A file the user picked.
    File,
}

/// Places block `root` of `source` with the palette's options: its name
/// settled first, the definition brought with the first block placed.
pub fn place_source(
    ed: &mut Editor,
    source: Document,
    root: BlockId,
    live: LiveOptions,
    origin: Origin,
) -> Result<(), Cancelled> {
    let defaults = ed.defaults();
    let folder_layer = match origin {
        Origin::Library(id) => of_block(&defaults.library, id),
        Origin::File => None,
    };
    let Some(def) = source.block(root).map(|b| b.with_unresolved_fields()) else {
        return Ok(());
    };
    let clashes = {
        let source = source.clone();
        ed.read(move |doc| doc.block_clashes(&source, root).unwrap_or_default())?
    };
    let choices = settle_all(ed, &source, clashes)?;

    let ratio = units_of(ed, &def)?;
    let Some(placement) = ask_placement(ed, &def, &live, ratio)? else {
        return Ok(());
    };
    let asked = ask_values(ed, &def, placement.scale, placement.rotation)?;
    let numbering = asked.numbering;
    let name = def.name.clone();
    let values = asked
        .references
        .into_iter()
        .map(|r| r.value)
        .collect::<Vec<FieldText>>();
    let mut placement = LibraryPlacement {
        insertion: placement.at,
        scale_x: placement.scale.0,
        scale_y: placement.scale.1,
        rotation: placement.rotation,
        values: Some(values),
        layer: None,
    };
    let on = wanted_layer(&live, folder_layer.as_ref());
    let layer = on.clone();
    let sink = LibraryInsertSink::default();
    let reporting = sink.clone();
    let guard = sink.clone();
    let step = match origin {
        Origin::Library(_) => "Insert from library",
        Origin::File => "Insert from file",
    };
    let done = ed.transaction(step, move |tx| {
        placement.layer = layer.as_ref().map(|layer| layer_in(tx, layer));
        let action = InsertFromLibrary::new(source, root, choices, placement);
        tx.perform(action.reporting(reporting));
        match guard.lock().map_or(None, |r| r.refused) {
            None => {
                crate::attribute_prompt::save_numbering(tx, &name, &numbering);
                Ok(())
            }
            Some(_) => Err(Cancelled),
        }
    });
    let report = sink.lock().map(|r| r.clone()).unwrap_or_default();
    if let Some(why) = report.refused {
        ed.say(crate::message_language::because(
            key!("Nothing was inserted: %{why}"),
            why.to_string(),
        ));
        return Ok(());
    }
    done?;
    for warning in &report.warnings {
        ed.say(warning.to_string());
    }
    say_if_hidden(ed, on.as_ref())?;
    let recent = match origin {
        Origin::Library(id) => {
            // Recent is a courtesy: a failure to note it is not worth saying.
            let _ = defaults.library.with(|lib| lib.touch_recent(id));
            RecentBlock::Library(id)
        }
        Origin::File => RecentBlock::Drawing(report.block_name.clone()),
    };
    note(ed, recent.clone());
    if !again(&live) {
        return Ok(());
    }
    let name = report.block_name.clone();
    match ed.read(move |doc| doc.block_named(&name).cloned())? {
        Some(block) => place(ed, block, live, recent, folder_layer),
        None => Ok(()),
    }
}
