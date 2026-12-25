//! Colours as R2000 and later files keep them.

use loricad_core::{Attr, Color};

use crate::dxf::write::aci_for;

/// A colour's AutoCAD number (group 62) and, when no number has exactly its
/// shade, the true colour (group 420) to write beside the nearest one. A
/// numbered colour is written by its number alone: beside a true colour
/// AutoCAD ignores the number, and with it the drawing's plot style table
/// (`.ctb`), which has a style for each number.
pub(super) fn colour_groups(color: Color) -> (i32, Option<i32>) {
    let (index, approximate) = aci_for(color);
    let rgb = match color {
        Color::Rgb(r, g, b) if approximate => Some(i32::from_be_bytes([0, r, g, b])),
        _ => None,
    };
    (index, rgb)
}

/// The two groups of an object's colour; none when it is its layer's.
pub(super) fn object_groups(color: &Attr<Color>) -> (Option<i32>, Option<i32>) {
    match color {
        Attr::Set(color) => {
            let (index, rgb) = colour_groups(*color);
            (Some(index), rgb)
        }
        Attr::ByBlock => (Some(0), None),
        Attr::ByLayer => (None, None),
    }
}

/// The same in the 32 bits some records take: the kind of colour, then a true
/// colour or a number.
pub(super) fn packed_colour(color: Color) -> [u8; 4] {
    match (aci_for(color), color) {
        ((_, true), Color::Rgb(r, g, b)) => [0xC2, r, g, b],
        ((index, _), _) => [0xC3, 0, 0, u8::try_from(index).unwrap_or(7)],
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::aci::aci_rgb;
    use loricad_core::mtext::{BackgroundFill, MTextBackground};
    use loricad_core::TextStyleId;
    use loricad_core::{Attributes, Document, Entity, Layer, LayerId, MText, Point};

    use super::*;

    #[test]
    fn a_numbered_colour_is_its_number_and_any_other_a_true_colour() {
        for number in (1..=255).filter(|n| *n != 7) {
            let (r, g, b) = aci_rgb(number);
            let (index, rgb) = colour_groups(Color::Rgb(r, g, b));
            assert_eq!(rgb, None, "{number}");
            assert_eq!(aci_rgb(index as u8), (r, g, b));
            assert_eq!(
                packed_colour(Color::Rgb(r, g, b)),
                [0xC3, 0, 0, index as u8]
            );
        }
        assert_eq!(colour_groups(Color::Foreground), (7, None));
        assert_eq!(packed_colour(Color::Foreground), [0xC3, 0, 0, 7]);
        let own = Color::Rgb(1, 2, 3);
        assert_eq!(colour_groups(own).1, Some(0x01_02_03));
        assert_eq!(packed_colour(own), [0xC2, 1, 2, 3]);
    }

    /// Objects, layers and the colour behind a text.
    #[test]
    fn a_file_has_true_colours_only_where_there_is_no_number_and_reads_back() {
        let colours = [
            Color::Rgb(255, 0, 0),
            Color::Rgb(255, 127, 0),
            Color::Rgb(1, 2, 3),
        ];
        let mut doc = Document::default();
        for (i, colour) in colours.into_iter().enumerate() {
            let mut layer = Layer::new(doc.allocate_layer_id(), format!("L{i}"));
            layer.color = colour;
            doc.push_layer(layer);
            let mut text = MText::new(Point::new(0.0, 0.0), 2.5, "A", TextStyleId::STANDARD);
            text.background = Some(MTextBackground {
                fill: BackgroundFill::Color(colour),
                scale: 1.5,
            });
            let mut attrs = Attributes::on_layer(LayerId::DEFAULT);
            attrs.color = Attr::Set(colour);
            doc.add_with(Entity::MText(Box::new(text)), attrs);
        }
        let bytes = super::super::write(&doc).unwrap().bytes;
        let text = String::from_utf8_lossy(&bytes).replace('\r', "");
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let true_colours = (lines.chunks(2)).filter(|pair| pair[0] == "420").count();
        assert_eq!(true_colours, 2, "one object and one layer");
        let read = crate::dxf::read::read(&bytes).unwrap().document;
        let kept: Vec<_> = (read.objects().iter())
            .filter_map(|o| match &o.entity {
                Entity::MText(t) => Some((o.attrs.color.clone(), t.background)),
                _ => None,
            })
            .collect();
        assert_eq!(kept.len(), colours.len());
        for (colour, (object, back)) in colours.into_iter().zip(kept) {
            assert_eq!(object, Attr::Set(colour));
            assert_eq!(back.unwrap().fill, BackgroundFill::Color(colour));
            assert!(read.layers().iter().any(|l| l.color == colour));
        }
    }
}
