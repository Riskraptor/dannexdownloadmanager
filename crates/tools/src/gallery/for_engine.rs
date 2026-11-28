//! Which listed files DDM's engine downloads, into which place in the gallery's folder, and why
//! gallery-dl keeps the others.

use super::*;

/// Why gallery-dl downloads a listed file itself rather than DDM's engine (#769).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Why {
    /// A video it hands to yt-dlp (`ytdl:`).
    Delegated,
    /// A text it writes itself (`text:`).
    Text,
    /// An address of another kind than the web's.
    Scheme(String),
    /// Its type, so its extension, comes from the server.
    NoExtension,
    /// Its place isn't in the gallery's folder.
    Outside,
    /// gallery-dl gave no address for it (its line came without one).
    Unlisted,
    /// DDM's engine couldn't download it (its words).
    Refused(String),
}

impl Why {
    /// For the download's log (English, as gallery-dl's own lines).
    pub(super) fn english(&self) -> String {
        match self {
            Why::Delegated => "a video it hands to yt-dlp".into(),
            Why::Text => "a text it writes".into(),
            Why::Scheme(s) => format!("an address of its own ({s}:)"),
            Why::NoExtension => "its type comes from the server".into(),
            Why::Outside => "its place is outside the gallery's folder".into(),
            Why::Unlisted => "gallery-dl gave no address for it".into(),
            Why::Refused(e) => format!("DDM's downloader couldn't download it: {e}"),
        }
    }
}

/// A listed file as DDM's engine downloads it (#769).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineFile {
    pub url: Url,
    /// Its place in the gallery's folder: gallery-dl's own.
    pub dest: PathBuf,
    /// gallery-dl's headers for it, and the gallery's site as the page it comes from
    /// (`Referer`, as gallery-dl's own requests and a browser's say) unless they name another.
    pub headers: Vec<(String, String)>,
}

/// Listed file `l` as DDM's engine downloads it into `folder` for the gallery at `page`, or why
/// gallery-dl downloads it itself.
pub(super) fn classify(l: &Listed, folder: &Path, page: &Url) -> Result<EngineFile, Why> {
    let dest = within(folder, &l.path).ok_or(Why::Outside)?;
    let scheme = l
        .url
        .split_once(':')
        .map_or("", |(s, _)| s)
        .to_ascii_lowercase();
    match scheme.as_str() {
        "http" | "https" => {}
        "ytdl" => return Err(Why::Delegated),
        "text" => return Err(Why::Text),
        _ => return Err(Why::Scheme(scheme)),
    }
    let url = Url::parse(&l.url).map_err(|_| Why::Unlisted)?;
    if l.extension.trim().is_empty() {
        return Err(Why::NoExtension);
    }
    let mut headers = l.headers.clone();
    let origin = page.origin();
    if origin.is_tuple()
        && !headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("referer"))
    {
        headers.push((
            "Referer".into(),
            format!("{}/", origin.ascii_serialization()),
        ));
    }
    Ok(EngineFile { url, dest, headers })
}

/// A path as the file system tells paths apart: letter case and the slash's direction aside on
/// Windows.
pub(super) fn key(p: &Path) -> String {
    let s = p.to_string_lossy();
    if cfg!(windows) {
        s.replace('/', "\\").to_lowercase()
    } else {
        s.into_owned()
    }
}

/// gallery-dl's `path` for a file as a place in `folder`: `folder` and the part of the path past
/// it (letter case aside on Windows), else the file's name in `folder`; never a place that
/// climbs out of it (`..`) or names a root.
pub(super) fn within(folder: &Path, path: &Path) -> Option<PathBuf> {
    let text = path.to_string_lossy();
    let path = Path::new(text.strip_prefix(r"\\?\").unwrap_or(&text));
    let n = folder.components().count();
    let same =
        |a: Component, b: Component| key(Path::new(a.as_os_str())) == key(Path::new(b.as_os_str()));
    let rel: PathBuf = match path.strip_prefix(folder) {
        Ok(rel) => rel.to_owned(),
        Err(_)
            if path.components().count() > n
                && path
                    .components()
                    .zip(folder.components())
                    .all(|(a, b)| same(a, b)) =>
        {
            path.components().skip(n).collect()
        }
        Err(_) => PathBuf::from(path.file_name()?),
    };
    let plain = rel.components().next().is_some()
        && rel
            .components()
            .all(|c| matches!(c, Component::Normal(n) if kept_as_named(n)));
    plain.then(|| folder.join(rel))
}

/// Whether the system keeps a file or folder of this name as written. On Windows, not one with
/// a `:` (another stream of a file), ending in a dot or a space (dropped from the name), or a
/// device's (`CON`, `NUL`, `COM1`, … with any extension): gallery-dl's own rules for names keep
/// them out, but a name it was told to keep as the site gives it goes to gallery-dl instead.
fn kept_as_named(name: &std::ffi::OsStr) -> bool {
    if !cfg!(windows) {
        return true;
    }
    let name = name.to_string_lossy();
    if name.contains(':') || name.ends_with(['.', ' ']) {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let numbered = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| {
            (n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
                || matches!(n, "\u{b9}" | "\u{b2}" | "\u{b3}")
        });
    let device = numbered
        || matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        );
    !device
}

/// A file's name, for the log.
pub(super) fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}
