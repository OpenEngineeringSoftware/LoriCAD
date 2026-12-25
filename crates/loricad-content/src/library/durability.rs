//! How safely the library's SQLite file is written.

use rusqlite::Connection;

/// Whether each commit waits until the disk has it (`PRAGMA synchronous`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Durability {
    /// The user's library: a change that was made survives a power cut.
    Synced,
    /// Only for tests: see [`super::Library::open_unsynced`].
    Unsynced,
}

/// Sets up a connection the library writes through.
pub(super) fn pragmas(conn: &Connection, durability: Durability) -> rusqlite::Result<()> {
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    let synchronous = match durability {
        Durability::Synced => "FULL",
        Durability::Unsynced => "OFF",
    };
    conn.pragma_update(None, "synchronous", synchronous)?;
    conn.pragma_update(None, "journal_mode", "DELETE")?;
    Ok(())
}
