//! A master playlist read as yt-dlp reads it: its renditions and variants as formats, its
//! subtitles, and the duration of its first playlist.

use super::*;

impl Master {
    /// The master playlist `text`, from `url` (the address it came from, after any redirect).
    /// None: not a master playlist, or one DDM doesn't read exactly as yt-dlp would.
    pub fn parse(text: &str, url: &Url) -> Option<Master> {
        let lines = lines(text)?;
        if !text.starts_with("#EXTM3U")
            || !text.contains("#EXT-X-STREAM-INF:")
            || drm(text, &lines)
            // yt-dlp's title would be the page's (`<title>`, `og:title`) if the text had one.
            || text.contains("<title")
            || text.contains("og:title")
        {
            return None;
        }
        let title = title_of(url)?;
        // The renditions first, all of them, then the variants, as yt-dlp reads them.
        let mut groups: HashMap<String, Vec<HashMap<String, String>>> = HashMap::new();
        let mut formats: Vec<Fmt> = Vec::new();
        let mut subtitles: Vec<String> = Vec::new();
        for line in lines.iter().filter(|l| l.starts_with("#EXT-X-MEDIA:")) {
            let media = attributes(line)?;
            let (Some(kind), Some(group), Some(name)) =
                (media.get("TYPE"), media.get("GROUP-ID"), media.get("NAME"))
            else {
                continue;
            };
            let (kind, group, name) = (kind.clone(), group.clone(), name.clone());
            let uri = media.get("URI").cloned();
            let language = media.get("LANGUAGE").cloned();
            groups.entry(group.clone()).or_default().push(media);
            match (kind.as_str(), uri) {
                ("SUBTITLES", Some(_)) => {
                    let code = language.unwrap_or_else(|| "und".into());
                    if !subtitles.contains(&code) {
                        subtitles.push(code);
                    }
                }
                // Another camera's picture: not mirrored.
                ("VIDEO", Some(_)) => return None,
                ("AUDIO", Some(uri)) => formats.push(Fmt {
                    id: format!("{group}-{name}"),
                    url: address_in(url, &uri)?,
                    width: None,
                    height: None,
                    fps: None,
                    vcodec: Some("none".into()),
                    acodec: None,
                    tbr: None,
                }),
                _ => {}
            }
        }
        let mut last: HashMap<String, String> = HashMap::new();
        for line in &lines {
            if line.starts_with("#EXT-X-STREAM-INF:") {
                last = attributes(line)?;
                continue;
            }
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let inf = std::mem::take(&mut last);
            // Dailymotion's plain-file twin of a variant: one more format, not mirrored.
            if inf.contains_key("PROGRESSIVE-URI") {
                return None;
            }
            let rate = inf
                .get("AVERAGE-BANDWIDTH")
                .or_else(|| inf.get("BANDWIDTH"))
                .map(|b| py_float(b))
                .transpose()
                .ok()?
                .flatten()
                .map(|b| b / 1000.0)
                // A variant without a bitrate is listed by yt-dlp all the same, unsized and
                // numbered by its place: not mirrored.
                .filter(|t| *t > 0.0)?;
            let name = inf.get("NAME").cloned().or_else(|| {
                let id = inf.get("VIDEO")?;
                Some(
                    groups
                        .get(id)
                        .and_then(|g| g.first())
                        .and_then(|r| r.get("NAME"))
                        .cloned()
                        .unwrap_or_else(|| id.clone()),
                )
            });
            let (width, height) = match inf.get("RESOLUTION") {
                Some(r) => resolution(r).ok()?.unzip(),
                None => (None, None),
            };
            let fps = match inf.get("FRAME-RATE") {
                Some(f) => py_float(f).ok()?,
                None => None,
            };
            let codecs = codecs(inf.get("CODECS").map(String::as_str)).ok()?;
            let (vcodec, mut acodec) = codecs.clone().unzip();
            // Its sound in another playlist (yt-dlp merges the two): the variant has none.
            if let (Some(group), Some(_)) = (inf.get("AUDIO"), &codecs)
                && vcodec.as_deref() != Some("none")
                && groups
                    .get(group)
                    .and_then(|g| g.first())
                    .is_some_and(|r| r.contains_key("URI"))
            {
                acodec = Some("none".into());
            }
            formats.push(Fmt {
                // Python's `'%d' % tbr`.
                id: name.unwrap_or_else(|| format!("{}", rate.trunc() as i64)),
                url: address_in(url, line.trim())?,
                width,
                height,
                fps,
                vcodec,
                acodec,
                tbr: Some(rate),
            });
            if formats.len() > MAX_FORMATS {
                return None;
            }
        }
        // Every picture has its height (no "MP4" line by type alone), and every playlist is on
        // the master's own server: one request more, to the same place.
        let home = origin(url);
        if formats.is_empty()
            || formats.len() > MAX_FORMATS
            || formats.iter().any(|f| f.video() && f.height.is_none())
            || formats.iter().any(|f| origin(&f.url) != home)
        {
            return None;
        }
        Some(Master {
            title,
            formats,
            subtitles,
        })
    }

    /// The playlist whose length is the video's, as yt-dlp reads it: the first format's.
    pub fn first(&self) -> &Url {
        &self.formats[0].url
    }

    /// The video, given [`Master::first`]'s playlist `text`: None when that is no whole video
    /// (a live stream's has no end), or DRM.
    pub fn video(&self, text: &str) -> Option<Video> {
        let lines = lines(text)?;
        if !text.contains("#EXT-X-ENDLIST")
            || text.contains("#EXT-X-STREAM-INF:")
            || drm(text, &lines)
        {
            return None;
        }
        // yt-dlp's `int(sum(float(…) for each #EXTINF))`, left to right: the same seconds.
        let mut sum = 0.0f64;
        for line in lines.iter().filter(|l| l.starts_with("#EXTINF:")) {
            let rest = &line["#EXTINF:".len()..];
            let secs = py_float(rest.split(',').next().unwrap_or_default())
                .ok()
                .flatten()
                .filter(|s| *s >= 0.0)?;
            sum += secs;
        }
        let duration = sum.trunc();
        if !(duration >= 1.0 && duration.is_finite()) {
            return None;
        }
        let mut sorted = self.formats.clone();
        sorted.sort_by(worse_first);
        let ids = unique_ids(&sorted);
        let formats: Vec<Format> = sorted
            .iter()
            .zip(ids)
            .map(|(f, id)| Format {
                id,
                ext: "mp4".into(),
                height: f.height,
                fps: f.fps,
                video: f.video(),
                audio: f.audio(),
                size: f
                    .tbr
                    .filter(|t| t.is_finite() && *t > 0.0)
                    .map(|t| crate::resolve::estimate(duration, t)),
                exact: false,
                tbr: f.tbr,
                // A variant of an HLS playlist: its pieces need ffmpeg to make one file (#569).
                hls: true,
                // A playlist's CHANNELS aren't read: its variants are offered whole.
                channels: None,
            })
            .collect();
        if !ties_are_harmless(&formats) {
            return None;
        }
        Some(Video {
            title: self.title.clone(),
            duration: Some(duration),
            formats,
            subtitles: crate::resolve::unnamed_tracks(self.subtitles.iter().cloned()),
            automatic: Vec::new(),
            language: None,
            direct: false,
            generic: false,
        })
    }
}
