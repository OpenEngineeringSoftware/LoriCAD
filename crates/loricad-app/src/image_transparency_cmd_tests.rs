use std::path::PathBuf;

use loricad_core::Entity;
use tempfile::TempDir;

use super::*;
use crate::state::AppState;

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
    out
}

/// An 8 x 8 black-and-white (1-bit) PNG: left half black, right half white.
fn one_bit_png() -> Vec<u8> {
    let mut header = Vec::new();
    header.extend_from_slice(&8u32.to_be_bytes());
    header.extend_from_slice(&8u32.to_be_bytes());
    header.extend_from_slice(&[1, 0, 0, 0, 0]); // 1 bit, grey, no interlace
                                                // Each row: a filter byte, then one byte of 8 pixels (0b0000_1111).
    let mut raw = Vec::new();
    for _ in 0..8 {
        raw.extend_from_slice(&[0, 0b0000_1111]);
    }
    // zlib: a stored block, then the Adler-32.
    let mut z = vec![0x78, 0x01, 0x01];
    z.extend_from_slice(&(raw.len() as u16).to_le_bytes());
    z.extend_from_slice(&(!(raw.len() as u16)).to_le_bytes());
    z.extend_from_slice(&raw);
    let (mut a, mut b) = (1u32, 0u32);
    for byte in &raw {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend(chunk(b"IHDR", &header));
    png.extend(chunk(b"IDAT", &z));
    png.extend(chunk(b"IEND", &[]));
    png
}

/// A drawing with one picture of this file.
fn drawing(bytes: Option<Vec<u8>>) -> (AppState, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("plan.png");
    match bytes {
        Some(bytes) => std::fs::write(&path, bytes).unwrap(),
        None => image::RgbaImage::from_pixel(8, 8, image::Rgba([10, 20, 30, 255]))
            .save(&path)
            .unwrap(),
    }
    let typed = path.to_string_lossy().replace('\\', "/");
    let mut state = AppState::new();
    state.start_command("-IMAGE", crate::image_cmd::image_attach_line);
    state.settle_command();
    for answer in [typed.as_str(), "0,0", "1", "0"] {
        state.cmd_submit(answer);
        state.settle_command();
    }
    (state, dir)
}

fn transparent(state: &AppState) -> bool {
    state
        .session()
        .document()
        .objects()
        .iter()
        .find_map(|o| match &o.entity {
            Entity::Image(i) => Some(i.transparency),
            _ => None,
        })
        .expect("a picture")
}

fn run(state: &mut AppState, mode: &str) {
    state.select_all();
    state.start_command("TRANSPARENCY", image_transparency);
    state.settle_command();
    state.answer_keyword(mode);
    state.settle_command();
}

#[test]
fn a_black_and_white_picture_can_have_its_background_cleared_and_restored() {
    let (mut state, _dir) = drawing(Some(one_bit_png()));
    assert!(!transparent(&state));
    run(&mut state, "ON");
    assert!(transparent(&state));
    state.undo();
    assert!(!transparent(&state), "one undo step");
    state.redo();
    run(&mut state, "OFF");
    assert!(!transparent(&state));
    assert_eq!(state.session().document().validate(), Ok(()));
}

#[test]
fn a_colour_picture_is_left_as_it_is() {
    let (mut state, _dir) = drawing(None);
    run(&mut state, "ON");
    assert!(!transparent(&state));
}

#[test]
fn nothing_but_pictures_is_changed() {
    let mut state = AppState::new();
    state.start_command("T", |ed| {
        ed.transaction("line", |tx| {
            tx.add(Entity::Line {
                start: loricad_core::Point::new(0.0, 0.0),
                end: loricad_core::Point::new(1.0, 0.0),
            });
            Ok(())
        })?;
        Ok(())
    });
    state.settle_command();
    state.select_all();
    state.start_command("TRANSPARENCY", image_transparency);
    state.settle_command();
    assert!(state.waiting().is_none());
}

#[test]
fn the_properties_panel_follows_the_same_rule() {
    use crate::properties::Field;
    let set = |state: &mut AppState, on: f64| {
        state.select_all();
        state.set_property(Field::Transparency, "Background transparency", on, None);
    };
    let (mut state, _dir) = drawing(Some(one_bit_png()));
    set(&mut state, 1.0);
    assert!(transparent(&state));
    set(&mut state, 0.0);
    assert!(!transparent(&state));
    let (mut state, _dir) = drawing(None);
    set(&mut state, 1.0);
    assert!(!transparent(&state));
    assert!(
        state.message.contains("black and white"),
        "{}",
        state.message
    );
}
