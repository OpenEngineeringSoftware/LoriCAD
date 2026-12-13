//! Painting into a scratch layer, so the shapes can be kept instead of drawn,
//! and turning them into triangles once.

use egui::epaint::{ClippedShape, Mesh, Primitive, Tessellator};
use egui::{Context, Id, LayerId, Order, Painter, Rect, TextureHandle};

use crate::view::text_raster;

/// What `paint` draws on the painter it is given, taken out of egui's frame
/// instead of going into it, with the textures that drawing used.
pub(crate) fn capture(
    ctx: &Context,
    clip: Rect,
    paint: impl FnOnce(&Painter),
) -> (Vec<ClippedShape>, Vec<TextureHandle>) {
    let layer = LayerId::new(Order::Background, Id::unique("loricad_layer_capture"));
    let painter = Painter::new(ctx.clone(), layer, clip);
    text_raster::hold_textures();
    paint(&painter);
    let textures = text_raster::release_textures();
    let list = ctx.graphics_mut(|g| g.get_mut(layer).map(std::mem::take));
    let shapes = list
        .map(|l| l.all_entries().cloned().collect())
        .unwrap_or_default();
    (shapes, textures)
}

/// What egui makes triangles with this frame, read from the context once so
/// that triangles can be made on another thread exactly as egui would make
/// them here.
#[derive(Clone)]
pub(crate) struct Tess(Tessellator);

impl Tess {
    pub fn of(ctx: &Context) -> Self {
        let options = ctx.tessellation_options(|o| *o);
        // egui 0.38 no longer hands out the font atlas, so the prerasterised
        // discs (which only speed up and soften small filled circles) are left out.
        let size = ctx.fonts(|f| f.font_image_resolution());
        let discs = Vec::new();
        Self(Tessellator::new(
            ctx.pixels_per_point(),
            options,
            size,
            discs,
        ))
    }
}

/// The triangles of `shapes`, made as egui would make them with `tess`.
pub(crate) fn tessellate(tess: &Tess, shapes: Vec<ClippedShape>) -> Vec<Mesh> {
    tess.0
        .clone()
        .tessellate_shapes(shapes)
        .into_iter()
        .filter_map(|p| match p.primitive {
            Primitive::Mesh(mesh) => Some(mesh),
            Primitive::Callback(_) | Primitive::Clear(_) => None,
        })
        .collect()
}
