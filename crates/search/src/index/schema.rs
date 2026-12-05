//! The index's tables, made when it is new and upgraded when an older DDM made it.
//!
//! Small per torrent, so millions fit in little room (measured: `bench`):
//!
//! * `torrent`: one row each. Its name; the names of its first files only (what a search needs:
//!   a torrent is found by a file in it, and the details show them while the whole list comes
//!   from its peers) and their sizes packed as varints; its size, file count, kind and flags in
//!   integers; the hash's first eight bytes (`hkey`, indexed: the full hash isn't, it would
//!   double the index's bytes per torrent); when it was found, last seen, how often seen, its
//!   swarm.
//! * `torrent_words`: FTS5 over the name and the files' names with an external content table
//!   (the text is kept once, in `torrent`), no positions or column sizes kept (`detail=none`,
//!   `columnsize=0`: phrases are checked on the candidates, the ranking is DDM's own), and
//!   prefixes of three to six letters indexed (a word being typed is found at once, even one
//!   that starts a third of all names).
//! * `torrent_seen`: the most seen torrents first, for the searches of very common words.

use super::*;

/// The schema this DDM writes; an index of a later one is read as far as it can be.
pub const VERSION: i64 = 2;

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
         CREATE TABLE IF NOT EXISTS torrent(
             id INTEGER PRIMARY KEY,
             hkey INTEGER NOT NULL,
             hash BLOB NOT NULL,
             name TEXT NOT NULL,
             paths TEXT NOT NULL,
             sizes BLOB,
             size INTEGER NOT NULL,
             files INTEGER NOT NULL,
             flags INTEGER NOT NULL,
             added INTEGER NOT NULL,
             seen INTEGER NOT NULL,
             times_seen INTEGER NOT NULL DEFAULT 1,
             seeds INTEGER,
             leechers INTEGER,
             checked INTEGER
         );
         CREATE INDEX IF NOT EXISTS torrent_hkey ON torrent(hkey);
         CREATE INDEX IF NOT EXISTS torrent_seen ON torrent(times_seen);
         CREATE VIRTUAL TABLE IF NOT EXISTS torrent_words USING fts5(
             name, paths,
             content = 'torrent', content_rowid = 'id',
             detail = none, columnsize = 0, prefix = '3 4 5 6',
             tokenize = 'unicode61 remove_diacritics 2'
         );
         CREATE TRIGGER IF NOT EXISTS torrent_in AFTER INSERT ON torrent BEGIN
             INSERT INTO torrent_words(rowid, name, paths) VALUES (new.id, new.name, new.paths);
         END;
         CREATE TRIGGER IF NOT EXISTS torrent_out AFTER DELETE ON torrent BEGIN
             INSERT INTO torrent_words(torrent_words, rowid, name, paths)
                 VALUES ('delete', old.id, old.name, old.paths);
         END;
         CREATE TRIGGER IF NOT EXISTS torrent_text AFTER UPDATE OF name, paths ON torrent BEGIN
             INSERT INTO torrent_words(torrent_words, rowid, name, paths)
                 VALUES ('delete', old.id, old.name, old.paths);
             INSERT INTO torrent_words(rowid, name, paths) VALUES (new.id, new.name, new.paths);
         END;",
    )?;
    let version: i64 = c
        .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
            r.get(0)
        })
        .optional()?
        .unwrap_or(VERSION);
    if version < 2 || old_tables(c)? {
        upgrade_v1(c)?;
    }
    c.execute(
        "INSERT OR REPLACE INTO meta(key, value) VALUES('schema', ?1)",
        params![VERSION.max(version)],
    )?;
    Ok(())
}

/// Whether the first schema's tables are there (an index of DDM 2.2 or earlier).
fn old_tables(c: &Connection) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'torrents'",
        [],
        |_| Ok(()),
    )
    .optional()
    .map(|r| r.is_some())
}

/// The first schema's torrents into this one (each with its first files), then its tables
/// dropped and their room given back.
fn upgrade_v1(c: &Connection) -> rusqlite::Result<()> {
    if !old_tables(c)? {
        return Ok(());
    }
    let has_files = c
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'files'",
            [],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    tracing::info!("search: the index is upgraded to its smaller form");
    c.execute_batch("BEGIN")?;
    let moved = (|| -> rusqlite::Result<u64> {
        let mut rows = c.prepare(
            "SELECT id, hash, name, size, files, kind, adult, verified, added, seen, times_seen,
                 seeds, leechers, checked FROM torrents",
        )?;
        let mut files = if has_files {
            Some(c.prepare(&format!(
                "SELECT path, size FROM files WHERE torrent = ?1 ORDER BY n LIMIT {}",
                write::FILES_KEPT
            ))?)
        } else {
            None
        };
        let mut n = 0u64;
        let mut it = rows.query([])?;
        while let Some(r) = it.next()? {
            let old_id: i64 = r.get(0)?;
            let hash: Vec<u8> = r.get(1)?;
            let Some(hash) = Id::from_slice(&hash) else {
                continue;
            };
            let list: Vec<File> = match &mut files {
                Some(s) => s
                    .query_map(params![old_id], |f| {
                        Ok(File {
                            path: f.get(0)?,
                            size: f.get::<_, i64>(1)?.max(0) as u64,
                        })
                    })?
                    .filter_map(Result::ok)
                    .collect(),
                None => Vec::new(),
            };
            let t = Torrent {
                name: r.get(2)?,
                size: r.get::<_, i64>(3)?.max(0) as u64,
                file_count: r.get::<_, i64>(4)?.max(0) as u64,
                files: list,
            };
            let row = write::Row {
                kind: Kind::from_code(r.get(5)?),
                adult: r.get(6)?,
                verified: r.get(7)?,
                added: r.get(8)?,
                seen: r.get(9)?,
                times_seen: r.get(10)?,
                seeds: r.get(11)?,
                leechers: r.get(12)?,
                checked: r.get(13)?,
            };
            write::insert(c, &hash, &t, &row)?;
            n += 1;
        }
        Ok(n)
    })();
    match moved {
        Ok(n) => {
            c.execute_batch(
                "DROP TABLE IF EXISTS words;
                 DROP TABLE IF EXISTS files;
                 DROP TABLE IF EXISTS torrents;
                 COMMIT;",
            )?;
            c.execute_batch("PRAGMA incremental_vacuum;")?;
            tracing::info!("search: {n} torrents moved to the smaller index");
            Ok(())
        }
        Err(e) => {
            let _ = c.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

/// How each connection reads: the file mapped in memory (random reads at millions of rows
/// cost no copy), a page cache of a few megabytes, temporary sets in memory.
pub fn tune(c: &Connection) -> rusqlite::Result<()> {
    c.pragma_update(None, "mmap_size", 1i64 << 30)?;
    c.pragma_update(None, "cache_size", -16_384)?;
    c.pragma_update(None, "temp_store", "MEMORY")?;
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
