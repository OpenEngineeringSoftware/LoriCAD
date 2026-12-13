//! A picture as an image (see `raster.rs`): once the triangles of a tile are
//! made they are drawn into an image, and the triangles are let go. What
//! cannot be drawn into an image (small text pictures) stays as triangles,
//! drawn over it.

use std::sync::Arc;

use egui::emath::TSTransform;
use egui::epaint::Mesh;
use egui::{
    pos2, Color32, ColorImage, Context, Painter, Pos2, Rect, Shape, TextureHandle, TextureOptions,
    Vec2,
};

use super::piece::Piece;
use super::raster::{rasterise, Rastered};

/// Where an image lands and how fine it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Geometry {
    /// The part of the screen the picture is of, in points.
    pub canvas: Rect,
    /// Pixels in a point.
    pub scale: f32,
}

impl Geometry {
    /// The corner (in points, on a pixel) and size in pixels of the image, so
    /// that each of its pixels is a pixel of the screen.
    pub(crate) fn placed(self) -> (Pos2, [usize; 2]) {
        let corner = (self.canvas.min.to_vec2() * self.scale).round() / self.scale;
        let pixels = (self.canvas.size() * self.scale).ceil();
        (
            corner.to_pos2(),
            [pixels.x.max(1.0) as usize, pixels.y.max(1.0) as usize],
        )
    }
}

/// The image of a tile.
pub(crate) struct Bitmap {
    texture: TextureHandle,
    /// Where it is drawn, in points.
    rect: Rect,
    /// Triangles to draw over it, and the textures they use.
    leftover: Vec<Arc<Mesh>>,
    _textures: Vec<TextureHandle>,
}

/// Worker threads for drawing an image: the cores there are, but not more
/// than eight (past that, tiles are too few to share).
#[cfg(test)]
fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get().min(8))
}

impl Bitmap {
    pub(super) fn bytes(&self) -> usize {
        let [w, h] = self.texture.resolution();
        w * h * 4
    }

    /// Draw the image, moved by `by` if it is, then the triangles over it, at
    /// `opacity` (1 is as made; less is for a cross-fade between pictures).
    pub(crate) fn draw(&self, painter: &Painter, by: Option<TSTransform>, opacity: f32) {
        let rect = match by {
            Some(by) => Rect::from_min_max(by * self.rect.min, by * self.rect.max),
            None => self.rect,
        };
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let tint = Color32::from_white_alpha((opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
        painter.image(self.texture.id(), rect, whole, tint);
        let faded: Vec<Arc<Mesh>>;
        let leftover = if opacity < 1.0 {
            faded = self
                .leftover
                .iter()
                .map(|m| {
                    let mut m = (**m).clone();
                    for v in &mut m.vertices {
                        v.color = v.color.gamma_multiply(opacity);
                    }
                    Arc::new(m)
                })
                .collect();
            &faded
        } else {
            &self.leftover
        };
        match by {
            Some(by) => super::covered::draw_moved(painter, leftover, by),
            None => {
                for mesh in leftover {
                    painter.add(Shape::Mesh(mesh.clone()));
                }
            }
        }
    }
}

fn meshes_of(pieces: &[Piece]) -> Vec<Arc<Mesh>> {
    pieces
        .iter()
        .flat_map(|p| p.meshes().iter().cloned())
        .collect()
}

/// The pixels of `pieces` over `geometry`, and the triangles that cannot be
/// drawn into them; no texture is made, so this can run on any thread.
#[cfg(test)]
pub(crate) fn rasterise_pieces(pieces: &[Piece], geometry: Geometry) -> Rastered {
    rasterise_on(pieces, geometry, threads())
}

/// [`rasterise_pieces`] on `threads` threads (a tile worker uses one).
pub(crate) fn rasterise_on(pieces: &[Piece], geometry: Geometry, threads: usize) -> Rastered {
    let (origin, size) = geometry.placed();
    rasterise(&meshes_of(pieces), size, origin, geometry.scale, threads)
}

/// A tile's image, loaded into `ctx` as a texture (made on `threads` threads).
pub(crate) fn make_on(
    ctx: &Context,
    name: &str,
    pieces: &[Piece],
    geometry: Geometry,
    threads: usize,
) -> Bitmap {
    let (origin, size) = geometry.placed();
    let done = rasterise_on(pieces, geometry, threads);
    let picture = ColorImage::from_rgba_premultiplied(size, &done.image.pixels);
    // Linear, so that an image drawn moved or scaled is smooth; drawn where it
    // was made it is exact, each pixel a pixel of the screen.
    let texture = ctx.load_texture(name, picture, TextureOptions::LINEAR);
    let extent = Vec2::new(size[0] as f32, size[1] as f32) / geometry.scale;
    Bitmap {
        texture,
        rect: Rect::from_min_size(origin, extent),
        leftover: done.leftover,
        _textures: pieces
            .iter()
            .flat_map(|p| p.textures().iter().cloned())
            .collect(),
    }
}
