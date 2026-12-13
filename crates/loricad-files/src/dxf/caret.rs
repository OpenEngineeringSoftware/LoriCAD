//! Caret notation: how DXF holds a control character in a value. A line
//! feed in an MTEXT is `^J`, a tab `^I`; a caret itself is `^ `. A raw line
//! feed would end the value and break the file, so every value written goes
//! through `encode`, and every value read through `decode`.

/// `text` with each control character as `^` and the letter 64 above it,
/// and each caret as `^ `.
pub(super) fn encode(text: &str) -> String {
    if !text.contains(|c: char| c == '^' || is_caret_control(c)) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + 4);
    for c in text.chars() {
        match c {
            '^' => out.push_str("^ "),
            c if is_caret_control(c) => {
                out.push('^');
                out.push(char::from(c as u8 + 64));
            }
            c => out.push(c),
        }
    }
    out
}

/// `text` with caret notation undone. A caret before anything else (as in
/// `x^2`, which some writers leave as it is) is kept.
pub(super) fn decode(text: &str) -> String {
    if !text.contains('^') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '^' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some(' ') => {
                out.push('^');
                chars.next();
            }
            Some(n @ '@'..='_') => {
                out.push(char::from(n as u8 - 64));
                chars.next();
            }
            _ => out.push('^'),
        }
    }
    out
}

/// Below a space: the characters caret notation stands for.
fn is_caret_control(c: char) -> bool {
    u32::from(c) < 0x20
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_feed_and_a_caret_go_both_ways() {
        let text = "rue\n\u{e9}chelle\tx^2";
        let written = encode(text);
        assert_eq!(written, "rue^J\u{e9}chelle^Ix^ 2");
        assert!(!written.contains(['\n', '\r']));
        assert_eq!(decode(&written), text);
    }

    #[test]
    fn a_caret_before_an_ordinary_character_stays() {
        assert_eq!(decode("x^2 a^"), "x^2 a^");
        assert_eq!(encode("plain"), "plain");
    }
}
