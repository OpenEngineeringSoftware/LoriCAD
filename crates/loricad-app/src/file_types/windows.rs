//! Registering LoriCAD's file types for the current user on Windows, by the same
//! per-user entries (`HKCU\Software\Classes`) the installer writes: the `.lcad`
//! class as the default, and `.dwg` and `.dxf` only as Open with choices. The
//! entries are written and removed with `reg.exe`, which needs no
//! administrator and no extra dependency.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::Failure;
use crate::no_console::no_window;

const CLASSES: &str = r"HKCU\Software\Classes";
const DRAWING: &str = "LoriCAD.Drawing";
const ICON_BYTES: &[u8] = include_bytes!("../../../../assets/file-icons/lcad-icon.ico");

/// One registry value: the default value of `key` when `name` is `None`.
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub name: Option<String>,
    pub value: String,
}

fn entry(key: &str, name: Option<&str>, value: &str) -> Entry {
    Entry {
        key: format!(r"{CLASSES}\{key}"),
        name: name.map(str::to_owned),
        value: value.to_owned(),
    }
}

/// One class that opens its files with `exe`: a description, an icon and the open command.
fn class(prog: &str, description: &str, icon: &str, exe: &str) -> Vec<Entry> {
    vec![
        entry(prog, None, description),
        entry(&format!(r"{prog}\DefaultIcon"), None, icon),
        entry(
            &format!(r"{prog}\shell\open\command"),
            None,
            &format!("\"{exe}\" \"%1\""),
        ),
    ]
}

/// Everything registered, in the order it is written. `.lcad` gets LoriCAD as its
/// default program; `.dwg` and `.dxf` only list it under `OpenWithProgids`, so a
/// program the user already uses keeps them.
pub fn entries(exe: &str, lcad_icon: &str) -> Vec<Entry> {
    let program_icon = format!("\"{exe}\",0");
    let mut all = vec![
        entry(".lcad", None, DRAWING),
        entry(r".lcad\OpenWithProgids", Some(DRAWING), ""),
    ];
    all.extend(class(
        DRAWING,
        "LoriCAD drawing",
        &format!("\"{lcad_icon}\",0"),
        exe,
    ));
    for (extension, prog, description) in [
        ("dwg", "LoriCAD.DWG", "AutoCAD drawing (DWG)"),
        ("dxf", "LoriCAD.DXF", "Drawing Exchange Format (DXF)"),
    ] {
        all.push(entry(
            &format!(r".{extension}\OpenWithProgids"),
            Some(prog),
            "",
        ));
        all.extend(class(prog, description, &program_icon, exe));
    }
    all
}

fn icon_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(Path::new(&base).join("LoriCAD").join("lcad-icon.ico"))
}

/// A `.reg` file's text for these values: `reg import` writes them all in one process, so
/// the page is not held up by a dozen starts of `reg.exe`.
fn reg_text(entries: &[Entry]) -> String {
    let escape = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
    let mut keys: Vec<(&str, Vec<&Entry>)> = Vec::new();
    for item in entries {
        match keys.iter_mut().find(|(key, _)| *key == item.key) {
            Some((_, values)) => values.push(item),
            None => keys.push((&item.key, vec![item])),
        }
    }
    let mut text = String::from("Windows Registry Editor Version 5.00\r\n");
    for (key, values) in keys {
        let key = key.replacen("HKCU", "HKEY_CURRENT_USER", 1);
        text.push_str(&format!("\r\n[{key}]\r\n"));
        for item in values {
            let name = item
                .name
                .as_deref()
                .map_or("@".to_owned(), |name| format!("\"{}\"", escape(name)));
            text.push_str(&format!("{name}=\"{}\"\r\n", escape(&item.value)));
        }
    }
    text
}

/// Run `reg import` on a file of that text.
fn import(text: &str) -> Result<(), Failure> {
    let path = std::env::temp_dir().join(format!("loricad-file-types-{}.reg", std::process::id()));
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    std::fs::write(&path, bytes).map_err(Failure::new)?;
    let done = no_window(&mut Command::new("reg"))
        .arg("import")
        .arg(&path)
        .output();
    let _ = std::fs::remove_file(&path);
    match done {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => Err(Failure::new(String::from_utf8_lossy(&out.stderr).trim())),
        Err(e) => Err(Failure::new(e)),
    }
}

/// Write the entries for the running program.
pub fn register() -> Result<(), Failure> {
    let exe = std::env::current_exe().map_err(Failure::new)?;
    let exe = exe.to_string_lossy().into_owned();
    let icon = icon_path().ok_or_else(|| Failure::new("no per-user application data folder"))?;
    if let Some(dir) = icon.parent() {
        std::fs::create_dir_all(dir).map_err(Failure::new)?;
    }
    std::fs::write(&icon, ICON_BYTES).map_err(Failure::new)?;
    import(&reg_text(&entries(&exe, &icon.to_string_lossy())))?;
    // Best effort: have Explorer redraw the icons now rather than at its next start.
    let _ = no_window(&mut Command::new("ie4uinit.exe"))
        .arg("-show")
        .spawn();
    Ok(())
}

/// What `unregister` deletes: the classes, and the program's value under each extension's
/// `OpenWithProgids`. The `.lcad` key goes whole when its default is ours (nothing else
/// lives there); a `.lcad` that belongs to another program keeps its default.
fn removal_text(lcad_default_is_ours: bool) -> String {
    let mut text = String::from("Windows Registry Editor Version 5.00\r\n");
    let mut delete_key = |key: String| {
        text.push_str(&format!(
            "\r\n[-HKEY_CURRENT_USER\\Software\\Classes\\{key}]\r\n"
        ))
    };
    for prog in [DRAWING, "LoriCAD.DWG", "LoriCAD.DXF"] {
        delete_key(prog.to_owned());
    }
    if lcad_default_is_ours {
        delete_key(".lcad".to_owned());
    }
    for (extension, prog) in [
        ("dwg", "LoriCAD.DWG"),
        ("dxf", "LoriCAD.DXF"),
        ("lcad", DRAWING),
    ] {
        if extension == "lcad" && lcad_default_is_ours {
            continue;
        }
        text.push_str(&format!(
            "\r\n[HKEY_CURRENT_USER\\Software\\Classes\\.{extension}\\OpenWithProgids]\r\n\"{prog}\"=-\r\n"
        ));
    }
    text
}

/// Remove what `register` wrote (and what the installer wrote: they are the same keys).
pub fn unregister() -> Result<(), Failure> {
    let ours = no_window(&mut Command::new("reg"))
        .args(["query", &format!(r"{CLASSES}\.lcad"), "/ve"])
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains(DRAWING));
    import(&removal_text(ours))?;
    if let Some(icon) = icon_path() {
        let _ = std::fs::remove_file(icon);
    }
    let _ = no_window(&mut Command::new("ie4uinit.exe"))
        .arg("-show")
        .spawn();
    Ok(())
}

/// Whether the `.lcad` class opens files with this program.
pub fn is_registered() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe = exe.to_string_lossy().to_lowercase();
    no_window(&mut Command::new("reg"))
        .args([
            "query",
            &format!(r"{CLASSES}\{DRAWING}\shell\open\command"),
            "/ve",
        ])
        .output()
        .is_ok_and(|out| {
            String::from_utf8_lossy(&out.stdout)
                .to_lowercase()
                .contains(&exe)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(all: &'a [Entry], key: &str, name: Option<&str>) -> Option<&'a Entry> {
        let key = format!(r"{CLASSES}\{key}");
        all.iter()
            .find(|e| e.key == key && e.name.as_deref() == name)
    }

    #[test]
    fn lcad_is_the_default_but_dwg_and_dxf_are_only_choices() {
        let all = entries(r"C:\App\loricad.exe", r"C:\Data\lcad-icon.ico");
        assert_eq!(
            find(&all, ".lcad", None).map(|e| e.value.as_str()),
            Some(DRAWING)
        );
        // No entry sets the default of .dwg or .dxf: only OpenWithProgids values.
        for extension in [".dwg", ".dxf"] {
            assert!(find(&all, extension, None).is_none());
            assert!(find(
                &all,
                &format!(r"{extension}\OpenWithProgids"),
                Some(if extension == ".dwg" {
                    "LoriCAD.DWG"
                } else {
                    "LoriCAD.DXF"
                })
            )
            .is_some());
        }
    }

    #[test]
    fn the_reg_file_groups_values_by_key_and_escapes_them() {
        let text = reg_text(&entries(r"C:\A\l.exe", r"C:\A\i.ico"));
        assert!(text.starts_with("Windows Registry Editor Version 5.00\r\n"));
        assert!(text.contains(
            "\r\n[HKEY_CURRENT_USER\\Software\\Classes\\.lcad]\r\n@=\"LoriCAD.Drawing\"\r\n"
        ));
        assert!(text.contains(r#"@="\"C:\\A\\l.exe\" \"%1\"""#), "{text}");
        assert!(text.contains("\"LoriCAD.Drawing\"=\"\"\r\n"));
        // One header per key.
        assert_eq!(
            text.matches("[HKEY_CURRENT_USER\\Software\\Classes\\.dwg\\OpenWithProgids]")
                .count(),
            1
        );
    }

    #[test]
    fn removing_keeps_a_lcad_that_is_another_programs() {
        let ours = removal_text(true);
        assert!(ours.contains("[-HKEY_CURRENT_USER\\Software\\Classes\\.lcad]"));
        let theirs = removal_text(false);
        assert!(!theirs.contains("[-HKEY_CURRENT_USER\\Software\\Classes\\.lcad]"));
        assert!(theirs.contains("\"LoriCAD.Drawing\"=-"));
        assert!(theirs.contains("[-HKEY_CURRENT_USER\\Software\\Classes\\LoriCAD.DWG]"));
    }

    #[test]
    fn the_open_command_quotes_the_program_and_the_file() {
        let all = entries(r"C:\Program Files\LoriCAD\loricad.exe", r"C:\Data\i.ico");
        let command = find(&all, r"LoriCAD.Drawing\shell\open\command", None);
        assert_eq!(
            command.map(|e| e.value.as_str()),
            Some(r#""C:\Program Files\LoriCAD\loricad.exe" "%1""#)
        );
        let icon = find(&all, r"LoriCAD.Drawing\DefaultIcon", None);
        assert_eq!(icon.map(|e| e.value.as_str()), Some(r#""C:\Data\i.ico",0"#));
    }
}
