//! The record AutoCAD puts on the Windows clipboard: it names a temporary DWG
//! and gives the base point. AutoCAD and AutoCAD LT write the same record,
//! each under its own format name. AutoCAD LT ignores AutoCAD's name.

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use loricad_core::Point;

/// Seen in AutoCAD 2022, then in AutoCAD LT 2027.
pub(super) const CLIP_FORMATS: [&str; 2] = ["AutoCAD.r22", "AutoCAD-LT22"];
const MAX_PATH_WORDS: usize = 260;
pub(super) const RECORD_BYTES: usize = 1120;
const VERSION_OFFSET: usize = 1040;
const BASE_OFFSET: usize = 1056;

/// Whether a clipboard format is AutoCAD's or AutoCAD LT's, of any release.
pub(super) fn is_format_name(name: &str) -> bool {
    ["AutoCAD.r", "AutoCAD-LT"]
        .into_iter()
        .filter_map(|prefix| name.strip_prefix(prefix))
        .any(|release| !release.is_empty() && release.bytes().all(|c| c.is_ascii_digit()))
}

/// Layout observed from COPYCLIP/COPYBASE in AutoCAD 2022, and the same
/// in AutoCAD LT 2027. The optional source path and the originating
/// application's handles are unused for paste.
pub(super) fn packet(path: &Path, base: Point) -> Option<[u8; RECORD_BYTES]> {
    let mut data = [0; RECORD_BYTES];
    let name: Vec<_> = path.as_os_str().encode_wide().collect();
    if name.len() >= MAX_PATH_WORDS {
        return None;
    }
    for (word, out) in name.into_iter().zip(data.as_chunks_mut::<2>().0) {
        *out = word.to_le_bytes();
    }
    for (i, word) in "R15".encode_utf16().enumerate() {
        let offset = VERSION_OFFSET + 2 * i;
        data[offset..offset + 2].copy_from_slice(&word.to_le_bytes());
    }
    for (i, value) in [base.x, base.y, 0.0].into_iter().enumerate() {
        let offset = BASE_OFFSET + 8 * i;
        data[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    Some(data)
}

/// A CAD clipboard file must be a local temporary DWG. Accept the path at
/// the start of the payload, in UTF-16 or UTF-8. Ignore opaque variants.
pub(super) fn staged_file(bytes: &[u8]) -> Option<PathBuf> {
    let wide: Vec<_> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .take_while(|&ch| ch != 0)
        .take(1024)
        .collect();
    let plain = bytes
        .split(|&byte| byte == 0)
        .next()
        .and_then(|b| std::str::from_utf8(b).ok());
    let wide = String::from_utf16(&wide).ok();
    let temp = std::env::temp_dir().canonicalize().ok()?;
    wide.as_deref().into_iter().chain(plain).find_map(|name| {
        let path = Path::new(name);
        if !path.starts_with(std::env::temp_dir())
            || !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("dwg"))
        {
            return None;
        }
        let path = path.canonicalize().ok()?;
        path.starts_with(&temp).then_some(path)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_has_the_layout_autocad_writes() {
        let data = packet(Path::new(r"C:\Temp\é.DWG"), Point::new(12.5, -3.0)).unwrap();
        assert_eq!(data.len(), 1120);
        let name: Vec<u8> = "C:\\Temp\\é.DWG\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(data[..name.len()], name);
        assert_eq!(data[1040..1048], *b"R\x001\x005\0\0\0");
        assert_eq!(data[1056..1064], 12.5_f64.to_le_bytes());
        assert_eq!(data[1064..1072], (-3.0_f64).to_le_bytes());
        assert!(data[1072..].iter().all(|&byte| byte == 0));
    }

    #[test]
    fn a_path_too_long_for_the_record_is_refused() {
        let origin = Point::new(0.0, 0.0);
        assert!(packet(Path::new(&"a".repeat(259)), origin).is_some());
        assert!(packet(Path::new(&"a".repeat(260)), origin).is_none());
    }

    #[test]
    fn the_formats_of_autocad_and_autocad_lt_are_recognized() {
        for name in CLIP_FORMATS
            .into_iter()
            .chain(["AutoCAD.r18", "AutoCAD-LT23"])
        {
            assert!(is_format_name(name), "{name}");
        }
        for name in [
            "AutoCAD.r",
            "AutoCAD-LT",
            "AutoCAD-LT22x",
            "AutoCAD",
            "Native",
        ] {
            assert!(!is_format_name(name), "{name}");
        }
    }

    #[test]
    fn a_record_gives_back_its_drawing_only_from_the_temporary_folder() {
        let folder = tempfile::tempdir().unwrap();
        let dwg = folder.path().join("A$C1.DWG");
        let origin = Point::new(0.0, 0.0);
        let data = packet(&dwg, origin).unwrap();
        assert_eq!(staged_file(&data), None, "no such file yet");
        std::fs::write(&dwg, b"AC1032").unwrap();
        assert_eq!(staged_file(&data), Some(dwg.canonicalize().unwrap()));
        let outside = packet(Path::new(r"C:\Windows\a.dwg"), origin).unwrap();
        assert_eq!(staged_file(&outside), None);
    }
}
