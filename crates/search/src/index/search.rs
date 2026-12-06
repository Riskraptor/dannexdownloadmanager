//! A search: the torrents whose names or first files' names hold every word, filtered, ranked
//! by how well the name matches (every word in it, in the order typed), how often the DHT named
//! the torrent and how big its swarm was, then sorted as the person asks.
//!
//! Fast at millions of rows: the full-text index gives the matching rows' ids; when they are a
//! few thousand, each is read and ranked; when they are more (a very common word), the most
//! seen torrents are read first, through their own index, until enough candidates are found.
//! One or two letters being typed aren't looked up (`query::MIN_PREFIX`): the candidates are
//! checked for a word starting so (`holds_start`), or, typed alone, the most seen names.

use super::*;

/// The matches read and ranked one by one at most; past this, the most seen first.
const DIRECT: i64 = 4_000;

/// The candidates read, most seen first, when the matches are more than [`DIRECT`].
const POPULAR: i64 = 800;

/// Matches this share of the index (percent) or more: the newest [`NEWEST`] matches are ranked,
/// instead of gathering every match first.
const DENSE_PERCENT: i64 = 3;
const NEWEST: i64 = 2_000;

/// The results handed back.
pub const MAX_RESULTS: usize = 500;

/// The columns a result is read from (`hit_of`).
pub(crate) const COLUMNS: &str = "t.id, t.hash, t.name, t.size, t.files, t.flags, t.added, \
     t.seen, t.times_seen, t.seeds, t.leechers, t.checked, t.paths";

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub id: i64,
    pub hash: Id,
    pub name: String,
    pub size: u64,
    pub files: u64,
    pub kind: Kind,
    pub adult: bool,
    /// Its whole metadata was checked against the hash.
    pub verified: bool,
    /// When the crawler found it, and last saw it in the DHT (Unix seconds).
    pub added: i64,
    pub seen: i64,
    pub times_seen: u32,
    /// The swarm when last checked (BEP 33's estimates), and when.
    pub seeds: Option<u32>,
    pub leechers: Option<u32>,
    pub checked: Option<i64>,
    /// How well it matches, higher better (the ranking's, before any sort).
    pub score: f64,
    /// Where it came from beyond this computer's index (an indexer the person added, the
    /// Internet Archive): its name. None for the index's own.
    pub source: Option<String>,
    /// Its link when it isn't the magnet of its hash alone (an indexer's magnet with its
    /// trackers, a .torrent's address).
    pub link: Option<String>,
}

impl Eq for Hit {}

pub(crate) fn hit_of(r: &rusqlite::Row) -> rusqlite::Result<Hit> {
    let hash: Vec<u8> = r.get(1)?;
    let (kind, adult, verified) = write::unflag(r.get(5)?);
    Ok(Hit {
        id: r.get(0)?,
        hash: Id::from_slice(&hash).unwrap_or_default(),
        name: r.get(2)?,
        size: r.get::<_, i64>(3)?.max(0) as u64,
        files: r.get::<_, i64>(4)?.max(0) as u64,
        kind,
        adult,
        verified,
        added: r.get(6)?,
        seen: r.get(7)?,
        times_seen: r.get::<_, i64>(8)?.clamp(0, u32::MAX as i64) as u32,
        seeds: r.get(9)?,
        leechers: r.get(10)?,
        checked: r.get(11)?,
        score: 0.0,
        source: None,
        link: None,
    })
}

/// What the results are limited to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filters {
    /// Only these kinds; empty: all.
    pub kinds: Vec<Kind>,
    pub min_size: u64,
    pub max_size: u64,
    /// Found at or after this time (Unix seconds); 0: any time.
    pub since: i64,
    /// Adult content shown too.
    pub adult: bool,
}

impl Default for Filters {
    fn default() -> Filters {
        Filters {
            kinds: Vec::new(),
            min_size: 0,
            max_size: u64::MAX,
            since: 0,
            adult: false,
        }
    }
}

impl Filters {
    /// Whether `h` passes (the sources' results are filtered as the index's).
    pub fn pass(&self, h: &Hit) -> bool {
        (self.kinds.is_empty() || self.kinds.contains(&h.kind))
            && h.size >= self.min_size
            && h.size <= self.max_size
            && h.added >= self.since
            && (self.adult || !h.adult)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// The best match first.
    #[default]
    Relevance,
    Name,
    Size,
    /// Newest first.
    Added,
    /// The biggest swarm first.
    Seeds,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Results {
    pub hits: Vec<Hit>,
    /// All the matches, before the results were cut at [`MAX_RESULTS`] (for a very common
    /// word, the full-text index's count: before the filters).
    pub total: usize,
}

impl Index {
    pub fn search(
        &self,
        text: &str,
        filters: &Filters,
        order: Order,
        descending: bool,
    ) -> Result<Results, IndexError> {
        self.search_as(0, text, filters, order, descending)
    }

    /// [`Index::search`] as search `generation` (from 1; 0: one that can't be stopped, a
    /// phone's): [`Index::stop_older`] stops it where it is when a newer one comes, so the
    /// newest search never waits for one whose answer would be thrown away.
    pub fn search_as(
        &self,
        generation: u64,
        text: &str,
        filters: &Filters,
        order: Order,
        descending: bool,
    ) -> Result<Results, IndexError> {
        let q = query::parse(text);
        if q.fts.is_none() && q.inside.is_empty() && q.starts.is_none() {
            return Ok(Results::default());
        }
        // Only the start of a word typed, nothing else to look up by: the most seen names.
        let start_only = q.fts.is_none() && q.inside.is_empty();
        let r = self.pool.hold();
        r.runs(generation);
        let found = (|| {
            let (hits, total) = match (&q.fts, &q.starts) {
                (Some(fts), _) => by_words(
                    &r,
                    fts,
                    filters,
                    !q.phrases.is_empty() || q.starts.is_some(),
                )?,
                (None, Some(start)) if start_only => by_start(&r, start, filters)?,
                (None, _) => (Vec::new(), 0),
            };
            let inside = if q.inside.is_empty() {
                None
            } else {
                Some(by_text(&r, &q.inside, filters)?)
            };
            Ok::<_, IndexError>((hits, total, inside))
        })();
        // Cleared before the reader is let go: a stop asked from now on finds none running.
        r.runs(0);
        drop(r);
        let (mut hits, mut total, inside) = found.map_err(|e| match e {
            IndexError::Sql(s) if interrupted(&s) => IndexError::Stopped,
            e => e,
        })?;
        if let Some(inside) = inside {
            if q.fts.is_some() {
                // Both: the word matches that also hold the text.
                let keep: std::collections::HashSet<i64> = inside.iter().map(|h| h.0.id).collect();
                hits.retain(|h| keep.contains(&h.0.id));
            } else {
                hits = inside;
            }
            total = hits.len();
        }
        // The start of a word being typed: the candidates with a word starting so, in the name
        // or a file's name (the matches' count, when only estimated, by the share kept).
        if let Some(start) = q.starts.as_deref().filter(|_| !start_only) {
            let had = hits.len();
            hits.retain(|(h, paths)| holds_start(&h.name, start) || holds_start(paths, start));
            total = if total > had && had > 0 {
                total * hits.len() / had
            } else {
                hits.len()
            };
        }
        // Phrases: their words next to each other, in the name or a file's name.
        if !q.phrases.is_empty() {
            hits.retain(|(h, paths)| {
                let text = format!(" {} {} ", normalized(&h.name), normalized(paths));
                q.phrases
                    .iter()
                    .all(|p| text.contains(&format!(" {} ", p.join(" "))))
            });
            if total as i64 <= DIRECT {
                total = hits.len();
            }
        }
        let mut hits: Vec<Hit> = hits.into_iter().map(|(h, _)| h).collect();
        rank(&mut hits, &q.words);
        sort(&mut hits, order, descending);
        let total = total.max(hits.len());
        hits.truncate(MAX_RESULTS);
        Ok(Results { hits, total })
    }

    /// Stops the searches the readers run that are older than `generation` (their answers
    /// would be replaced at once): they end with [`IndexError::Stopped`]. Nothing else a reader
    /// runs is ever stopped.
    pub fn stop_older(&self, generation: u64) {
        self.pool.stop_older(generation);
    }
}

/// Whether `e` is SQLite's "interrupted" (a search stopped by [`Index::stop_older`]).
fn interrupted(e: &rusqlite::Error) -> bool {
    matches!(
        e,
        rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::OperationInterrupted
    )
}

/// Lower case, each run of letters and digits a word, one space between: as the full-text
/// index cuts words.
fn normalized(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The filters as SQL, after `?1` (the query); their values in order.
fn filter_sql(f: &Filters) -> (String, Vec<rusqlite::types::Value>) {
    use rusqlite::types::Value as V;
    let mut sql = String::new();
    let mut vals: Vec<V> = Vec::new();
    if !f.kinds.is_empty() {
        let codes: Vec<String> = f.kinds.iter().map(|k| k.code().to_string()).collect();
        sql.push_str(&format!(" AND (t.flags & 7) IN ({})", codes.join(",")));
    }
    if f.min_size > 0 {
        vals.push(V::Integer(f.min_size.min(i64::MAX as u64) as i64));
        sql.push_str(&format!(" AND t.size >= ?{}", vals.len() + 1));
    }
    if f.max_size < u64::MAX {
        vals.push(V::Integer(f.max_size.min(i64::MAX as u64) as i64));
        sql.push_str(&format!(" AND t.size <= ?{}", vals.len() + 1));
    }
    if f.since > 0 {
        vals.push(V::Integer(f.since));
        sql.push_str(&format!(" AND t.added >= ?{}", vals.len() + 1));
    }
    if !f.adult {
        sql.push_str(" AND (t.flags & 8) = 0");
    }
    (sql, vals)
}

type Candidate = (Hit, String);

fn read(
    c: &Connection,
    sql: &str,
    first: rusqlite::types::Value,
    vals: Vec<rusqlite::types::Value>,
) -> Result<Vec<Candidate>, IndexError> {
    let mut s = c.prepare_cached(sql)?;
    let mut params = vec![first];
    params.extend(vals);
    let rows = s.query_map(rusqlite::params_from_iter(params), |row| {
        Ok((hit_of(row)?, row.get::<_, String>(12)?))
    })?;
    // A row that can't be read is left out; a search stopped ends here (its rows so far are
    // only part of the answer).
    let mut out = Vec::new();
    for r in rows {
        match r {
            Ok(c) => out.push(c),
            Err(e) if interrupted(&e) => return Err(IndexError::Stopped),
            Err(_) => {}
        }
    }
    Ok(out)
}

/// How many torrents match, without reading them all: counted up to [`DIRECT`] (exact when
/// fewer), else from how many ids the first [`DIRECT`] matches spread over (their share of
/// the index, the full-text index giving them in the order of their ids).
fn estimate(c: &Connection, fts: &str, rows: i64) -> Result<i64, IndexError> {
    let (first, last): (i64, Option<i64>) = c
        .prepare_cached(&format!(
            "SELECT count(*), max(rowid) FROM (SELECT rowid FROM torrent_words
                 WHERE torrent_words MATCH ?1 LIMIT {})",
            DIRECT + 1
        ))?
        .query_row(params![fts], |r| Ok((r.get(0)?, r.get(1)?)))?;
    if first <= DIRECT {
        return Ok(first);
    }
    let lowest: i64 = c
        .prepare_cached("SELECT coalesce(min(id), 0) FROM torrent")?
        .query_row([], |r| r.get(0))?;
    let spread = (last.unwrap_or(rows) - lowest + 1).max(1);
    let span = (rows - lowest + 1).max(1);
    Ok((first * span / spread).max(first))
}

/// The torrents matching the words, and how many match in all (past [`DIRECT`], about how
/// many).
fn by_words(
    c: &Connection,
    fts: &str,
    f: &Filters,
    with_paths: bool,
) -> Result<(Vec<Candidate>, usize), IndexError> {
    let rows: i64 = c
        .prepare_cached("SELECT coalesce(max(id), 0) FROM torrent")?
        .query_row([], |r| r.get(0))?;
    let est = estimate(c, fts, rows)?;
    let (filters, vals) = filter_sql(f);
    let columns = columns(with_paths);
    if est <= DIRECT {
        // Each match read by its id as the full-text index gives them.
        let sql = format!(
            "SELECT {columns} FROM torrent_words w JOIN torrent t ON t.id = w.rowid
             WHERE torrent_words MATCH ?1{filters}"
        );
        let hits = read(c, &sql, fts.to_owned().into(), vals)?;
        let n = hits.len();
        return Ok((hits, n));
    }
    let sql = if est * 100 >= rows * DENSE_PERCENT {
        // A word in a good share of the index ("1080p"): the matches among the newest
        // torrents (the full-text index seeks to the first id asked, reads no further than
        // needed), ranked; gathering every match would cost more than the search is worth.
        // The newest ids holding about twice the matches wanted, by the word's share.
        let window = (NEWEST * 2 * rows / est.max(1)).max(NEWEST);
        let from = (rows - window).max(0);
        format!(
            "SELECT {columns} FROM (SELECT rowid AS id FROM torrent_words
                 WHERE torrent_words MATCH ?1 AND rowid >= {from} LIMIT {NEWEST}) m
             JOIN torrent t ON t.id = m.id WHERE 1{filters}"
        )
    } else {
        // A common word: the most seen torrents first, read through their index until enough
        // match (the matches' ids gathered once into a set).
        format!(
            "SELECT {columns} FROM torrent t INDEXED BY torrent_seen
             WHERE t.id IN (SELECT rowid FROM torrent_words WHERE torrent_words MATCH ?1){filters}
             ORDER BY t.times_seen DESC LIMIT {POPULAR}"
        )
    };
    let hits = read(c, &sql, fts.to_owned().into(), vals)?;
    Ok((hits, est as usize))
}

/// The columns read: the files' names only when a phrase is checked against them.
fn columns(with_paths: bool) -> String {
    COLUMNS.replace("t.paths", if with_paths { "t.paths" } else { "''" })
}

/// Names that hold each piece of text (scripts without spaces, which the words can't cut): the
/// most seen torrents first.
fn by_text(c: &Connection, inside: &[String], f: &Filters) -> Result<Vec<Candidate>, IndexError> {
    let (filters, vals) = filter_sql(f);
    let n = vals.len();
    let likes: Vec<String> = (0..inside.len())
        .map(|i| format!(" AND t.name LIKE ?{} ESCAPE '\\'", n + 2 + i))
        .collect();
    let sql = format!(
        "SELECT {COLUMNS} FROM torrent t INDEXED BY torrent_seen WHERE ?1 = ?1{filters}{}
         ORDER BY t.times_seen DESC LIMIT {POPULAR}",
        likes.concat()
    );
    let mut vals = vals;
    for t in inside {
        let escaped = t
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        vals.push(format!("%{escaped}%").into());
    }
    read(c, &sql, 0i64.into(), vals)
}

/// The most seen torrents read for a word's start typed alone, at most (a letter few names
/// hold reads them all: about 20 ms at a million torrents).
const SCAN: i64 = 20_000;

/// Names with a word starting with `start` (one or two letters typed, nothing else): the most
/// seen torrents first, read through their index until [`POPULAR`] hold one ([`SCAN`] read at
/// most, whatever the filters), and how many would in all (by the share of those read).
fn by_start(
    c: &Connection,
    start: &str,
    f: &Filters,
) -> Result<(Vec<Candidate>, usize), IndexError> {
    let (filters, vals) = filter_sql(f);
    // The filters as a column: every row read counts, passing or not.
    let sql = format!(
        "SELECT {}, (?1 = ?1{filters}) FROM (SELECT id FROM torrent INDEXED BY torrent_seen
             ORDER BY times_seen DESC LIMIT {SCAN}) s JOIN torrent t ON t.id = s.id",
        columns(false)
    );
    let mut s = c.prepare_cached(&sql)?;
    let mut params: Vec<rusqlite::types::Value> = vec![0i64.into()];
    params.extend(vals);
    let stopped = |e: rusqlite::Error| match e {
        e if interrupted(&e) => IndexError::Stopped,
        e => IndexError::Sql(e),
    };
    let (mut read, mut out) = (0i64, Vec::new());
    let mut rows = s.query(rusqlite::params_from_iter(params))?;
    while let Some(row) = rows.next().map_err(stopped)? {
        read += 1;
        if !row.get::<_, bool>(13).unwrap_or(false) {
            continue;
        }
        let Ok(hit) = hit_of(row) else { continue };
        if holds_start(&hit.name, start) {
            out.push((hit, String::new()));
            if out.len() as i64 == POPULAR {
                break;
            }
        }
    }
    drop(rows);
    if read < SCAN && (out.len() as i64) < POPULAR {
        // Every torrent read.
        let n = out.len();
        return Ok((out, n));
    }
    let all: i64 = c
        .prepare_cached("SELECT coalesce(max(id), 0) FROM torrent")?
        .query_row([], |r| r.get(0))?;
    let n = out.len();
    Ok((out, ((n as i64 * all) / read.max(1)).max(n as i64) as usize))
}

/// Whether a word of `text` starts with `start` (lower case, as the query's words), the case
/// and the accents of the text's own letters set aside, as the full-text index sets them.
fn holds_start(text: &str, start: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric()).any(|w| {
        let mut letters = w.chars().flat_map(char::to_lowercase).map(bare);
        start.chars().map(bare).all(|c| letters.next() == Some(c))
    })
}

/// A Latin letter without its accent (lower case), as the full-text index reads it.
fn bare(c: char) -> char {
    const ACCENTED: [(&str, char); 19] = [
        ("àáâãäåāăą", 'a'),
        ("çćĉċč", 'c'),
        ("ďđ", 'd'),
        ("èéêëēĕėęě", 'e'),
        ("ĝğġģ", 'g'),
        ("ĥħ", 'h'),
        ("ìíîïĩīĭįı", 'i'),
        ("ĵ", 'j'),
        ("ķ", 'k'),
        ("ĺļľŀł", 'l'),
        ("ñńņň", 'n'),
        ("òóôõöøōŏő", 'o'),
        ("ŕŗř", 'r'),
        ("śŝşš", 's'),
        ("ţťŧ", 't'),
        ("ùúûüũūŭůűų", 'u'),
        ("ŵ", 'w'),
        ("ýÿŷ", 'y'),
        ("źżž", 'z'),
    ];
    if c.is_ascii() {
        return c;
    }
    ACCENTED
        .iter()
        .find(|(from, _)| from.contains(c))
        .map_or(c, |(_, to)| *to)
}

/// The ranking (also of the sources' results, `rank_text`): a name holding every word counts
/// four times one whose files hold some, more when the words come in the order typed and the
/// name starts with the first, a little more for a short name; then how often the DHT named it
/// and how big its swarm was.
pub fn rank(hits: &mut [Hit], words: &[String]) {
    let phrase = words.join(" ");
    for h in hits.iter_mut() {
        let name = normalized(&h.name);
        let name_words: Vec<&str> = name.split(' ').filter(|w| !w.is_empty()).collect();
        let in_name = words
            .iter()
            .filter(|w| name_words.iter().any(|n| n.starts_with(w.as_str())))
            .count();
        let mut score = 1.0;
        if !words.is_empty() {
            score *= 1.0 + 3.0 * in_name as f64 / words.len() as f64;
        }
        if words.len() > 1 && name.contains(&phrase) {
            score *= 1.5;
        }
        if words.first().is_some_and(|w| {
            name_words
                .first()
                .is_some_and(|n| n.starts_with(w.as_str()))
        }) {
            score *= 1.2;
        }
        score *= 1.0 + 4.0 / (4.0 + name_words.len() as f64);
        let popularity = 1.0
            + 0.25 * (h.times_seen as f64).ln_1p()
            + 0.15 * (h.seeds.unwrap_or(0) as f64).ln_1p();
        h.score = score * popularity;
    }
}

/// [`rank`] for what the person typed.
pub fn rank_text(hits: &mut [Hit], text: &str) {
    rank(hits, &query::parse(text).words);
}

pub fn sort(hits: &mut [Hit], order: Order, descending: bool) {
    use std::cmp::Ordering;
    let by: fn(&Hit, &Hit) -> Ordering = match order {
        Order::Relevance => |a, b| b.score.total_cmp(&a.score),
        Order::Name => |a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then(a.name.cmp(&b.name))
        },
        // The biggest first.
        Order::Size => |a, b| b.size.cmp(&a.size),
        Order::Added => |a, b| b.added.cmp(&a.added),
        Order::Seeds => |a, b| {
            b.seeds
                .unwrap_or(0)
                .cmp(&a.seeds.unwrap_or(0))
                .then(b.times_seen.cmp(&a.times_seen))
        },
    };
    hits.sort_by(|a, b| {
        let o = by(a, b).then(b.score.total_cmp(&a.score));
        if descending { o.reverse() } else { o }
    });
}
