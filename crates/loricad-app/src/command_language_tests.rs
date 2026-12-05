use std::collections::BTreeMap;
use std::path::Path;

use super::*;
use crate::cmdline::suggestions_in;

/// The languages with a translation file, and English.
fn locales() -> Vec<String> {
    let backend = crate::_rust_i18n_backend();
    let mut locales: Vec<String> = backend
        .available_locales()
        .into_iter()
        .map(|l| l.to_string())
        .collect();
    if !locales.iter().any(|l| l == "en") {
        locales.push("en".to_owned());
    }
    locales
}

#[test]
fn english_names_with_an_underscore_work_in_every_language() {
    for locale in locales() {
        for (typed, id) in [
            ("_LINE", "draw.line"),
            ("_l", "draw.line"),
            ("_-PLOT", "file.plot_line"),
            ("-_PLOT", "file.plot_line"),
            ("'_ZOOM", "view.zoom"),
            ("_CIRCLE TTR", "draw.circle_ttr"),
        ] {
            assert_eq!(command_for(typed, &locale), Some(id), "{locale}: {typed}");
        }
        assert_eq!(command_for("_", &locale), None);
        assert_eq!(command_for("_NOSUCH", &locale), None);
    }
}

#[test]
fn english_names_without_an_underscore_work_in_english() {
    for (typed, id) in [
        ("LINE", "draw.line"),
        ("l", "draw.line"),
        ("'Z", "view.zoom"),
    ] {
        assert_eq!(command_for(typed, "en"), Some(id), "{typed}");
    }
}

#[test]
fn french_names_and_aliases_work_and_english_needs_an_underscore() {
    for (typed, id) in [
        ("LIGNE", "draw.line"),
        ("ligne", "draw.line"),
        ("L", "draw.line"),
        ("DÉPLACER", "modify.move"),
        ("deplacer", "modify.move"),
        ("-TRACEUR", "file.plot_line"),
        ("'Z", "view.zoom"),
    ] {
        assert_eq!(command_for(typed, "fr"), Some(id), "{typed}");
    }
    assert_eq!(command_for("LINE", "fr"), None, "English only after _");
    assert_eq!(command_for("MOVE", "fr"), None, "English only after _");
}

#[test]
fn german_names_can_be_typed_with_umlauts() {
    for (typed, id) in [
        ("LÖSCHEN", "modify.erase"),
        ("löschen", "modify.erase"),
        ("RÜCKGÄNGIG", "edit.undo"),
        ("loeschen", "modify.erase"),
    ] {
        assert_eq!(command_for(typed, "de"), Some(id), "{typed}");
    }
}

#[test]
fn turkish_keeps_english_command_names_and_shortcuts() {
    let english = local_names("en");
    let turkish = local_names("tr");
    assert_eq!(turkish.len(), english.len());
    for (local, original) in turkish.iter().zip(&english) {
        assert_eq!(local.alias, original.alias);
        assert_eq!(local.name, original.name);
        assert_eq!(local.command, original.command);
    }
    assert_eq!(command_for("REC", "tr"), command_for("REC", "en"));
}

#[test]
fn no_two_commands_share_a_name_in_any_language() {
    let mut sets = vec![("English after _".to_owned(), english_names())];
    sets.extend(locales().into_iter().map(|l| (l.clone(), local_names(&l))));
    for (language, names) in sets {
        let mut seen: BTreeMap<String, &str> = BTreeMap::new();
        let mut clashes = Vec::new();
        for s in &names {
            for typed in [&s.alias, &s.name] {
                let typed = fold(typed).into_owned();
                match seen.get(&typed) {
                    Some(other) if *other != s.command => {
                        clashes.push(format!("{typed}: {other} and {}", s.command));
                    }
                    _ => {
                        seen.insert(typed, s.command);
                    }
                }
            }
        }
        clashes.sort();
        clashes.dedup();
        assert!(clashes.is_empty(), "{language}: {clashes:#?}");
    }
}

#[test]
fn every_command_is_translated() {
    // Only locales that provide command names need a complete dictionary.
    for locale in locales()
        .into_iter()
        .filter(|l| !matches!(l.as_str(), "en" | "tr"))
    {
        let missing: Vec<&str> = commands()
            .into_iter()
            .filter(|(_, name)| translated(name, &locale).is_none())
            .map(|(_, name)| name)
            .collect();
        assert!(missing.is_empty(), "{locale}: {missing:#?}");
    }
}

#[test]
fn every_command_translation_is_a_command() {
    let names: Vec<String> = commands()
        .into_iter()
        .map(|(_, name)| translation_key(name))
        .collect();
    let backend = crate::_rust_i18n_backend();
    let mut stale = Vec::new();
    for locale in backend.available_locales() {
        for (key, _) in backend.messages_for_locale(&locale).unwrap_or_default() {
            if key.starts_with('$') && !names.iter().any(|n| *n == *key) {
                stale.push(format!("{locale}: {key}"));
            }
        }
    }
    assert!(stale.is_empty(), "no such command: {stale:#?}");
}

#[test]
fn commands_are_echoed_and_prompted_in_the_language() {
    assert_eq!(shown_name("draw.line", "LINE", "fr"), "LIGNE");
    assert_eq!(shown_name("draw.line", "LINE", "en"), "LINE");
    assert_eq!(prompt_name("Line", "fr"), "LIGNE");
    assert_eq!(prompt_name("Line", "en"), "LINE");
    assert_eq!(prompt_name("Pick", "fr"), "PICK", "not a command");
}

#[test]
fn suggestions_follow_the_language() {
    let all = |_: &str| true;
    let french = suggestions_in("LIGN", all, "fr");
    assert_eq!(french[0].command, "draw.line");
    assert_eq!(french[0].name, "LIGNE");
    assert!(suggestions_in("LINE", all, "fr")
        .iter()
        .all(|s| s.command != "draw.line"));
    let english = suggestions_in("_LINE", all, "fr");
    assert_eq!(english[0].command, "draw.line");
    assert_eq!(english[0].label(), "_L (_LINE)");
    assert!(suggestions_in("_", all, "fr").is_empty());
}

/// The quoted texts at the start of each `marker(` call in `source`, up to
/// the first argument that is not a quoted text.
fn quoted_calls(source: &str, marker: &str) -> Vec<Vec<String>> {
    let mut calls = Vec::new();
    for (at, _) in source.match_indices(marker) {
        let mut texts = Vec::new();
        for argument in source[at + marker.len()..].split(',') {
            let argument = argument.trim();
            match argument.strip_prefix('"').and_then(|a| a.strip_suffix('"')) {
                Some(text) => texts.push(text.to_owned()),
                None => break,
            }
        }
        calls.push(texts);
    }
    calls
}

#[test]
fn every_running_command_is_named_after_its_own_command() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let commands = std::fs::read_to_string(folder.join("commands.rs")).unwrap();
    // editor_command!("draw.line", "Line") or ("select.fence", "Fence", "FENCE").
    let mut checked = 0;
    for texts in quoted_calls(&commands, "editor_command!(") {
        let (id, name) = match texts.as_slice() {
            [id, label] => (id, label),
            [id, _, name] => (id, name),
            _ => continue,
        };
        if let Some(command) = runner_command(name) {
            assert_eq!(command, id, "{name}");
            checked += 1;
        }
    }
    assert!(checked > 30, "only {checked} commands read");

    // The other commands name themselves with `start_command("…"`; a name
    // found only as an alias must be that command's own alias.
    let mut folders = vec![folder];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            if !file.ends_with(".rs") || file.contains("tests") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for texts in quoted_calls(&source, "start_command(") {
                let Some(name) = texts.first() else { continue };
                let upper = name.to_uppercase();
                let by_name = ALIASES.iter().any(|(_, n, _)| *n == upper);
                if !by_name && runner_command(name).is_some() {
                    assert_eq!(
                        (name.as_str(), runner_command(name)),
                        ("QSELECT", Some("select.power")),
                        "{file}"
                    );
                }
            }
        }
    }
    assert_eq!(prompt_name("QSELECT", "fr"), "FILTRESELECTION");
}
