//! Which waiting download a new link is: the same file name (the site's own naming, without the
//! number DDM gave a second copy), the same size, and the same version when both servers say
//! which (ETag, Last-Modified).

use mdm_engine::state::Validators;

/// A download waiting for a new address, as matching knows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    pub id: u64,
    pub name: String,
    pub size: Option<u64>,
    pub validators: Validators,
}

/// A new link, as its server (or the browser) described it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// Its file's name: the server's (Content-Disposition), else the browser's, else the
    /// address's.
    pub name: Option<String>,
    pub size: Option<u64>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

/// What a new link is to the waiting downloads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The same file as download `id`'s: it takes the new address and goes on.
    Take(u64),
    /// A file of the same name as download `id`'s, of another size (`theirs`, the link's; `ours`,
    /// the download's): asked about.
    Differs { id: u64, theirs: u64, ours: u64 },
    /// None of theirs: it goes on as a new download.
    No,
}

/// Below this, a size alone says too little to take a link that doesn't name its file.
const SIZE_ALONE: u64 = 256 * 1024;

/// What `seen` is to the downloads `waiting` (oldest first). The same name and size take it;
/// so does the same size with the same version (ETag or Last-Modified); or the same size alone
/// when the link doesn't name its file (a script's address, `download.php?id=…`), the size is
/// no small one and only one waiting download has it. The same name of another size is asked
/// about. `only`: the link was given for that download (pasted for it): the same size takes it,
/// a size unknown too.
pub fn verdict(waiting: &[Known], seen: &Seen, only: Option<u64>) -> Verdict {
    let mut differs = None;
    let candidates = waiting.iter().filter(|w| only.is_none_or(|id| w.id == id));
    let named = seen.name.as_deref().filter(|n| names_a_file(n));
    let mut by_size = Vec::new();
    for w in candidates {
        let same_name = named.is_some_and(|n| same_name(n, &w.name));
        match (w.size, seen.size) {
            (Some(ours), Some(theirs)) if ours == theirs => {
                if same_name || only.is_some() || same_version(&w.validators, seen) {
                    return Verdict::Take(w.id);
                }
                by_size.push(w);
            }
            (Some(ours), Some(theirs)) => {
                if (same_name || only.is_some()) && differs.is_none() {
                    differs = Some(Verdict::Differs {
                        id: w.id,
                        theirs,
                        ours,
                    });
                }
            }
            // A size not known on one side: its name (or the person's word) says.
            _ => {
                if only.is_some() || (same_name && w.size.is_none()) {
                    return Verdict::Take(w.id);
                }
            }
        }
    }
    // The same size alone: a link that doesn't name its file, one download of that size.
    if named.is_none()
        && let [w] = by_size[..]
        && w.size.is_some_and(|s| s >= SIZE_ALONE)
        && waiting.iter().filter(|o| o.size == w.size).count() == 1
    {
        return Verdict::Take(w.id);
    }
    differs.unwrap_or(Verdict::No)
}

/// Both servers name the same version: the same strong ETag, or the same Last-Modified.
fn same_version(ours: &Validators, seen: &Seen) -> bool {
    let strong = |e: &str| !e.starts_with("W/");
    let etag = matches!((&ours.etag, &seen.etag), (Some(a), Some(b)) if a == b && strong(a));
    let date = matches!((&ours.last_modified, &seen.last_modified), (Some(a), Some(b)) if a == b);
    etag || date
}

/// Whether `name` names a file (`movie.mkv`), not a server's script (`download.php`, `get`):
/// a link named so says nothing of its file by its name.
pub fn names_a_file(name: &str) -> bool {
    let Some((stem, ext)) = name.trim().rsplit_once('.') else {
        return false;
    };
    let script = [
        "php", "asp", "aspx", "cgi", "jsp", "do", "action", "pl", "py", "html", "htm",
    ];
    !stem.is_empty()
        && !ext.is_empty()
        && ext.len() <= 8
        && !script.iter().any(|s| ext.eq_ignore_ascii_case(s))
}

/// The same file name, letters' case aside, without the ` (2)` DDM gives a second copy of a
/// name (`a (2).zip` is `a.zip`'s), and as DDM would save it (characters a file name can't hold
/// replaced).
pub fn same_name(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        let s = mdm_engine::naming::sanitize(s.trim());
        unnumbered(&s).to_lowercase()
    };
    norm(a) == norm(b)
}

/// `name` without the ` (N)` before its extension that DDM adds to a taken name.
fn unnumbered(name: &str) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, Some(e)),
        _ => (name, None),
    };
    let stem = match stem.strip_suffix(')').and_then(|s| s.rsplit_once(" (")) {
        Some((base, n))
            if !base.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) =>
        {
            base
        }
        _ => stem,
    };
    match ext {
        Some(e) => format!("{stem}.{e}"),
        None => stem.to_owned(),
    }
}
