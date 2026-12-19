//! What a video's download takes and keeps: its streams (where each comes from, the file it goes
//! to) and what makes the finished file of them ([`Saved`]), kept with the download so that a
//! later run goes on with the very streams it had.

use super::*;

/// What makes the finished file of the streams.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Finish {
    /// One stream: the file it makes, named for what it holds.
    One,
    /// A picture and its sound, joined by ffmpeg.
    Merge,
    /// The sound made an MP3, Opus or FLAC by ffmpeg (the choice's selector: `mp3:320`).
    Convert(String),
    /// One MPEG-TS stream put in an MP4 by ffmpeg as it is, nothing encoded again (the choice's
    /// selector: `AS_MP4` before the stream's); kept as the TS it is when that can't be done.
    Remux,
}

/// How a kept stream comes down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SavedKind {
    /// An HLS media playlist at its address.
    Hls,
    /// DASH's pieces (kept in their folder's list).
    Dash,
    /// One file.
    File,
}

/// One stream of a download, as kept.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SavedStream {
    /// Its format's id (yt-dlp's, or DDM's reading's).
    pub format_id: String,
    /// The file it comes down into.
    pub path: PathBuf,
    /// Its playlist's or its file's address (DASH: its first piece's).
    pub url: Url,
    pub kind: SavedKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exact: bool,
    /// yt-dlp's extra queries for an HLS stream's pieces and keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_key: Option<String>,
    /// The headers its requests carry; a `Cookie` among them is kept in memory only.
    #[serde(default, with = "no_cookies")]
    pub headers: Vec<(String, String)>,
    /// The browser's cookies for each host its requests go to: in memory only, as the cookie.
    #[serde(skip)]
    pub browser: Option<crate::pieces::Browser>,
}

/// Headers written without their cookies (credentials never go into the list on disk).
mod no_cookies {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(h: &[(String, String)], s: S) -> Result<S::Ok, S::Error> {
        h.iter()
            .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
            .collect::<Vec<_>>()
            .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(String, String)>, D::Error> {
        Vec::<(String, String)>::deserialize(d)
    }
}

/// A video's download as kept with it: its streams, what makes its file of them, and where they
/// came from (the stream DDM read itself, its manifest; else yt-dlp's look-up of the page).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Saved {
    /// The finished file, as it was meant (one stream's is named for what it holds at the end).
    pub output: PathBuf,
    pub streams: Vec<SavedStream>,
    pub finish: Finish,
    /// The manifest DDM read the streams from: read again when their addresses die.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest: Option<Url>,
    /// What its page gives the finished file (its chapters, a song's cover).
    #[serde(default, skip_serializing_if = "crate::video::Extras::is_empty")]
    pub extras: crate::video::Extras,
    /// The subtitles chosen of those the manifest lists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub captions: Vec<Caption>,
}

impl Saved {
    /// Whether an earlier run left anything of it on the disk (a stream whole, its pieces, its
    /// part file): only then does a run go on with it rather than look again.
    pub fn begun(&self) -> bool {
        self.streams.iter().any(|s| {
            s.path.is_file()
                || crate::pieces::folder(&s.path).is_dir()
                || mdm_engine::state::state_path(&s.path).is_file()
        })
    }

    /// Whether every stream is one DDM's engine downloads in pieces or whole (none is yt-dlp's).
    pub fn in_pieces(&self) -> bool {
        self.streams.iter().any(|s| s.kind != SavedKind::File)
    }

    /// The engine's plan for it (DASH's pieces from their folder's list; none there: asked for
    /// again as the stream starts).
    pub fn plan(&self) -> crate::streams::Plan {
        crate::streams::Plan {
            output: self.output.clone(),
            streams: self
                .streams
                .iter()
                .map(|s| crate::streams::Stream {
                    format_id: s.format_id.clone(),
                    path: s.path.clone(),
                    size: s.size,
                    exact: s.exact,
                    url: s.url.clone(),
                    headers: s.headers.clone(),
                    browser: s.browser.clone(),
                    available_at: None,
                    kind: match s.kind {
                        SavedKind::Hls => crate::streams::Kind::Hls {
                            extra: s.extra.clone(),
                            extra_key: s.extra_key.clone(),
                        },
                        SavedKind::Dash => crate::streams::Kind::Dash(
                            crate::pieces::saved_for(&s.path)
                                .map(|l| l.pieces)
                                .unwrap_or_default(),
                        ),
                        SavedKind::File => crate::streams::Kind::File { chunk: None },
                    },
                })
                .collect(),
        }
    }

    /// The engine's plan `plan` (yt-dlp's formats), kept; `merged`: its streams are joined
    /// (a picture and its sound), `convert`: the sound is converted (an MP3 choice).
    pub fn of_plan(plan: &crate::streams::Plan, convert: Option<&str>) -> Saved {
        Saved {
            output: plan.output.clone(),
            streams: plan
                .streams
                .iter()
                .map(|s| {
                    let (kind, extra, extra_key) = match &s.kind {
                        crate::streams::Kind::Hls { extra, extra_key } => {
                            (SavedKind::Hls, extra.clone(), extra_key.clone())
                        }
                        crate::streams::Kind::Dash(_) => (SavedKind::Dash, None, None),
                        crate::streams::Kind::File { .. } => (SavedKind::File, None, None),
                    };
                    SavedStream {
                        format_id: s.format_id.clone(),
                        path: s.path.clone(),
                        url: s.url.clone(),
                        kind,
                        size: s.size,
                        exact: s.exact,
                        extra,
                        extra_key,
                        headers: s.headers.clone(),
                        browser: s.browser.clone(),
                    }
                })
                .collect(),
            finish: match (convert, plan.streams.len()) {
                (Some(sel), _) => Finish::Convert(sel.to_owned()),
                (None, 1) => Finish::One,
                _ => Finish::Merge,
            },
            manifest: None,
            extras: Default::default(),
            captions: Vec::new(),
        }
    }
}

/// The streams' files beside `output` (`dir/<stem>.<ext>`): `<stem>.fddm-video.<ext>` and
/// `<stem>.fddm-audio.<ext>`, by what each is, so that a stream given anew (a refreshed address)
/// finds its pieces again.
pub fn stream_path(output: &Path, role: &str, ext: &str) -> PathBuf {
    let stem = output
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "video".into());
    output.with_file_name(format!("{stem}.fddm-{role}.{ext}"))
}

impl Read {
    /// What choice `selector` downloads into `output` (`dir/<stem>.<ext>`), with the browser's
    /// context `asked`; None for a choice this stream doesn't offer.
    pub fn saved(&self, selector: &str, output: &Path, asked: &Asked) -> Option<Saved> {
        let picked = self.pick(selector)?;
        let n = picked.formats.len();
        let streams = picked
            .formats
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let role = if n > 1 && i == 1 {
                    "audio"
                } else if f.video {
                    "video"
                } else {
                    "audio"
                };
                let ext = if f.ext.is_empty() {
                    "mp4"
                } else {
                    f.ext.as_str()
                };
                let (url, kind) = match &f.source {
                    Source::Playlist(u) => (u.clone(), SavedKind::Hls),
                    Source::File(u) => (u.clone(), SavedKind::File),
                    Source::Pieces(p) => (
                        p.first()
                            .map_or_else(|| self.manifest.clone(), |p| p.url.clone()),
                        SavedKind::Dash,
                    ),
                };
                SavedStream {
                    format_id: f.id.clone(),
                    path: stream_path(output, role, ext),
                    headers: asked.headers(&url, &self.manifest),
                    browser: asked.browser(),
                    url,
                    kind,
                    size: f.size,
                    exact: false,
                    extra: None,
                    extra_key: None,
                }
            })
            .collect();
        Some(Saved {
            output: output.to_owned(),
            streams,
            finish: picked.finish,
            manifest: Some(self.manifest.clone()),
            extras: Default::default(),
            captions: Vec::new(),
        })
    }

    /// The pieces of format `id` as reading the stream read them (DASH's; an HLS playlist's
    /// when it was read), with the playlist they came from: for its stream's first run, which
    /// takes them without asking again.
    pub fn pieces_of(&self, id: &str) -> Option<(Vec<crate::pieces::Piece>, Option<Url>)> {
        let f = self.formats.iter().find(|f| f.id == id)?;
        match (&f.source, &f.listed) {
            (Source::Pieces(p), _) => Some((p.clone(), None)),
            (Source::Playlist(u), Some(p)) => Some((p.clone(), Some(u.clone()))),
            _ => None,
        }
    }
}
