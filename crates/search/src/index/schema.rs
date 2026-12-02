//! The index's tables, made when it is new and upgraded when an older DDM made it.

use super::*;

/// The schema this DDM writes; an index of a later one is read as far as it can be.
pub const VERSION: i64 = 1;

pub fn prepare(c: &Connection) -> rusqlite::Result<()> {
    // Freed pages go back to the disk (the size limit deletes torrents), only set while the
    // database is empty.
    c.pragma_update(None, "auto_vacuum", "INCREMENTAL")?;
    c.pragma_update(None, "journal_mode", "WAL")?;
    // WAL with NORMAL: a power cut can lose the last transactions, never corrupt the file.
    c.pragma_update(None, "synchronous", "NORMAL")?;
    c.pragma_update(None, "foreign_keys", false)?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS torrents(
             id INTEGER PRIMARY KEY,
             hash BLOB NOT NULL UNIQUE,
             name TEXT NOT NULL,
             size INTEGER NOT NULL,
             files INTEGER NOT NULL,
             kind INTEGER NOT NULL,
             adult INTEGER NOT NULL,
             verified INTEGER NOT NULL,
             added INTEGER NOT NULL,
             seen INTEGER NOT NULL,
             times_seen INTEGER NOT NULL DEFAULT 1,
             seeds INTEGER,
             leechers INTEGER,
             checked INTEGER
         );
         CREATE INDEX IF NOT EXISTS torrents_seen ON torrents(seen);
         CREATE TABLE IF NOT EXISTS files(
             torrent INTEGER NOT NULL,
             n INTEGER NOT NULL,
             path TEXT NOT NULL,
             size INTEGER NOT NULL,
             PRIMARY KEY(torrent, n)
         ) WITHOUT ROWID;
         CREATE VIRTUAL TABLE IF NOT EXISTS words USING fts5(
             name, paths, tokenize = 'unicode61 remove_diacritics 2'
         );",
    )?;
    c.execute(
        "INSERT OR IGNORE INTO meta(key, value) VALUES('schema', ?1)",
        params![VERSION],
    )?;
    Ok(())
}

/// The database's pages (an index in memory has no file).
pub fn pages_bytes(c: &Connection) -> u64 {
    let get = |p: &str| {
        c.query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as u64
    };
    get("page_count") * get("page_size")
}
