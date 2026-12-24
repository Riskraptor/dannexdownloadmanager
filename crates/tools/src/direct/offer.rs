//! A stream DDM read as the choices a person picks from (the same rows, keys and selectors as a
//! page yt-dlp read: `resolve::choices`), and the formats a choice's selector takes.

use super::*;

/// The choice of a stream taken whole, as yt-dlp's "best": its best picture with its sound.
pub const BEST: &str = "bv*+ba/b";

/// Before a stream's selector: the stream, one MPEG-TS, made an MP4 once it is whole
/// (`Finish::Remux`).
pub const AS_MP4: &str = "mp4:";

impl Read {
    /// The stream as `resolve` sees a page: its formats, worst first.
    pub fn video(&self) -> Video {
        Video {
            // A live stream is left to yt-dlp (crate::direct).
            live: false,
            title: self.title.clone(),
            duration: self.duration,
            formats: self
                .formats
                .iter()
                .map(|f| Format {
                    id: f.id.clone(),
                    ext: f.ext.clone(),
                    width: f.width,
                    height: f.height,
                    fps: f.fps,
                    video: f.video,
                    audio: f.audio,
                    size: f.size,
                    exact: false,
                    tbr: f.tbr,
                    // DDM joins the pieces itself: no ffmpeg needed for one stream.
                    hls: false,
                    channels: None,
                    vcodec: None,
                    acodec: None,
                    hdr: false,
                    language: None,
                })
                .collect(),
            subtitles: self.captions.iter().map(Caption::track).collect(),
            automatic: Vec::new(),
            language: None,
            direct: false,
            // Its title is its address's name (`title_of`), not the video's: the page's title
            // names it, as a generic page's (`page_title`), whether the stream was the player's
            // own or one the page's data named.
            generic: true,
            chapters: 0,
        }
    }

    /// The choices offered (`merge`: ffmpeg is there to join a picture and a sound, and to make
    /// MP3, Opus and FLAC), as for a page; each one's label says the type it makes, and a
    /// stream of one MPEG-TS makes a `.ts` (or an MP4 of it). A stream of one picture is offered
    /// by its type, not a quality.
    pub fn choices(&self, merge: bool) -> Vec<Choice> {
        let mut out: Vec<Choice> = crate::resolve::choices(&self.video(), merge)
            .into_iter()
            .filter_map(|mut c| {
                let p = self.pick(&c.selector)?;
                if p.finish == Finish::One
                    && let Some(f) = p.formats.first()
                    && f.ext != c.ext
                    && crate::resolve::audio_conversion(&c.selector).is_none()
                {
                    let upper = c.ext.to_uppercase();
                    c.label = c.label.replacen(&upper, &f.ext.to_uppercase(), 1);
                    c.ext = f.ext.clone();
                }
                Some(c)
            })
            .collect();
        // A stream of one picture, its sound in it (HLS or DASH with no qualities to choose
        // from): told by its type and the video's length, not a quality (no `Choice::key`: the
        // stream's own format by its ID). One in MPEG-TS: the TS it is and, with ffmpeg there,
        // the same pieces in an MP4 (nothing encoded again).
        let pictures: Vec<&DFormat> = self.formats.iter().filter(|f| f.video).collect();
        if let [one] = pictures.as_slice()
            && one.audio
            && let Some(i) = out
                .iter()
                .position(|c| c.ext == one.ext && c.key().is_none_or(|k| k.starts_with('v')))
        {
            let (size, approx) = (out[i].size, out[i].approx);
            out[i] = Choice {
                label: one.ext.to_uppercase(),
                selector: one.id.clone(),
                ext: one.ext.clone(),
                size,
                approx,
            };
            if merge && one.ext == "ts" {
                out.insert(
                    i + 1,
                    Choice {
                        label: "MP4".into(),
                        selector: format!("{AS_MP4}{}", one.id),
                        ext: "mp4".into(),
                        size,
                        approx: size.is_some(),
                    },
                );
            }
        }
        out
    }

    /// What the window's list offers: [`Read::choices`], and beside each quality that comes as
    /// MPEG-TS the same pieces in an MP4 (the browser's menu has one row for a quality).
    pub fn window_choices(&self, merge: bool) -> Vec<Choice> {
        let mut out = Vec::new();
        for c in self.choices(merge) {
            let quality = c.key().is_some_and(|k| k.starts_with('v'));
            let mp4 = (merge && quality && c.ext == "ts").then(|| Choice {
                label: c.label.replacen("TS", "MP4", 1),
                selector: format!("{AS_MP4}{}", c.selector),
                ext: "mp4".into(),
                size: c.size,
                approx: c.size.is_some(),
            });
            out.push(c);
            out.extend(mp4);
        }
        out
    }

    /// Whether choice `selector` takes two streams, which ffmpeg joins.
    pub fn joins(&self, selector: &str) -> bool {
        self.pick(selector)
            .is_some_and(|p| p.finish == Finish::Merge)
    }

    /// The formats choice `selector` takes, and what makes the file of them; None for a choice
    /// this stream doesn't offer.
    pub fn pick(&self, selector: &str) -> Option<Picked<'_>> {
        // One MPEG-TS stream made an MP4.
        if let Some(inner) = selector.strip_prefix(AS_MP4) {
            let p = self.pick(inner)?;
            let ts = p.finish == Finish::One && p.formats.len() == 1 && p.formats[0].ext == "ts";
            return ts.then_some(Picked {
                formats: p.formats,
                finish: Finish::Remux,
            });
        }
        let sounds: Vec<&DFormat> = self
            .formats
            .iter()
            .filter(|f| f.audio && !f.video)
            .collect();
        // The sound a picture goes with: its group's default, else its group's first; else the
        // stream's default, else its last (its best).
        let sound_for = |group: Option<&String>| -> Option<&DFormat> {
            let in_group: Vec<&&DFormat> = sounds
                .iter()
                .filter(|s| group.is_some() && s.group.as_ref() == group)
                .collect();
            in_group
                .iter()
                .find(|s| s.default)
                .or(in_group.first())
                .map(|s| **s)
                .or_else(|| sounds.iter().rev().find(|s| s.default).copied())
                .or_else(|| sounds.last().copied())
        };
        if crate::resolve::audio_conversion(selector).is_some() || selector == "ba" {
            // The best sound alone; for a conversion, else the best picture with its sound.
            let sound = sound_for(None).or_else(|| {
                (selector != "ba")
                    .then(|| self.formats.iter().rev().find(|f| f.audio))
                    .flatten()
            })?;
            let finish = if selector == "ba" {
                Finish::One
            } else {
                Finish::Convert(selector.to_owned())
            };
            return Some(Picked {
                formats: vec![sound],
                finish,
            });
        }
        let height = selector
            .strip_prefix("bv*[height=")
            .or_else(|| selector.strip_prefix("b[height="))
            .and_then(|r| r.split(']').next())
            .and_then(|h| h.parse::<u32>().ok());
        // The best there is (`BEST`: a stream taken with no choice made, a file's address that
        // answered with its playlist): its best picture with its sound, else its best sound.
        let best = selector == BEST;
        if best && !self.formats.iter().any(|f| f.video) {
            let sound = self.formats.iter().rev().find(|f| f.audio)?;
            return Some(Picked {
                formats: vec![sound],
                finish: Finish::One,
            });
        }
        if best || height.is_some() {
            let merge = best || selector.starts_with("bv*");
            let video = self
                .formats
                .iter()
                .rev()
                .find(|f| f.video && (best || f.height == height) && (merge || f.audio))?;
            if video.audio || !merge {
                return Some(Picked {
                    formats: vec![video],
                    finish: Finish::One,
                });
            }
            return Some(match sound_for(video.group.as_ref()) {
                Some(sound) => Picked {
                    formats: vec![video, sound],
                    finish: Finish::Merge,
                },
                None => Picked {
                    formats: vec![video],
                    finish: Finish::One,
                },
            });
        }
        // A format offered by its id (no height known).
        let f = self.formats.iter().find(|f| f.id == selector)?;
        Some(Picked {
            formats: vec![f],
            finish: Finish::One,
        })
    }

    /// Format `id`, as yt-dlp would give it (`streams::stream_of` reads it): its address, its
    /// protocol, its pieces, the browser's headers for it.
    pub fn format_json(&self, id: &str, asked: &Asked) -> Option<Value> {
        let f = self.formats.iter().find(|f| f.id == id)?;
        Some(f.json(&self.manifest, asked))
    }
}

impl DFormat {
    /// As yt-dlp gives a format (`streams::stream_of` reads it).
    pub fn json(&self, manifest: &Url, asked: &Asked) -> Value {
        let headers = |u: &Url| -> serde_json::Map<String, Value> {
            asked
                .headers(u, manifest)
                .into_iter()
                .map(|(k, v)| (k, Value::String(v)))
                .collect()
        };
        match &self.source {
            Source::Playlist(u) => json!({
                "format_id": self.id, "ext": self.ext, "protocol": "m3u8_native",
                "url": u.as_str(), "http_headers": headers(u),
            }),
            Source::File(u) => json!({
                "format_id": self.id, "ext": self.ext, "protocol": "https",
                "url": u.as_str(), "http_headers": headers(u),
            }),
            Source::Pieces(p) => {
                let first = p
                    .first()
                    .map(|p| p.url.clone())
                    .unwrap_or_else(|| manifest.clone());
                json!({
                    "format_id": self.id, "ext": self.ext, "protocol": "http_dash_segments",
                    "url": manifest.as_str(), "http_headers": headers(&first),
                    "fragments": p.iter().map(|p| match p.range {
                        Some((start, len)) => json!({"url": p.url.as_str(), "range": format!("{start}-{}", start + len.max(1) - 1)}),
                        None => json!({"url": p.url.as_str()}),
                    }).collect::<Vec<_>>(),
                })
            }
        }
    }
}

/// What a choice takes: its formats (a picture, then its sound) and what makes the file of them.
#[derive(Debug, PartialEq)]
pub struct Picked<'a> {
    pub formats: Vec<&'a DFormat>,
    pub finish: Finish,
}
