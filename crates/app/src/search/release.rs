//! What a torrent's name says beyond its title, read for the details pane: the picture's
//! quality (2160p, 1080p...), where it comes from (Blu-ray, web, a camera in a cinema), its
//! codec and HDR, the sound, the languages, the season and episode, the year. Release names
//! write these as tags between dots, dashes and brackets; only whole tags count.

/// What a name says (each when it says it).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Release {
    /// "2160p", "1080p", "720p", "480p".
    pub quality: Option<&'static str>,
    /// "Blu-ray", "Web", "TV", "DVD", or "Cam" (filmed in a cinema: poor).
    pub source: Option<&'static str>,
    pub codec: Option<&'static str>,
    pub hdr: bool,
    /// "FLAC", "DTS", "Atmos", "AAC", "MP3", "5.1".
    pub audio: Vec<&'static str>,
    /// Languages named ("Multi", "Dual audio", "French", ...), English names (shown through
    /// `crate::i18n::language_name` where there is one).
    pub languages: Vec<&'static str>,
    /// Subtitles said to be in it.
    pub subtitles: bool,
    /// "S02E05", "S02".
    pub episode: Option<String>,
    pub year: Option<u16>,
}

impl Release {
    /// Whether it is a copy filmed in a cinema (worth saying: the picture is poor).
    pub fn poor(&self) -> bool {
        self.source == Some("Cam")
    }
}

/// Reads `name`'s tags.
pub fn of(name: &str) -> Release {
    let mut r = Release::default();
    let lower = name.to_lowercase();
    let tags: Vec<&str> = lower
        .split(|c: char| !(c.is_alphanumeric() || c == '+'))
        .filter(|t| !t.is_empty())
        .collect();
    let has = |t: &str| tags.contains(&t);
    r.quality = if has("2160p") || has("4k") || has("uhd") {
        Some("2160p")
    } else if has("1080p") || has("1080i") {
        Some("1080p")
    } else if has("720p") {
        Some("720p")
    } else if has("480p") || has("576p") {
        Some("480p")
    } else {
        None
    };
    r.source = if has("cam") || has("camrip") || has("hdcam") || has("ts") || has("telesync") {
        Some("Cam")
    } else if has("bluray")
        || has("bdrip")
        || has("brrip")
        || has("remux")
        || lower.contains("blu-ray")
    {
        Some("Blu-ray")
    } else if has("webrip") || has("webdl") || lower.contains("web-dl") || has("web") {
        Some("Web")
    } else if has("hdtv") || has("pdtv") {
        Some("TV")
    } else if has("dvdrip") || has("dvd") || has("dvd5") || has("dvd9") {
        Some("DVD")
    } else {
        None
    };
    r.codec = if has("x265") || has("h265") || has("hevc") {
        Some("HEVC")
    } else if has("av1") {
        Some("AV1")
    } else if has("x264") || has("h264") || has("avc") {
        Some("H.264")
    } else if has("xvid") || has("divx") {
        Some("XviD")
    } else {
        None
    };
    r.hdr =
        has("hdr") || has("hdr10") || has("dv") || has("dovi") || lower.contains("dolby vision");
    for (tag, label) in [
        ("flac", "FLAC"),
        ("dts", "DTS"),
        ("atmos", "Atmos"),
        ("truehd", "TrueHD"),
        ("aac", "AAC"),
        ("ac3", "AC3"),
        ("mp3", "MP3"),
        ("opus", "Opus"),
    ] {
        if has(tag) && !r.audio.contains(&label) {
            r.audio.push(label);
        }
    }
    if lower.contains("5.1") || has("ddp5") {
        r.audio.push("5.1");
    }
    for (tags_of, label) in [
        (&["multi", "multisub"][..], "Multi"),
        (&["dual"][..], "Dual audio"),
        (&["french", "vf", "vff", "truefrench"][..], "French"),
        (&["german", "deutsch"][..], "German"),
        (
            &["spanish", "espanol", "castellano", "latino"][..],
            "Spanish",
        ),
        (&["italian", "ita"][..], "Italian"),
        (&["russian", "rus"][..], "Russian"),
        (&["portuguese", "dublado"][..], "Portuguese"),
        (&["hindi"][..], "Hindi"),
        (&["japanese", "jpn"][..], "Japanese"),
        (&["korean", "kor"][..], "Korean"),
        (&["chinese", "chs", "cht"][..], "Chinese"),
        (&["arabic"][..], "Arabic"),
        (&["turkish"][..], "Turkish"),
        (&["polish", "pl"][..], "Polish"),
    ] {
        if tags_of.iter().any(|t| has(t)) {
            r.languages.push(label);
        }
    }
    r.subtitles =
        has("subs") || has("subbed") || has("subtitles") || has("multisub") || has("esub");
    r.episode = tags.iter().find_map(|t| episode_of(t));
    r.year = tags
        .iter()
        .rev()
        .filter_map(|t| t.parse::<u16>().ok())
        .find(|y| (1900..=2100).contains(y));
    r
}

/// "s02e05" → "S02E05", "s02" → "S02".
fn episode_of(t: &str) -> Option<String> {
    let rest = t.strip_prefix('s')?;
    let (season, episode) = match rest.split_once('e') {
        Some((s, e)) => (s, Some(e)),
        None => (rest, None),
    };
    if season.is_empty() || season.len() > 2 || !season.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match episode {
        Some(e) if !e.is_empty() && e.len() <= 3 && e.bytes().all(|b| b.is_ascii_digit()) => {
            Some(format!("S{season:0>2}E{e:0>2}"))
        }
        Some(_) => None,
        None => Some(format!("S{season:0>2}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_release_is_read() {
        let r = of("Sintel.2010.2160p.UHD.BluRay.x265.10bit.HDR.DTS-HD.MA.5.1-GROUP");
        assert_eq!(r.quality, Some("2160p"));
        assert_eq!(r.source, Some("Blu-ray"));
        assert_eq!(r.codec, Some("HEVC"));
        assert!(r.hdr);
        assert_eq!(r.audio, ["DTS", "5.1"]);
        assert_eq!(r.year, Some(2010));
        assert!(!r.poor());
    }

    #[test]
    fn episodes_languages_and_poor_copies() {
        let r = of("Some Show S02E05 1080p WEB-DL MULTi FRENCH x264");
        assert_eq!(r.episode.as_deref(), Some("S02E05"));
        assert_eq!(r.source, Some("Web"));
        assert_eq!(r.languages, ["Multi", "French"]);
        let cam = of("New Film (2026) HDCAM");
        assert!(cam.poor());
        assert_eq!(cam.year, Some(2026));
        assert_eq!(of("Season Pack S1 720p").episode.as_deref(), Some("S01"));
    }

    #[test]
    fn only_whole_tags_count() {
        // "Its" isn't TS, "cameo" isn't a camera, "Atmosphere" isn't Atmos.
        let r = of("Its Cameo Atmosphere - Live Album");
        assert_eq!(r, Release::default());
        let music = of("Musopen - Beethoven Symphonies [FLAC]");
        assert_eq!(music.audio, ["FLAC"]);
        assert_eq!(music.quality, None);
    }
}
