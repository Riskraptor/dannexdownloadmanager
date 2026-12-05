//! What a gallery download asks gallery-dl: whether it reads an address, the gallery's name, its
//! arguments to list the files for DDM's engine or download them itself, the browser's context.

use super::*;

/// Whether gallery-dl has a way to read `url` (a gallery, a user's page, a post…). Asked
/// offline: its extractors are matched against the address, nothing is fetched (`-E`, about a
/// second, most of it the program starting).
pub fn handles(tool: &Installed, url: &str) -> Result<bool, ProcError> {
    let cmd = proc::gallery_dl(tool, &["--extractor-info".into()], url)?;
    match proc::output(cmd, "gallery-dl", Duration::from_secs(30)) {
        Ok(_) => Ok(true),
        // Its words since 1.24, and before (#236: a distribution's may be that old).
        Err(ProcError::Failed { message, .. })
            if message.contains("Unsupported URL")
                || message.contains("No suitable extractor found") =>
        {
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

/// A gallery's name, for its folder and its row: its site and the address's last part
/// (`commons.wikimedia.org - Category_Birds`), else its site; safe as a folder name.
pub fn name_of(page: &url::Url) -> String {
    let last = page
        .path_segments()
        .and_then(|mut s| s.rfind(|s| !s.is_empty()))
        .map(|s| {
            percent_encoding::percent_decode_str(s)
                .decode_utf8_lossy()
                .replace('_', " ")
        });
    let host = page
        .host_str()
        .unwrap_or("gallery")
        .trim_start_matches("www.");
    let name = match last {
        Some(l) => format!("{host} - {l}"),
        None => host.to_owned(),
    };
    mdm_engine::naming::sanitize(&name)
}

/// What a gallery download is asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ask {
    /// At most this many files, the first ones gallery-dl lists (on most sites the newest).
    pub limit: Option<u64>,
    /// Bytes/s, for the files gallery-dl downloads itself (#708: it takes a limit only as it
    /// starts). DDM's engine keeps to the gallery's own limit instead (#769: its options'
    /// `speed_limit`, then [`GalleryJob::set_speed_limit`]).
    pub rate: Option<u64>,
}

/// What `--print` writes for each file gallery-dl would save (#769; its `file` event, once the
/// path is made; with `--no-download` nothing is written): `MDMG`, then as JSON (`!j`),
/// separated by tabs (JSON writes a tab inside a value as `\t`): its address (`url-metadata`),
/// its path (`path-metadata`: the PathFormat's `path`, the line gallery-dl prints once it has
/// saved a file), its extension (empty when gallery-dl learns it from the server) and the HTTP
/// headers its extractor wants for it (`_http_headers`; `null`, or `None`, when there are none).
pub const LISTED: &str = "MDMG\t{gdl_url!j}\t{gdl_path.path!j}\t{extension!j}\t{_http_headers!j}";

/// gallery-dl's arguments to list a gallery's files in `folder` for DDM's engine (#769):
/// nothing downloaded and nothing slept for (`--sleep` waits before each file, downloaded or
/// not). Both spellings of the metadata options: newer releases call them `metadata-url` and
/// `metadata-path`, and a release ignores a name it doesn't know.
pub fn listing_args(folder: &Path, ask: &Ask) -> Vec<String> {
    let mut a: Vec<String> = vec![
        "--directory".into(),
        folder.to_string_lossy().into_owned(),
        "--no-download".into(),
        "--print".into(),
        format!("file:{LISTED}"),
    ];
    for (key, name) in [
        ("url-metadata", "gdl_url"),
        ("metadata-url", "gdl_url"),
        ("path-metadata", "gdl_path"),
        ("metadata-path", "gdl_path"),
    ] {
        a.extend(["-o".into(), format!("{key}={name}")]);
    }
    a.extend(range(ask));
    a
}

/// `--range 1-N`, for at most `ask.limit` files.
fn range(ask: &Ask) -> Vec<String> {
    ask.limit
        .filter(|n| *n > 0)
        .map(|n| vec!["--range".into(), format!("1-{n}")])
        .unwrap_or_default()
}

/// gallery-dl's arguments to download a gallery's files into `folder` itself (all of them, or
/// those DDM's engine left it: it skips every file already there), at most `rate` bytes/s.
pub(super) fn download_args(folder: &Path, ask: &Ask, rate: Option<u64>) -> Vec<String> {
    let mut a: Vec<String> = vec![
        // The files right in `folder` (the gallery's own), not in subfolders of the site's.
        "--directory".into(),
        folder.to_string_lossy().into_owned(),
        // One file a second at most: gentle with the sites (Wikimedia answers 429 to
        // faster tools) and with the person's line.
        "--sleep".into(),
        "1".into(),
    ];
    a.extend(range(ask));
    if let Some(r) = rate.filter(|r| *r > 0) {
        a.extend(["--limit-rate".into(), r.to_string()]);
    }
    a
}

/// The browser's context (`FromBrowser::args`, made for yt-dlp) as gallery-dl takes it: its
/// cookies, and its User-Agent or DDM's (`--user-agent`, or `-o user-agent=…` before 1.24); no
/// Referer, which gallery-dl has no option for.
pub(crate) fn browser_args(theirs: Vec<String>, accepts: Accepts) -> Vec<String> {
    let mut out = Vec::new();
    let mut agent = None;
    let mut theirs = theirs.into_iter();
    while let Some(a) = theirs.next() {
        match a.as_str() {
            "--referer" => {
                theirs.next();
            }
            "--user-agent" => agent = theirs.next(),
            "--cookies" => {
                out.push(a);
                out.extend(theirs.next());
            }
            _ => out.push(a),
        }
    }
    let agent = agent.unwrap_or_else(|| USER_AGENT.to_owned());
    if accepts.user_agent {
        out.extend(["--user-agent".into(), agent]);
    } else {
        out.extend(["-o".into(), format!("user-agent={agent}")]);
    }
    out
}
