//! What the crawler writes: a torrent found, a torrent seen again, a swarm checked; and the
//! index kept under its size, the stale and dead torrents going first.

use super::*;

/// The files kept per torrent, and their names' bytes at most: what a search needs (a torrent is
/// found by a file in it) and what its details show at once; the whole list comes from its
/// peers when a result is opened.
pub const FILES_KEPT: usize = 12;
const PATHS_MAX: usize = 600;

/// The share of torrents removed at once when the index is over its size.
const TRIM_SHARE: f64 = 0.05;

/// How long a sighting of a torrent counts against its age when the index makes room: each
/// time a node named it again keeps it six hours longer (up to 50 times).
const SIGHTING_SECS: i64 = 6 * 3600;

/// The flags column: the kind's code in the low bits, then adult and verified.
const ADULT: i64 = 1 << 3;
const VERIFIED: i64 = 1 << 4;

pub(crate) fn flags(kind: Kind, adult: bool, verified: bool) -> i64 {
    kind.code() | if adult { ADULT } else { 0 } | if verified { VERIFIED } else { 0 }
}

pub(crate) fn unflag(f: i64) -> (Kind, bool, bool) {
    (Kind::from_code(f & 7), f & ADULT != 0, f & VERIFIED != 0)
}

/// The hash's first eight bytes: the column the index looks a torrent up by.
pub(crate) fn hkey(hash: &Id) -> i64 {
    i64::from_be_bytes(hash.0[..8].try_into().expect("eight bytes"))
}

/// A torrent's other columns.
pub(crate) struct Row {
    pub kind: Kind,
    pub adult: bool,
    pub verified: bool,
    pub added: i64,
    pub seen: i64,
    pub times_seen: i64,
    pub seeds: Option<u32>,
    pub leechers: Option<u32>,
    pub checked: Option<i64>,
}

/// The first files' names (one a line) and their sizes as varints. A single file named as the
/// torrent keeps nothing: its name is the torrent's.
pub(crate) fn pack_files(t: &Torrent) -> (String, Vec<u8>) {
    let mut paths = String::new();
    let mut sizes = Vec::new();
    if t.files.len() == 1 && t.files[0].path == t.name {
        return (paths, sizes);
    }
    for f in t.files.iter().take(FILES_KEPT) {
        if !paths.is_empty() && paths.len() + f.path.len() > PATHS_MAX {
            break;
        }
        if !paths.is_empty() {
            paths.push('\n');
        }
        // Cut at a character, never inside one.
        let mut end = f.path.len().min(PATHS_MAX);
        while !f.path.is_char_boundary(end) {
            end -= 1;
        }
        paths.push_str(&f.path[..end].replace('\n', " "));
        let mut v = f.size;
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                sizes.push(b);
                break;
            }
            sizes.push(b | 0x80);
        }
    }
    (paths, sizes)
}

/// What [`pack_files`] kept, read back.
pub(crate) fn unpack_files(name: &str, size: u64, paths: &str, sizes: &[u8]) -> Vec<File> {
    if paths.is_empty() {
        return vec![File {
            path: name.to_owned(),
            size,
        }];
    }
    let mut at = 0;
    let mut next = || {
        let mut v: u64 = 0;
        let mut shift = 0;
        while at < sizes.len() && shift < 64 {
            let b = sizes[at];
            at += 1;
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                break;
            }
            shift += 7;
        }
        v
    };
    paths
        .split('\n')
        .map(|p| File {
            path: p.to_owned(),
            size: next(),
        })
        .collect()
}

/// The torrent's row id by its hash, when the index has it.
pub(crate) fn id_of(c: &Connection, hash: &Id) -> rusqlite::Result<Option<(i64, bool)>> {
    let mut s = c.prepare_cached("SELECT id, hash, flags FROM torrent WHERE hkey = ?1")?;
    let mut rows = s.query(params![hkey(hash)])?;
    while let Some(r) = rows.next()? {
        let h: Vec<u8> = r.get(1)?;
        if h == hash.0 {
            let (_, _, verified) = unflag(r.get(2)?);
            return Ok(Some((r.get(0)?, verified)));
        }
    }
    Ok(None)
}

pub(crate) fn insert(c: &Connection, hash: &Id, t: &Torrent, row: &Row) -> rusqlite::Result<()> {
    let (paths, sizes) = pack_files(t);
    c.prepare_cached(
        "INSERT INTO torrent(hkey, hash, name, paths, sizes, size, files, flags, added, seen,
             times_seen, seeds, leechers, checked)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
    )?
    .execute(params![
        hkey(hash),
        hash.0.as_slice(),
        t.name,
        paths,
        (!sizes.is_empty()).then_some(sizes),
        t.size.min(i64::MAX as u64) as i64,
        t.file_count.min(i64::MAX as u64) as i64,
        flags(row.kind, row.adult, row.verified),
        row.added,
        row.seen,
        row.times_seen,
        row.seeds,
        row.leechers,
        row.checked,
    ])?;
    Ok(())
}

fn add_in(
    tx: &Connection,
    hash: &Id,
    t: &Torrent,
    verified: bool,
    now: i64,
    swarm: Option<(u32, u32)>,
) -> Result<bool, IndexError> {
    match id_of(tx, hash)? {
        Some((id, was_verified)) if was_verified || !verified => {
            tx.prepare_cached(
                "UPDATE torrent SET seen = ?2, times_seen = times_seen + 1 WHERE id = ?1",
            )?
            .execute(params![id, now])?;
            Ok(false)
        }
        Some((id, _)) => {
            // Checked metadata over the names a peer gave: the text again (the trigger
            // rewrites the full-text index), the rest kept.
            let (paths, sizes) = pack_files(t);
            tx.execute(
                "UPDATE torrent SET name = ?2, paths = ?3, sizes = ?4, size = ?5, files = ?6,
                     flags = ?7, seen = ?8 WHERE id = ?1",
                params![
                    id,
                    t.name,
                    paths,
                    (!sizes.is_empty()).then_some(sizes),
                    t.size.min(i64::MAX as u64) as i64,
                    t.file_count.min(i64::MAX as u64) as i64,
                    flags(Kind::of(t), kind::adult(t), true),
                    now
                ],
            )?;
            Ok(false)
        }
        None => {
            let row = Row {
                kind: Kind::of(t),
                adult: kind::adult(t),
                verified,
                added: now,
                seen: now,
                times_seen: 1,
                seeds: swarm.map(|s| s.0),
                leechers: swarm.map(|s| s.1),
                checked: swarm.map(|_| now),
            };
            insert(tx, hash, t, &row)?;
            Ok(true)
        }
    }
}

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
        let new = add_in(&tx, hash, t, verified, now, swarm)?;
        tx.commit()?;
        Ok(new)
    }

    /// Many torrents in one transaction, each checked (made-up ones for the measurements).
    pub fn add_batch(&self, list: &[(Id, Torrent, i64)]) -> Result<usize, IndexError> {
        let mut w = self.writer.lock().unwrap();
        let tx = w.transaction()?;
        let mut n = 0;
        for (h, t, now) in list {
            n += usize::from(add_in(&tx, h, t, true, *now, None)?);
        }
        tx.commit()?;
        Ok(n)
    }

    /// Torrents sampled again: when they were last seen, and how often (their popularity).
    /// Returns those the index has.
    pub fn seen(&self, hashes: &[Id], now: i64) -> Result<usize, IndexError> {
        let mut w = self.writer.lock().unwrap();
        let tx = w.transaction()?;
        let mut n = 0;
        for h in hashes {
            if let Some((id, _)) = id_of(&tx, h)? {
                n += tx
                    .prepare_cached(
                        "UPDATE torrent SET seen = ?2, times_seen = times_seen + 1 WHERE id = ?1",
                    )?
                    .execute(params![id, now])?;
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
        let w = self.writer.lock().unwrap();
        if let Some((id, _)) = id_of(&w, hash)? {
            w.execute(
                "UPDATE torrent SET seeds = ?2, leechers = ?3, checked = ?4, seen = ?4
                 WHERE id = ?1",
                params![id, seeds, leechers, now],
            )?;
        }
        Ok(())
    }

    /// Keeps the index under `max_bytes`: a few percent at a time, the dead first (a swarm
    /// checked and found empty), then the stalest (seen longest ago, each sighting counting
    /// for six hours), and their pages given back to the disk. Returns how many went.
    pub fn keep_under(&self, max_bytes: u64) -> Result<u64, IndexError> {
        let mut removed = 0u64;
        for _ in 0..20 {
            if self.disk_bytes() <= max_bytes {
                break;
            }
            let w = self.writer.lock().unwrap();
            let total: i64 = w.query_row("SELECT COUNT(*) FROM torrent", [], |r| r.get(0))?;
            if total == 0 {
                break;
            }
            let n = ((total as f64 * TRIM_SHARE).ceil() as i64).max(1);
            let gone = w.execute(
                &format!(
                    "DELETE FROM torrent WHERE id IN (
                         SELECT id FROM torrent ORDER BY
                             (checked IS NOT NULL AND seeds = 0 AND leechers = 0) DESC,
                             seen + min(times_seen, 50) * {SIGHTING_SECS}
                         LIMIT ?1)"
                ),
                params![n],
            )?;
            removed += gone as u64;
            // The full-text index's segments merged a little, the freed pages returned, the
            // log folded back in.
            w.execute(
                "INSERT INTO torrent_words(torrent_words, rank) VALUES('merge', 500)",
                [],
            )?;
            w.execute_batch("PRAGMA incremental_vacuum;")?;
            let _ = w.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        }
        Ok(removed)
    }

    /// Every torrent forgotten, the disk's room given back.
    pub fn clear(&self) -> Result<(), IndexError> {
        let w = self.writer.lock().unwrap();
        w.execute_batch(
            "BEGIN;
             DELETE FROM torrent;
             INSERT INTO torrent_words(torrent_words) VALUES('delete-all');
             COMMIT;
             PRAGMA incremental_vacuum;",
        )?;
        let _ = w.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        drop(w);
        self.pool.forget();
        Ok(())
    }

    /// The write-ahead log folded back into the index and emptied (it grows to a few
    /// megabytes between SQLite's own checkpoints): what the disk holds is the index's size.
    pub fn tidy(&self) {
        let w = self.writer.lock().unwrap();
        let _ = w.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    }
}
