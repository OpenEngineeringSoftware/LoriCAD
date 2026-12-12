//! Pictures of blocks, drawn by the canvas's CPU rasteriser and kept as
//! textures until the block or the library changes. A picture of a drawing
//! block is kept through every change of the drawing that leaves its
//! definition alone (a block inserted, a line drawn, a layer switched off or
//! given another colour): a picture shows the block, not the drawing's
//! current look. A picture of a library block is kept
//! through changes of the library that leave its blocks alone (one noted as
//! recent, a favourite, a block renamed or moved). A few are made each frame
//! so opening a big library does not stall the window.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use eframe::egui;
use loricad_canvas::preview::Preview;
use loricad_content::blocks_payload::BlockUuid;
use loricad_content::library::BlockInfo;
use loricad_core::{BlockId, Document};

use super::Env;

/// Pictures made in one frame.
const PER_FRAME: usize = 4;

/// A picture, or `None` for a block that has nothing to draw.
type Slot = Option<egui::TextureHandle>;

/// A drawing block's picture and the definition it was made from (its
/// address: a changed definition is a new one).
type Made = (usize, Slot);

/// A picture kept through a change no picture shows, whose definition's
/// address is noted at the next frame.
const UNNOTED: usize = 0;

/// The address of a block's definition, which changes with the definition.
fn address(doc: &Document, name: &str) -> Option<usize> {
    doc.block_named(name).map(|b| Arc::as_ptr(b) as usize)
}

/// What a library block's picture shows of its row: not its name, folder,
/// description, tags or favourite mark.
fn shape_of(info: &BlockInfo) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (info.unit.code(), info.dynamic, info.has_attributes).hash(&mut hasher);
    info.components.hash(&mut hasher);
    hasher.finish()
}

/// The library's blocks and Trash as the pictures see them: each block's
/// `shape_of`, and one number for the Trash. A block replaced by a new one
/// of the same id passes through the Trash, so a changed Trash lets every
/// picture go.
fn library_look(env: &Env) -> Option<(HashMap<BlockUuid, u64>, u64)> {
    env.library
        .with(|lib| {
            let shapes = lib.blocks().iter().map(|b| (b.id, shape_of(b))).collect();
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            for item in lib.trash_items() {
                item.id.hash(&mut hasher);
            }
            (shapes, hasher.finish())
        })
        .ok()
}

#[derive(Default)]
pub struct Thumbnails {
    /// Each library block's picture and the `shape_of` it was made from.
    library: HashMap<BlockUuid, (u64, Slot)>,
    /// The library's Trash when its pictures were last checked.
    trash: u64,
    drawing: HashMap<String, Made>,
    library_stamp: u64,
    drawing_revision: u64,
    /// Pictures of the file being imported: its blocks, and (`None`) the
    /// whole file as one block; by file, for a folder being imported.
    import: HashMap<(usize, Option<BlockId>), Slot>,
    made: usize,
}

impl Thumbnails {
    /// Lets go of pictures that no longer match the library or the drawing.
    pub fn keep_current(&mut self, env: &Env) {
        let (doc, drawing_revision) = (env.document, env.revision);
        let library_stamp = env.library.stamp();
        if self.library_stamp != library_stamp {
            // The high half is the library's folder: another folder, another library.
            let same_folder = self.library_stamp >> 32 == library_stamp >> 32;
            match library_look(env) {
                Some((shapes, trash)) if same_folder && trash == self.trash => {
                    self.library
                        .retain(|id, (shape, _)| shapes.get(id) == Some(shape));
                }
                look => {
                    self.library.clear();
                    self.trash = look.map_or(0, |(_, trash)| trash);
                }
            }
            self.library_stamp = library_stamp;
        }
        if self.drawing_revision == drawing_revision {
            for (name, (made, _)) in self.drawing.iter_mut() {
                if *made == UNNOTED {
                    *made = address(doc, name).unwrap_or(UNNOTED);
                }
            }
        } else {
            self.drawing
                .retain(|name, (made, _)| address(doc, name) == Some(*made));
            self.drawing_revision = drawing_revision;
        }
        self.made = 0;
    }

    /// Follows a block of the drawing renamed from `from` to `to`, which
    /// took the drawing from revision `before` to `after`. No picture shows a
    /// block's name, so every picture still holds: the renamed one is kept
    /// under its new name instead of all being made again.
    pub fn drawing_block_renamed(&mut self, from: &str, to: &str, (before, after): (u64, u64)) {
        if self.drawing_revision != before {
            return;
        }
        if let Some((_, slot)) = self.drawing.remove(from) {
            // Its definition is a new one: its address is noted next frame.
            self.drawing.insert(to.to_owned(), (UNNOTED, slot));
        }
        self.drawing_revision = after;
    }

    /// The drawing blocks that have a picture, by name.
    #[cfg(test)]
    pub fn drawing_pictures(&self) -> Vec<String> {
        let mut names: Vec<String> = self.drawing.keys().cloned().collect();
        names.sort_unstable();
        names
    }

    /// Keeps every picture through a change of the drawing from revision
    /// `before` to `after` that no picture shows (a block's unit).
    pub fn drawing_unchanged(&mut self, (before, after): (u64, u64)) {
        if self.drawing_revision == before {
            self.drawing_revision = after;
            for (made, _) in self.drawing.values_mut() {
                *made = UNNOTED;
            }
        }
    }

    /// The picture of a library block. `Err(())` while it has not been made
    /// yet this frame; `Ok(None)` when there is nothing to draw.
    pub fn library_block(
        &mut self,
        ctx: &egui::Context,
        env: &Env,
        id: BlockUuid,
    ) -> Result<Option<&egui::TextureHandle>, ()> {
        if !self.library.contains_key(&id) {
            if self.made >= PER_FRAME {
                ctx.request_repaint();
                return Err(());
            }
            self.made += 1;
            let (shape, picture) = env
                .library
                .with(|lib| {
                    let shape = lib.block(id).map_or(0, |b| shape_of(&b));
                    let picture = lib.source(id).and_then(|(doc, b)| picture_of(&doc, b));
                    (shape, picture)
                })
                .unwrap_or((0, None));
            let slot = upload(ctx, "cm_lib", picture);
            self.library.insert(id, (shape, slot));
        }
        Ok(self.library.get(&id).and_then(|(_, slot)| slot.as_ref()))
    }

    /// As `library_block`, for a block of the open drawing.
    pub fn drawing_block(
        &mut self,
        ctx: &egui::Context,
        env: &Env,
        name: &str,
        id: BlockId,
    ) -> Result<Option<&egui::TextureHandle>, ()> {
        if !self.drawing.contains_key(name) {
            if self.made >= PER_FRAME {
                ctx.request_repaint();
                return Err(());
            }
            self.made += 1;
            let picture = picture_of(env.document, id);
            let made = address(env.document, name).unwrap_or(UNNOTED);
            let slot = upload(ctx, "cm_drawing", picture);
            self.drawing.insert(name.to_owned(), (made, slot));
        }
        Ok(self.drawing.get(name).and_then(|(_, slot)| slot.as_ref()))
    }
}

impl Thumbnails {
    /// Lets go of the pictures of the last file imported.
    pub fn forget_import(&mut self) {
        self.import.clear();
    }

    /// As `library_block`, for block `block` of `doc`, a file being imported;
    /// `key` is the file (0 but in a folder) and the block offered (`None`
    /// for the whole file).
    pub fn import_block(
        &mut self,
        ctx: &egui::Context,
        doc: &Document,
        key: (usize, Option<BlockId>),
        block: BlockId,
    ) -> Result<Option<&egui::TextureHandle>, ()> {
        if !self.import.contains_key(&key) {
            if self.made >= PER_FRAME {
                ctx.request_repaint();
                return Err(());
            }
            self.made += 1;
            let slot = upload(ctx, "cm_import", picture_of(doc, block));
            self.import.insert(key, slot);
        }
        Ok(self.import.get(&key).and_then(Option::as_ref))
    }
}

/// What the block draws, in the dark picture the drawing area has.
fn picture_of(doc: &Document, block: BlockId) -> Option<Preview> {
    crate::purge_cmd::block_picture(doc, block)
}

fn upload(ctx: &egui::Context, name: &str, picture: Option<Preview>) -> Slot {
    // Shrunk here so a tile (about 112 points wide) is not made by the GPU
    // squeezing a 512 pixel picture, which drops thin lines out of it.
    let by = if ctx.pixels_per_point() >= 1.5 { 2 } else { 4 };
    let p = shrink(&picture?, by);
    let image =
        egui::ColorImage::from_rgba_unmultiplied([p.width as usize, p.height as usize], &p.rgba);
    Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR))
}

/// How far a pixel is from the picture's background.
fn contrast(px: &[u8]) -> u32 {
    let bg = loricad_canvas::preview::BACKGROUND;
    (0..3).map(|i| u32::from(px[i].abs_diff(bg[i]))).sum()
}

/// `p` at `1/by` the size. Each new pixel is half the average of the `by` x
/// `by` pixels it covers and half the one that differs most from the
/// background, so the picture's one-pixel lines stay lines, not faint dots.
fn shrink(p: &Preview, by: usize) -> Preview {
    let (w, h) = (p.width as usize / by, p.height as usize / by);
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 3];
            let mut far = (0u32, [0u8; 3]);
            for dy in 0..by {
                for dx in 0..by {
                    let at = ((y * by + dy) * p.width as usize + x * by + dx) * 4;
                    let px = &p.rgba[at..at + 3];
                    for (total, c) in sum.iter_mut().zip(px) {
                        *total += u32::from(*c);
                    }
                    let c = contrast(px);
                    if c >= far.0 {
                        far = (c, [px[0], px[1], px[2]]);
                    }
                }
            }
            let n = (by * by) as u32;
            for (total, far) in sum.iter().zip(far.1) {
                rgba.push(((total / n + u32::from(far)) / 2) as u8);
            }
            rgba.push(255);
        }
    }
    Preview {
        width: w as u32,
        height: h as u32,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_one_pixel_line_is_still_clearly_there_after_shrinking() {
        let bg = loricad_canvas::preview::BACKGROUND;
        let (w, h) = (16usize, 16usize);
        let mut rgba = Vec::new();
        for y in 0..h {
            for _ in 0..w {
                let on = y == 8;
                let c = if on { 255 } else { bg[0] };
                rgba.extend([c, c, c, 255]);
            }
        }
        let small = shrink(
            &Preview {
                width: w as u32,
                height: h as u32,
                rgba,
            },
            4,
        );
        assert_eq!((small.width, small.height), (4, 4));
        // Row 2 holds the line: well above the background and the plain average.
        let on = small.rgba[(2 * 4) * 4];
        let off = small.rgba[0];
        assert_eq!(off, bg[0]);
        assert!(on > 140, "line faded to {on}");
    }

    fn env_at<'a>(
        library: &'a crate::content_library::LibraryHandle,
        document: &'a Document,
        revision: u64,
    ) -> Env<'a> {
        Env {
            library,
            document,
            revision,
        }
    }

    fn a_picture(ctx: &egui::Context) -> Slot {
        let rgba = vec![200; 8 * 8 * 4];
        let picture = Preview {
            width: 8,
            height: 8,
            rgba,
        };
        upload(ctx, "test", Some(picture))
    }

    #[test]
    fn renaming_a_drawing_block_keeps_every_picture_instead_of_making_them_again() {
        let ctx = egui::Context::default();
        let doc = Document::default();
        let handle = crate::content_library::LibraryHandle::default();
        let mut thumbs = Thumbnails::default();
        thumbs.keep_current(&env_at(&handle, &doc, 5));
        thumbs
            .drawing
            .insert("Box".into(), (UNNOTED, a_picture(&ctx)));
        thumbs
            .drawing
            .insert("Other".into(), (UNNOTED, a_picture(&ctx)));

        thumbs.drawing_block_renamed("Box", "Crate", (5, 6));
        thumbs.keep_current(&env_at(&handle, &doc, 6));
        let mut kept: Vec<&str> = thumbs.drawing.keys().map(String::as_str).collect();
        kept.sort_unstable();
        assert_eq!(kept, ["Crate", "Other"]);

        // Pictures made before another change are let go, as for any change.
        thumbs.drawing_block_renamed("Crate", "Tile", (5, 7));
        thumbs.keep_current(&env_at(&handle, &doc, 7));
        assert!(thumbs.drawing.is_empty());
    }

    #[test]
    fn changing_a_layer_keeps_the_pictures_and_a_changed_block_lets_its_own_go() {
        let ctx = egui::Context::default();
        let handle = crate::content_library::LibraryHandle::default();
        let block = |id: u64, name: &str| {
            Arc::new(loricad_core::BlockDef {
                id: BlockId(id),
                name: name.to_owned(),
                base: loricad_core::Point::default(),
                description: String::new(),
                unit: Default::default(),
                entities: Vec::new(),
                dynamic: None,
            })
        };
        let mut doc = Document::default();
        doc.push_block(block(0, "Valve"));
        doc.push_block(block(1, "Pump"));
        let mut thumbs = Thumbnails::default();
        thumbs.keep_current(&env_at(&handle, &doc, 1));
        for name in ["Valve", "Pump"] {
            let made = address(&doc, name).unwrap();
            thumbs.drawing.insert(name.into(), (made, a_picture(&ctx)));
        }

        // Every layer switched off, frozen and given another colour.
        for layer in doc.layers().to_vec() {
            doc.replace_layer(loricad_core::Layer {
                on: false,
                frozen: true,
                color: loricad_core::Color::Rgb(255, 0, 0),
                ..layer
            });
        }
        thumbs.keep_current(&env_at(&handle, &doc, 2));
        assert_eq!(thumbs.drawing_pictures(), ["Pump", "Valve"]);

        // Pump redefined: only its picture goes.
        let pump = doc.blocks().iter().position(|b| b.name == "Pump").unwrap();
        let mut blocks = doc.blocks().to_vec();
        blocks[pump] = block(1, "Pump");
        doc.set_blocks(blocks);
        thumbs.keep_current(&env_at(&handle, &doc, 3));
        assert_eq!(thumbs.drawing_pictures(), ["Valve"]);
    }
}
