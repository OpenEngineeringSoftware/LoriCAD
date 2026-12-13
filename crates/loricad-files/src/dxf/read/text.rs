//! STYLE table records and MTEXT entities.
//!
//! A text style is read for its name, font, width factor, oblique angle,
//! fixed height and the backward, upside-down and vertical flags. The font
//! family is the one AutoCAD records in the style's extended data when there
//! is one, else the font file's name. MTEXT keeps its contents as written
//! (format codes included), its box width, direction, attachment, flow, line
//! spacing and mask; text in columns, or not drawn in the XY plane, is
//! skipped by reason.

use std::collections::HashMap;
use std::f64::consts::PI;

use loricad_core::block::{TextHorizontal, TextVertical};
use loricad_core::mtext::{
    BackgroundFill, EntityLineSpacing, LineSpacingStyle, MTextAttachment, MTextBackground,
    MTextFlow,
};
use loricad_core::{Entity, FontDescriptor, MText, Point, SingleLineText, TextStyle, TextStyleId};

use loricad_core::text::percent_codes;

use super::{aci_color, decode, Importer, Record};

/// The text styles the file named, by lower-cased name and by handle.
#[derive(Default)]
pub(super) struct Styles {
    pub(super) by_name: HashMap<String, TextStyleId>,
    pub(super) by_handle: HashMap<String, TextStyleId>,
}

/// The font a STYLE record asks for.
fn font_of(record: &Record) -> FontDescriptor {
    let file = decode(record.text(3).unwrap_or(""));
    if file.to_ascii_lowercase().ends_with(".shx") {
        return FontDescriptor::from_name(&file, false, false);
    }
    // `1001 ACAD` then `1000 family`: the family name AutoCAD recorded.
    let family = record
        .groups
        .iter()
        .skip_while(|g| !(g.code == 1001 && g.value == "ACAD"))
        .find(|g| g.code == 1000)
        .map(|g| decode(&g.value));
    let stem = file
        .rsplit_once('.')
        .map_or(file.as_str(), |(stem, _)| stem)
        .to_owned();
    match family.filter(|f| !f.is_empty()).unwrap_or(stem) {
        name if name.is_empty() => FontDescriptor::BundledSans,
        name => FontDescriptor::from_name(&name, false, false),
    }
}

/// The value of a group as stored: trimmed, except in the words of text,
/// where a space at either end is part of them (a long text is cut into
/// chunks, and the cut can fall after a space).
pub(super) fn value_of(record: &str, code: i32, raw: &str) -> String {
    let kept = match (record, code) {
        // A dimension's one space means "no text".
        ("MTEXT", 1 | 3) | ("MULTILEADER", 304) | ("DIMENSION" | "TEXT" | "XRECORD", 1) => {
            raw.trim_end_matches(['\r', '\n'])
        }
        _ => raw.trim(),
    };
    // `^J` (a line feed in an MTEXT) and the rest of caret notation.
    crate::dxf::caret::decode(kept)
}

/// Whether two MTEXT contents read the same once formatting is set aside.
fn same_words(a: &str, b: &str) -> bool {
    let words = |text: &str| loricad_core::text::plain_text_of(text, 0..text.len());
    loricad_core::text::parse(a).is_ok() && words(a) == words(b)
}

impl Importer {
    /// AutoCAD puts some paragraph controls in an extension dictionary's
    /// ACAD_MTEXT_2008_RT record rather than in the entity's own text groups.
    pub(super) fn scan_mtext_round_trip(&mut self, records: &[Record]) {
        let dictionaries: HashMap<_, _> = self
            .clips
            .entries_named("ACAD_MTEXT_2008_RT")
            .map(|(dictionary, target)| (target, dictionary))
            .collect();
        if dictionaries.is_empty() {
            return;
        }
        for record in records.iter().filter(|record| record.name == "XRECORD") {
            let Some(handle) = record.text(5) else {
                continue;
            };
            let Some(&dictionary) = dictionaries.get(handle.to_ascii_uppercase().as_str()) else {
                continue;
            };
            let contents: String = record
                .groups
                .iter()
                .filter(|g| g.code == 1)
                .map(|g| g.value.as_str())
                .collect();
            if !contents.is_empty() {
                self.mtext_round_trip
                    .insert(dictionary.to_owned(), contents);
            }
        }
    }

    /// Read the STYLE table before any text refers to a style.
    pub(super) fn scan_text_styles(&mut self, records: &[Record]) {
        for record in records.iter().filter(|r| r.name == "STYLE") {
            let name = decode(record.text(2).unwrap_or(""));
            if name.trim().is_empty() {
                continue;
            }
            let key = name.to_lowercase();
            let standard = key == "standard";
            if self.text_styles.by_name.contains_key(&key) {
                continue;
            }
            let id = if standard {
                TextStyleId::STANDARD
            } else {
                self.document.allocate_text_style_id()
            };
            let flags = record.int(70).unwrap_or(0);
            let generation = record.int(71).unwrap_or(0);
            let mut style = TextStyle::new(id, name);
            style.font = font_of(record);
            style.big_font = record.text(4).map(decode).filter(|f| !f.trim().is_empty());
            style.fixed_height = record.number(40).filter(|h| *h > 0.0);
            style.width_factor = record.number(41).unwrap_or(1.0);
            style.oblique_radians = record.number(50).unwrap_or(0.0).to_radians();
            style.vertical = flags & 4 != 0;
            style.backward = generation & 2 != 0;
            style.upside_down = generation & 4 != 0;
            if !style.is_valid() {
                if standard {
                    self.text_styles.by_name.insert(key, id);
                }
                continue;
            }
            if standard {
                self.document.replace_text_style(style);
            } else {
                self.document.push_text_style(style);
            }
            if let Some(handle) = record.text(5) {
                self.text_styles.by_handle.insert(handle.to_owned(), id);
            }
            self.text_styles.by_name.insert(key, id);
        }
    }

    /// An MTEXT entity: into the drawing, or counted by why not.
    pub(super) fn mtext(&mut self, record: &Record) {
        match self.read_mtext(record) {
            Ok(text) if text.validate().is_ok() => self.add(record, Entity::MText(Box::new(text))),
            Ok(_) => self.damaged += 1,
            Err(why) => self.skip(&format!("MTEXT ({why})")),
        }
    }

    /// A DXF `TEXT` entity, including the two-point aligned and fit modes.
    pub(super) fn text(&mut self, record: &Record) {
        match self.read_text(record) {
            Ok(text) if text.validate().is_ok() => self.add(record, Entity::Text(Box::new(text))),
            Ok(_) => self.damaged += 1,
            Err(why) => self.skip(&format!("TEXT ({why})")),
        }
    }

    fn read_text(&self, record: &Record) -> Result<SingleLineText, &'static str> {
        let height = record.number(40).filter(|h| *h > 0.0).ok_or("damaged")?;
        let horizontal = record.int(72).unwrap_or(0);
        let vertical = record.int(73).unwrap_or(0);
        let normal = (
            record.number(210).unwrap_or(0.0),
            record.number(220).unwrap_or(0.0),
            record.number(230).unwrap_or(1.0),
        );
        if normal != (0.0, 0.0, 1.0) {
            return Err("not drawn in the XY plane");
        }
        let aligned = matches!(horizontal, 3 | 5);
        let at = if aligned {
            Self::point(record, 10, 20)
        } else if horizontal != 0 || vertical != 0 {
            Self::point(record, 11, 21).or_else(|| Self::point(record, 10, 20))
        } else {
            Self::point(record, 10, 20)
        }
        .ok_or("damaged")?;
        let style = record
            .text(7)
            .and_then(|n| self.text_styles.by_name.get(&decode(n).to_lowercase()))
            .copied()
            .unwrap_or(TextStyleId::STANDARD);
        let mut text = SingleLineText::new(
            at,
            height,
            percent_codes(&decode(record.text(1).unwrap_or("")), false),
            style,
        );
        text.placement.rotation = record.number(50).unwrap_or(0.0).to_radians();
        if !aligned && (horizontal != 0 || vertical != 0) {
            if let Some(first) = Self::point(record, 10, 20).filter(|first| *first != at) {
                let (sin, cos) = text.placement.rotation.sin_cos();
                let offset = ((first.y - at.y) * cos - (first.x - at.x) * sin) / height;
                text.baseline_offset = offset.is_finite().then_some(offset);
            }
        }
        text.placement.width_factor = record.number(41).unwrap_or(1.0);
        text.placement.oblique = record.number(51).unwrap_or(0.0).to_radians();
        text.placement.generation_flags = record.int(71).unwrap_or(0) as u8;
        text.placement.horizontal = match horizontal {
            0 => TextHorizontal::Left,
            1 | 4 => TextHorizontal::Center,
            2 => TextHorizontal::Right,
            3 | 5 => TextHorizontal::Left,
            _ => return Err("unknown horizontal justification"),
        };
        text.placement.vertical = match (horizontal, vertical) {
            (4, _) => TextVertical::Middle,
            (_, 0) => TextVertical::Baseline,
            (_, 1) => TextVertical::Bottom,
            (_, 2) => TextVertical::Middle,
            (_, 3) => TextVertical::Top,
            _ => return Err("unknown vertical justification"),
        };
        if aligned {
            let second = Self::point(record, 11, 21).ok_or("missing second alignment point")?;
            text.placement.rotation = (second.y - at.y).atan2(second.x - at.x);
            text.alignment = Some(loricad_core::TextAlignment {
                mode: if horizontal == 3 {
                    loricad_core::TextAlignmentMode::Align
                } else {
                    loricad_core::TextAlignmentMode::Fit
                },
                second,
            });
            text.placement.rotation = (second.y - at.y).atan2(second.x - at.x);
        }
        Ok(text)
    }

    fn read_mtext(&self, record: &Record) -> Result<MText, &'static str> {
        let at = Self::point(record, 10, 20).ok_or("damaged")?;
        let height = record.number(40).filter(|h| *h > 0.0).ok_or("damaged")?;
        let normal = (
            record.number(210).unwrap_or(0.0),
            record.number(220).unwrap_or(0.0),
            record.number(230).unwrap_or(1.0),
        );
        if normal != (0.0, 0.0, 1.0) {
            return Err("not drawn in the XY plane");
        }
        if record.int(75).is_some_and(|columns| columns != 0) {
            return Err("columns");
        }
        // The chunks (3) come first and the last (1) ends the contents.
        let mut contents = String::new();
        for g in record.groups.iter().filter(|g| g.code == 3 || g.code == 1) {
            contents.push_str(&g.value);
        }
        let style = record
            .text(7)
            .and_then(|n| self.text_styles.by_name.get(&decode(n).to_lowercase()))
            .copied()
            .unwrap_or(TextStyleId::STANDARD);
        let own = percent_codes(&decode(&contents), true);
        // The record is a cache AutoCAD writes beside the entity. Another
        // program may edit the entity's own groups and leave it behind, so
        // it is used only while it holds the same words.
        let contents = super::clips::extension_dictionary(record)
            .and_then(|handle| self.mtext_round_trip.get(&handle))
            .map(|contents| percent_codes(&decode(contents), true))
            .filter(|restored| same_words(restored, &own))
            .unwrap_or(own);
        let mut text = MText::new(at, height, contents, style);
        text.reference_width = record.number(41).filter(|w| *w > 0.0).unwrap_or(0.0);
        text.attachment = record
            .int(71)
            .and_then(MTextAttachment::from_code)
            .unwrap_or(MTextAttachment::TopLeft);
        text.flow = record
            .int(72)
            .and_then(MTextFlow::from_code)
            .unwrap_or(MTextFlow::LeftToRight);
        text.direction = match Self::point(record, 11, 21) {
            Some(d) if d.x.hypot(d.y) > 1e-12 => d,
            _ => {
                let angle = record.number(50).unwrap_or(0.0) * PI / 180.0;
                Point::new(angle.cos(), angle.sin())
            }
        };
        if let Some(factor) = record.number(44).filter(|f| (0.25..=4.0).contains(f)) {
            text.line_spacing = EntityLineSpacing {
                style: record
                    .int(73)
                    .and_then(LineSpacingStyle::from_code)
                    .unwrap_or(LineSpacingStyle::AtLeast),
                factor,
            };
        }
        let fill = record.int(90).unwrap_or(0);
        if fill & 3 != 0 {
            let scale = record.number(45).filter(|s| *s >= 1.0).unwrap_or(1.5);
            let fill = match (fill & 1 != 0, record.int(63)) {
                (true, Some(index)) => BackgroundFill::Color(aci_color(index.abs())),
                _ => BackgroundFill::Window,
            };
            text.background = Some(MTextBackground { fill, scale });
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxf::read::read as read_dxf;

    fn texts(bytes: &[u8]) -> Vec<MText> {
        read_dxf(bytes)
            .unwrap()
            .document
            .objects()
            .iter()
            .filter_map(|o| match &o.entity {
                Entity::MText(m) => Some((**m).clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn text_written_by_the_dxf_writer_reads_back_with_its_style() {
        let mut doc = loricad_core::Document::default();
        let notes = doc.allocate_text_style_id();
        let mut style = TextStyle::new(notes, "Notes");
        style.width_factor = 0.8;
        style.oblique_radians = 0.2;
        doc.push_text_style(style);
        let mut text = MText::new(Point::new(3.0, 4.0), 2.5, r"Hello \Pthere ", notes);
        text.attachment = MTextAttachment::BottomRight;
        text.reference_width = 12.0;
        text.direction = Point::new(0.0, 1.0);
        doc.add(Entity::MText(Box::new(text.clone())));
        let bytes = crate::dxf::write2000::write(&doc).unwrap().bytes;
        let back = read_dxf(&bytes).unwrap().document;
        let found = back.objects().iter().find_map(|o| match &o.entity {
            Entity::MText(m) => Some((**m).clone()),
            _ => None,
        });
        let found = found.unwrap();
        let style = back.text_style(found.style).unwrap();
        assert_eq!(style.name, "Notes");
        assert!((style.width_factor - 0.8).abs() < 1e-9);
        assert!((style.oblique_radians - 0.2).abs() < 1e-9);
        assert_eq!(found.contents, text.contents);
        assert_eq!(found.attachment, text.attachment);
        assert_eq!(found.reference_width, 12.0);
        assert_eq!(found.direction, Point::new(0.0, 1.0));
        assert!(back.validate().is_ok());
    }

    #[test]
    fn single_line_text_written_by_us_reads_back_as_text() {
        use loricad_core::block::{TextHorizontal, TextVertical};
        use loricad_core::SingleLineText;

        let mut doc = loricad_core::Document::default();
        let notes = doc.allocate_text_style_id();
        doc.push_text_style(TextStyle::new(notes, "Notes"));
        let mut text = SingleLineText::new(Point::new(3.0, 4.0), 2.5, "Hello \u{2312}", notes);
        text.placement.rotation = 0.5;
        text.placement.width_factor = 0.8;
        text.placement.oblique = 0.1;
        text.placement.horizontal = TextHorizontal::Right;
        text.placement.vertical = TextVertical::Top;
        doc.add(Entity::Text(Box::new(text.clone())));
        let bytes = crate::dxf::write2000::write(&doc).unwrap().bytes;
        let back = read_dxf(&bytes).unwrap().document;
        let Entity::Text(found) = &back.objects()[0].entity else {
            panic!("not text")
        };
        assert_eq!(found.contents, text.contents);
        assert_eq!(found.placement.position, text.placement.position);
        assert_eq!(found.placement.horizontal, TextHorizontal::Right);
        assert_eq!(found.placement.vertical, TextVertical::Top);
        assert!((found.placement.rotation - 0.5).abs() < 1e-9);
        assert_eq!(back.text_style(found.style()).unwrap().name, "Notes");
    }

    #[test]
    fn justified_text_uses_its_own_width_baseline_and_legacy_underlining() {
        let dxf = concat!(
            "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nSTYLE\n",
            "0\nSTYLE\n2\nNotes\n41\n0.8\n0\nENDTAB\n0\nENDSEC\n",
            "0\nSECTION\n2\nENTITIES\n0\nTEXT\n",
            "10\n10\n20\n12\n11\n40\n21\n8\n40\n2\n41\n0.65\n",
            "72\n2\n73\n1\n7\nNotes\n1\n%%UAB \n0\nENDSEC\n0\nEOF\n",
        );
        let doc = read_dxf(dxf.as_bytes()).unwrap().document;
        let Entity::Text(text) = &doc.objects()[0].entity else {
            panic!("expected TEXT");
        };
        assert_eq!(text.contents, "%%UAB ");
        let style = doc.text_style(text.style()).unwrap();
        assert_eq!(style.width_factor, 0.8);
        let projection = text.projection();
        let layout = projection.layout(style);
        let normal_width = MText::new(Point::default(), 2.0, "AB", TextStyleId::STANDARD)
            .layout(&TextStyle::standard())
            .actual_width;
        assert!(
            layout.actual_width > normal_width * 0.65,
            "count the last space"
        );
        let mut without_style_width = style.clone();
        without_style_width.width_factor = 1.0;
        assert_eq!(
            layout.actual_width,
            projection.layout(&without_style_width).actual_width
        );
        assert_eq!(layout.glyphs.len(), 2);
        assert_eq!(layout.decorations.len(), 1);
        let start = projection.world_point(&layout, 0.0, layout.lines[0].baseline);
        assert!((start.x + layout.actual_width - 40.0).abs() < 1e-9);
        assert!((start.y - 12.0).abs() < 1e-9);
    }

    #[test]
    fn aligned_and_fit_text_keep_both_points() {
        use loricad_core::{SingleLineText, TextAlignmentMode};

        for mode in [TextAlignmentMode::Align, TextAlignmentMode::Fit] {
            let mut doc = loricad_core::Document::default();
            let style = doc.text_style(TextStyleId::STANDARD).unwrap().clone();
            let mut text = SingleLineText::new(Point::new(1.0, 2.0), 2.5, "Two points", style.id);
            text.resolve_alignment(mode, Point::new(7.0, 10.0), &style)
                .unwrap();
            doc.add(Entity::Text(Box::new(text.clone())));
            let bytes = crate::dxf::write2000::write(&doc).unwrap().bytes;
            let back = read_dxf(&bytes).unwrap().document;
            let Entity::Text(found) = &back.objects()[0].entity else {
                panic!("not text")
            };
            assert_eq!(found.alignment, text.alignment);
            assert!((found.placement.rotation - text.placement.rotation).abs() < 1e-9);
            assert!((found.placement.height - text.placement.height).abs() < 1e-9);
            assert!((found.placement.width_factor - text.placement.width_factor).abs() < 1e-9);
        }
    }

    fn file(entity: &str) -> Vec<u8> {
        format!("0\nSECTION\n2\nENTITIES\n0\nMTEXT\n{entity}0\nENDSEC\n0\nEOF\n").into_bytes()
    }

    #[test]
    fn character_codes_in_mtext_become_characters_and_underline() {
        let bytes = file("10\n0\n20\n0\n40\n2\n1\n%%C50 45%%d %%p0.1 5%%% %%uend%%u 7 %\n");
        assert_eq!(
            texts(&bytes)[0].contents,
            "\u{D8}50 45\u{B0} \u{B1}0.1 5% \\Lend\\l 7 %"
        );
    }

    #[test]
    fn character_codes_in_text_become_characters_and_come_back_from_a_save() {
        let file = "0\nSECTION\n2\nENTITIES\n0\nTEXT\n10\n0\n20\n0\n40\n2\n\
                    1\n%%c50 45%%D %%p0.1 5%%% %%uend%%u %<\\AcVar Date>% 7 %\n0\nENDSEC\n0\nEOF\n";
        let back = read_dxf(file.as_bytes()).unwrap().document;
        let Entity::Text(found) = &back.objects()[0].entity else {
            panic!("not text")
        };
        // Single-line text has no underline: `%%u` stays, so a save keeps it.
        let words = "\u{D8}50 45\u{B0} \u{B1}0.1 5% %%uend%%u %<\\AcVar Date>% 7 %";
        assert_eq!(found.contents, words);
        let bytes = crate::dxf::write2000::write(&back).unwrap().bytes;
        let again = read_dxf(&bytes).unwrap().document;
        let Entity::Text(found) = &again.objects()[0].entity else {
            panic!("not text")
        };
        assert_eq!(found.contents, words);
    }

    #[test]
    fn a_line_feed_in_mtext_is_read_from_caret_notation_and_written_back_in_it() {
        // AutoCAD writes a line feed in an MTEXT as `^J`, a caret as `^ `.
        let bytes = file("10\n0\n20\n0\n40\n2\n1\nrue^Jechelle\\S1^ 2;\n");
        let words = "rue\nechelle\\S1^2;";
        assert_eq!(texts(&bytes)[0].contents, words);
        let back = read_dxf(&bytes).unwrap().document;
        let saved = crate::dxf::write2000::write(&back).unwrap().bytes;
        let text = String::from_utf8_lossy(&saved);
        assert!(
            text.contains("rue^Jechelle\\S1^ 2;"),
            "one line in the file"
        );
        assert_eq!(texts(&saved)[0].contents, words);
    }

    #[test]
    fn mtext_uses_its_round_trip_record_for_paragraph_formatting() {
        let bytes = file(concat!(
            "5\nA\n102\n{ACAD_XDICTIONARY\n360\nB\n102\n}\n",
            "10\n0\n20\n0\n40\n2\n41\n20\n71\n9\n1\nA\\PB\n",
        ));
        let text = String::from_utf8(bytes).unwrap();
        let entities = text.strip_suffix("0\nEOF\n").unwrap();
        let objects = concat!(
            "0\nSECTION\n2\nOBJECTS\n",
            "0\nDICTIONARY\n5\nB\n330\nA\n3\nACAD_MTEXT_2008_RT\n360\nC\n",
            "0\nXRECORD\n5\nC\n330\nB\n100\nAcDbXrecord\n40\n2109.0\n",
            "1\n\\pxqc;A\\P\n1\nB\n",
            "0\nENDSEC\n0\nEOF\n",
        );
        let restored = texts(format!("{entities}{objects}").as_bytes());
        assert_eq!(restored[0].contents, r"\pxqc;A\PB");
        assert_eq!(restored[0].attachment, MTextAttachment::BottomRight);
        assert_eq!(texts(text.as_bytes())[0].contents, r"A\PB");
    }

    #[test]
    fn a_round_trip_record_that_no_longer_matches_the_entity_is_ignored() {
        let bytes = file(concat!(
            "5\nA\n102\n{ACAD_XDICTIONARY\n360\nB\n102\n}\n",
            "10\n0\n20\n0\n40\n2\n41\n20\n71\n9\n1\nEDITED\n",
        ));
        let text = String::from_utf8(bytes).unwrap();
        let entities = text.strip_suffix("0\nEOF\n").unwrap();
        let objects = concat!(
            "0\nSECTION\n2\nOBJECTS\n",
            "0\nDICTIONARY\n5\nB\n330\nA\n3\nACAD_MTEXT_2008_RT\n360\nC\n",
            "0\nXRECORD\n5\nC\n330\nB\n100\nAcDbXrecord\n40\n2109.0\n",
            "1\n\\pxqc;OLD\n",
            "0\nENDSEC\n0\nEOF\n",
        );
        let read = texts(format!("{entities}{objects}").as_bytes());
        assert_eq!(read[0].contents, "EDITED");
    }

    #[test]
    fn chunks_join_and_the_last_group_ends_the_text() {
        let bytes = file("10\n1\n20\n2\n40\n2.5\n3\nHello \n3\nthere \n1\nworld\n");
        let found = texts(&bytes);
        assert_eq!(found[0].contents, "Hello there world");
    }

    #[test]
    fn rotation_or_a_direction_turns_the_text_and_a_mask_and_spacing_come_in() {
        let turned = texts(&file("10\n0\n20\n0\n40\n2\n1\nx\n50\n90\n"));
        assert!(turned[0].direction.x.abs() < 1e-9 && (turned[0].direction.y - 1.0).abs() < 1e-9);
        let along = texts(&file("10\n0\n20\n0\n40\n2\n1\nx\n11\n0\n21\n-1\n"));
        assert_eq!(along[0].direction, Point::new(0.0, -1.0));
        let masked = texts(&file(
            "10\n0\n20\n0\n40\n2\n1\nx\n90\n1\n63\n1\n45\n1.5\n73\n2\n44\n2\n",
        ));
        assert!(masked[0].background.is_some());
        assert_eq!(masked[0].line_spacing.factor, 2.0);
    }

    #[test]
    fn what_cannot_come_in_is_said_by_reason_and_bad_records_are_damaged() {
        for (entity, reason) in [
            ("10\n0\n20\n0\n40\n2\n1\nx\n75\n1\n", "columns"),
            (
                "10\n0\n20\n0\n40\n2\n1\nx\n230\n-1\n",
                "not drawn in the XY plane",
            ),
        ] {
            let loaded = read_dxf(&file(entity)).unwrap();
            assert!(loaded.document.objects().is_empty());
            assert!(loaded.warnings.join(" ").contains(reason), "{reason}");
        }
        let loaded = read_dxf(&file("10\n0\n20\n0\n40\n0\n1\nx\n")).unwrap();
        assert!(loaded.document.objects().is_empty());
        assert!(loaded.warnings.join(" ").contains("damaged"));
    }
}
