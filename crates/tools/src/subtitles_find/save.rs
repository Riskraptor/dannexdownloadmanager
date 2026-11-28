//! The subtitle written beside its video, as players and DDM's own player look for it:
//! `<video name>.<lang>.srt` ("Movie.2010.1080p.en.srt", "Show.S01E02.pt-BR.ass"). A file of
//! that name the person has (DDM didn't write it) is never replaced: the new one takes the next
//! free name ("Movie.en.2.srt").

use std::path::{Path, PathBuf};

use super::{Subtitle, langs};

/// Where a subtitle in `lang` for `video` goes (its `n`th name: 1 is the plain one).
fn nth(video: &Path, lang: &str, ext: &str, n: u32) -> PathBuf {
    let stem = video
        .file_stem()
        .map_or_else(|| "video".into(), |s| s.to_string_lossy().into_owned());
    let tag = langs::file_tag(lang);
    let name = if n <= 1 {
        format!("{stem}.{tag}.{ext}")
    } else {
        format!("{stem}.{tag}.{n}.{ext}")
    };
    video.with_file_name(name)
}

/// The plain name for a subtitle in `lang` beside `video`.
pub fn path_for(video: &Path, lang: &str, format: super::Format) -> PathBuf {
    nth(video, lang, format.ext(), 1)
}

/// Write `sub` beside `video` (a temporary file renamed into place). `ours`: whether DDM wrote
/// the file at a path before (it may be replaced). The same text already there is kept as it is.
/// Returns where it is.
pub fn save(
    video: &Path,
    sub: &Subtitle,
    ours: &dyn Fn(&Path) -> bool,
) -> std::io::Result<PathBuf> {
    let ext = sub.format.ext();
    for n in 1..=20 {
        let path = nth(video, &sub.lang, ext, n);
        match std::fs::read(&path) {
            Ok(old) if old == sub.text.as_bytes() => return Ok(path),
            Ok(_) if !ours(&path) => continue,
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        craft_atomic::atomic_write(&path, sub.text.as_bytes())?;
        return Ok(path);
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "too many subtitle files of that name",
    ))
}
