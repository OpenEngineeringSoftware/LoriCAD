use super::*;

/// The lines of one pen, `change`d from "everything as the object has it".
fn pen(index: usize, change: &[(&str, &str)]) -> String {
    let mut lines = format!(" {index}{{\n  name=\"Color_{}\n", index + 1);
    for (name, plain) in [
        ("description", "\"a}b{c=d"),
        ("color", "-1006632961"),
        ("color_policy", "1"),
        ("screen", "100"),
        ("linetype", "31"),
        ("lineweight", "0"),
        ("fill_style", "73"),
        ("end_style", "4"),
        ("join_style", "5"),
    ] {
        let value = change.iter().find(|c| c.0 == name).map_or(plain, |c| c.1);
        lines.push_str(&format!("  {name}={value}\n"));
    }
    lines + " }\n"
}

fn text(pens: &str) -> String {
    format!(
        "description=\"\nscale_factor=1.0\naci_table{{\n 0=\"Color_1\n}}\nplot_style{{\n{pens}}}\n\
         custom_lineweight_table{{\n 0=0.0\n 1=0.05\n 2=0.7\n}}\n\0"
    )
}

fn file(text: &str) -> Vec<u8> {
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(text.as_bytes(), 6);
    let mut bytes = SIGNATURE.to_vec();
    bytes.extend([0; 4]);
    bytes.extend((text.len() as u32).to_le_bytes());
    bytes.extend((packed.len() as u32).to_le_bytes());
    bytes.extend(packed);
    bytes
}

fn read(pens: &str) -> Result<PenTable, TableError> {
    read_ctb(&file(&text(pens)))
}

#[test]
fn a_pens_colour_grey_screening_and_width_are_read() {
    let pens = [
        pen(0, &[("color", "-1023442945"), ("color_policy", "5")]),
        pen(1, &[("color_policy", "3"), ("screen", "40")]),
        pen(2, &[("lineweight", "3")]),
        pen(3, &[("lineweight", "1")]),
    ];
    let table = read(&pens.concat()).unwrap();
    let object = PenStyle::OBJECT;
    let color = Some([0xff, 0x7f, 0xff]);
    assert_eq!(table.pen(1), PenStyle { color, ..object });
    let (gray, screen) = (true, 40);
    assert_eq!(
        table.pen(2),
        PenStyle {
            gray,
            screen,
            ..object
        }
    );
    let width = Some(0.7);
    assert_eq!(table.pen(3), PenStyle { width, ..object });
    let width = Some(0.0);
    assert_eq!(table.pen(4), PenStyle { width, ..object });
    assert_eq!(table.pen(5), object);
    assert!(!table.partly_applied);
}

#[test]
fn what_is_read_and_not_applied_is_known() {
    for change in [
        ("linetype", "3"),
        ("end_style", "0"),
        ("join_style", "2"),
        ("fill_style", "66"),
    ] {
        let table = read(&(pen(0, &[]) + &pen(1, &[change]))).unwrap();
        assert!(table.partly_applied, "{change:?}");
    }
}

#[test]
fn values_that_make_no_sense_are_refused() {
    for change in [
        ("screen", "101"),
        ("screen", "-1"),
        ("lineweight", "4"),
        ("lineweight", "-2"),
        ("lineweight", "99999999999999999999"),
        ("color", "red"),
        ("color_policy", ""),
    ] {
        assert_eq!(
            read(&pen(0, &[change])),
            Err(TableError::Damaged),
            "{change:?}"
        );
    }
    assert_eq!(read(&pen(255, &[])), Err(TableError::Damaged));
    assert_eq!(read(""), Err(TableError::Damaged));
    for width in ["NaN", "inf", "-1", "1e9"] {
        let bad = text(&pen(0, &[])).replace("2=0.7", &format!("2={width}"));
        assert_eq!(read_ctb(&file(&bad)), Err(TableError::Damaged), "{width}");
    }
}

#[test]
fn another_file_or_a_damaged_one_never_panics() {
    let good = file(&text(&pen(0, &[])));
    assert!(read_ctb(&good).is_ok());
    for (bytes, why) in [
        (&b""[..], TableError::NotATable),
        (b"AC1027", TableError::NotATable),
        (
            b"PIAFILEVERSION_2.0,STBVER1,compress",
            TableError::NotATable,
        ),
        (SIGNATURE, TableError::Damaged),
    ] {
        assert_eq!(read_ctb(bytes), Err(why));
    }
    for end in SIGNATURE.len()..good.len() {
        assert_eq!(read_ctb(&good[..end]), Err(TableError::Damaged), "{end}");
    }
    for at in 0..good.len() {
        let mut bytes = good.clone();
        bytes[at] ^= 0x55;
        let _ = read_ctb(&bytes);
    }
    // Text cut short, though its compression is whole.
    let whole = text(&pen(0, &[]));
    for end in [10, 60, whole.len() - 4] {
        assert_eq!(read_ctb(&file(&whole[..end])), Err(TableError::Damaged));
    }
}

#[test]
fn a_file_that_swells_when_unpacked_is_refused() {
    let huge = " ".repeat(MAX_TEXT + 1);
    let bytes = file(&huge);
    assert!((bytes.len() as u64) < MAX_FILE);
    assert_eq!(read_ctb(&bytes), Err(TableError::Damaged));
}

#[test]
fn the_fixture_reads_as_it_was_made() {
    let table = read_ctb(include_bytes!("../tests/fixtures/office.ctb")).unwrap();
    let first = table.pen(1);
    assert_eq!((first.color, first.width), (Some([0; 3]), Some(0.7)));
    assert_eq!(table.pen(2).color, Some([0, 0, 255]));
    assert_eq!(table.pen(3).screen, 50);
    assert!(table.pen(4).gray);
    assert!((5..=255).all(|n| table.pen(n) == PenStyle::OBJECT));
}
