//! AutoCAD's Windows clipboard points to a temporary DWG rather than
//! containing the drawing. Use the DWG writer in the installed Core Console.

use std::fs::{self, File};
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use loricad_core::{Document, Point};
use loricad_files::{DxfFormat, FileFormat};
use tempfile::{Builder, TempDir};

pub(super) const CLIP_FORMAT: &str = "AutoCAD.r22";
const MAX_PATH_WORDS: usize = 260;
const RECORD_BYTES: usize = 1120;
const VERSION_OFFSET: usize = 1040;
const BASE_OFFSET: usize = 1056;
const DWG: &str = "selection.DWG";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CONVERSION_TIMEOUT: Duration = Duration::from_secs(20);
const RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);

pub(super) struct Prepared {
    temp: TempDir,
    pub data: [u8; RECORD_BYTES],
}

impl Prepared {
    /// The system clipboard retains the path after LoriCAD closes.
    pub fn keep(self) {
        let _ = self.temp.keep();
    }
}

pub(super) fn prepare(document: &Document, base: Point) -> Result<Option<Prepared>, String> {
    let Some(console) = installed_console() else {
        return Ok(None);
    };
    if !base.x.is_finite() || !base.y.is_finite() {
        return Err("the copy base point is invalid".to_owned());
    }
    let root = std::env::temp_dir().join("loricad-acad-clipboard");
    fs::create_dir_all(&root).map_err(|error| error.to_string())?;
    prune_expired(&root);
    let temp = Builder::new()
        .prefix("copy-")
        .tempdir_in(root)
        .map_err(|error| error.to_string())?;
    let dwg = temp.path().join(DWG);
    let data = packet(&dwg, base)
        .ok_or_else(|| "the temporary DWG path is too long for AutoCAD".to_owned())?;

    let dxf = DxfFormat
        .write(document)
        .map_err(|error| error.to_string())?;
    let source = temp.path().join("selection.dxf");
    let script = temp.path().join("convert.scr");
    fs::write(&source, &dxf.bytes).map_err(|error| error.to_string())?;
    // DWGPREFIX comes from the DXF opened by this process. Keeping the
    // command file ASCII also works under a Unicode Windows user profile.
    let lisp = format!(
        "(progn (setvar \"INSBASE\" (list {:.17e} {:.17e} 0.0)) (command \"_.SAVEAS\" \"_2018\" (strcat (getvar \"DWGPREFIX\") \"{DWG}\")))\r\n",
        base.x, base.y
    );
    fs::write(&script, lisp).map_err(|error| error.to_string())?;
    convert(console, temp.path(), &source, &script).map_err(|error| error.to_string())?;
    let mut signature = [0; 6];
    File::open(&dwg)
        .and_then(|mut file| file.read_exact(&mut signature))
        .map_err(|_| "AutoCAD Core Console did not produce the temporary drawing".to_owned())?;
    if &signature != b"AC1032" {
        return Err("AutoCAD Core Console produced an unexpected DWG version".to_owned());
    }
    let _ = fs::remove_file(source);
    let _ = fs::remove_file(script);
    Ok(Some(Prepared { temp, data }))
}

/// Layout observed from COPYCLIP/COPYBASE in AutoCAD 2022. The optional
/// source path and the originating application's handles are unused for paste.
fn packet(path: &Path, base: Point) -> Option<[u8; RECORD_BYTES]> {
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

fn installed_console() -> Option<&'static Path> {
    static CONSOLE: OnceLock<Option<PathBuf>> = OnceLock::new();
    CONSOLE
        .get_or_init(|| {
            ["ProgramW6432", "ProgramFiles"]
                .into_iter()
                .filter_map(std::env::var_os)
                .filter_map(|root| fs::read_dir(PathBuf::from(root).join("Autodesk")).ok())
                .flatten()
                .filter_map(Result::ok)
                .filter(|entry| entry.file_name().to_string_lossy().starts_with("AutoCAD "))
                .map(|entry| entry.path().join("accoreconsole.exe"))
                .filter(|path| path.is_file())
                .max()
        })
        .as_deref()
}

fn convert(console: &Path, working: &Path, source: &Path, script: &Path) -> std::io::Result<()> {
    let mut process = Command::new(console)
        .current_dir(working)
        .arg("/i")
        .arg(source)
        .arg("/s")
        .arg(script)
        .args(["/l", "en-US"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = process.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(std::io::Error::other(format!(
                    "AutoCAD Core Console exited with {status}"
                )))
            };
        }
        if start.elapsed() >= CONVERSION_TIMEOUT {
            let _ = process.kill();
            let _ = process.wait();
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "AutoCAD Core Console timed out",
            ));
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn prune_expired(root: &Path) {
    static PRUNED: std::sync::Once = std::sync::Once::new();
    PRUNED.call_once(|| {
        let Ok(entries) = fs::read_dir(root) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            if !entry.file_name().to_string_lossy().starts_with("copy-")
                || !entry
                    .file_type()
                    .is_ok_and(|kind| kind.is_dir() && !kind.is_symlink())
            {
                continue;
            }
            let dwg = entry.path().join(DWG);
            let old = fs::symlink_metadata(&dwg)
                .ok()
                .filter(|meta| meta.is_file())
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.elapsed().ok())
                .is_some_and(|age| age > RETENTION);
            if old {
                let _ = fs::remove_file(dwg);
                let _ = fs::remove_dir(entry.path());
            }
        }
    });
}
