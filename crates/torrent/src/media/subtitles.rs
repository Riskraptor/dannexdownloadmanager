//! Subtitles: a file's language from its name, and the ones that go with each video (beside it,
//! in a folder named after it or its episode).

use super::*;

/// A subtitle file's language, from its name ("Movie.en.srt", "2_English.srt", "Show.S01E01.FR.srt",
/// "Movie.pt-BR.forced.srt"): an ISO 639-1 code such as "en". None when the name gives none.
pub fn subtitle_language(path: &Path) -> Option<&'static str> {
    const LANGS: &[(&str, &[&str])] = &[
        ("en", &["en", "eng", "english"]),
        (
            "fr",
            &[
                "fr",
                "fre",
                "fra",
                "french",
                "francais",
                "français",
                "vff",
                "vf",
            ],
        ),
        (
            "es",
            &[
                "es",
                "spa",
                "spanish",
                "espanol",
                "español",
                "castellano",
                "latino",
            ],
        ),
        (
            "pt",
            &["pt", "por", "portuguese", "ptbr", "brazilian", "português"],
        ),
        ("de", &["de", "ger", "deu", "german", "deutsch"]),
        ("it", &["it", "ita", "italian", "italiano"]),
        ("nl", &["nl", "dut", "nld", "dutch", "nederlands"]),
        ("ru", &["ru", "rus", "russian", "русский"]),
        ("ar", &["ar", "ara", "arabic", "العربية"]),
        (
            "zh",
            &["zh", "chi", "zho", "chinese", "chs", "cht", "简体", "繁體"],
        ),
        ("ja", &["ja", "jpn", "japanese", "日本語"]),
        ("ko", &["ko", "kor", "korean"]),
        ("tr", &["tr", "tur", "turkish"]),
        ("pl", &["pl", "pol", "polish"]),
        ("sv", &["sv", "swe", "swedish"]),
        ("da", &["da", "dan", "danish"]),
        ("fi", &["fi", "fin", "finnish"]),
        ("no", &["no", "nor", "norwegian", "nob"]),
        ("hi", &["hi", "hin", "hindi"]),
        ("id", &["id", "ind", "indonesian"]),
        ("vi", &["vi", "vie", "vietnamese"]),
        ("he", &["he", "heb", "hebrew"]),
        ("el", &["el", "gre", "ell", "greek"]),
        ("cs", &["cs", "cze", "ces", "czech"]),
        ("hu", &["hu", "hun", "hungarian"]),
        ("ro", &["ro", "rum", "ron", "romanian"]),
        ("uk", &["uk", "ukr", "ukrainian"]),
        ("fa", &["fa", "per", "fas", "persian", "farsi"]),
        ("th", &["th", "tha", "thai"]),
        ("ms", &["ms", "may", "msa", "malay"]),
        ("bn", &["bn", "ben", "bengali"]),
        ("sw", &["sw", "swa", "swahili"]),
    ];
    // Words that follow a language and say what kind of subtitle it is.
    const FLAGS: &[&str] = &[
        "forced", "sdh", "hi", "cc", "full", "signs", "songs", "default",
    ];
    let stem = path.file_stem()?.to_string_lossy();
    let w = words(&stem);
    // The language is usually the name's last words: "Movie.2019.1080p.en.srt",
    // "3_English.srt", "Movie.en.forced.srt", "Movie.pt-BR.srt".
    let lang = |word: &str| {
        LANGS
            .iter()
            .find(|(_, names)| names.contains(&word))
            .map(|(code, _)| *code)
    };
    let last = w.len().saturating_sub(4);
    for k in (last..w.len()).rev() {
        // A word saying what kind of subtitle it is, after the language ("en.hi": hearing
        // impaired, not Hindi; "en.forced").
        if FLAGS.contains(&w[k].as_str()) && k > 0 && lang(&w[k - 1]).is_some() {
            continue;
        }
        // "pt-BR": "br" isn't a language, "pt" is.
        if let Some(code) = lang(&w[k]) {
            return Some(code);
        }
    }
    None
}

/// The episode a subtitle names, by its name or its folder ("Subs/Show.S01E01/2_English.srt",
/// "Subs/S01E01/English.srt").
pub(super) fn subtitle_episode(path: &Path) -> Option<Episode> {
    episode(path).or_else(|| {
        let folder = path.parent()?.file_name()?.to_string_lossy();
        episode(Path::new(&format!("{folder}.srt")))
    })
}

/// The subtitle files that go with the video `video` (indexes into `files`): beside it with its
/// name ("Movie.mkv", "Movie.en.srt"), in a "Subs" folder named after it, or naming its episode;
/// for a torrent of one video, every subtitle in it. English first, then by name.
pub fn subtitles_for(video: usize, files: &[FileEntry]) -> Vec<usize> {
    let Some(v) = files.get(video) else {
        return Vec::new();
    };
    let stem = v
        .path
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let ep = episode(&v.path);
    let videos = files
        .iter()
        .filter(|f| !f.padding && kind(&f.path) == Kind::Video && !is_extra(&f.path))
        .count();
    let mut subs: Vec<usize> = (0..files.len())
        .filter(|&i| !files[i].padding && kind(&files[i].path) == Kind::Subtitle)
        .filter(|&i| {
            let p = &files[i].path;
            let name = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let in_named_folder = p
                .parent()
                .is_some_and(|f| f.iter().any(|c| c.to_string_lossy().to_lowercase() == stem));
            (!stem.is_empty() && name.starts_with(&stem))
                || in_named_folder
                || (ep.is_some() && subtitle_episode(p) == ep)
                || videos <= 1
        })
        .collect();
    subs.sort_by(|&a, &b| {
        let la = subtitle_language(&files[a].path) != Some("en");
        let lb = subtitle_language(&files[b].path) != Some("en");
        la.cmp(&lb).then_with(|| {
            natural_cmp(
                &files[a].path.to_string_lossy(),
                &files[b].path.to_string_lossy(),
            )
        })
    });
    subs
}
