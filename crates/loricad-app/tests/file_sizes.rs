//! docs/ARCHITECTURE.md rule 5: files stay under about 400 lines of production
//! code (everything before the `mod tests` block). Files already over the
//! limit are listed with their current size and may not grow; split them and
//! remove them from the list.

use std::fs;
use std::path::{Path, PathBuf};

const LIMIT: usize = 450;

/// Known over the limit: (path from the repository root, most lines allowed).
/// Empty now: `dxf/read.rs` (401 lines) and `view.rs` are inside the rule.
const TO_SPLIT: &[(&str, usize)] = &[];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

fn production_lines(text: &str) -> usize {
    let end = text
        .find("#[cfg(test)]\nmod tests")
        .or_else(|| text.find("#[cfg(test)]\r\nmod tests"))
        .unwrap_or(text.len());
    text[..end].lines().count()
}

#[test]
fn files_stay_within_the_size_rule() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    sources(&root.join("crates"), &mut files);
    assert!(files.len() > 50, "found the source tree");

    let mut problems = Vec::new();
    for path in files {
        let relative = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/")
            .replace("/../..", "");
        let relative = relative.trim_start_matches("../../").to_owned();
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let lines = production_lines(&text);
        let allowed = TO_SPLIT
            .iter()
            .find(|(name, _)| relative.ends_with(name))
            .map_or(LIMIT, |&(_, cap)| cap);
        if lines > allowed {
            problems.push(format!("{relative}: {lines} lines (limit {allowed})"));
        }
    }
    assert!(problems.is_empty(), "too long:\n{}", problems.join("\n"));
}

/// Most files allowed over 400 production lines, the rule's "about" size.
/// The hard limit above is 450, so without this the real limit is 450 and 400
/// is a fiction. Lower it as files are split; it may not rise.
const OVER_400: usize = 88;

#[test]
fn files_over_the_soft_limit_do_not_increase() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    sources(&root.join("crates"), &mut files);
    let over = files
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .filter(|text| production_lines(text) > 400)
        .count();
    assert!(
        over <= OVER_400,
        "{over} files are over 400 production lines (allowed {OVER_400}): split one instead of growing it"
    );
    assert!(
        over >= OVER_400,
        "only {over} files are over 400 production lines: lower OVER_400 from {OVER_400}"
    );
}
