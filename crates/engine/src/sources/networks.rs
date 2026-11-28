//! Known mirror networks: projects whose files are copied, path for path, to many servers, with a
//! public list of those servers. A download from one of them (its address, a redirect on the way,
//! or where it ended) is recognised here (`plan`), its list read (`candidates`, pure), and the
//! published hash file beside it read (`hash_in`) when the project has one. The formats were
//! read from the lists themselves (2026-11-28); every parser is tested on a sample of its own.
//!
//! - SourceForge: `sourceforge.net/settings/mirror_choices` (its mirrors' names, each serving
//!   `NAME.dl.sourceforge.net/project/...`)
//! - Apache: `www.apache.org/dyn/closer.lua?as_json=1`; each release's `.sha512` beside it
//! - Fedora: MirrorManager's `mirrorlist?path=` (every mirror's address of the file)
//! - Debian: the mirror masterlist (archive and CD images); `SHA256SUMS` beside CD images
//! - Ubuntu's archive: `mirrors.ubuntu.com/mirrors.txt` (the mirrors of the asker's country)
//! - Arch Linux: `archlinux.org/mirrorlist`; `sha256sums.txt` beside the ISO
//! - GNU: `www.gnu.org/prep/ftp.html`
//! - kernel.org: its own servers (`cdn.kernel.org`, `mirrors.edge.kernel.org`);
//!   `sha256sums.asc` beside the releases
//! - mirrorbits redirectors (VideoLAN, Kodi, LibreELEC): `?mirrorlist` and `?sha256`
//! - MirrorBrain and MirrorCache redirectors (openSUSE, LibreOffice): the `.meta4` beside the
//!   file, mirrors and hashes in one

use reqwest::header::HeaderMap;
use url::Url;

use super::{Candidate, Origin, links};
use crate::verify::{Algo, Hash};

/// How a network's list is read (`candidates`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListKind {
    /// The file's address on each mirror, one per line (`#` comments): Fedora's.
    Lines,
    /// Each mirror's base address, one per line: Ubuntu's.
    Bases,
    /// Apache's `closer.lua` JSON.
    ApacheJson,
    /// SourceForge's mirror choices page.
    SourceForge,
    /// Debian's masterlist, for its archive or its CD images.
    Debian(DebianTree),
    /// Arch Linux's mirrorlist.
    Arch,
    /// GNU's mirror page.
    Gnu,
    /// A mirrorbits redirector's `?mirrorlist` page.
    Mirrorbits,
    /// No list: these bases (kernel.org's own servers), or none (a Metalink says).
    Fixed(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DebianTree {
    Archive,
    CdImage,
}

/// How to find a recognised download's mirrors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    /// The network, for the log.
    pub(crate) network: &'static str,
    /// Where its list is (none: `ListKind::Fixed`).
    pub(crate) list: Option<Url>,
    pub(crate) kind: ListKind,
    /// The file's path in the network's tree (no leading `/`), after each mirror's base.
    pub(crate) rel: String,
    /// The project's published hash file for it, on its own server.
    pub(crate) hash_file: Option<Url>,
    /// A Metalink document of it (MirrorBrain, MirrorCache).
    pub(crate) metalink: Option<Url>,
}

/// The first network one of `urls` belongs to: the download's address, the redirects it went
/// through and where it ended, read from the last (the server closest to the file) back.
pub(crate) fn plan(urls: &[Url]) -> Option<Plan> {
    let recognisers: [fn(&Url) -> Option<Plan>; 10] = [
        mirrorbrain,
        mirrorbits,
        sourceforge,
        apache,
        fedora,
        debian,
        ubuntu,
        arch,
        gnu,
        kernel,
    ];
    urls.iter()
        .rev()
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .find_map(|u| recognisers.iter().find_map(|f| f(u)))
}

fn host(u: &Url) -> String {
    u.host_str().unwrap_or("").to_ascii_lowercase()
}

/// `u` with its query replaced by `q` (none when empty) and no fragment.
fn with_query(u: &Url, q: &str) -> Url {
    let mut u = u.clone();
    u.set_query((!q.is_empty()).then_some(q));
    u.set_fragment(None);
    u
}

/// The file `name` beside `u` (same folder), its query dropped.
fn beside(u: &Url, name: &str) -> Option<Url> {
    let mut u = with_query(u, "");
    u.path_segments_mut().ok()?.pop().push(name);
    Some(u)
}

fn last_segment(u: &Url) -> &str {
    u.path_segments()
        .and_then(|mut s| s.next_back())
        .unwrap_or("")
}

fn decode(s: &str) -> String {
    percent_encoding::percent_decode_str(s)
        .decode_utf8_lossy()
        .into_owned()
}

/// MirrorBrain and MirrorCache: a Metalink of every file beside it (`FILE.meta4`), with its
/// mirrors and hashes; on the last address of that server (it renames aliases first).
fn mirrorbrain(u: &Url) -> Option<Plan> {
    let h = host(u);
    if !matches!(
        h.as_str(),
        "download.opensuse.org" | "download.documentfoundation.org"
    ) || u.path().ends_with('/')
        || u.path().ends_with(".meta4")
    {
        return None;
    }
    let mut meta = with_query(u, "");
    meta.set_path(&format!("{}.meta4", u.path()));
    Some(Plan {
        network: "MirrorBrain",
        list: None,
        kind: ListKind::Fixed(&[]),
        rel: u.path().trim_start_matches('/').to_owned(),
        hash_file: None,
        metalink: Some(meta),
    })
}

/// mirrorbits redirectors: `?mirrorlist` lists every mirror's address of the file, `?sha256`
/// its hash.
fn mirrorbits(u: &Url) -> Option<Plan> {
    let h = host(u);
    if !matches!(
        h.as_str(),
        "get.videolan.org" | "mirrors.kodi.tv" | "releases.libreelec.tv"
    ) || u.path().ends_with('/')
    {
        return None;
    }
    Some(Plan {
        network: "mirrorbits",
        list: Some(with_query(u, "mirrorlist")),
        kind: ListKind::Mirrorbits,
        rel: u.path().trim_start_matches('/').to_owned(),
        hash_file: Some(with_query(u, "sha256")),
        metalink: None,
    })
}

fn sourceforge(u: &Url) -> Option<Plan> {
    let h = host(u);
    let segs: Vec<&str> = u.path_segments()?.collect();
    let (project, rest): (&str, Vec<&str>) = if h == "downloads.sourceforge.net"
        || h == "download.sourceforge.net"
        || h.ends_with(".dl.sourceforge.net")
    {
        match segs.as_slice() {
            ["project", p, rest @ ..] if !rest.is_empty() => (p, rest.to_vec()),
            _ => return None,
        }
    } else if h == "sourceforge.net" || h == "www.sourceforge.net" {
        match segs.as_slice() {
            ["projects", p, "files", rest @ .., "download"] if !rest.is_empty() => {
                (p, rest.to_vec())
            }
            _ => return None,
        }
    } else {
        return None;
    };
    let rest = rest.join("/");
    if project.is_empty() || rest.is_empty() {
        return None;
    }
    let mut list: Url = "https://sourceforge.net/settings/mirror_choices"
        .parse()
        .ok()?;
    list.query_pairs_mut()
        .append_pair("projectname", &decode(project))
        .append_pair("filename", &decode(&rest));
    Some(Plan {
        network: "SourceForge",
        list: Some(list),
        kind: ListKind::SourceForge,
        rel: format!("project/{project}/{rest}"),
        hash_file: None,
        metalink: None,
    })
}

fn apache(u: &Url) -> Option<Plan> {
    let h = host(u);
    let path = u.path();
    let (rel, archive) = match h.as_str() {
        "downloads.apache.org" | "dlcdn.apache.org" => {
            (path.trim_start_matches('/').to_owned(), false)
        }
        "archive.apache.org" => (path.strip_prefix("/dist/")?.to_owned(), true),
        "www.apache.org" | "apache.org" if path.starts_with("/dist/") => {
            (path.strip_prefix("/dist/")?.to_owned(), false)
        }
        "www.apache.org" | "apache.org" | "closer.apache.org"
            if path.starts_with("/dyn/closer") =>
        {
            let p = u.query_pairs().find(|(k, _)| k == "path")?.1.into_owned();
            (p.trim_start_matches('/').to_owned(), false)
        }
        _ => return None,
    };
    let lower = rel.to_ascii_lowercase();
    if rel.is_empty()
        || rel.ends_with('/')
        || [".sha512", ".sha256", ".sha1", ".md5", ".asc", ".sig"]
            .iter()
            .any(|e| lower.ends_with(e))
    {
        return None;
    }
    let mut list: Url = "https://www.apache.org/dyn/closer.lua".parse().ok()?;
    list.query_pairs_mut()
        .append_pair("path", &decode(&rel))
        .append_pair("as_json", "1");
    let origin = if archive {
        "https://archive.apache.org/dist/"
    } else {
        "https://downloads.apache.org/"
    };
    Some(Plan {
        network: "Apache",
        list: Some(list),
        kind: ListKind::ApacheJson,
        hash_file: Url::parse(origin)
            .ok()
            .and_then(|o| o.join(&format!("{rel}.sha512")).ok()),
        rel,
        metalink: None,
    })
}

fn fedora(u: &Url) -> Option<Plan> {
    let h = host(u);
    if !matches!(
        h.as_str(),
        "download.fedoraproject.org" | "dl.fedoraproject.org"
    ) {
        return None;
    }
    let path = u.path().strip_prefix("/pub/")?;
    if path.is_empty() || path.ends_with('/') {
        return None;
    }
    let mut list: Url = "https://mirrors.fedoraproject.org/mirrorlist"
        .parse()
        .ok()?;
    list.query_pairs_mut()
        .append_pair("path", &format!("pub/{}", decode(path)));
    Some(Plan {
        network: "Fedora",
        list: Some(list),
        kind: ListKind::Lines,
        rel: format!("pub/{path}"),
        hash_file: None,
        metalink: None,
    })
}

fn debian(u: &Url) -> Option<Plan> {
    let h = host(u);
    let debian_host = matches!(
        h.as_str(),
        "deb.debian.org"
            | "ftp.debian.org"
            | "http.debian.net"
            | "cdimage.debian.org"
            | "get.debian.org"
    ) || (h.starts_with("ftp.")
        && h.ends_with(".debian.org")
        && h.len() == "ftp.xx.debian.org".len());
    if !debian_host {
        return None;
    }
    let path = u.path();
    let (tree, rel) = match path.strip_prefix("/debian-cd/") {
        Some(r) => (DebianTree::CdImage, r),
        None => (DebianTree::Archive, path.strip_prefix("/debian/")?),
    };
    if rel.is_empty() || rel.ends_with('/') {
        return None;
    }
    Some(Plan {
        network: "Debian",
        list: "https://mirror-master.debian.org/status/Mirrors.masterlist"
            .parse()
            .ok(),
        kind: ListKind::Debian(tree),
        rel: rel.to_owned(),
        hash_file: (tree == DebianTree::CdImage)
            .then(|| beside(u, "SHA256SUMS"))
            .flatten(),
        metalink: None,
    })
}

fn ubuntu(u: &Url) -> Option<Plan> {
    let h = host(u);
    if h != "archive.ubuntu.com" && !h.ends_with(".archive.ubuntu.com") {
        return None;
    }
    let rel = u.path().strip_prefix("/ubuntu/")?;
    if rel.is_empty() || rel.ends_with('/') {
        return None;
    }
    Some(Plan {
        network: "Ubuntu",
        list: "http://mirrors.ubuntu.com/mirrors.txt".parse().ok(),
        kind: ListKind::Bases,
        rel: rel.to_owned(),
        hash_file: None,
        metalink: None,
    })
}

fn arch(u: &Url) -> Option<Plan> {
    let h = host(u);
    let path = u.path();
    let rel = if h.ends_with(".pkgbuild.com") || h == "mirror.pkgbuild.com" {
        path.trim_start_matches('/')
    } else {
        path.split_once("/archlinux/")?.1
    };
    // The ISO, or a repository's package (`core/os/x86_64/...`): not any path that happens to
    // hold "archlinux".
    let segs: Vec<&str> = rel.split('/').collect();
    let looks = match segs.as_slice() {
        ["iso", _, f] => !f.is_empty(),
        [_, "os", _, f] => !f.is_empty(),
        _ => false,
    };
    if !looks {
        return None;
    }
    Some(Plan {
        network: "Arch Linux",
        list: "https://archlinux.org/mirrorlist/?country=all&protocol=https&protocol=http&use_mirror_status=on"
            .parse()
            .ok(),
        kind: ListKind::Arch,
        rel: rel.to_owned(),
        hash_file: rel
            .starts_with("iso/")
            .then(|| beside(u, "sha256sums.txt"))
            .flatten(),
        metalink: None,
    })
}

fn gnu(u: &Url) -> Option<Plan> {
    let h = host(u);
    let rel = match h.as_str() {
        "ftp.gnu.org" => u.path().strip_prefix("/gnu/")?,
        "ftpmirror.gnu.org" => u.path().trim_start_matches('/'),
        _ => return None,
    };
    if rel.is_empty() || rel.ends_with('/') || rel.ends_with(".sig") {
        return None;
    }
    Some(Plan {
        network: "GNU",
        list: "https://www.gnu.org/prep/ftp.html".parse().ok(),
        kind: ListKind::Gnu,
        rel: rel.to_owned(),
        hash_file: None,
        metalink: None,
    })
}

/// kernel.org's own servers hold the same tree: the CDN and the edge mirrors.
const KERNEL_HOSTS: &[&str] = &[
    "https://cdn.kernel.org/",
    "https://mirrors.edge.kernel.org/",
];

fn kernel(u: &Url) -> Option<Plan> {
    let h = host(u);
    if !matches!(
        h.as_str(),
        "cdn.kernel.org" | "mirrors.edge.kernel.org" | "www.kernel.org" | "kernel.org"
    ) {
        return None;
    }
    let rel = u.path().strip_prefix("/pub/")?;
    if rel.is_empty() || rel.ends_with('/') {
        return None;
    }
    let releases = rel.starts_with("linux/kernel/v");
    Some(Plan {
        network: "kernel.org",
        list: None,
        kind: ListKind::Fixed(KERNEL_HOSTS),
        rel: format!("pub/{rel}"),
        hash_file: releases.then(|| beside(u, "sha256sums.asc")).flatten(),
        metalink: None,
    })
}

/// The mirrors a network's list names for the plan's file: `list` as the network serves it.
/// Mirrors in plain http are listed too (with a published hash any will do; without one the
/// caller keeps only those as safe as the main address).
pub(crate) fn candidates(plan: &Plan, list: &str, main_scheme: &str) -> Vec<Candidate> {
    let rel = plan.rel.as_str();
    let join = |base: &str| -> Option<Url> {
        let base = if base.ends_with('/') {
            base.to_owned()
        } else {
            format!("{base}/")
        };
        Url::parse(&base).ok()?.join(rel).ok()
    };
    let mut out: Vec<(Url, Option<String>)> = Vec::new();
    match plan.kind {
        ListKind::Lines => {
            for line in list.lines().map(str::trim) {
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Ok(u) = Url::parse(line) {
                    out.push((u, None));
                }
            }
        }
        ListKind::Bases => {
            for line in list.lines().map(str::trim) {
                if !line.is_empty() && !line.starts_with('#') {
                    out.extend(join(line).map(|u| (u, None)));
                }
            }
        }
        ListKind::ApacheJson => {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(list) {
                let path = v
                    .get("path_info")
                    .and_then(|p| p.as_str())
                    .filter(|p| !p.is_empty())
                    .unwrap_or(rel)
                    .to_owned();
                let mut bases: Vec<String> = Vec::new();
                for key in ["preferred", "http", "backup"] {
                    match v.get(key) {
                        Some(serde_json::Value::String(s)) => bases.push(s.clone()),
                        Some(serde_json::Value::Array(a)) => {
                            bases.extend(a.iter().filter_map(|s| s.as_str().map(str::to_owned)));
                        }
                        _ => {}
                    }
                }
                for b in bases {
                    let b = if b.ends_with('/') { b } else { format!("{b}/") };
                    if let Some(u) = Url::parse(&b).ok().and_then(|b| b.join(&path).ok()) {
                        out.push((u, None));
                    }
                }
            }
        }
        ListKind::SourceForge => {
            for id in attr_values(list, "<li id=\"") {
                if id == "autoselect"
                    || id.is_empty()
                    || !id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    continue;
                }
                let base = format!("https://{}.dl.sourceforge.net/", id.to_ascii_lowercase());
                out.extend(join(&base).map(|u| (u, None)));
            }
        }
        ListKind::Debian(tree) => {
            for entry in debian_masterlist(list) {
                let path = match tree {
                    DebianTree::Archive => entry.archive,
                    DebianTree::CdImage => entry.cdimage,
                };
                let Some(path) = path else { continue };
                let scheme = if main_scheme == "https" {
                    "https"
                } else {
                    "http"
                };
                let base = format!("{scheme}://{}/{}", entry.site, path.trim_start_matches('/'));
                out.extend(join(&base).map(|u| (u, entry.country.clone())));
            }
        }
        ListKind::Arch => {
            for line in list.lines() {
                let line = line.trim().trim_start_matches('#').trim();
                let Some(v) = line.strip_prefix("Server") else {
                    continue;
                };
                let v = v.trim_start().trim_start_matches('=').trim();
                if let Some(base) = v.split("$repo").next().filter(|b| b.len() < v.len()) {
                    out.extend(join(base).map(|u| (u, None)));
                }
            }
        }
        ListKind::Gnu => {
            for href in attr_values(list, "href=\"") {
                let trimmed = href.trim_end_matches('/');
                if (href.starts_with("https://") || href.starts_with("http://"))
                    && trimmed.ends_with("/gnu")
                {
                    out.extend(join(trimmed).map(|u| (u, None)));
                }
            }
        }
        ListKind::Mirrorbits => {
            let name = rel.rsplit('/').next().unwrap_or("");
            let own = plan.list.as_ref().map(host).unwrap_or_default();
            for href in attr_values(list, "href=\"") {
                let href = href.replace("&amp;", "&");
                if let Ok(u) = Url::parse(&href)
                    && matches!(u.scheme(), "http" | "https")
                    && !name.is_empty()
                    && last_segment(&u) == name
                    && host(&u) != own
                {
                    out.push((u, None));
                }
            }
        }
        ListKind::Fixed(bases) => {
            for b in bases {
                out.extend(join(b).map(|u| (u, None)));
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.into_iter()
        .filter(|(u, _)| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
        .filter(|(u, _)| seen.insert(u.as_str().to_owned()))
        .enumerate()
        .map(|(i, (url, country))| Candidate {
            url,
            origin: Origin::Network,
            // The list's own order (Fedora's and Ubuntu's are sorted for the asker).
            priority: i as u32,
            country,
            headers: HeaderMap::new(),
            needs_hash: false,
        })
        .collect()
}

/// The values of an attribute that starts with `start` (`href="`, `<li id="`), up to its
/// closing quote.
fn attr_values<'a>(text: &'a str, start: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(start) {
        rest = &rest[i + start.len()..];
        let Some(end) = rest.find('"') else { break };
        out.push(&rest[..end]);
        rest = &rest[end..];
    }
    out
}

/// One mirror of Debian's masterlist.
#[derive(Debug, Default, PartialEq, Eq)]
struct DebianMirror {
    site: String,
    archive: Option<String>,
    cdimage: Option<String>,
    country: Option<String>,
}

/// Debian's masterlist (`Site:`, `Archive-http:`, `CDImage-http:`, `Country: XX Name` stanzas,
/// separated by blank lines).
fn debian_masterlist(text: &str) -> Vec<DebianMirror> {
    let mut out = Vec::new();
    let mut cur = DebianMirror::default();
    let mut flush = |cur: &mut DebianMirror| {
        if !cur.site.is_empty() && (cur.archive.is_some() || cur.cdimage.is_some()) {
            out.push(std::mem::take(cur));
        } else {
            *cur = DebianMirror::default();
        }
    };
    for line in text.lines() {
        if line.trim().is_empty() {
            flush(&mut cur);
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let v = v.trim();
        match k.trim() {
            "Site" => cur.site = v.to_ascii_lowercase(),
            "Archive-http" => cur.archive = Some(v.to_owned()),
            "CDImage-http" => cur.cdimage = Some(v.to_owned()),
            "Country" => cur.country = v.split_whitespace().next().and_then(links::country_code),
            _ => {}
        }
    }
    flush(&mut cur);
    out
}

/// The hash of file `name` in a published hash file: `SHA256SUMS`-style lines (`HEX  name`,
/// `HEX *name`), BSD's `SHA256 (name) = HEX`, Apache's `name: HEX HEX ...` (its groups may run
/// over several lines), a clear-signed list (kernel.org's), or a file holding only the hash.
/// The algorithm goes by the digest's length (CRC32 never).
pub(crate) fn hash_in(text: &str, name: &str) -> Option<Hash> {
    let is_hex = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_hexdigit());
    let names_it = |t: &str| {
        let t = t.trim_start_matches('*').trim_start_matches("./");
        t == name || t.rsplit('/').next() == Some(name)
    };
    let lines: Vec<&str> = text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        // BSD: `SHA256 (name) = HEX`.
        if let Some((left, right)) = line.split_once(") = ")
            && let Some((_, n)) = left.split_once(" (")
            && names_it(n.trim())
            && let Some(h) = digest(right.trim())
        {
            return Some(h);
        }
        // Apache's `name: HEX HEX ...`, continued on the following indented lines.
        if let Some((left, right)) = line.split_once(':')
            && names_it(left.trim())
        {
            let mut hex: String = right.split_whitespace().filter(|t| is_hex(t)).collect();
            for next in &lines[i + 1..] {
                if !next.starts_with([' ', '\t']) {
                    break;
                }
                let groups: Vec<&str> = next.split_whitespace().collect();
                if groups.is_empty() || !groups.iter().all(|t| is_hex(t)) {
                    break;
                }
                hex.extend(groups);
            }
            if let Some(h) = digest(&hex) {
                return Some(h);
            }
        }
        // `HEX  name`, `HEX *name`.
        let mut tokens = line.split_whitespace();
        if let (Some(first), Some(second)) = (tokens.next(), tokens.next())
            && names_it(second)
            && let Some(h) = digest(first)
        {
            return Some(h);
        }
    }
    // A file holding only the hash (maybe followed by a name of its own).
    let tokens: Vec<&str> = text.split_whitespace().collect();
    match tokens.as_slice() {
        [only] | [only, _] => digest(only),
        _ => None,
    }
}

/// Hex of a digest's length: MD5, SHA-1, SHA-256 or SHA-512.
fn digest(hex_text: &str) -> Option<Hash> {
    let value = hex::decode(hex_text.trim()).ok()?;
    let algo = match value.len() {
        16 => Algo::Md5,
        20 => Algo::Sha1,
        32 => Algo::Sha256,
        64 => Algo::Sha512,
        _ => return None,
    };
    Some(Hash { algo, value })
}

#[cfg(test)]
mod tests;
