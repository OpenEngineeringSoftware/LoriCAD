//! The triangles of the part of a placed picture that shows: its rectangle,
//! or what its clip boundary keeps. They are in the picture's own pixel
//! coordinates, so they stay good while the picture is moved, turned or
//! zoomed; the view maps each vertex to the screen.
//!
//! The clip boundary is clamped to the picture first, so a boundary that
//! reaches past the edge cannot show anything that is not there.

use loricad_core::{ImageClip, ImageEntity};
use lyon_tessellation::math::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers,
};

/// Triangles in pixel coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureMesh {
    pub vertices: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// What a mesh was made from: the same again makes the same mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshKey {
    size: (u32, u32),
    clip: Option<ImageClip>,
}

impl MeshKey {
    pub fn of(image: &ImageEntity) -> Self {
        MeshKey {
            size: image.size_px,
            clip: image.clip.clone().filter(|_| image.clipping),
        }
    }
}

/// The part of `image` that shows, as triangles; `None` when nothing does
/// (a clip that keeps no area) or the boundary cannot be filled.
pub fn mesh_of(image: &ImageEntity) -> Option<PictureMesh> {
    let key = MeshKey::of(image);
    let (w, h) = (key.size.0 as f32, key.size.1 as f32);
    let whole = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
    let Some(clip) = key.clip else {
        return Some(PictureMesh {
            vertices: whole.to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
        });
    };
    let boundary: Vec<[f32; 2]> = image
        .clip_points()?
        .iter()
        .map(|p| [(p.x as f32).clamp(0.0, w), (p.y as f32).clamp(0.0, h)])
        .collect();
    // Outside mode keeps what is inside the boundary; Inside mode keeps the
    // picture round it: the rectangle and the boundary, filled even-odd.
    let mut loops: Vec<Vec<[f32; 2]>> = Vec::new();
    if clip.inside {
        loops.push(whole.to_vec());
    }
    loops.push(boundary);
    let mut builder = Path::builder();
    for corners in &loops {
        let mut points = corners.iter().map(|p| point(p[0], p[1]));
        let first = points.next()?;
        builder.begin(first);
        for next in points {
            builder.line_to(next);
        }
        builder.end(true);
    }
    let mut buffers: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    let options = FillOptions::default().with_fill_rule(FillRule::EvenOdd);
    FillTessellator::new()
        .tessellate_path(
            &builder.build(),
            &options,
            &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| v.position().to_array()),
        )
        .ok()?;
    (!buffers.indices.is_empty()).then_some(PictureMesh {
        vertices: buffers.vertices,
        indices: buffers.indices,
    })
}

/// Which picture a mesh is for: a picture of the drawing, or a block
/// reference and the picture's place among its pieces.
pub type PictureId = (loricad_core::EntityId, Option<usize>);

/// The meshes already made, by picture, so a boundary of many vertices is
/// filled once and not every frame.
#[derive(Default)]
pub struct PictureMeshes {
    kept: std::collections::HashMap<PictureId, (MeshKey, Option<PictureMesh>)>,
}

/// Most meshes kept before the cache is emptied and started again.
const MAX_KEPT: usize = 256;

impl PictureMeshes {
    pub fn get(&mut self, id: PictureId, image: &ImageEntity) -> Option<&PictureMesh> {
        let key = MeshKey::of(image);
        if self.kept.get(&id).is_none_or(|(old, _)| *old != key) {
            if self.kept.len() >= MAX_KEPT {
                self.kept.clear();
            }
            let mesh = mesh_of(image);
            self.kept.insert(id, (key, mesh));
        }
        self.kept.get(&id).and_then(|(_, mesh)| mesh.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{ImageClipBoundary, Point, RasterImageDefId};

    fn image() -> ImageEntity {
        ImageEntity::new(
            RasterImageDefId(1),
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(0.0, 1.0),
            (10, 10),
        )
        .unwrap()
    }

    fn clipped(boundary: ImageClipBoundary, inside: bool) -> ImageEntity {
        let mut image = image();
        image.clip = Some(ImageClip { boundary, inside });
        image.clipping = true;
        image
    }

    /// The area the triangles cover.
    fn area(mesh: &PictureMesh) -> f32 {
        mesh.indices
            .chunks(3)
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| mesh.vertices[i as usize]);
                ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0
            })
            .sum()
    }

    fn square(min: f64, max: f64) -> ImageClipBoundary {
        ImageClipBoundary::Rectangle {
            first: Point::new(min, min),
            second: Point::new(max, max),
        }
    }

    #[test]
    fn an_unclipped_picture_is_its_whole_rectangle() {
        let mesh = mesh_of(&image()).unwrap();
        assert!((area(&mesh) - 100.0).abs() < 1e-3);
    }

    #[test]
    fn a_clip_that_is_off_shows_the_whole_picture() {
        let mut image = clipped(square(2.0, 4.0), false);
        image.clipping = false;
        assert!((area(&mesh_of(&image).unwrap()) - 100.0).abs() < 1e-3);
    }

    #[test]
    fn outside_mode_keeps_what_is_inside_the_boundary() {
        let mesh = mesh_of(&clipped(square(2.0, 8.0), false)).unwrap();
        assert!((area(&mesh) - 36.0).abs() < 1e-3);
    }

    #[test]
    fn inside_mode_keeps_the_picture_round_the_boundary() {
        let mesh = mesh_of(&clipped(square(2.0, 8.0), true)).unwrap();
        assert!((area(&mesh) - 64.0).abs() < 1e-3);
    }

    #[test]
    fn a_polygon_clip_keeps_its_own_area() {
        let triangle = ImageClipBoundary::Polygon(vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(0.0, 10.0),
        ]);
        let mesh = mesh_of(&clipped(triangle, false)).unwrap();
        assert!((area(&mesh) - 50.0).abs() < 1e-3);
    }

    #[test]
    fn a_boundary_past_the_edge_cannot_show_more_than_the_picture() {
        let mesh = mesh_of(&clipped(square(-5.0, 20.0), false)).unwrap();
        assert!((area(&mesh) - 100.0).abs() < 1e-3);
        for v in &mesh.vertices {
            assert!((0.0..=10.0).contains(&v[0]) && (0.0..=10.0).contains(&v[1]));
        }
    }

    #[test]
    fn a_mesh_is_kept_until_the_clip_changes() {
        let mut kept = PictureMeshes::default();
        let id = loricad_core::EntityId(1);
        let mut picture = clipped(square(2.0, 8.0), false);
        let first = kept.get((id, None), &picture).unwrap().clone();
        assert_eq!(kept.get((id, None), &picture).unwrap(), &first);
        picture.clip = Some(ImageClip {
            boundary: square(1.0, 3.0),
            inside: false,
        });
        assert!((area(kept.get((id, None), &picture).unwrap()) - 4.0).abs() < 1e-3);
    }
}
