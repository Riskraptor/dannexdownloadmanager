//! The same file downloaded from elsewhere: the downloads of this DDM register the file they get
//! (its name, size and address) while they run and for a while after, and a new download of a
//! file of that name and size learns the other address as a candidate. It is proven like any
//! other (the same bytes as its own server's, or the file's hash) before it is used, and asked
//! without the other download's cookies or logins (they never enter this table).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::header::HeaderMap;
use url::Url;

use super::{Candidate, Origin};

/// How long a finished download's address stays known.
const KEPT: Duration = Duration::from_secs(600);

/// The most addresses kept.
const MOST: usize = 256;

struct Entry {
    id: u64,
    name: String,
    size: u64,
    url: Url,
    /// None while the download runs; then when it is forgotten.
    until: Option<Instant>,
}

static TABLE: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// A running download's entry: forgotten `KEPT` after this is dropped.
pub(crate) struct Registered(u64);

impl Drop for Registered {
    fn drop(&mut self) {
        let mut t = TABLE.lock().unwrap();
        if let Some(e) = t.iter_mut().find(|e| e.id == self.0) {
            e.until = Some(Instant::now() + KEPT);
        }
    }
}

/// `url` serves file `name` of `size` bytes (an address with a login in it is never kept).
pub(crate) fn register(name: &str, size: u64, url: &Url) -> Option<Registered> {
    if name.is_empty()
        || size == 0
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(url.scheme(), "http" | "https")
    {
        return None;
    }
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut t = TABLE.lock().unwrap();
    let now = Instant::now();
    t.retain(|e| e.until.is_none_or(|u| u > now));
    if t.len() >= MOST {
        t.remove(0);
    }
    t.push(Entry {
        id,
        name: name.to_lowercase(),
        size,
        url: url.clone(),
        until: None,
    });
    Some(Registered(id))
}

/// Other addresses known for file `name` of `size` bytes, none on `own_host`.
pub(crate) fn lookup(name: &str, size: u64, own_host: &str) -> Vec<Candidate> {
    let name = name.to_lowercase();
    let now = Instant::now();
    let t = TABLE.lock().unwrap();
    let mut seen = std::collections::HashSet::new();
    t.iter()
        .filter(|e| e.until.is_none_or(|u| u > now))
        .filter(|e| e.size == size && e.name == name)
        .filter(|e| {
            e.url
                .host_str()
                .is_some_and(|h| !h.eq_ignore_ascii_case(own_host))
        })
        .filter(|e| seen.insert(e.url.as_str().to_owned()))
        .map(|e| Candidate {
            url: e.url.clone(),
            origin: Origin::Elsewhere,
            priority: 500,
            country: None,
            headers: HeaderMap::new(),
            needs_hash: false,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_file_elsewhere_is_found_by_name_and_size() {
        let a: Url = "https://one.example/files/Report-2026.pdf?token=1"
            .parse()
            .unwrap();
        let b: Url = "https://two.example/Report-2026.pdf".parse().unwrap();
        let ra = register("Report-2026.pdf", 7_000_001, &a).unwrap();
        let _rb = register("report-2026.pdf", 7_000_001, &b).unwrap();
        let found = lookup("Report-2026.pdf", 7_000_001, "two.example");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].url, a);
        assert!(
            lookup("Report-2026.pdf", 7_000_002, "x.example").is_empty(),
            "size"
        );
        assert!(
            lookup("Other.pdf", 7_000_001, "x.example").is_empty(),
            "name"
        );
        // Kept a while after it ends.
        drop(ra);
        assert_eq!(lookup("Report-2026.pdf", 7_000_001, "two.example").len(), 1);
        // A login in the address: never kept.
        let secret: Url = "https://u:p@three.example/Report-2026.pdf".parse().unwrap();
        assert!(register("Report-2026.pdf", 7_000_001, &secret).is_none());
    }
}
