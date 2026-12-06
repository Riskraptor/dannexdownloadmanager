//! The formats a run's engine downloads, chosen by DDM on the page at hand
//! ([`crate::resolve::select`]) and written as yt-dlp's own choice would be (`-O "%()j"`: the
//! formats, the file each goes to): no helper process between a pick and its first bytes. What
//! DDM can't decide as yt-dlp would is left to yt-dlp ([`choose`]), as before.

use super::*;
use crate::resolve::{Selected, Undecided};

/// What a run's formats are chosen with: the selector yt-dlp is given (after `files_first` and
/// `stereo_first`), the file's folder and name without its extension, and whether ffmpeg merges
/// a picture and its sound into an MP4 (`--merge-output-format mp4`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pick {
    pub(crate) selector: String,
    pub(crate) dir: PathBuf,
    pub(crate) stem: String,
    pub(crate) merge: bool,
}

/// yt-dlp's words when the page offers nothing the selector takes (supervise.rs reads them: the
/// nearest quality below is tried then).
pub(super) const UNAVAILABLE: &str = "Requested format is not available";

impl Pick {
    /// The same pick with another selector (a format asked for by its id).
    pub(super) fn with(&self, selector: &str) -> Pick {
        Pick {
            selector: selector.to_owned(),
            ..self.clone()
        }
    }

    /// `dir/<stem>.<ext>`, as yt-dlp names it from `-o dir/<stem>.%(ext)s`; undecided where
    /// yt-dlp would change the name (Windows: a character a file name can't hold, or a name
    /// ending in a dot or a space, becomes `#`).
    fn file(&self, ext: &str) -> Result<PathBuf, Undecided> {
        if cfg!(windows) {
            let odd = |part: &str| {
                part.contains(['<', '>', ':', '"', '|', '?', '*', '/', '\\'])
                    || part.ends_with(['.', ' '])
            };
            let dir_odd = self.dir.components().any(|c| match c {
                std::path::Component::Normal(p) => odd(&p.to_string_lossy()),
                std::path::Component::CurDir | std::path::Component::ParentDir => true,
                _ => false,
            });
            if dir_odd || odd(&self.stem) {
                return Err(Undecided("a file name the helper would change".into()));
            }
        }
        if ext.is_empty() || ext.contains(['/', '\\']) {
            return Err(Undecided("a format without a type".into()));
        }
        Ok(self.dir.join(format!("{}.{ext}", self.stem)))
    }
}

/// The page's own fields a choice carries for the engine (`streams::plan` reads whether it is
/// live).
const PAGE_FIELDS: [&str; 5] = ["id", "title", "is_live", "live_status", "was_live"];

/// yt-dlp's choice on `page` for `pick`, made by DDM: the chosen format's fields (or the merged
/// ones in `requested_formats`), `ext` and `filename`. Err(Some): DDM's answer is that the page
/// offers nothing the selector takes ([`UNAVAILABLE`]); Err(None) with the reason: yt-dlp
/// decides.
pub(super) fn here(page: &Value, pick: &Pick) -> Result<Value, Result<String, Undecided>> {
    let selected = crate::resolve::select(page, &pick.selector).map_err(Err)?;
    let mut chosen = serde_json::Map::new();
    for k in PAGE_FIELDS {
        if let Some(v) = page.get(k).filter(|v| !v.is_null()) {
            chosen.insert(k.to_owned(), v.clone());
        }
    }
    match selected {
        Selected::Unavailable => return Err(Ok(UNAVAILABLE.to_owned())),
        Selected::One(f) => {
            let Some(fields) = f.as_object() else {
                return Err(Err(Undecided("a format that isn't one".into())));
            };
            for (k, v) in fields {
                // A page that is its own format (no list) carries its formats' list as nothing.
                if k != "formats" {
                    chosen.insert(k.clone(), v.clone());
                }
            }
            let ext = f.get("ext").and_then(Value::as_str).unwrap_or("");
            let file = pick.file(ext).map_err(Err)?;
            chosen.insert(
                "filename".into(),
                file.to_string_lossy().into_owned().into(),
            );
        }
        Selected::Merged(fs) => {
            // Without ffmpeg yt-dlp keeps the streams apart under names of its own: its choice.
            if !pick.merge {
                return Err(Err(Undecided("streams to merge without ffmpeg".into())));
            }
            let ids: Vec<&str> = fs
                .iter()
                .map(|f| f.get("format_id").and_then(Value::as_str).unwrap_or(""))
                .collect();
            if fs.iter().any(|f| {
                f.get("ext")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty)
            }) {
                return Err(Err(Undecided("a format without a type".into())));
            }
            chosen.insert("format_id".into(), ids.join("+").into());
            chosen.insert("ext".into(), "mp4".into());
            chosen.insert(
                "requested_formats".into(),
                Value::Array(fs.into_iter().cloned().collect()),
            );
            let file = pick.file("mp4").map_err(Err)?;
            chosen.insert(
                "filename".into(),
                file.to_string_lossy().into_owned().into(),
            );
        }
    }
    Ok(Value::Object(chosen))
}

/// The choice on the page at hand (`page`): DDM's ([`here`]), else yt-dlp's ([`choose`], with
/// the run's `args`, on the page written into `file` for it). Said in DDM's log, with its time.
pub(super) fn chosen(
    exe: &Path,
    args: &[String],
    pick: &Pick,
    page: &Value,
    file: &mut InfoFile,
) -> Result<Value, String> {
    let t = Instant::now();
    match here(page, pick) {
        Ok(c) => {
            // Outside the log's macro, whose own `Value` would stand for serde_json's.
            let ids = c.get("format_id").and_then(Value::as_str).unwrap_or("?");
            tracing::info!(
                "start time: video: formats {ids} chosen by DDM in {} ms",
                t.elapsed().as_millis()
            );
            Ok(c)
        }
        Err(Ok(unavailable)) => Err(unavailable),
        Err(Err(Undecided(why))) => {
            let c = choose(exe, args, &file.of(page)?);
            tracing::info!(
                "start time: video: formats chosen by the helper in {} ms ({why})",
                t.elapsed().as_millis()
            );
            c
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(selector: &str, merge: bool) -> Pick {
        Pick {
            selector: selector.into(),
            dir: std::env::temp_dir().join("videos"),
            stem: "A talk".into(),
            merge,
        }
    }

    fn page() -> Value {
        serde_json::json!({
            "id": "t", "title": "Talk", "is_live": false, "formats": [
                {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2",
                 "url": "https://s.example/a", "protocol": "https", "filesize": 10},
                {"format_id": "18", "ext": "mp4", "vcodec": "avc1", "acodec": "mp4a.40.2",
                 "url": "https://s.example/b", "protocol": "https", "filesize": 30},
                {"format_id": "137", "ext": "mp4", "vcodec": "avc1", "acodec": "none",
                 "url": "https://s.example/v", "protocol": "https", "filesize": 20}]
        })
    }

    #[test]
    fn a_merge_is_written_as_the_helper_writes_it() {
        let c = here(&page(), &pick("bv*+ba/b", true)).unwrap();
        assert_eq!(c["format_id"], "137+140");
        assert_eq!(c["ext"], "mp4");
        let file = std::env::temp_dir().join("videos").join("A talk.mp4");
        assert_eq!(c["filename"].as_str().unwrap(), file.to_string_lossy());
        assert_eq!(c["is_live"], false);
        let plan = crate::streams::plan(&c).unwrap();
        assert_eq!(plan.output, file);
        assert_eq!(
            plan.streams
                .iter()
                .map(|s| s.path.file_name().unwrap().to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            ["A talk.f137.mp4", "A talk.f140.m4a"]
        );
        assert_eq!(plan.total(), Some(30));
    }

    #[test]
    fn one_format_keeps_its_own_type() {
        let c = here(&page(), &pick("ba", true)).unwrap();
        assert_eq!(c["format_id"], "140");
        assert!(c["filename"].as_str().unwrap().ends_with("A talk.m4a"));
        assert!(c.get("formats").is_none());
        let plan = crate::streams::plan(&c).unwrap();
        assert_eq!(plan.streams.len(), 1);
        assert_eq!(plan.streams[0].url.as_str(), "https://s.example/a");
    }

    #[test]
    fn what_ddm_leaves_to_the_helper() {
        // Without ffmpeg, a merge is yt-dlp's (it keeps the streams apart).
        assert!(matches!(here(&page(), &pick("bv*+ba", false)), Err(Err(_))));
        // Nothing the selector takes: DDM's own answer, in yt-dlp's words.
        assert_eq!(
            here(&page(), &pick("bv*[height=4320]+ba", true)).unwrap_err(),
            Ok(UNAVAILABLE.to_owned())
        );
        // A regular expression is the helper's.
        assert!(matches!(
            here(&page(), &pick("b[format_id~=1]", true)),
            Err(Err(_))
        ));
        if cfg!(windows) {
            let mut p = pick("b", true);
            p.stem = "Ends in a dot.".into();
            assert!(matches!(here(&page(), &p), Err(Err(_))));
        }
    }

    #[test]
    fn a_live_page_stays_live() {
        let mut p = page();
        p["is_live"] = true.into();
        let c = here(&p, &pick("b", true)).unwrap();
        assert_eq!(
            crate::streams::plan(&c).unwrap_err(),
            crate::streams::Helper::Live
        );
    }
}
