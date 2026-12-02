//! A search: the torrents whose names or files' names hold every word, as filtered, ranked by
//! how well they match (the name counts four times a file's name), how often they were seen in
//! the DHT and how big their swarm was, then sorted as the person asks.

use super::*;

/// The candidates read from the full-text index before ranking: the best matches by words
/// alone, enough for any page of results.
const CANDIDATES: i64 = 2_000;

/// The results handed back.
pub const MAX_RESULTS: usize = 500;

/// The columns a result is read from (`hit_of`).
pub(crate) const COLUMNS: &str = "t.id, t.hash, t.name, t.size, t.files, t.kind, t.adult, \
     t.verified, t.added, t.seen, t.times_seen, t.seeds, t.leechers, t.checked";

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
}

impl Eq for Hit {}

pub(crate) fn hit_of(r: &rusqlite::Row, score: f64) -> rusqlite::Result<Hit> {
    let hash: Vec<u8> = r.get(1)?;
    Ok(Hit {
        id: r.get(0)?,
        hash: Id::from_slice(&hash).unwrap_or_default(),
        name: r.get(2)?,
        size: r.get::<_, i64>(3)?.max(0) as u64,
        files: r.get::<_, i64>(4)?.max(0) as u64,
        kind: Kind::from_code(r.get(5)?),
        adult: r.get(6)?,
        verified: r.get(7)?,
        added: r.get(8)?,
        seen: r.get(9)?,
        times_seen: r.get::<_, i64>(10)?.clamp(0, u32::MAX as i64) as u32,
        seeds: r.get(11)?,
        leechers: r.get(12)?,
        checked: r.get(13)?,
        score,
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
    /// All the matches, before the results were cut at [`MAX_RESULTS`].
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
        let q = query::parse(text);
        if q.fts.is_none() && q.inside.is_empty() {
            return Ok(Results::default());
        }
        let r = self.reader.lock().unwrap();
        let mut hits = match &q.fts {
            Some(fts) => by_words(&r, fts, filters)?,
            None => Vec::new(),
        };
        if !q.inside.is_empty() {
            let inside = by_text(&r, &q.inside, filters)?;
            if q.fts.is_some() {
                // Both: the word matches that also hold the text.
                let keep: std::collections::HashSet<i64> = inside.iter().map(|h| h.id).collect();
                hits.retain(|h| keep.contains(&h.id));
            } else {
                hits = inside;
            }
        }
        drop(r);
        rank(&mut hits, &q.words);
        sort(&mut hits, order, descending);
        let total = hits.len();
        hits.truncate(MAX_RESULTS);
        Ok(Results { hits, total })
    }
}

/// The filters as SQL, after `?1` (the query); their values in order.
fn filter_sql(f: &Filters) -> (String, Vec<rusqlite::types::Value>) {
    use rusqlite::types::Value as V;
    let mut sql = String::new();
    let mut vals: Vec<V> = Vec::new();
    if !f.kinds.is_empty() {
        let codes: Vec<String> = f.kinds.iter().map(|k| k.code().to_string()).collect();
        sql.push_str(&format!(" AND t.kind IN ({})", codes.join(",")));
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
        sql.push_str(" AND t.adult = 0");
    }
    (sql, vals)
}

fn by_words(c: &Connection, fts: &str, f: &Filters) -> Result<Vec<Hit>, IndexError> {
    let (filters, vals) = filter_sql(f);
    let sql = format!(
        "SELECT {COLUMNS}, bm25(words, 4.0, 1.0) AS score FROM words
         JOIN torrents t ON t.id = words.rowid
         WHERE words MATCH ?1{filters} ORDER BY score LIMIT {CANDIDATES}"
    );
    let mut s = c.prepare_cached(&sql)?;
    let mut params: Vec<rusqlite::types::Value> = vec![fts.to_owned().into()];
    params.extend(vals);
    let rows = s.query_map(rusqlite::params_from_iter(params), |row| {
        // bm25 is lower for better matches: turned around.
        let bm25: f64 = row.get(14)?;
        hit_of(row, -bm25)
    })?;
    Ok(rows.filter_map(Result::ok).collect())
}

/// Names that hold each piece of text (scripts without spaces, which FTS5's words can't cut).
fn by_text(c: &Connection, inside: &[String], f: &Filters) -> Result<Vec<Hit>, IndexError> {
    let (filters, vals) = filter_sql(f);
    let n = vals.len();
    let likes: Vec<String> = (0..inside.len())
        .map(|i| format!(" AND t.name LIKE ?{} ESCAPE '\\'", n + 2 + i))
        .collect();
    let sql = format!(
        "SELECT {COLUMNS} FROM torrents t WHERE ?1 = ?1{filters}{} LIMIT {CANDIDATES}",
        likes.concat()
    );
    let mut params: Vec<rusqlite::types::Value> = vec![0i64.into()];
    params.extend(vals);
    for t in inside {
        let escaped = t
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        params.push(format!("%{escaped}%").into());
    }
    let mut s = c.prepare_cached(&sql)?;
    let rows = s.query_map(rusqlite::params_from_iter(params), |row| hit_of(row, 1.0))?;
    Ok(rows.filter_map(Result::ok).collect())
}

/// The ranking: the words' match, raised for a name that holds every word (a file's name
/// matching is weaker), for a torrent seen often in the DHT and for a big swarm.
fn rank(hits: &mut [Hit], words: &[String]) {
    for h in hits.iter_mut() {
        let name = h.name.to_lowercase();
        let name_words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).collect();
        let in_name = words
            .iter()
            .filter(|w| name_words.iter().any(|n| n.starts_with(w.as_str())))
            .count();
        let all_in_name = !words.is_empty() && in_name == words.len();
        let mut score = h.score.max(0.01);
        if all_in_name {
            score *= 2.0;
            // The words in the order typed, next to each other: the name itself.
            if name.contains(&words.join(" ")) || name.contains(&words.join(".")) {
                score *= 1.3;
            }
        }
        let popularity = 1.0
            + 0.15 * (h.times_seen as f64).ln_1p()
            + 0.10 * (h.seeds.unwrap_or(0) as f64).ln_1p();
        h.score = score * popularity;
    }
}

fn sort(hits: &mut [Hit], order: Order, descending: bool) {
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
