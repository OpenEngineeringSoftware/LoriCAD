//! Tests of the R2004 (AC1018) layout where it differs from R2010: the object
//! envelope, text among the data in the drawing's code page, the table record
//! flags, and the fields R2007 and R2010 added. Two AutoCAD drawings saved in
//! both formats were the check that the reader agrees with AutoCAD; these
//! keep the differences in place without them.

use crate::checksum::{crc16, CRC16_SEED};
use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::object::{read_object, Format};
use crate::testkit::{BitWriter, Buffers};
use crate::version::DwgVersion;

const R2004: Format = Format {
    version: DwgVersion::R2004,
    codepage: 30,
};

fn limits() -> DwgLimits {
    DwgLimits::default()
}

/// An object as R2004 stores it: the size, the body (type, the bit count
/// before the handles, the data, the handles) and the CRC.
fn object_2004(type_code: u16, data: &BitWriter, handles: &BitWriter) -> Vec<u8> {
    let data_bits = data.finish();
    let mut head = BitWriter::new();
    head.bs(type_code);
    // The type as written above takes 10 bits for a code below 256.
    let handles_at = 10 + 32 + data_bits.len() as u32 * 8;
    head.rl(handles_at);
    for byte in &data_bits {
        head.rc(*byte);
    }
    for byte in handles.finish() {
        head.rc(byte);
    }
    let body = head.finish();
    let mut out = (body.len() as u16).to_le_bytes().to_vec();
    out.extend(&body);
    out.extend(crc16(CRC16_SEED, &out).to_le_bytes());
    out
}

#[test]
fn an_object_has_its_type_then_the_bits_before_its_handles() {
    let mut data = BitWriter::new();
    data.rc(0xAB).code_page_text(b"Caf\xE9");
    let mut handles = BitWriter::new();
    handles.handle(5, 0x42);
    let bytes = object_2004(0x13, &data, &handles);
    let mut obj = read_object(&bytes, 0, &limits(), R2004).unwrap();
    assert_eq!(obj.type_code, 0x13);
    assert_eq!(obj.extent, bytes.len() as u64);
    let s = &mut obj.streams;
    assert_eq!(s.data.rc(), Ok(0xAB));
    assert_eq!(s.text(100).as_deref(), Ok("Café"));
    assert!(s.data.remaining() < 8, "the data ends at the handles");
    assert_eq!(s.handles.handle(8).map(|h| h.value), Ok(0x42));
}

#[test]
fn a_bit_count_past_the_body_is_refused() {
    let mut body = BitWriter::new();
    body.bs(0x13).rl(4000).rc(0);
    let body = body.finish();
    let mut bytes = (body.len() as u16).to_le_bytes().to_vec();
    bytes.extend(&body);
    bytes.extend(crc16(CRC16_SEED, &bytes).to_le_bytes());
    assert!(read_object(&bytes, 0, &limits(), R2004).is_err());
}

#[test]
fn a_layer_has_the_old_record_flags_and_no_material() {
    let mut data = BitWriter::new();
    data.code_page_text(b"Fa\xE7ades");
    data.bit(true).bs(0).bit(false); // the "64" bit, xref index, xref-dependent bit
    data.bs(1 | 8).bs(0).bl(0xC300_0003).rc(0);
    let mut handles = BitWriter::new();
    handles.handle(4, 0).handle(4, 0x0F).handle(5, 0x14);
    let b = Buffers::new(&data, &BitWriter::new(), &handles);
    let layer =
        crate::tables::read_layer(&mut b.streams_2004(), DwgHandle(0x10), &limits()).unwrap();
    assert_eq!(layer.name, "Façades");
    assert!(layer.frozen && layer.locked);
    assert_eq!(layer.color.aci(), Some(3));
    assert_eq!(layer.linetype, Some(DwgHandle(0x14)));
}

#[test]
fn an_mtext_has_no_box_height_before_r2007() {
    let mut data = BitWriter::new();
    data.bd3([1.0, 2.0, 0.0])
        .bd3([0.0, 0.0, 1.0])
        .bd3([1.0, 0.0, 0.0])
        .bd(40.0)
        .bd(2.5)
        .bs(1)
        .bs(1)
        .bd(2.5)
        .bd(30.0);
    data.code_page_text(b"2\\U+1D49 \xE9tage");
    data.bs(1).bd(1.0).bit(false).bl(0);
    let mut handles = BitWriter::new();
    handles.handle(5, 0x11);
    let b = Buffers::new(&data, &BitWriter::new(), &handles);
    let m = crate::text::read_mtext(&mut b.streams_2004(), DwgHandle(0x40), &limits()).unwrap();
    assert_eq!((m.width, m.height), (40.0, 2.5));
    assert_eq!(m.text, "2ᵉ étage");
    assert_eq!(m.background, None);
}

#[test]
fn an_attribute_has_no_version_byte_and_no_lock_before_r2007() {
    let mut data = BitWriter::new();
    data.rc(0xFF)
        .rd2([5.0, 6.0])
        .extrusion([0.0, 0.0, 1.0])
        .thickness(0.0)
        .rd(2.5);
    data.code_page_text(b"Valeur");
    data.code_page_text(b"REP\xC8RE").bs(7).rc(1);
    data.code_page_text(b"Rep\xE8re ?");
    let mut handles = BitWriter::new();
    handles.handle(5, 0x11);
    let b = Buffers::new(&data, &BitWriter::new(), &handles);
    let mut s = b.streams_2004();
    let a = crate::attrib::read_attrib(&mut s, DwgHandle(0x40), DwgVersion::R2004, &limits(), true)
        .unwrap();
    assert_eq!(
        (a.text.value.as_str(), a.tag.as_str(), a.prompt.as_str()),
        ("Valeur", "REPÈRE", "Repère ?")
    );
    assert_eq!((a.field_length, a.flags, a.lock_position), (7, 1, false));
    assert!(s.data.remaining() < 8);
}

#[test]
fn classes_keep_their_names_among_the_data() {
    use crate::framed::{CLASSES_END, CLASSES_START};
    let mut data = BitWriter::new();
    data.bs(500).rc(0).rc(0).bit(true);
    data.bs(500).bs(0);
    data.code_page_text(b"ObjectDBX Classes")
        .code_page_text(b"AcDbDictionaryWithDefault")
        .code_page_text(b"ACDBDICTIONARYWDFLT");
    data.bit(false).bs(0x1F3).bl(1).bl(25).bl(0).bl(0).bl(0);
    let region = data.finish();
    let mut section = CLASSES_START.to_vec();
    section.extend((region.len() as u32).to_le_bytes());
    section.extend(&region);
    let crc = crc16(CRC16_SEED, &section[16..]);
    section.extend(crc.to_le_bytes());
    section.extend(CLASSES_END);
    let registry = crate::classes::parse_classes(&section, R2004, &limits()).unwrap();
    let class = registry.get(500).unwrap();
    assert_eq!(class.dxf_name, "ACDBDICTIONARYWDFLT");
    assert!(!class.is_entity);
}
