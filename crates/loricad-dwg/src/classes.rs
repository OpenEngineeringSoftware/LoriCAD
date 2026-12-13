//! `AcDb:Classes`: the classes that give non-fixed object types their meaning
//! (Open Design Specification chapter 10).

use std::collections::BTreeMap;

use crate::bit::BitReader;
use crate::cursor::Cursor;
use crate::error::{DwgError, DwgErrorKind, DwgStage};
use crate::framed::{frame, CLASSES_END, CLASSES_START};
use crate::limits::{check, DwgLimits};
use crate::object::{split_streams, Format, ObjectStreams};
use crate::types::FIRST_CLASS_CODE;

/// `itemclassid` of a class that produces entities; objects use 0x1F3.
const ENTITY_CLASS: u16 = 0x1F2;
const OBJECT_CLASS: u16 = 0x1F3;

/// One class definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassRecord {
    /// The object type code objects of this class carry (500 or more).
    pub number: u16,
    pub proxy_flags: u16,
    pub app_name: String,
    pub cpp_name: String,
    pub dxf_name: String,
    pub was_zombie: bool,
    /// Whether the class produces entities rather than other objects.
    pub is_entity: bool,
    pub instance_count: u32,
}

/// The class table, looked up by object type code.
#[derive(Clone, Debug, Default)]
pub struct ClassRegistry {
    classes: Vec<ClassRecord>,
    by_number: BTreeMap<u16, usize>,
}

impl ClassRegistry {
    pub fn classes(&self) -> &[ClassRecord] {
        &self.classes
    }

    /// The class for an object type code of 500 or more.
    pub fn get(&self, type_code: u32) -> Option<&ClassRecord> {
        let number = u16::try_from(type_code).ok()?;
        self.by_number
            .get(&number)
            .and_then(|&i| self.classes.get(i))
    }
}

fn read_class(s: &mut ObjectStreams<'_>, limits: &DwgLimits) -> Result<ClassRecord, DwgError> {
    let number = s.data.bs()?;
    let proxy_flags = s.data.bs()?;
    let text_limit = limits.max_string_code_units;
    let app_name = s.text(text_limit)?;
    let cpp_name = s.text(text_limit)?;
    let dxf_name = s.text(text_limit)?;
    let data = &mut s.data;
    let was_zombie = data.bit()?;
    let item_class = data.bs()?;
    let instance_count = data.bl()?;
    // Version, maintenance version and two longs that are normally zero. All
    // four are BL from R2004 on: AutoCAD 2027 writes maintenance versions
    // above 255, which a BS reads short.
    data.bl()?;
    data.bl()?;
    data.bl()?;
    data.bl()?;
    if item_class != ENTITY_CLASS && item_class != OBJECT_CLASS {
        return Err(data.error(DwgErrorKind::InvalidObject));
    }
    Ok(ClassRecord {
        number,
        proxy_flags,
        app_name,
        cpp_name,
        dxf_name,
        was_zombie,
        is_entity: item_class == ENTITY_CLASS,
        instance_count,
    })
}

/// Decodes the decompressed `AcDb:Classes` section.
///
/// The region starts with a 32-bit count of the bits it really uses, which
/// includes that count itself; any bits after it are padding to a byte. That
/// leaves the data stream, the string stream and the string-stream length and
/// flag in the same arrangement as an object, with the padding in the place of
/// the handle stream. Before R2007 there is no count and no string stream:
/// the region is the data, names included, padded to a byte.
pub(crate) fn parse_classes(
    data: &[u8],
    format: Format,
    limits: &DwgLimits,
) -> Result<ClassRegistry, DwgError> {
    let stage = DwgStage::Classes;
    let sentinels = (&CLASSES_START, &CLASSES_END);
    let region = frame(data, format.version, sentinels, stage, "AcDb:Classes")?;
    let invalid = || DwgError::new(DwgErrorKind::InvalidObject, stage);
    let mut streams = if format.version.has_string_stream() {
        let used = u64::from(Cursor::new(region, stage).u32()?);
        let padding = (region.len() as u64 * 8)
            .checked_sub(used)
            .filter(|&p| p < 8);
        let mut streams = split_streams(region, padding.ok_or_else(invalid)?, stage, format)?;
        streams.data.skip(32)?;
        streams
    } else {
        let data = BitReader::new(region, stage);
        let empty = data.window(0, 0)?;
        ObjectStreams {
            data,
            strings: empty.clone(),
            handles: empty,
            format,
        }
    };
    let max_number = streams.data.bs()?;
    streams.data.skip(16 + 1)?; // two zero bytes and a true bit
    let mut registry = ClassRegistry::default();
    while streams.data.remaining() >= 8 {
        let count = registry.classes.len() as u64 + 1;
        check(stage, "class count", count, limits.max_collection_items)?;
        let class = read_class(&mut streams, limits)?;
        let fresh = registry
            .by_number
            .insert(class.number, registry.classes.len())
            .is_none();
        if !fresh || u32::from(class.number) < FIRST_CLASS_CODE || class.number > max_number {
            return Err(invalid());
        }
        registry.classes.push(class);
    }
    if streams.strings.remaining() != 0 {
        return Err(invalid());
    }
    Ok(registry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{BitWriter, Buffers};

    /// One class as AutoCAD writes it: its data, then its three names in the
    /// string stream.
    fn class(data: &mut BitWriter, strings: &mut BitWriter, number: u16, name: &str, maint: u32) {
        data.bs(number).bs(4095);
        strings.text("ObjectDBX Classes").text(name).text(name);
        data.bit(false).bs(OBJECT_CLASS).bl(2);
        data.bl(33).bl(maint).bl(0).bl(0);
    }

    #[test]
    fn a_maintenance_version_above_255_keeps_the_next_class_in_place() {
        // AutoCAD LT 2027 writes 427 for MLEADERSTYLE (AutoCAD 2018 wrote 4).
        let (mut data, mut strings) = (BitWriter::new(), BitWriter::new());
        class(&mut data, &mut strings, 508, "MLEADERSTYLE", 427);
        class(&mut data, &mut strings, 509, "CELLSTYLEMAP", 1);
        let buffers = Buffers::new(&data, &strings, &BitWriter::new());
        let mut s = buffers.streams();
        let limits = DwgLimits::default();
        let first = read_class(&mut s, &limits).unwrap();
        let second = read_class(&mut s, &limits).unwrap();
        assert_eq!(
            (first.number, first.dxf_name.as_str()),
            (508, "MLEADERSTYLE")
        );
        assert_eq!(
            (second.number, second.dxf_name.as_str()),
            (509, "CELLSTYLEMAP")
        );
        assert_eq!(second.instance_count, 2);
        assert!(!second.is_entity);
    }
}
