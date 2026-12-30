//! Changing the justification of text that is already drawn: the text stays
//! where it is and its point moves to the new place on it. Moving the text to
//! the point instead would shift every text of a drawing being put in order.

use super::attribute_draft::Justification;
use crate::mtext::{MText, MTextAttachment};
use crate::text_style::TextStyle;
use crate::{Entity, Point};

/// How many of [`Justification::ALL`] sit on the baseline, which multiline
/// text does not have; the rest are in the order of the attachments.
const ON_BASELINE: usize = 3;

impl Justification {
    /// The ones multiline text has.
    pub fn of_multiline_text() -> &'static [Justification] {
        &Self::ALL[ON_BASELINE..]
    }

    pub fn from_attachment(attachment: MTextAttachment) -> Self {
        Self::of_multiline_text()[usize::from(attachment.code()) - 1]
    }

    /// `None` for one on the baseline.
    pub fn attachment(self) -> Option<MTextAttachment> {
        let index = Self::of_multiline_text().iter().position(|j| *j == self)?;
        MTextAttachment::from_code(index as i64 + 1)
    }
}

/// Where the top left corner of the text's box is drawn.
fn corner(text: &MText, style: &TextStyle) -> Point {
    text.world_point(&text.layout(style), 0.0, 0.0)
}

impl Entity {
    /// How text hangs on its point; `None` for anything else, and for text
    /// aligned or fitted between two points.
    pub fn justification(&self) -> Option<Justification> {
        match self {
            Entity::MText(m) => Some(Justification::from_attachment(m.attachment)),
            Entity::Text(t) if t.alignment.is_some() => None,
            Entity::Text(t) => Some(Justification::from_parts(
                t.placement.horizontal,
                t.placement.vertical,
            )),
            Entity::AttributeDefinition(d) => Some(Justification::from_parts(
                d.text.horizontal,
                d.text.vertical,
            )),
            _ => None,
        }
    }

    /// This text (written in `style`) justified as `to` without moving it:
    /// its box stays and its point goes to the new place on the box. Text
    /// aligned or fitted keeps its size and lets go of its second point.
    /// `None` when it is not text or cannot be justified that way.
    pub fn rejustified(&self, to: Justification, style: &TextStyle) -> Option<Entity> {
        let mut out = self.clone();
        let (horizontal, vertical) = to.parts();
        let (before, after, point) = match &mut out {
            Entity::MText(m) => {
                let before = corner(m, style);
                m.attachment = to.attachment()?;
                (before, corner(m, style), &mut m.insertion)
            }
            Entity::Text(t) => {
                let before = corner(&t.projection(), style);
                t.alignment = None;
                t.baseline_offset = None;
                t.placement.horizontal = horizontal;
                t.placement.vertical = vertical;
                let after = corner(&t.projection(), style);
                (before, after, &mut t.placement.position)
            }
            Entity::AttributeDefinition(d) => {
                let before = corner(&d.tag_view(), style);
                d.text.horizontal = horizontal;
                d.text.vertical = vertical;
                let after = corner(&d.tag_view(), style);
                (before, after, &mut d.text.position)
            }
            _ => return None,
        };
        *point = point.translated(before.x - after.x, before.y - after.y);
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::attribute_draft::DefinitionDraft;
    use crate::block::{AttributeDefinitionId, AttributeFlags};
    use crate::{SingleLineText, TextAlignmentMode, TextStyleId};

    /// Where the letters of `entity` are drawn.
    fn letters(entity: &Entity) -> Vec<Point> {
        let text = match entity {
            Entity::MText(m) => (**m).clone(),
            Entity::Text(t) => t.projection(),
            Entity::AttributeDefinition(d) => d.tag_view(),
            _ => panic!("text expected"),
        };
        let layout = text.layout(&TextStyle::standard());
        assert!(!layout.glyphs.is_empty());
        layout
            .glyphs
            .iter()
            .map(|g| text.world_point(&layout, g.x, g.y))
            .collect()
    }

    fn assert_still(before: &Entity, after: &Entity, what: &str) {
        for (a, b) in letters(before).iter().zip(letters(after)) {
            let apart = (a.x - b.x).hypot(a.y - b.y);
            assert!(apart < 1e-9, "{what}: moved by {apart}");
        }
    }

    fn line() -> SingleLineText {
        let mut text =
            SingleLineText::new(Point::new(3.0, 4.0), 2.5, "Room 12", TextStyleId::STANDARD);
        text.placement.rotation = 0.6;
        text.placement.width_factor = 0.8;
        text
    }

    fn texts() -> Vec<Entity> {
        let mut mirrored = line();
        mirrored.placement.generation_flags = 6;
        let mut offset = line();
        offset.baseline_offset = Some(-0.4);
        let mut paragraph = MText::new(Point::new(3.0, 4.0), 2.5, "Room", TextStyleId::STANDARD);
        paragraph.direction = Point::new(0.8, 0.6);
        let definition = DefinitionDraft {
            tag: "ROOM".into(),
            rotation: 30.0,
            ..DefinitionDraft::new(AttributeFlags(0), false, 2.5, TextStyleId::STANDARD)
        }
        .definition(AttributeDefinitionId(1), Point::new(3.0, 4.0));
        vec![
            Entity::Text(Box::new(line())),
            Entity::Text(Box::new(mirrored)),
            Entity::Text(Box::new(offset)),
            Entity::MText(Box::new(paragraph)),
            Entity::AttributeDefinition(Box::new(definition)),
        ]
    }

    #[test]
    fn text_stays_where_it_is_whatever_its_justification_becomes() {
        let style = TextStyle::standard();
        for text in texts() {
            for to in Justification::ALL {
                let Some(next) = text.rejustified(to, &style) else {
                    assert!(matches!(text, Entity::MText(_)) && to.attachment().is_none());
                    continue;
                };
                assert_eq!(next.justification(), Some(to));
                assert_still(&text, &next, to.label());
                let back = next.rejustified(Justification::TopLeft, &style).unwrap();
                assert_still(&text, &back, "and back");
            }
        }
    }

    /// Its bottom edge may differ: only some attachments reserve room there
    /// for descenders.
    #[test]
    fn the_top_of_wrapped_text_stays() {
        let mut m = MText::new(
            Point::new(1.0, 2.0),
            2.5,
            "one two\\Pthree",
            TextStyleId::STANDARD,
        );
        m.reference_width = 40.0;
        let before = m.frame();
        let next = Entity::MText(Box::new(m))
            .rejustified(Justification::BottomRight, &TextStyle::standard())
            .unwrap();
        let Entity::MText(next) = next else {
            panic!("still text")
        };
        for (a, b) in before.iter().zip(next.frame()).take(2) {
            let apart = (a.x - b.x).hypot(a.y - b.y);
            assert!(apart < 1e-9, "{a:?} {b:?}");
        }
        assert!((next.insertion.x - 41.0).abs() < 1e-9);
    }

    #[test]
    fn fitted_text_keeps_its_size_and_loses_its_second_point() {
        let style = TextStyle::standard();
        for mode in [TextAlignmentMode::Align, TextAlignmentMode::Fit] {
            let mut text = line();
            text.resolve_alignment(mode, Point::new(30.0, 9.0), &style)
                .unwrap();
            let fitted = Entity::Text(Box::new(text));
            assert_eq!(fitted.justification(), None);
            let next = fitted
                .rejustified(Justification::MiddleCenter, &style)
                .unwrap();
            assert_eq!(next.justification(), Some(Justification::MiddleCenter));
            assert_still(&fitted, &next, "fitted");
            let Entity::Text(next) = next else {
                panic!("still text")
            };
            assert!(next.alignment.is_none() && next.validate().is_ok());
        }
    }

    #[test]
    fn only_text_is_justified() {
        let point = Entity::Point {
            at: Point::default(),
        };
        assert!(point.justification().is_none());
        assert!(point
            .rejustified(Justification::Left, &TextStyle::standard())
            .is_none());
    }
}
