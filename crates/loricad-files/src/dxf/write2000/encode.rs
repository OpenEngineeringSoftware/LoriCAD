//! Turning the writer's text into the bytes DXF 2000 and later files hold.

use super::version::Version;

/// The text as the file's bytes. AutoCAD 2007 and later files are UTF-8, so
/// they carry their characters as they are: other programs do not look for
/// escapes there. An older file is in some code page, so it stays ASCII.
pub(super) fn encoded(text: &str, version: Version) -> Vec<u8> {
    if version > Version::R2000 {
        unescaped(text).into_bytes()
    } else {
        ascii(text)
    }
}

/// The text as ASCII bytes, with other characters as `\U+XXXX`, which reads
/// the same whatever code page the reader assumes.
fn ascii(text: &str) -> Vec<u8> {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut buffer = [0u16; 2];
            for unit in c.encode_utf16(&mut buffer) {
                out.push_str(&format!("\\U+{unit:04X}"));
            }
        }
    }
    out.into_bytes()
}

/// The text with the `\U+XXXX` the writers put in for characters beyond
/// Latin-1 turned back into those characters. A backslash that is itself
/// escaped (`\\U+00E9` in multiline text) starts no escape, and one that
/// stands for ASCII or for no character stays as it is.
fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (c, length) = match unit(rest) {
            Some(high @ 0xD800..=0xDBFF) => {
                let low = unit(&rest[7..]).unwrap_or(0);
                let pair = char::decode_utf16([high, low]).next();
                (pair.and_then(Result::ok), 14)
            }
            Some(one) => (char::from_u32(u32::from(one)), 7),
            None => (None, 0),
        };
        if let Some(c) = c.filter(|c| !c.is_ascii()) {
            out.push(c);
            rest = &rest[length..];
        } else {
            let kept = if rest.starts_with("\\\\") { 2 } else { 1 };
            out.push_str(&rest[..kept]);
            rest = &rest[kept..];
        }
    }
    out.push_str(rest);
    out
}

/// The UTF-16 unit of the `\U+XXXX` the text starts with.
fn unit(text: &str) -> Option<u16> {
    let digits = text.strip_prefix("\\U+")?.get(..4)?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(digits, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_2000_file_is_ascii_and_a_later_one_utf8() {
        assert_eq!(encoded("\u{e9}", Version::R2000), b"\\U+00E9");
        for version in [Version::R2007, Version::R2010] {
            assert_eq!(encoded("\u{e9}", version), "\u{e9}".as_bytes());
        }
    }

    #[test]
    fn a_later_file_has_the_characters_themselves() {
        assert_eq!(unescaped("a\\U+2312b\\P\\U+03a9"), "a\u{2312}b\\P\u{3a9}");
        assert_eq!(unescaped("\\U+D83D\\U+DE00."), "\u{1F600}.");
    }

    #[test]
    fn what_is_no_escape_stays() {
        for text in [
            "\\\\U+00E9",
            "\\U+000A",
            "\\U+D83D",
            "\\U+D83D\\U+0041",
            "\\U+12",
            "\\U+12\u{e9}4",
            "end\\",
        ] {
            assert_eq!(unescaped(text), text);
        }
    }
}
