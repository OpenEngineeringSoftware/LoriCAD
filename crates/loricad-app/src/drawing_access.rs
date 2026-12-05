//! A drawing's write reservation follows its tab, even when an atomic save
//! replaces the file. The lock file beside it (`sidecar.rs`) works on network
//! shares; the handle on the drawing adds an OS lock, which on Windows also
//! denies writes by other programs. The OS releases handles when the process
//! exits, and a lock file a crash leaves is broken by the next opener on the
//! same machine.

use std::fs::{self, File, OpenOptions};
use std::io;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use loricad_core::Document;
use loricad_files::FileError;
use rust_i18n::t;

use crate::sidecar::{self, Claim, Holder, Sidecar};
use crate::state::{AppState, Doc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenMode {
    Ask,
    ReadOnly,
    Unattended,
}

pub(crate) enum Access {
    Writable(Arc<DrawingLock>),
    ReadOnly(PathBuf),
}

impl Access {
    /// A readable drawing whose write reservation is unavailable needs a
    /// decision from the person opening it. A failed read is an open error.
    pub(crate) fn request(path: &Path, mode: OpenMode) -> io::Result<Option<Self>> {
        if mode == OpenMode::ReadOnly {
            return Ok(Some(Self::ReadOnly(path.to_owned())));
        }
        if !path.metadata()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a drawing file",
            ));
        }
        match DrawingLock::acquire(path) {
            Ok(lock) => Ok(Some(Self::Writable(lock))),
            Err(_) if mode == OpenMode::Ask => {
                File::open(path)?;
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    pub(crate) fn path(&self) -> &Path {
        match self {
            Self::Writable(lock) => &lock.path,
            Self::ReadOnly(path) => path,
        }
    }

    pub(crate) fn is_read_only(&self) -> bool {
        matches!(self, Self::ReadOnly(_))
    }
}

pub(crate) struct DrawingLock {
    path: PathBuf,
    // Held for the life of the tab, and across the atomic saves. It goes when
    // the lock is dropped, so a closed tab leaves no file behind.
    _sidecar: Option<Sidecar>,
    drawing: Mutex<Option<File>>,
}

impl DrawingLock {
    pub(crate) fn acquire(path: &Path) -> io::Result<Arc<Self>> {
        let path = target_path(path)?;
        let sidecar = match sidecar::claim(&path) {
            Claim::Held(sidecar) => Some(sidecar),
            Claim::Unavailable => None,
            Claim::Busy(holder) => {
                return Err(io::Error::new(io::ErrorKind::WouldBlock, busy_text(holder)));
            }
        };
        let drawing = existing_handle(&path)?;
        Ok(Arc::new(Self {
            path,
            _sidecar: sidecar,
            drawing: Mutex::new(drawing),
        }))
    }

    pub(crate) fn with_replacement<T>(
        &self,
        write: impl FnOnce(&Path) -> io::Result<T>,
    ) -> io::Result<T> {
        let mut drawing = self
            .drawing
            .lock()
            .map_err(|_| io::Error::other("drawing lock is unavailable"))?;
        if drawing.is_none() {
            *drawing = existing_handle(&self.path)?;
        }
        // Windows cannot replace an open destination with the standard
        // atomic rename. Keep the path reservation throughout the replacement.
        drop(drawing.take());
        let result = write(&self.path);
        *drawing = existing_handle(&self.path).ok().flatten();
        result
    }

    fn save(&self, document: &Document, cancelled: &AtomicBool) -> Result<Vec<String>, FileError> {
        loricad_files::save_with_replace(&self.path, document, cancelled, |temporary, _| {
            self.with_replacement(|path| {
                if cancelled.load(Ordering::Relaxed) {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                fs::rename(temporary, path)
            })
        })
    }
}

fn target_path(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let name = path.file_name().ok_or(error)?;
            let parent = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            Ok(parent.canonicalize()?.join(name))
        }
        Err(error) => Err(error),
    }
}

fn busy_text(holder: Option<Holder>) -> String {
    match holder {
        Some(h) => format!("in use by {} on {}", h.user, h.host),
        None => "in use".to_owned(),
    }
}

fn existing_handle(path: &Path) -> io::Result<Option<File>> {
    match claim_file(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(windows)]
fn claim_file(path: &Path) -> io::Result<File> {
    const FILE_SHARE_READ: u32 = 0x1;
    // Verify write access, then keep a read handle that still denies new
    // writes and deletion. A read-only opener can share just read access.
    OpenOptions::new()
        .write(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)?;
    let reader = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)?;
    match reader.try_lock_shared().map_err(io::Error::from) {
        Err(error) if error.kind() != io::ErrorKind::Unsupported => Err(error),
        _ => Ok(reader),
    }
}

#[cfg(not(windows))]
fn claim_file(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    // A file system that has no locks (some network shares) leaves the lock
    // file to hold the drawing.
    match file.try_lock().map_err(io::Error::from) {
        Err(error) if error.kind() != io::ErrorKind::Unsupported => Err(error),
        _ => Ok(file),
    }
}

impl Doc {
    /// The name, unsaved marker, write access and block in the editor.
    pub fn tab_title(&self) -> String {
        let star = if self.is_modified() { "*" } else { "" };
        let mut title = format!("{}{star}", self.title);
        if self.is_read_only() {
            title.push_str(&format!(" [{}]", t!("Read Only")));
        }
        if let Some(edit) = &self.block_edit {
            title.push_str(&format!(
                " - {}",
                t!("Block Editor: %{name}", name = edit.name)
            ));
        }
        title
    }

    pub(crate) fn source_path(&self) -> Option<&Path> {
        self.path
            .as_deref()
            .or_else(|| self.file_access.as_ref().map(Access::path))
    }

    pub(crate) fn is_read_only(&self) -> bool {
        self.file_access
            .as_ref()
            .is_some_and(crate::drawing_access::Access::is_read_only)
    }

    pub(crate) fn lock_for_save(&self, path: &Path) -> io::Result<Option<Arc<DrawingLock>>> {
        match self
            .file_access
            .as_ref()
            .filter(|access| crate::files::same_file(access.path(), path))
        {
            Some(Access::Writable(lock)) => Ok(Some(Arc::clone(lock))),
            Some(Access::ReadOnly(_)) => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                t!("This drawing was opened read-only. Save it under a different name.")
                    .into_owned(),
            )),
            None => Ok(None),
        }
    }
}

impl Doc {
    /// Show a drawing just loaded: the extents, with the Model tab turned as
    /// it was left (zero when the file says nothing).
    pub(crate) fn show_as_saved(&mut self) {
        match self.session.document().model_twist() {
            0.0 => self.view.request_zoom_extents(),
            twist => self.view.request_plan(twist),
        }
    }
}

impl AppState {
    pub(crate) fn report_read_only(&mut self, name: &str) {
        self.tell(loricad_commands::Wording::new(
            loricad_ui::key!("Opened %{name} read-only."),
            &[("name", name)],
        ));
    }
}

pub(crate) fn save(
    existing: Result<Option<Arc<DrawingLock>>, io::Error>,
    path: &Path,
    document: &Document,
    cancelled: &AtomicBool,
) -> Result<(Vec<String>, Arc<DrawingLock>), FileError> {
    let lock = match existing? {
        Some(lock) => lock,
        None => DrawingLock::acquire(path)?,
    };
    let notes = lock.save(document, cancelled)?;
    Ok((notes, lock))
}
