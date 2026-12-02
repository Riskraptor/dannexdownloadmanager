//! What the crawler writes: a torrent found, a torrent seen again, a swarm checked; and the
//! index kept under its size.

use super::*;

/// The files' names indexed per torrent for the full-text search: enough to find a torrent by
/// a file in it, never a whole site's worth of names.
const MAX_PATHS_TEXT: usize = 8_000;

/// The share of torrents removed at once when the index is over its size.
const TRIM_SHARE: f64 = 0.05;

impl Index {
    /// Adds a torrent; an unchecked one already there is replaced by a checked one. True when
    /// it is new.
    pub fn add(
        &self,
        hash: &Id,
        t: &Torrent,
        verified: bool,
        now: i64,
        swarm: Option<(u32, u32)>,
    ) -> Result<bool, IndexError> {
        let mut w = self.writer.lock().unwrap();
        let tx = w.transaction()?;
        let old: Option<(i64, bool)> = tx
            .query_row(
                "SELECT id, verified FROM torrents WHERE hash = ?1",
                params![hash.0.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let id = match old {
            Some((id, was_verified)) if was_verified || !verified => {
                tx.execute(
                    "UPDATE torrents SET seen = ?2, times_seen = times_seen + 1 WHERE id = ?1",
                    params![id, now],
                )?;
                tx.commit()?;
                return Ok(false);
            }
            Some((id, _)) => {
                tx.execute("DELETE FROM files WHERE torrent = ?1", params![id])?;
                tx.execute("DELETE FROM words WHERE rowid = ?1", params![id])?;
                tx.execute(
                    "UPDATE torrents SET name = ?2, size = ?3, files = ?4, kind = ?5, adult = ?6,
                         verified = 1, seen = ?7 WHERE id = ?1",
                    params![
                        id,
                        t.name,
                        t.size as i64,
                        t.file_count as i64,
                        Kind::of(t).code(),
                        kind::adult(t),
                        now
                    ],
                )?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO torrents(hash, name, size, files, kind, adult, verified, added,
                         seen, seeds, leechers, checked)
                     VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?10, ?11)",
                    params![
                        hash.0.as_slice(),
                        t.name,
                        t.size as i64,
                        t.file_count as i64,
                        Kind::of(t).code(),
                        kind::adult(t),
                        verified,
                        now,
                        swarm.map(|s| s.0),
                        swarm.map(|s| s.1),
                        swarm.map(|_| now),
                    ],
                )?;
                tx.last_insert_rowid()
            }
        };
        {
            let mut files = tx.prepare_cached(
                "INSERT INTO files(torrent, n, path, size) VALUES(?1, ?2, ?3, ?4)",
            )?;
            for (n, f) in t.files.iter().enumerate() {
                files.execute(params![id, n as i64, f.path, f.size as i64])?;
            }
        }
        tx.execute(
            "INSERT INTO words(rowid, name, paths) VALUES(?1, ?2, ?3)",
            params![id, t.name, paths_text(t)],
        )?;
        tx.commit()?;
        Ok(old.is_none())
    }

    /// Torrents sampled again: when they were last seen, and how often (their popularity).
    /// Returns those the index has.
    pub fn seen(&self, hashes: &[Id], now: i64) -> Result<usize, IndexError> {
        let mut w = self.writer.lock().unwrap();
        let tx = w.transaction()?;
        let mut n = 0;
        {
            let mut s = tx.prepare_cached(
                "UPDATE torrents SET seen = ?2, times_seen = times_seen + 1 WHERE hash = ?1",
            )?;
            for h in hashes {
                n += s.execute(params![h.0.as_slice(), now])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// A swarm's size as just checked (BEP 33's estimates).
    pub fn set_swarm(
        &self,
        hash: &Id,
        seeds: u32,
        leechers: u32,
        now: i64,
    ) -> Result<(), IndexError> {
        self.writer.lock().unwrap().execute(
            "UPDATE torrents SET seeds = ?2, leechers = ?3, checked = ?4, seen = ?4 WHERE hash = ?1",
            params![hash.0.as_slice(), seeds, leechers, now],
        )?;
        Ok(())
    }

    /// Keeps the index under `max_bytes`: the torrents seen longest ago go, a few percent at a
    /// time, and their pages are given back to the disk. Returns how many went.
    pub fn keep_under(&self, max_bytes: u64) -> Result<u64, IndexError> {
        let mut removed = 0u64;
        for _ in 0..20 {
            if self.disk_bytes() <= max_bytes {
                break;
            }
            let w = self.writer.lock().unwrap();
            let total: i64 = w.query_row("SELECT COUNT(*) FROM torrents", [], |r| r.get(0))?;
            if total == 0 {
                break;
            }
            let n = ((total as f64 * TRIM_SHARE).ceil() as i64).max(1);
            w.execute_batch("BEGIN")?;
            let gone = (|| -> rusqlite::Result<usize> {
                w.execute(
                    "CREATE TEMP TABLE IF NOT EXISTS gone(id INTEGER PRIMARY KEY);
                     ",
                    [],
                )?;
                w.execute("DELETE FROM gone", [])?;
                w.execute(
                    "INSERT INTO gone SELECT id FROM torrents ORDER BY seen LIMIT ?1",
                    params![n],
                )?;
                w.execute(
                    "DELETE FROM files WHERE torrent IN (SELECT id FROM gone)",
                    [],
                )?;
                w.execute("DELETE FROM words WHERE rowid IN (SELECT id FROM gone)", [])?;
                w.execute("DELETE FROM torrents WHERE id IN (SELECT id FROM gone)", [])
            })();
            match gone {
                Ok(g) => {
                    w.execute_batch("COMMIT")?;
                    removed += g as u64;
                }
                Err(e) => {
                    let _ = w.execute_batch("ROLLBACK");
                    return Err(e.into());
                }
            }
            // FTS5's segments merged, the freed pages returned, the log folded back in.
            w.execute("INSERT INTO words(words) VALUES('optimize')", [])?;
            w.execute_batch("PRAGMA incremental_vacuum;")?;
            let _ = w.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        }
        Ok(removed)
    }
}

impl Index {
    /// Every torrent forgotten, the disk's room given back.
    pub fn clear(&self) -> Result<(), IndexError> {
        let w = self.writer.lock().unwrap();
        w.execute_batch(
            "BEGIN;
             DELETE FROM files;
             DELETE FROM words;
             DELETE FROM torrents;
             COMMIT;
             INSERT INTO words(words) VALUES('optimize');
             PRAGMA incremental_vacuum;",
        )?;
        let _ = w.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        Ok(())
    }

    /// The write-ahead log folded back into the index and emptied (it grows to a few
    /// megabytes between SQLite's own checkpoints): what the disk holds is the index's size.
    pub fn tidy(&self) {
        let w = self.writer.lock().unwrap();
        let _ = w.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    }
}

/// The files' names for the full-text search, their folders' names too.
fn paths_text(t: &Torrent) -> String {
    let mut s = String::new();
    if t.file_count <= 1 {
        return s;
    }
    for f in &t.files {
        if s.len() >= MAX_PATHS_TEXT {
            break;
        }
        s.push_str(&f.path.replace('/', " "));
        s.push('\n');
    }
    s
}
