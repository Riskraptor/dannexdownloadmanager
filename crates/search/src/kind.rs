//! What a torrent mostly is, from its files' types weighed by their sizes: the Search view's
//! type filter and the icon before each result. And whether its names are plainly adult, for
//! the filter that hides those (on until the person turns it off).

use serde::{Deserialize, Serialize};

use crate::info::Torrent;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Video,
    Audio,
    /// Programs, games, disk images.
    Software,
    /// Books, papers, comics.
    Document,
    Image,
    Archive,
    #[default]
    Other,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Video,
        Kind::Audio,
        Kind::Software,
        Kind::Document,
        Kind::Image,
        Kind::Archive,
        Kind::Other,
    ];

    /// The number the index keeps.
    pub fn code(self) -> i64 {
        match self {
            Kind::Video => 1,
            Kind::Audio => 2,
            Kind::Software => 3,
            Kind::Document => 4,
            Kind::Image => 5,
            Kind::Archive => 6,
            Kind::Other => 0,
        }
    }

    pub fn from_code(c: i64) -> Kind {
        Kind::ALL
            .into_iter()
            .find(|k| k.code() == c)
            .unwrap_or(Kind::Other)
    }

    /// A file's kind by its extension.
    pub fn of_path(path: &str) -> Kind {
        let ext = path
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "mkv" | "mp4" | "avi" | "m4v" | "mov" | "wmv" | "webm" | "ts" | "m2ts" | "mpg"
            | "mpeg" | "flv" | "ogv" | "vob" | "3gp" | "rmvb" | "divx" => Kind::Video,
            "mp3" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wav" | "ape" | "wv" | "alac"
            | "aiff" | "wma" | "m4b" | "dsf" | "mka" => Kind::Audio,
            "exe" | "msi" | "dmg" | "pkg" | "deb" | "rpm" | "apk" | "appimage" | "iso" | "img"
            | "bin" | "msix" | "xapk" | "nsp" | "xci" | "cso" | "wbfs" => Kind::Software,
            "pdf" | "epub" | "mobi" | "azw3" | "djvu" | "fb2" | "cbz" | "cbr" | "doc" | "docx"
            | "txt" | "chm" | "odt" | "rtf" | "xls" | "xlsx" | "ppt" | "pptx" => Kind::Document,
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "heic" | "raw"
            | "cr2" | "nef" | "psd" | "svg" => Kind::Image,
            "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "zst" | "tgz" => Kind::Archive,
            _ => Kind::Other,
        }
    }

    /// The torrent's kind: the one with the most bytes; an archive or a mix of small files
    /// counts as its biggest kind.
    pub fn of(t: &Torrent) -> Kind {
        let mut bytes = [0u64; 7];
        for f in &t.files {
            let k = Kind::of_path(&f.path);
            let i = Kind::ALL.iter().position(|x| *x == k).expect("listed");
            // At least one byte, so a list of empty files still has a kind.
            bytes[i] = bytes[i].saturating_add(f.size.max(1));
        }
        let (best, n) = bytes
            .iter()
            .enumerate()
            .max_by_key(|(_, n)| **n)
            .expect("seven kinds");
        if *n == 0 {
            return Kind::Other;
        }
        Kind::ALL[best]
    }
}

/// Words that say a torrent is adult content, whole words in its name or files' names. Plain
/// ones only: a short, unambiguous list, so ordinary films and music are never hidden.
/// ("Nude", "Erotica", "Fetish" and "Uncensored" are also songs, albums and documentaries.)
const ADULT_WORDS: &[&str] = &[
    "porn",
    "porno",
    "xxx",
    "hentai",
    "milf",
    "bdsm",
    "blowjob",
    "creampie",
    "gangbang",
    "anal",
    "cumshot",
    "handjob",
    "deepthroat",
    "bukkake",
    "femdom",
    "nsfw",
    "onlyfans",
    "sexart",
    "pornhub",
    "brazzers",
    "bangbros",
    "camgirl",
    "jav",
    "orgasm",
];

/// Whether `t`'s names are plainly adult.
pub fn adult(t: &Torrent) -> bool {
    adult_names(
        std::iter::once(t.name.as_str()).chain(t.files.iter().take(50).map(|f| f.path.as_str())),
    )
}

/// Whether any of `names` is plainly adult.
pub fn adult_names<'a>(names: impl IntoIterator<Item = &'a str>) -> bool {
    names.into_iter().any(|n| {
        n.split(|c: char| !c.is_alphanumeric())
            .any(|w| ADULT_WORDS.iter().any(|a| w.eq_ignore_ascii_case(a)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::info::File;

    fn torrent(files: &[(&str, u64)]) -> Torrent {
        Torrent {
            name: "set".into(),
            size: files.iter().map(|f| f.1).sum(),
            files: files
                .iter()
                .map(|(p, s)| File {
                    path: (*p).into(),
                    size: *s,
                })
                .collect(),
            file_count: files.len() as u64,
        }
    }

    #[test]
    fn the_biggest_kind_wins() {
        let t = torrent(&[
            ("film.MKV", 1 << 30),
            ("cover.jpg", 1 << 20),
            ("a.srt", 1 << 10),
        ]);
        assert_eq!(Kind::of(&t), Kind::Video);
        let album = torrent(&[
            ("01.flac", 30 << 20),
            ("02.flac", 30 << 20),
            ("cover.png", 5 << 20),
        ]);
        assert_eq!(Kind::of(&album), Kind::Audio);
        assert_eq!(
            Kind::of(&torrent(&[("ubuntu-24.04.iso", 6 << 30)])),
            Kind::Software
        );
        assert_eq!(Kind::of(&torrent(&[("README", 10)])), Kind::Other);
        for k in Kind::ALL {
            assert_eq!(Kind::from_code(k.code()), k);
        }
    }

    #[test]
    fn adult_names_are_whole_words() {
        let mut t = torrent(&[("Sintel.2010.1080p.mkv", 1)]);
        assert!(!adult(&t));
        t.name = "Some XXX film".into();
        assert!(adult(&t));
        // A word that merely contains one isn't.
        t.name = "Analysis of Algorithms (Javanese edition)".into();
        assert!(!adult(&t));
    }
}
