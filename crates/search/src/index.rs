//! The index on this computer (`search/index.sqlite` in DDM's data folder): every torrent the
//! crawler got the metadata of, its files, when it was found and last seen in the DHT, its
//! swarm's size when last checked; SQLite's full-text search (FTS5) over the names and the
//! files' names. One writer (the crawler) and one reader (the searches), in WAL mode so a
//! search never waits for a write. Kept under the size the person allows: the torrents seen
//! longest ago go first.
//!
//! * [`schema`]: the tables, made or upgraded when opened.
//! * [`write`]: a torrent added, seen again, its swarm checked; the size kept down.
//! * [`query`]: what the person typed, as an FTS5 query.
//! * [`search`]: the results, filtered, ranked and sorted.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};

use crate::id::Id;
use crate::info::{File, Torrent};
use crate::kind::{self, Kind};

pub mod query;
pub mod schema;
pub mod search;
pub mod write;

#[cfg(test)]
mod tests;

pub use search::{Filters, Hit, Order, Results};

#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    #[error("the index: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("the index's folder: {0}")]
    Io(#[from] std::io::Error),
}

pub struct Index {
    path: PathBuf,
    writer: Mutex<Connection>,
    reader: Mutex<Connection>,
}

/// One torrent as the details pane shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    pub hit: Hit,
    pub files: Vec<File>,
}

/// What the index holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub torrents: u64,
    /// The index's file on the disk, its write-ahead log included.
    pub bytes: u64,
}

impl Index {
    pub fn open(path: &Path) -> Result<Index, IndexError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let writer = Connection::open(path)?;
        schema::prepare(&writer)?;
        let reader = Connection::open(path)?;
        reader.pragma_update(None, "query_only", true)?;
        Ok(Index {
            path: path.to_owned(),
            writer: Mutex::new(writer),
            reader: Mutex::new(reader),
        })
    }

    /// An index in memory only (tests).
    pub fn in_memory() -> Result<Index, IndexError> {
        // One shared in-memory database for both connections, named for this index alone.
        let name = format!(
            "file:mdm-search-{}?mode=memory&cache=shared",
            Id::random().hex()
        );
        let flags = rusqlite::OpenFlags::default() | rusqlite::OpenFlags::SQLITE_OPEN_URI;
        let writer = Connection::open_with_flags(&name, flags)?;
        schema::prepare(&writer)?;
        let reader = Connection::open_with_flags(&name, flags)?;
        Ok(Index {
            path: PathBuf::new(),
            writer: Mutex::new(writer),
            reader: Mutex::new(reader),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn has(&self, hash: &Id) -> bool {
        let r = self.reader.lock().unwrap();
        r.prepare_cached("SELECT 1 FROM torrents WHERE hash = ?1")
            .and_then(|mut s| {
                s.query_row(params![hash.0.as_slice()], |_| Ok(()))
                    .optional()
            })
            .ok()
            .flatten()
            .is_some()
    }

    pub fn totals(&self) -> Totals {
        let r = self.reader.lock().unwrap();
        let torrents = r
            .query_row("SELECT COUNT(*) FROM torrents", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap_or(0) as u64;
        Totals {
            torrents,
            bytes: self.disk_bytes(),
        }
    }

    /// The index's files on the disk.
    pub fn disk_bytes(&self) -> u64 {
        if self.path.as_os_str().is_empty() {
            let r = self.reader.lock().unwrap();
            return schema::pages_bytes(&r);
        }
        ["", "-wal", "-shm"]
            .iter()
            .filter_map(|s| {
                let mut p = self.path.clone().into_os_string();
                p.push(s);
                std::fs::metadata(PathBuf::from(p)).ok()
            })
            .map(|m| m.len())
            .sum()
    }

    /// One torrent and its files.
    pub fn details(&self, hash: &Id) -> Option<Details> {
        let r = self.reader.lock().unwrap();
        let hit = r
            .query_row(
                &format!(
                    "SELECT {} FROM torrents t WHERE t.hash = ?1",
                    search::COLUMNS
                ),
                params![hash.0.as_slice()],
                |row| search::hit_of(row, 0.0),
            )
            .optional()
            .ok()
            .flatten()?;
        let mut s = r
            .prepare_cached("SELECT path, size FROM files WHERE torrent = ?1 ORDER BY n")
            .ok()?;
        let files = s
            .query_map(params![hit.id], |row| {
                Ok(File {
                    path: row.get(0)?,
                    size: row.get::<_, i64>(1)? as u64,
                })
            })
            .ok()?
            .filter_map(Result::ok)
            .collect();
        Some(Details { hit, files })
    }
}
