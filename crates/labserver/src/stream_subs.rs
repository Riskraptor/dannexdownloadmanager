//! The subtitles of a `/tube` stream (`subs=1`), as a site's player gets them: the master playlist
//! names a playlist for each language, each of those its WebVTT files. English comes in three
//! short files on the stream's clock, a line said across a border in both of them; German in
//! one; the files of the French ones are gone (404).

/// How long one of the English files is, in seconds.
const EACH: u32 = 6;

/// The master playlist's lines for them; `query` goes on to their playlists.
pub(crate) fn media(query: &str) -> String {
    [("English", "en"), ("Deutsch", "de"), ("Français", "fr")]
        .iter()
        .map(|(name, code)| {
            format!(
                "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME=\"{name}\",LANGUAGE=\"{code}\",\
                 AUTOSELECT=YES,URI=\"subs_{code}.m3u8?{query}\"\n"
            )
        })
        .collect()
}

/// `subs_{code}.m3u8`, `subs_{code}_{n}.vtt`: its type and text; None: there is none.
pub(crate) fn file(name: &str) -> Option<(&'static str, String)> {
    let name = name.strip_prefix("subs_")?;
    if let Some(code) = name.strip_suffix(".m3u8") {
        let n = match code {
            "en" => 3,
            "de" | "fr" => 1,
            _ => return None,
        };
        let mut text = format!(
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:{EACH}\n#EXT-X-PLAYLIST-TYPE:VOD\n"
        );
        for i in 0..n {
            text += &format!("#EXTINF:{EACH}.000,\nsubs_{code}_{i}.vtt\n");
        }
        text += "#EXT-X-ENDLIST\n";
        return Some(("application/vnd.apple.mpegurl", text));
    }
    let (code, n) = name.strip_suffix(".vtt")?.split_once('_')?;
    let n: u32 = n.parse().ok()?;
    let text = match (code, n) {
        ("en", 0) => "00:01.000 --> 00:03.000\nThe first <i>line</i>.\n\n\
                      00:05.000 --> 00:07.000\nAcross the border.\n"
            .to_owned(),
        ("en", 1) => "00:00.000 --> 00:01.000\nAcross the border.\n\n\
                      00:02.000 --> 00:04.000\n<v Guide>The second line.\n"
            .to_owned(),
        ("en", 2) => "00:01.000 --> 00:02.000\nThe end.\n".to_owned(),
        ("de", 0) => {
            return Some((
                "text/vtt",
                "WEBVTT\n\n00:00:01.000 --> 00:00:03.000\nDie erste Zeile.\n".into(),
            ));
        }
        _ => return None,
    };
    // Its times begin at 0 in each file: where that is, the stream's clock says (90 kHz).
    let clock = 900_000 + u64::from(n * EACH) * 90_000;
    Some((
        "text/vtt",
        format!("WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:{clock},LOCAL:00:00:00.000\n\n{text}"),
    ))
}
