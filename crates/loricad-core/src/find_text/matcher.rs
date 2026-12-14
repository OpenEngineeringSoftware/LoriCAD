//! The search string: plain text, or a pattern with wildcards.

use std::ops::Range;

/// How a search compares text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Capitals must agree.
    pub match_case: bool,
    /// A match must not touch a letter or digit on either side.
    pub whole_words: bool,
    /// `*` any run, `?` any one character, `#` a digit, `@` a letter, and
    /// `\` takes the next character as it is.
    pub wildcards: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Lit(char),
    Any,
    Digit,
    Alpha,
    Star,
}

/// A search string ready to run over text.
#[derive(Clone, Debug)]
pub struct Query {
    toks: Vec<Tok>,
    options: Options,
}

impl Query {
    /// `None` when there is nothing to look for.
    pub fn new(text: &str, options: Options) -> Option<Query> {
        let mut toks = Vec::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            let tok = match (options.wildcards, c) {
                (true, '*') => Tok::Star,
                (true, '?') => Tok::Any,
                (true, '#') => Tok::Digit,
                (true, '@') => Tok::Alpha,
                (true, '\\') => Tok::Lit(chars.next().unwrap_or('\\')),
                _ => Tok::Lit(c),
            };
            // Two stars in a row mean one.
            if tok == Tok::Star && toks.last() == Some(&Tok::Star) {
                continue;
            }
            toks.push(tok);
        }
        if toks.iter().all(|t| *t == Tok::Star) {
            return None;
        }
        Some(Query { toks, options })
    }

    /// The matches in `text`, left to right and not overlapping, as byte
    /// ranges. A match is never empty.
    pub fn find_all(&self, text: &str) -> Vec<Range<usize>> {
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let at = |i: usize| chars.get(i).map_or(text.len(), |(b, _)| *b);
        let mut out = Vec::new();
        let mut start = 0;
        while start < chars.len() {
            match self.end_from(&chars, start) {
                Some(end) if end > start && self.whole(&chars, start, end) => {
                    out.push(at(start)..at(end));
                    start = end;
                }
                _ => start += 1,
            }
        }
        out
    }

    /// The end (in characters) of the shortest whole-word match starting at
    /// `start`, trying longer ones when the short one is not a whole word.
    fn end_from(&self, chars: &[(usize, char)], start: usize) -> Option<usize> {
        let mut from = start;
        loop {
            let end = self.run(chars, 0, start, from)?;
            if !self.options.whole_words || self.whole(chars, start, end) {
                return Some(end);
            }
            // Only a star can make it longer.
            if !self.toks.contains(&Tok::Star) || end >= chars.len() {
                return None;
            }
            from = end + 1;
        }
    }

    fn whole(&self, chars: &[(usize, char)], start: usize, end: usize) -> bool {
        if !self.options.whole_words {
            return true;
        }
        let word = |i: usize| chars.get(i).is_some_and(|(_, c)| c.is_alphanumeric());
        !(start > 0 && word(start - 1)) && !word(end)
    }

    /// Match `toks[p..]` at `t`, where a match may not end before `least`.
    /// A star takes as little as it can.
    fn run(&self, chars: &[(usize, char)], p: usize, t: usize, least: usize) -> Option<usize> {
        let Some(tok) = self.toks.get(p) else {
            return (t >= least).then_some(t);
        };
        if *tok == Tok::Star {
            let mut at = t;
            loop {
                if let Some(end) = self.run(chars, p + 1, at, least) {
                    return Some(end);
                }
                if at >= chars.len() {
                    return None;
                }
                at += 1;
            }
        }
        let c = chars.get(t)?.1;
        let ok = match tok {
            Tok::Lit(l) => self.same(*l, c),
            Tok::Any => true,
            Tok::Digit => c.is_ascii_digit(),
            Tok::Alpha => c.is_alphabetic(),
            Tok::Star => false,
        };
        if ok {
            self.run(chars, p + 1, t + 1, least)
        } else {
            None
        }
    }

    fn same(&self, a: char, b: char) -> bool {
        a == b || (!self.options.match_case && a.to_lowercase().eq(b.to_lowercase()))
    }
}
