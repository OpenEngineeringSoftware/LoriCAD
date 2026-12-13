//! Putting a dictionary's suggestions in a better order.
//!
//! A Hunspell engine lists every word it can reach by a few edits, in an
//! order that puts "Or" and "Dior" before "Door" for `Dor`. Here they are
//! sorted by how a slip of the keyboard works: the fewest edits first (an
//! accent costs half), then whole words (not two made of one), then words that are words in lower
//! case (not names or nouns),
//! then words that keep every typed letter (the commonest slip is a missing
//! one), then words that double a letter (a missing second `l` or `o`), then the same
//! first letter, then the longest shared start. What
//! still ties keeps the engine's order.

use unicode_normalization::UnicodeNormalization;

/// `candidates` sorted best first, without repeats (ignoring case). `is_word`
/// says whether a lower-case form is a word of the dictionary.
pub fn rank_suggestions(
    word: &str,
    candidates: Vec<String>,
    is_word: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let typed: Vec<char> = word.chars().flat_map(char::to_lowercase).collect();
    let mut seen = std::collections::HashSet::new();
    let mut scored: Vec<(Key, usize, String)> = Vec::new();
    for (index, candidate) in candidates.into_iter().enumerate() {
        let lower: String = candidate.chars().flat_map(char::to_lowercase).collect();
        if !seen.insert(lower.clone()) {
            continue;
        }
        let chars: Vec<char> = lower.chars().collect();
        let key = Key {
            distance: distance(&typed, &chars),
            joined: lower.contains(is_break) && !word.contains(is_break),
            class: u8::from(!is_word(&lower)) + u8::from(!is_word(&lower) && !is_word(&candidate)),
            drops_letters: !is_subsequence(&typed, &chars),
            no_doubling: !is_subsequence(&typed, &chars) || doubles(&chars) <= doubles(&typed),
            other_start: typed.first() != chars.first(),
            shared_start: usize::MAX - typed.iter().zip(&chars).take_while(|(a, b)| a == b).count(),
        };
        scored.push((key, index, candidate));
    }
    scored.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    scored.into_iter().map(|(_, _, word)| word).collect()
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    distance: usize,
    /// Two words, or a hyphenated one, made out of one.
    joined: bool,
    /// 0: a word in lower case; 1: only with its capital (a name, a German
    /// noun); 2: not a word.
    class: u8,
    drops_letters: bool,
    /// Does not repeat a letter the typed word has once (`Dor`, `Door`).
    no_doubling: bool,
    other_start: bool,
    shared_start: usize,
}

/// How many letters are the same as the one before.
fn doubles(chars: &[char]) -> usize {
    chars.windows(2).filter(|w| w[0] == w[1]).count()
}

fn is_break(c: char) -> bool {
    c == ' ' || c == '-' || c == '\u{2010}'
}

/// The letter without its accent, for comparing.
fn base(c: char) -> char {
    std::iter::once(c).nfd().next().unwrap_or(c)
}

/// Whether every typed letter is in `candidate`, in order.
fn is_subsequence(typed: &[char], candidate: &[char]) -> bool {
    let mut rest = candidate.iter();
    typed.iter().all(|t| rest.any(|c| c == t))
}

/// Edits from `a` to `b` in quarter-units: an insertion, deletion or
/// substitution is 4, two letters swapped is 3 (a very common slip, but not at the start of a
/// word: the first letter is rarely the wrong one), and a
/// letter that differs only by its accent is 2.
fn distance(a: &[char], b: &[char]) -> usize {
    let cost = |x: char, y: char| {
        if x == y {
            0
        } else if base(x) == base(y) {
            2
        } else {
            4
        }
    };
    let width = b.len() + 1;
    let mut table = vec![0usize; (a.len() + 1) * width];
    for (j, cell) in table.iter_mut().enumerate().take(width) {
        *cell = j * 4;
    }
    for i in 1..=a.len() {
        table[i * width] = i * 4;
        for j in 1..=b.len() {
            let mut best = (table[(i - 1) * width + j] + 4)
                .min(table[i * width + j - 1] + 4)
                .min(table[(i - 1) * width + j - 1] + cost(a[i - 1], b[j - 1]));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(table[(i - 2) * width + j - 2] + if i == 2 { 4 } else { 3 });
            }
            table[i * width + j] = best;
        }
    }
    table[a.len() * width + b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranked(word: &str, from: &[&str], words: &[&str]) -> Vec<String> {
        rank_suggestions(word, from.iter().map(|s| (*s).to_owned()).collect(), &|w| {
            words.contains(&w)
        })
    }

    #[test]
    fn a_missing_letter_beats_a_shorter_word_and_a_name() {
        let got = ranked(
            "Dor",
            &["Or", "Dr", "Dior", "Dora", "Dot", "Door"],
            &["or", "door", "dot"],
        );
        assert_eq!(got[0], "Door");
    }

    #[test]
    fn a_split_word_comes_after_whole_ones_and_a_swap_at_the_start_is_not_cheap() {
        let got = ranked("porete", &["pore-te", "porte"], &["porte", "pore-te"]);
        assert_eq!(got[0], "porte");
        let got = ranked("wal", &["awl", "wall"], &["awl", "wall"]);
        assert_eq!(got[0], "wall");
    }

    #[test]
    fn fewer_edits_come_first_and_a_swap_is_cheap() {
        let got = ranked("teh", &["tech", "the", "tea"], &["tech", "the", "tea"]);
        assert_eq!(got[0], "the");
    }

    #[test]
    fn an_accent_is_half_an_edit() {
        let got = ranked(
            "fenetre",
            &["fenestre", "fenêtre"],
            &["fenêtre", "fenestre"],
        );
        assert_eq!(got[0], "fenêtre");
    }

    #[test]
    fn repeats_are_dropped_and_ties_keep_the_engines_order() {
        let got = ranked("cat", &["cot", "Cot", "cut"], &["cot", "cut"]);
        assert_eq!(got, ["cot", "cut"]);
    }
}
