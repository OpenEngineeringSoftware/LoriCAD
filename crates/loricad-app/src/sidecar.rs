//! The lock file beside an open drawing, `.name.loricad-lock`.
//!
//! Its presence is the lock: it is made with exclusive-create, which is
//! atomic on local disks and on NFS and SMB shares, where `flock`-style
//! locks may be ignored or not seen by other machines. It says who holds the
//! drawing. The holder also keeps a shared OS lock on it, so another process
//! on the same machine can tell a live holder from one that crashed. A lock
//! from another machine is never broken: it is reported as busy.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Who holds a drawing, as written in its lock file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Holder {
    pub user: String,
    pub host: String,
    pub pid: u32,
    /// Seconds since 1970 when the drawing was opened.
    pub since: u64,
}

impl Holder {
    fn this_process() -> Self {
        Self {
            user: env_first(&["USERNAME", "USER"]).unwrap_or_default(),
            host: host_name(),
            pid: std::process::id(),
            since: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
        }
    }

    /// "ann on PC-1", for a question to the user; empty parts are left out.
    pub(crate) fn describe(&self) -> String {
        match (self.user.is_empty(), self.host.is_empty()) {
            (false, false) => format!("{} on {}", self.user, self.host),
            (false, true) => self.user.clone(),
            _ => self.host.clone(),
        }
    }

    fn render(&self) -> String {
        format!(
            "loricad-lock 1\nuser={}\nhost={}\npid={}\nsince={}\n",
            self.user, self.host, self.pid, self.since
        )
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()? != "loricad-lock 1" {
            return None;
        }
        let (mut user, mut host, mut pid, mut since) = (None, None, None, None);
        for line in lines {
            match line.split_once('=')? {
                ("user", v) => user = Some(v.to_owned()),
                ("host", v) => host = Some(v.to_owned()),
                ("pid", v) => pid = v.parse().ok(),
                ("since", v) => since = v.parse().ok(),
                _ => {}
            }
        }
        Some(Self {
            user: user?,
            host: host?,
            pid: pid?,
            since: since?,
        })
    }
}

pub(crate) enum Claim {
    /// This process holds the drawing; the file goes when this is dropped.
    Held(Sidecar),
    /// Somebody else holds it. Their details, when the file could be read.
    Busy(Option<Holder>),
    /// No lock file can be made here (a folder that cannot be written, or a
    /// file system without them): the caller relies on the OS lock alone.
    Unavailable,
}

pub(crate) struct Sidecar {
    path: PathBuf,
    file: Option<File>,
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        // Close first: Windows will not delete a file that is open.
        drop(self.file.take());
        let _ = fs::remove_file(&self.path);
    }
}

pub(crate) fn path_for(drawing: &Path) -> PathBuf {
    let mut name = OsString::from(".");
    name.push(drawing.file_name().unwrap_or_default());
    name.push(".loricad-lock");
    drawing.with_file_name(name)
}

/// Take the lock for `drawing`, breaking one its machine's own crashed
/// process left behind.
pub(crate) fn claim(drawing: &Path) -> Claim {
    claim_as(drawing, &Holder::this_process())
}

fn claim_as(drawing: &Path, me: &Holder) -> Claim {
    let path = path_for(drawing);
    for _ in 0..2 {
        match create(&path, me) {
            Ok(file) => {
                return Claim::Held(Sidecar {
                    path,
                    file: Some(file),
                })
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let holder = read_holder(&path);
                let ours_to_break = holder.as_ref().is_some_and(|h| h.host == me.host);
                if ours_to_break && no_live_holder(&path) {
                    let _ = fs::remove_file(&path);
                    continue;
                }
                return Claim::Busy(holder);
            }
            Err(_) => return Claim::Unavailable,
        }
    }
    Claim::Busy(read_holder(&path))
}

fn create(path: &Path, me: &Holder) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(windows)]
    options.attributes(0x2).share_mode(0x1 | 0x2); // hidden; no deletion while held
    let mut file = options.open(path)?;
    if let Err(error) = file.write_all(me.render().as_bytes()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error);
    }
    // Written first: a shared lock stops writes on Windows. Where locks are
    // not supported the file's presence still holds the drawing.
    let _ = file.try_lock_shared();
    Ok(file)
}

/// Who the lock file beside `drawing` says holds it, if there is one.
pub(crate) fn holder_of(drawing: &Path) -> Option<Holder> {
    let drawing = fs::canonicalize(drawing).unwrap_or_else(|_| drawing.to_owned());
    read_holder(&path_for(&drawing))
}

fn read_holder(path: &Path) -> Option<Holder> {
    let mut text = String::new();
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    options.share_mode(0x1 | 0x2);
    options.open(path).ok()?.read_to_string(&mut text).ok()?;
    Holder::parse(&text)
}

/// True only when the OS says nobody holds the file: a process that dies
/// releases its lock. A refusal to lock at all is not proof of a dead holder.
fn no_live_holder(path: &Path) -> bool {
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    #[cfg(windows)]
    options.share_mode(0x1 | 0x2);
    options.open(path).is_ok_and(|file| file.try_lock().is_ok())
}

fn env_first(names: &[&str]) -> Option<String> {
    names
        .iter()
        .find_map(|n| std::env::var(n).ok().filter(|v| !v.is_empty()))
}

fn host_name() -> String {
    env_first(&["COMPUTERNAME", "HOSTNAME"])
        .or_else(|| {
            fs::read_to_string("/proc/sys/kernel/hostname")
                .or_else(|_| fs::read_to_string("/etc/hostname"))
                .ok()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me(host: &str) -> Holder {
        Holder {
            user: "ann".into(),
            host: host.into(),
            pid: 4242,
            since: 1,
        }
    }

    fn drawing(dir: &tempfile::TempDir) -> PathBuf {
        dir.path().join("plan.lcad")
    }

    #[test]
    fn a_second_claim_is_busy_and_names_the_holder() {
        let dir = tempfile::tempdir().unwrap();
        let first = claim_as(&drawing(&dir), &me("pc-1"));
        assert!(matches!(first, Claim::Held(_)));
        match claim_as(&drawing(&dir), &me("pc-1")) {
            Claim::Busy(Some(holder)) => assert_eq!(holder, me("pc-1")),
            _ => panic!("expected busy with the holder's details"),
        }
    }

    #[test]
    fn dropping_the_claim_removes_the_file_and_frees_the_drawing() {
        let dir = tempfile::tempdir().unwrap();
        let held = claim_as(&drawing(&dir), &me("pc-1"));
        assert!(path_for(&drawing(&dir)).exists());
        drop(held);
        assert!(!path_for(&drawing(&dir)).exists());
        assert!(matches!(
            claim_as(&drawing(&dir), &me("pc-1")),
            Claim::Held(_)
        ));
    }

    #[test]
    fn a_crashed_holder_on_this_machine_is_taken_over() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(path_for(&drawing(&dir)), me("pc-1").render()).unwrap();
        assert!(matches!(
            claim_as(&drawing(&dir), &me("pc-1")),
            Claim::Held(_)
        ));
    }

    #[test]
    fn a_lock_from_another_machine_is_never_broken() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(path_for(&drawing(&dir)), me("pc-2").render()).unwrap();
        match claim_as(&drawing(&dir), &me("pc-1")) {
            Claim::Busy(Some(holder)) => assert_eq!(holder.host, "pc-2"),
            _ => panic!("another machine's lock must stay"),
        }
    }

    #[test]
    fn an_unreadable_lock_file_is_busy_not_stale() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(path_for(&drawing(&dir)), "garbage").unwrap();
        assert!(matches!(
            claim_as(&drawing(&dir), &me("pc-1")),
            Claim::Busy(None)
        ));
    }

    #[test]
    fn a_folder_that_cannot_hold_a_lock_file_is_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("gone").join("plan.lcad");
        assert!(matches!(
            claim_as(&missing, &me("pc-1")),
            Claim::Unavailable
        ));
    }

    #[test]
    fn the_holder_of_a_drawing_is_read_from_its_lock_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(drawing(&dir), "x").unwrap();
        assert_eq!(holder_of(&drawing(&dir)), None);
        let _held = claim_as(&drawing(&dir), &me("pc-1"));
        assert_eq!(holder_of(&drawing(&dir)), Some(me("pc-1")));
    }

    #[test]
    fn a_holder_is_described_without_empty_parts() {
        assert_eq!(me("pc-1").describe(), "ann on pc-1");
        let mut nameless = me("pc-1");
        nameless.user.clear();
        assert_eq!(nameless.describe(), "pc-1");
    }

    #[test]
    fn a_holder_round_trips_and_a_bad_file_does_not_parse() {
        assert_eq!(Holder::parse(&me("pc-1").render()), Some(me("pc-1")));
        assert_eq!(Holder::parse("loricad-lock 1\nuser=a\n"), None);
        assert_eq!(Holder::parse("something else"), None);
    }
}
