//! A plugin's own Python environment, made when it lists packages it needs.
//! The shipped Python is never installed into: each such plugin gets a venv
//! under the profile, filled by pip the first time it is switched on (this
//! needs the network, unless the plugin brings a `wheels/` folder, in which
//! case it installs from that alone). The venv is made again if the packages
//! or the Python it was made from change.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Packages one plugin may ask for, and the longest requirement.
pub const DEPENDENCIES_MAX: usize = 20;
const REQUIREMENT_MAX: usize = 100;
/// How long making the venv, or pip, may take.
const STEP_LIMIT: Duration = Duration::from_secs(900);
/// The file in the venv that says what it was made for.
const STAMP: &str = "loricad-venv.txt";
/// How many of pip's last lines are shown when it fails.
const TAIL: usize = 3;

/// Why an environment could not be made, as a sentence for the page.
#[derive(Debug)]
pub struct Failed(pub String);

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Whether `text` is a plain pip requirement: a name, extras and version
/// limits such as `shapely[vectorized]>=2,<3`. Web addresses, paths, options
/// and markers are refused, so a manifest cannot make pip fetch from or
/// write to a place the user did not see.
pub fn requirement_ok(text: &str) -> bool {
    let text = text.trim();
    let first = text.chars().next();
    !text.is_empty()
        && text.chars().count() <= REQUIREMENT_MAX
        && first.is_some_and(|c| c.is_ascii_alphanumeric())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " ._-[],<>=!~*".contains(c))
}

/// The venv's Python.
pub fn python_in(venv: &Path) -> PathBuf {
    if cfg!(windows) {
        venv.join("Scripts/python.exe")
    } else {
        venv.join("bin/python3")
    }
}

/// What a venv is made for: the Python it came from and the packages.
fn stamp(base: &Path, deps: &[String]) -> String {
    format!("{}\n{}\n", base.display(), deps.join("\n"))
}

/// The Python to run a plugin with: `base` itself when it needs no packages,
/// else its venv under `root`, made or repaired here. Slow the first time, so
/// the caller runs it off the UI thread.
pub fn prepare(
    root: &Path,
    id: &str,
    base: &Path,
    plugin_dir: &Path,
    deps: &[String],
) -> Result<PathBuf, Failed> {
    if deps.is_empty() {
        return Ok(base.to_path_buf());
    }
    let venv = root.join(id);
    let wanted = stamp(base, deps);
    let python = python_in(&venv);
    if python.is_file() && std::fs::read_to_string(venv.join(STAMP)).is_ok_and(|s| s == wanted) {
        return Ok(python);
    }
    let _ = std::fs::remove_dir_all(&venv);
    std::fs::create_dir_all(root)
        .map_err(|e| Failed(format!("The packages' folder cannot be made: {e}")))?;
    let mut make = Command::new(base);
    make.arg("-m").arg("venv").arg(&venv);
    run(make, "Its Python environment could not be made")?;
    let mut install = Command::new(&python);
    install
        .args([
            "-m",
            "pip",
            "install",
            "--disable-pip-version-check",
            "--no-input",
        ])
        .env("PIP_NO_COLOR", "1");
    let wheels = plugin_dir.join("wheels");
    if has_wheels(&wheels) {
        install.arg("--no-index").arg("--find-links").arg(&wheels);
    }
    install.args(deps);
    if let Err(why) = run(install, "Its Python packages could not be installed") {
        let _ = std::fs::remove_dir_all(&venv);
        return Err(why);
    }
    std::fs::write(venv.join(STAMP), wanted)
        .map_err(|e| Failed(format!("The environment could not be recorded: {e}")))?;
    Ok(python)
}

/// Delete a plugin's venv (when the plugin is removed). Best effort.
pub fn forget(root: &Path, id: &str) {
    let _ = std::fs::remove_dir_all(root.join(id));
}

fn has_wheels(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| e.path().extension().is_some_and(|x| x == "whl"))
    })
}

/// Run `command` to its end within the limit; its last lines explain a failure.
fn run(mut command: Command, what: &str) -> Result<(), Failed> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    crate::no_console::no_window(&mut command);
    let mut child = command
        .spawn()
        .map_err(|e| Failed(format!("{what}: {e}")))?;
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let text = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(e) = err.as_mut() {
            let _ = e.read_to_string(&mut text);
        }
        if let Some(o) = out.as_mut() {
            let _ = o.read_to_string(&mut text);
        }
        text
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > STEP_LIMIT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Failed(format!("{what}: it took too long.")));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(Failed(format!("{what}: {e}"))),
        }
    };
    if status.success() {
        return Ok(());
    }
    let text = text.join().unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(TAIL)..].join(" | ");
    Err(Failed(format!("{what}. {tail}")))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn plain_requirements_pass_and_addresses_options_and_paths_do_not() {
        for good in [
            "shapely",
            "shapely>=2",
            "numpy[extra]>=1.2,<3",
            "a_b-c.d == 1.*",
        ] {
            assert!(requirement_ok(good), "{good}");
        }
        for bad in [
            "",
            "-r other.txt",
            "--index-url=http://evil",
            "pkg @ https://x/y.whl",
            "https://x/y.whl",
            "../local",
            "C:\\\\pkg",
            "pkg; python_version<'3'",
            &"a".repeat(101),
        ] {
            assert!(!requirement_ok(bad), "{bad}");
        }
    }

    #[test]
    fn no_packages_means_the_shipped_python_is_used_as_it_is() {
        let base = Path::new("/the/python");
        let got = prepare(Path::new("/nowhere"), "p", base, Path::new("/p"), &[]).unwrap();
        assert_eq!(got, base);
    }

    /// A wheel with one module, written by hand so the test needs no network.
    pub(in crate::plugins) fn write_wheel(dir: &Path) {
        use std::io::Write;
        std::fs::create_dir_all(dir).unwrap();
        let file = std::fs::File::create(dir.join("lcdemo-1.0-py3-none-any.whl")).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, body) in [
            (
                "lcdemo.py",
                "VALUE = 42
",
            ),
            (
                "lcdemo-1.0.dist-info/METADATA",
                "Metadata-Version: 2.1
Name: lcdemo
Version: 1.0
",
            ),
            (
                "lcdemo-1.0.dist-info/WHEEL",
                "Wheel-Version: 1.0
Generator: test
Root-Is-Purelib: true
Tag: py3-none-any
",
            ),
            ("lcdemo-1.0.dist-info/RECORD", ""),
        ] {
            zip.start_file(name, options).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn a_venv_is_made_from_the_plugins_wheels_and_kept_until_something_changes() {
        let base =
            super::super::launch::python(None, std::env::var_os("LORICAD_PYTHON").as_deref());
        let has_venv = Command::new(&base)
            .args(["-c", "import venv, ensurepip"])
            .output()
            .is_ok_and(|o| o.status.success());
        if !has_venv {
            return;
        }
        let root = std::env::temp_dir().join(format!("lcad-venv-{}", std::process::id()));
        let plugin = root.join("plugin");
        write_wheel(&plugin.join("wheels"));
        let deps = vec!["lcdemo==1.0".to_string()];
        let python = prepare(&root.join("venvs"), "demo", &base, &plugin, &deps).unwrap();
        let said = Command::new(&python)
            .args(["-c", "import lcdemo; print(lcdemo.VALUE)"])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&said.stdout).trim(), "42");
        // Unchanged: reused, not made again.
        let marker = root.join("venvs/demo/marker");
        std::fs::write(&marker, "").unwrap();
        prepare(&root.join("venvs"), "demo", &base, &plugin, &deps).unwrap();
        assert!(marker.exists());
        // A package nobody has is explained, and leaves no half-made venv.
        let bad = vec!["lcmissing==9".to_string()];
        let why = prepare(&root.join("venvs"), "other", &base, &plugin, &bad).unwrap_err();
        assert!(
            why.0
                .starts_with("Its Python packages could not be installed"),
            "{why}"
        );
        assert!(!root.join("venvs/other").exists());
        // Changed packages make it again.
        let changed = vec!["lcdemo==1.0".to_string(), "lcdemo>=0.5".to_string()];
        prepare(&root.join("venvs"), "demo", &base, &plugin, &changed).unwrap();
        assert!(!marker.exists());
        forget(&root.join("venvs"), "demo");
        assert!(!root.join("venvs/demo").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
