//! The index on this computer (`search/index.sqlite` in DDM's data folder): every torrent the
//! crawler got the metadata of, its first files, when it was found and last seen in the DHT,
//! its swarm's size when last checked; SQLite's full-text search (FTS5) over the names and the
//! files' names. A few hundred bytes a torrent, so a million take a few hundred megabytes
//! (`schema`, `bench`). One writer (the crawler, and its own questions: whether a torrent is
//! known, the totals) and one reader (the searches and the details), in WAL mode so a search
//! never waits for a write nor for the crawl's questions; a search a newer one replaces is
//! stopped where it is ([`Index::search_as`]). Kept under the size the person allows: dead and
//! stale torrents go first.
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
mod bench;
#[cfg(test)]
pub(crate) mod synth;
#[cfg(test)]
mod tests;

pub use search::{Filters, Hit, Order, Results};

#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    #[error("the index: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("the index's folder: {0}")]
    Io(#[from] std::io::Error),
    /// A search a newer one replaced, stopped where it was (`Index::stop_older`).
    #[error("stopped for a newer search")]
    Stopped,
}

pub struct Index {
    path: PathBuf,
    writer: Mutex<Connection>,
    reader: Mutex<Connection>,
    /// Stops what the reader runs (a search a newer one replaces).
    interrupt: rusqlite::InterruptHandle,
    /// The search the reader runs now, by its generation (0: none, or one that can't be
    /// stopped): set and cleared while the reader is held, so stopping it never stops another
    /// question.
    running: Mutex<u64>,
}

/// One torrent as the details pane shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    pub hit: Hit,
    /// Its first files (the index keeps the first few; `hit.files` counts them all), or all of
    /// them once its whole metadata came from its peers.
    pub files: Vec<File>,
}

impl Details {
    /// Whether the index holds only its first files (the rest come from its peers).
    pub fn partial(&self) -> bool {
        (self.files.len() as u64) < self.hit.files
    }
}

/// What the index holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub torrents: u64,
    /// The index's file on the disk, its write-ahead log included.
    pub bytes: u64,
}

impl Totals {
    /// Bytes a torrent takes, as measured on this index (None while it holds too few to say).
    pub fn per_torrent(&self) -> Option<u64> {
        (self.torrents >= 1_000).then(|| self.bytes / self.torrents)
    }
}

impl Index {
    pub fn open(path: &Path) -> Result<Index, IndexError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let writer = Connection::open(path)?;
        schema::prepare(&writer)?;
        schema::tune(&writer)?;
        let reader = Connection::open(path)?;
        schema::tune(&reader)?;
        reader.pragma_update(None, "query_only", true)?;
        Ok(Index {
            path: path.to_owned(),
            writer: Mutex::new(writer),
            interrupt: reader.get_interrupt_handle(),
            reader: Mutex::new(reader),
            running: Mutex::new(0),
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
            interrupt: reader.get_interrupt_handle(),
            reader: Mutex::new(reader),
            running: Mutex::new(0),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the index has this torrent (the crawler asks for each hash it hears: on the
    /// writer's connection, so a search never waits behind thousands of these).
    pub fn has(&self, hash: &Id) -> bool {
        let w = self.writer.lock().unwrap();
        write::id_of(&w, hash).ok().flatten().is_some()
    }

    /// How many torrents and how many bytes. Counting a million rows takes a while: on the
    /// writer's connection, so a search typed meanwhile doesn't wait for it.
    pub fn totals(&self) -> Totals {
        let r = self.writer.lock().unwrap();
        let torrents = r
            .query_row("SELECT COUNT(*) FROM torrent", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap_or(0) as u64;
        drop(r);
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

    /// One torrent and its first files.
    pub fn details(&self, hash: &Id) -> Option<Details> {
        let r = self.reader.lock().unwrap();
        let (id, _) = write::id_of(&r, hash).ok().flatten()?;
        r.query_row(
            &format!(
                "SELECT {}, t.sizes FROM torrent t WHERE t.id = ?1",
                search::COLUMNS
            ),
            params![id],
            |row| {
                let hit = search::hit_of(row)?;
                let paths: String = row.get(12)?;
                let sizes: Option<Vec<u8>> = row.get(13)?;
                let files =
                    write::unpack_files(&hit.name, hit.size, &paths, &sizes.unwrap_or_default());
                Ok(Details { hit, files })
            },
        )
        .optional()
        .ok()
        .flatten()
    }
}
