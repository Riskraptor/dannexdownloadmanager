//! What this DDM offers its paired DDMs: the files in its own download list, nothing else (the
//! app hands them over as the list changes), and how another DDM's question is matched to one of
//! them: the same size, and the same address (the one given or where it led, with the same
//! `ETag` and `Last-Modified` when both know them), or the same SHA-256.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use url::Url;

/// A file in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Where it is (or will be, while it downloads).
    pub path: PathBuf,
    /// The address it was added with.
    pub url: Url,
    pub size: u64,
    /// Finished and in place (else downloading: its running download says what it holds).
    pub complete: bool,
    /// Its SHA-256 (lowercase hex), once the safety checks read it.
    pub sha256: Option<String>,
}

/// Another DDM's question: the file it downloads.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ask {
    pub url: String,
    #[serde(default)]
    pub final_url: String,
    pub size: u64,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub modified: Option<String>,
    /// Its SHA-256 when known (lowercase hex).
    #[serde(default)]
    pub sha256: Option<String>,
}

/// An address without its fragment, as compared.
fn norm(u: &str) -> Option<String> {
    let mut u = Url::parse(u.trim()).ok()?;
    u.set_fragment(None);
    matches!(u.scheme(), "http" | "https" | "ftp" | "ftps").then(|| u.to_string())
}

/// Whether `ask` is `entry`'s file. `running`: what its download says, while it runs (its
/// addresses and validators).
pub fn matches(entry: &Entry, running: Option<&mdm_engine::sharing::Facts>, ask: &Ask) -> bool {
    if ask.size == 0 || entry.size != ask.size {
        return false;
    }
    let hash = |h: &Option<String>| h.as_deref().map(str::to_ascii_lowercase);
    if let (Some(a), Some(b)) = (hash(&ask.sha256), hash(&entry.sha256)) {
        return a == b;
    }
    let asked: Vec<String> = [ask.url.as_str(), ask.final_url.as_str()]
        .iter()
        .filter_map(|u| norm(u))
        .collect();
    let mut ours = vec![entry.url.to_string()];
    if let Some(r) = running {
        ours.push(r.url.to_string());
        ours.push(r.final_url.to_string());
    }
    let ours: Vec<String> = ours.iter().filter_map(|u| norm(u)).collect();
    if !asked.iter().any(|a| ours.contains(a)) {
        return false;
    }
    // The same version of it, where both know.
    if let Some(r) = running {
        let differ =
            |a: &Option<String>, b: &Option<String>| matches!((a, b), (Some(x), Some(y)) if x != y);
        if differ(&ask.modified, &r.modified) {
            return false;
        }
        if differ(&ask.etag, &r.etag) && !(ask.modified.is_some() && ask.modified == r.modified) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Entry {
        Entry {
            path: "C:/Downloads/ubuntu.iso".into(),
            url: "https://releases.example/ubuntu.iso".parse().unwrap(),
            size: 5_000_000_000,
            complete: true,
            sha256: None,
        }
    }

    fn ask(url: &str, size: u64) -> Ask {
        Ask {
            url: url.into(),
            size,
            ..Default::default()
        }
    }

    #[test]
    fn the_same_address_and_size() {
        let e = entry();
        assert!(matches(
            &e,
            None,
            &ask("https://releases.example/ubuntu.iso", e.size)
        ));
        assert!(matches(
            &e,
            None,
            &ask("https://releases.example/ubuntu.iso#x", e.size)
        ));
        assert!(!matches(
            &e,
            None,
            &ask("https://releases.example/ubuntu.iso", 1)
        ));
        assert!(!matches(
            &e,
            None,
            &ask("https://other.example/ubuntu.iso", e.size)
        ));
        assert!(!matches(
            &e,
            None,
            &ask("file:///C:/Downloads/ubuntu.iso", e.size)
        ));
        // Where it led.
        let a = Ask {
            url: "https://get.example/latest".into(),
            final_url: "https://releases.example/ubuntu.iso".into(),
            ..ask("", e.size)
        };
        assert!(matches(&e, None, &a));
    }

    #[test]
    fn or_the_same_hash() {
        let e = Entry {
            sha256: Some("AB".repeat(32)),
            ..entry()
        };
        let mut a = ask("https://mirror.example/x.iso", e.size);
        a.sha256 = Some("ab".repeat(32));
        assert!(matches(&e, None, &a), "another address, the same hash");
        a.url = e.url.to_string();
        a.sha256 = Some("cd".repeat(32));
        assert!(!matches(&e, None, &a), "the same address, another hash");
    }

    #[test]
    fn a_running_download_matches_its_version() {
        let mut e = entry();
        e.complete = false;
        let r = mdm_engine::sharing::Facts {
            url: e.url.clone(),
            final_url: "https://cdn.example/u.iso".parse().unwrap(),
            size: e.size,
            etag: Some("\"v1\"".into()),
            modified: Some("Mon, 01 Jan 2024 00:00:00 GMT".into()),
        };
        let mut a = ask("https://cdn.example/u.iso", e.size);
        assert!(matches(&e, Some(&r), &a));
        a.etag = Some("\"v2\"".into());
        assert!(!matches(&e, Some(&r), &a), "another ETag");
        a.modified = r.modified.clone();
        assert!(
            matches(&e, Some(&r), &a),
            "the same date: a CDN node's own ETag"
        );
        a.modified = Some("Tue, 02 Jan 2024 00:00:00 GMT".into());
        assert!(!matches(&e, Some(&r), &a), "another date");
    }
}
