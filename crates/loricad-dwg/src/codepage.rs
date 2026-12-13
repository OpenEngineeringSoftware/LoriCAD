//! Text in the drawing's code page, as files before R2007 store it: one byte
//! per character in a Windows or ISO code page named by the file header's
//! code page number (the numbers of `$DWGCODEPAGE`), with characters outside
//! it written as `\U+XXXX`.

/// The code page numbers this reader decodes exactly.
const US_ASCII: u16 = 1;
const ISO_8859_1: u16 = 2;
const ANSI_1252: u16 = 30;

/// Windows-1252's characters for bytes 0x80 to 0x9F, where it differs from
/// ISO 8859-1. The five unassigned bytes keep their C1 control code, as
/// Windows itself maps them.
const WINDOWS_1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{8D}', '\u{017D}', '\u{8F}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{9D}', '\u{017E}', '\u{0178}',
];

/// Whether text in code page `number` decodes exactly. Any other code page is
/// read as Windows-1252, which keeps ASCII but may get accented letters wrong.
pub(crate) fn is_known(number: u16) -> bool {
    matches!(number, US_ASCII | ISO_8859_1 | ANSI_1252)
}

fn char_of(byte: u8, number: u16) -> char {
    match byte {
        0x80..=0x9F if number != ISO_8859_1 => WINDOWS_1252_HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// Decodes `bytes` (without their terminating zero) and turns each `\U+XXXX`
/// into its character. An escape that is not four hex digits naming a
/// character stays as written.
pub(crate) fn decode(bytes: &[u8], number: u16) -> String {
    let plain: String = bytes.iter().map(|&b| char_of(b, number)).collect();
    let mut out = String::with_capacity(plain.len());
    let mut rest = plain.as_str();
    while let Some(at) = rest.find("\\U+") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 3..];
        let digits = after
            .get(..4)
            .filter(|d| d.chars().all(|c| c.is_ascii_hexdigit()));
        match digits
            .and_then(|d| u32::from_str_radix(d, 16).ok())
            .and_then(char::from_u32)
        {
            Some(c) => {
                out.push(c);
                rest = &after[4..];
            }
            None => {
                out.push_str("\\U+");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_1252_accents_and_its_own_high_characters() {
        let bytes = b"Fa\xE7ade c\xF4t\xE9 rue \x96 \x80 \xD8 12";
        assert_eq!(decode(bytes, ANSI_1252), "Façade côté rue – € Ø 12");
        assert_eq!(decode(b"\x80", ISO_8859_1), "\u{80}");
        assert!(is_known(ANSI_1252) && !is_known(29));
    }

    #[test]
    fn unicode_escapes_become_characters() {
        assert_eq!(decode(b"2\\U+1D49 \xE9tage", ANSI_1252), "2ᵉ étage");
        assert_eq!(decode(b"\\U+03a9\\U+03A9", ANSI_1252), "ΩΩ");
        assert_eq!(decode(b"a\\U+zz b\\U+12", ANSI_1252), "a\\U+zz b\\U+12");
        assert_eq!(decode(b"\\U+D800!", ANSI_1252), "\\U+D800!");
    }
}
