//! Non-rectangular viewports: each names its outline object (group 340 and
//! status bit 0x10000), and the object names its viewport among its
//! reactors, as AutoCAD writes them. Both handles are made before anything
//! is written, since the viewport comes before the object.

use std::collections::HashMap;

use loricad_core::{Document, EntityId, Layout, ViewportId};

use super::Handles;

#[derive(Default)]
pub(super) struct OutlineHandles {
    /// By outline object: its own handle and its viewport's.
    pub objects: HashMap<EntityId, (u32, u32)>,
    /// By viewport: its own handle and its outline object's.
    pub viewports: HashMap<ViewportId, (u32, u32)>,
}

impl OutlineHandles {
    /// Handles for the viewports of `layouts` whose outline can be written:
    /// an object on the same sheet that encloses an area. An object outlines
    /// one viewport at most; another viewport naming it stays a rectangle.
    pub fn new(document: &Document, layouts: &[Layout], h: &mut Handles) -> Self {
        let mut result = Self::default();
        for layout in layouts {
            for (vp_id, vp) in document.viewports(layout.id) {
                let Some(id) = vp.clip else {
                    continue;
                };
                if result.objects.contains_key(&id)
                    || document.viewport_outline(layout.id, vp).is_none()
                {
                    continue;
                }
                let (object, viewport) = (h.next(), h.next());
                result.objects.insert(id, (object, viewport));
                result.viewports.insert(vp_id, (viewport, object));
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Document, Entity, Point};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn ell() -> Vec<Point> {
        vec![
            p(20.0, 20.0),
            p(200.0, 20.0),
            p(200.0, 100.0),
            p(110.0, 100.0),
            p(110.0, 200.0),
            p(20.0, 200.0),
        ]
    }

    /// A drawing whose one viewport takes the shape of an L on its sheet.
    fn drawing() -> Document {
        let mut doc = Document::default();
        doc.add(Entity::Circle {
            center: p(0.0, 0.0),
            radius: 50.0,
        });
        let (layout, mut vp) = doc.new_layout("Layout1", 420.0, 297.0);
        let id = layout.id;
        doc.set_layouts(vec![layout]);
        doc.set_active_layout(Some(id));
        let outline = doc.add(Entity::Polyline {
            points: ell(),
            closed: true,
            bulges: Vec::new(),
            widths: Vec::new(),
        });
        doc.set_active_layout(None);
        vp.clip = Some(outline);
        doc.push_viewport(id, vp);
        doc
    }

    type Pairs = Vec<(i32, String)>;

    fn pairs(bytes: &[u8]) -> Pairs {
        let text = String::from_utf8_lossy(bytes).into_owned();
        let lines: Vec<&str> = text.split("\r\n").collect();
        lines
            .chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| (c[0].trim().parse().unwrap(), c[1].to_owned()))
            .collect()
    }

    /// Every entity of `kind`, each as its pairs up to the next group 0.
    fn all<'a>(pairs: &'a Pairs, kind: &str) -> Vec<&'a [(i32, String)]> {
        let starts: Vec<usize> = (0..pairs.len()).filter(|&i| pairs[i].0 == 0).collect();
        starts
            .iter()
            .enumerate()
            .filter(|(_, &s)| pairs[s].1 == kind)
            .map(|(n, &s)| &pairs[s..starts.get(n + 1).copied().unwrap_or(pairs.len())])
            .collect()
    }

    fn value(object: &[(i32, String)], code: i32) -> Option<&str> {
        object
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn a_clipped_viewport_names_its_outline_and_the_outline_its_viewport() {
        let written = crate::dxf::write::write(&drawing()).unwrap();
        let pairs = pairs(&written.bytes);
        let viewports = all(&pairs, "VIEWPORT");
        let clipped: Vec<_> = viewports
            .iter()
            .filter(|v| value(v, 340).is_some())
            .collect();
        assert_eq!(
            clipped.len(),
            1,
            "only the window is clipped, not the sheet"
        );
        let vp = clipped[0];
        let flags: i32 = value(vp, 90).unwrap().parse().unwrap();
        assert_ne!(flags & 0x1_0000, 0);
        // Its rectangle is the outline's box.
        assert_eq!(value(vp, 40).unwrap().parse::<f64>().unwrap(), 180.0);
        assert_eq!(value(vp, 41).unwrap().parse::<f64>().unwrap(), 180.0);
        let outline = all(&pairs, "LWPOLYLINE")
            .into_iter()
            .find(|o| value(o, 5) == value(vp, 340))
            .expect("the outline is written under the handle the viewport names");
        let reactors: Vec<&str> = outline
            .iter()
            .skip_while(|(c, v)| !(*c == 102 && v == "{ACAD_REACTORS"))
            .take_while(|(c, v)| !(*c == 102 && v == "}"))
            .filter(|(c, _)| *c == 330)
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(reactors, vec![value(vp, 5).unwrap()]);
    }

    #[test]
    fn a_clipped_viewport_comes_back_with_its_outline() {
        let written = crate::dxf::write::write(&drawing()).unwrap();
        let loaded = crate::dxf::read::read(&written.bytes).unwrap();
        assert!(
            loaded
                .warnings
                .iter()
                .all(|w| !w.contains("non-rectangular")),
            "{:?}",
            loaded.warnings
        );
        let doc = loaded.document;
        let layout = doc.layouts()[0].id;
        let vp = doc.viewports(layout)[0].1;
        let outline = doc.viewport_outline(layout, vp).expect("an outline");
        assert_eq!(outline, ell());
    }
}
