//! What a finished file is given besides its streams, in one pass over it, nothing encoded again:
//! - the chapters its page lists, for the player's menu and its seek bar;
//! - a song's cover, the picture the site shows for the video, with the song's name and whose it
//!   is when the page says them;
//! - the languages of its sounds, when it has several, for the player's menu;
//! - the index a file made of fragments lacks ([`super::indexed`]).
//!
//! Anything that goes wrong leaves the file as it came, and says so in DDM's log: it plays all
//! the same.

use super::*;
use base64::Engine as _;

/// The most of a page's chapters taken, and of a chapter's title.
const CHAPTERS: usize = 1000;
const TITLE: usize = 300;
/// The most of a picture taken (a site's are some hundreds of KB), how many of the page's are
/// tried, and how long each may take.
const PICTURE: usize = 8 << 20;
const PICTURES: usize = 3;
const PICTURE_TIME: Duration = Duration::from_secs(20);

/// Whether songs get a cover ([`covers`]).
static COVERS: AtomicBool = AtomicBool::new(true);

/// Songs saved from videos from now on get the video's picture as their cover, or don't.
pub fn covers(on: bool) {
    COVERS.store(on, Ordering::Relaxed);
}

/// One chapter: its times in thousandths of a second, and its title ("" when it has none).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Chapter {
    pub(super) start: u64,
    pub(super) end: u64,
    pub(super) title: String,
}

/// What a page gives its file; kept with the download's streams (`direct::Saved`), for a later run
/// that goes on with them without the page.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Extras {
    pub(super) chapters: Vec<Chapter>,
    /// The file has its chapters already (they went in as its streams were joined).
    #[serde(skip)]
    pub(super) inside: bool,
    /// The site's pictures of the video, the best first.
    pictures: Vec<String>,
    /// A song's tags, as the page says them (`artist`, `title`, `album`).
    tags: Vec<(String, String)>,
    /// The languages of the page's sounds, by their formats' ids (`deu`).
    #[serde(skip)]
    spoken: Vec<(String, &'static str)>,
    /// Those of the file's own, in their order ([`Extras::heard`]); none unless it has several.
    sounds: Vec<String>,
}

/// What a run needs to finish its file: what joins and converts, the engine (a cover comes on
/// its network settings), the download's Stop, and the part of the video it takes.
#[derive(Clone, Default)]
pub(super) struct After {
    pub(super) ffmpeg: Option<PathBuf>,
    pub(super) engine: Option<crate::streams::Engine>,
    pub(super) stop: Arc<AtomicBool>,
    pub(super) section: Option<Section>,
    /// One file per chapter too ([`super::parts`]).
    pub(super) per_chapter: bool,
}

/// One line of a page's text, cut to `most` characters.
fn line(text: &str, most: usize) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    text.trim().chars().take(most).collect()
}

/// The chapters page `info` lists, in order, each ending where the next one starts when it doesn't
/// say; only those within `section` of the video, counted from its start. None of them when
/// they make no sense, or are one (the whole video).
fn chapters(info: &Value, section: Option<Section>) -> Vec<Chapter> {
    let length = info.get("duration").and_then(Value::as_f64);
    let Some(all) = info.get("chapters").and_then(Value::as_array) else {
        return Vec::new();
    };
    // Thousandths of a second, of at most a thousand hours.
    let time = |v: Option<&Value>| {
        v.and_then(Value::as_f64)
            .filter(|t| (0.0..3_600_000.0).contains(t))
            .map(|t| (t * 1000.0).round() as u64)
    };
    let given: Vec<(u64, Option<u64>, String)> = all
        .iter()
        .take(CHAPTERS)
        .filter_map(|c| {
            let title = c.get("title").and_then(Value::as_str).unwrap_or("");
            let start = time(c.get("start_time"))?;
            Some((start, time(c.get("end_time")), line(title, TITLE)))
        })
        .collect();
    let (from, to) = section.map_or((0, u64::MAX), |s| {
        (s.start * 1000, s.end.map_or(u64::MAX, |e| e * 1000))
    });
    let mut out: Vec<Chapter> = Vec::with_capacity(given.len());
    for (i, (start, end, title)) in given.iter().enumerate() {
        let next = given.get(i + 1).map(|n| n.0);
        let end = end
            .or(next)
            .or_else(|| length.map(|l| (l * 1000.0) as u64))
            .unwrap_or(*start);
        let (start, end) = ((*start).max(from), end.min(to));
        // Out of the part taken, empty, or before the one it follows.
        if end <= start || out.last().is_some_and(|c| start < from + c.start) {
            continue;
        }
        out.push(Chapter {
            start: start - from,
            end: end - from,
            title: title.clone(),
        });
    }
    if out.len() < 2 { Vec::new() } else { out }
}

/// The pictures page `info` names for its video, the best first: the one it shows (`thumbnail`),
/// then the others from the largest the site prefers. Web addresses only, each once.
fn pictures(info: &Value) -> Vec<String> {
    let mut others: Vec<(f64, f64, &str)> = info
        .get("thumbnails")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let n = |key: &str| t.get(key).and_then(Value::as_f64).unwrap_or(0.0);
            let url = t.get("url")?.as_str()?;
            Some((n("preference"), n("width") * n("height"), url))
        })
        .collect();
    others.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1)));
    let shown = info.get("thumbnail").and_then(Value::as_str);
    let mut out: Vec<String> = Vec::new();
    for u in shown.into_iter().chain(others.into_iter().map(|o| o.2)) {
        let web = url::Url::parse(u).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
        if web && out.len() < PICTURES && !out.iter().any(|o| o == u) {
            out.push(u.to_owned());
        }
    }
    out
}

/// What page `info` says of a song: only when it names the song itself (YouTube Music, a music
/// site), never guessed from a video's title.
fn tags(info: &Value) -> Vec<(String, String)> {
    let of = |key: &str| {
        let t = line(info.get(key).and_then(Value::as_str)?, TITLE);
        (!t.is_empty()).then_some(t)
    };
    let Some(track) = of("track") else {
        return Vec::new();
    };
    let artist = of("artist").or_else(|| of("creator"));
    [
        ("title", Some(track)),
        ("artist", artist),
        ("album", of("album")),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((key.to_owned(), value?)))
    .collect()
}

/// The languages of page `info`'s sounds, by their formats' ids, as files name them.
fn spoken(info: &Value) -> Vec<(String, &'static str)> {
    use crate::subtitles_find::langs;
    let formats = info.get("formats").and_then(Value::as_array);
    formats
        .into_iter()
        .flatten()
        .filter(|f| f.get("vcodec").and_then(Value::as_str) == Some("none"))
        .filter_map(|f| {
            let id = f.get("format_id")?.as_str()?;
            let lang = langs::of_site(f.get("language")?.as_str()?)?;
            Some((id.to_owned(), langs::alpha3(lang)?))
        })
        .collect()
}

impl Extras {
    /// The formats the file was made of (`quality`: `137+140-0+140-1 1920x1080`): with several
    /// sounds among them, each says its language in the file.
    pub(super) fn heard(&mut self, quality: Option<&str>) {
        let ids = quality.and_then(|q| q.split(' ').next()).unwrap_or("");
        let language = |id: &str| self.spoken.iter().find(|s| s.0 == id).map(|s| s.1);
        let sounds: Vec<String> = ids
            .split('+')
            .filter_map(language)
            .map(str::to_owned)
            .collect();
        self.sounds = if sounds.len() > 1 { sounds } else { Vec::new() };
    }

    pub fn is_empty(&self) -> bool {
        *self == Extras::default()
    }

    /// What page `info` gives the file of its video, or of `section` of it.
    pub(super) fn of(info: &Value, section: Option<Section>) -> Extras {
        Extras {
            chapters: chapters(info, section),
            inside: false,
            pictures: pictures(info),
            tags: tags(info),
            spoken: spoken(info),
            sounds: Vec::new(),
        }
    }

    /// The chapters as ffmpeg reads them (its "ffmetadata"), in a file that goes with the value.
    pub(super) fn chapters_file(&self) -> Option<Scratch> {
        if self.chapters.is_empty() {
            return None;
        }
        Scratch::with("txt", self.metadata(None).as_bytes())
            .inspect_err(|e| tracing::warn!("video: its chapters couldn't be written: {e}"))
            .ok()
    }

    /// The chapters, and `cover` as an Ogg file carries one, as ffmpeg reads them.
    fn metadata(&self, cover: Option<&Picture>) -> String {
        let mut out = String::from(";FFMETADATA1\n");
        if let Some(p) = cover {
            out.push_str(&format!("METADATA_BLOCK_PICTURE={}\n", escaped(&p.block())));
        }
        for c in &self.chapters {
            out.push_str(&format!(
                "[CHAPTER]\nTIMEBASE=1/1000\nSTART={}\nEND={}\ntitle={}\n",
                c.start,
                c.end,
                escaped(&c.title)
            ));
        }
        out
    }

    /// The song's cover, when songs get one: the first of the page's pictures that comes, on the
    /// download's own network settings, unless `stop`.
    fn cover(&self, engine: &crate::streams::Engine, stop: &AtomicBool) -> Option<Picture> {
        if !COVERS.load(Ordering::Relaxed) {
            return None;
        }
        let first = async {
            for u in &self.pictures {
                let asked = tokio::time::timeout(PICTURE_TIME, picture_at(u, &engine.opts));
                match asked
                    .await
                    .unwrap_or_else(|_| Err("it took too long".into()))
                {
                    Ok(p) => return Some(p),
                    Err(why) => tracing::info!("video: a cover couldn't be had: {why}"),
                }
            }
            None
        };
        let stopped = async {
            while !stop.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        };
        engine.handle.block_on(async {
            tokio::select! {
                p = first => p,
                () = stopped => None,
            }
        })
    }
}

/// A value as ffmetadata wants it.
fn escaped(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 8);
    for c in value.chars() {
        if matches!(c, '=' | ';' | '#' | '\\' | '\n') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A picture as a site gives it: its bytes, and its type as ffmpeg and a song's tags name it.
struct Picture {
    bytes: Vec<u8>,
    kind: PictureKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PictureKind {
    Jpeg,
    Png,
    /// WebP: no song's player reads one, so it is made a JPEG.
    Webp,
}

fn picture_kind(bytes: &[u8]) -> Option<PictureKind> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(PictureKind::Jpeg)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(PictureKind::Png)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(PictureKind::Webp)
    } else {
        None
    }
}

impl Picture {
    /// The front cover as FLAC writes it, which an Ogg file's tags carry in base64 (its size in
    /// pictures left unsaid, 0, as the format allows).
    fn block(&self) -> String {
        let mime: &[u8] = match self.kind {
            PictureKind::Png => b"image/png",
            _ => b"image/jpeg",
        };
        let mut out = Vec::with_capacity(self.bytes.len() + 64);
        let number = |out: &mut Vec<u8>, n: usize| {
            out.extend(u32::try_from(n).unwrap_or(u32::MAX).to_be_bytes());
        };
        number(&mut out, 3);
        number(&mut out, mime.len());
        out.extend(mime);
        // No words about it; width, height, depth and colours unsaid.
        for _ in 0..5 {
            number(&mut out, 0);
        }
        number(&mut out, self.bytes.len());
        out.extend(&self.bytes);
        base64::engine::general_purpose::STANDARD.encode(out)
    }

    /// The same picture as a JPEG, made by `ffmpeg`; itself when it is one, or a PNG.
    fn readable(self, ffmpeg: &Path, stop: &AtomicBool) -> Result<Picture, String> {
        if self.kind != PictureKind::Webp {
            return Ok(self);
        }
        let from = Scratch::with("webp", &self.bytes).map_err(|e| e.to_string())?;
        let mut cmd = ffmpeg_on(ffmpeg);
        cmd.arg("-i").arg(&from.0);
        cmd.args(["-frames:v", "1", "-c:v", "mjpeg", "-q:v", "2"]);
        cmd.args(["-pix_fmt", "yuvj420p", "-f", "image2pipe", "pipe:1"]);
        let bytes = proc::output_until(cmd, "ffmpeg", Duration::from_secs(60), Some(stop))
            .map_err(|e| e.to_string())?;
        match picture_kind(&bytes) {
            Some(PictureKind::Jpeg) => Ok(Picture {
                bytes,
                kind: PictureKind::Jpeg,
            }),
            _ => Err("it couldn't be made a JPEG".into()),
        }
    }
}

/// The picture at `address`.
async fn picture_at(address: &str, opts: &mdm_engine::Options) -> Result<Picture, String> {
    let url = url::Url::parse(address).map_err(|e| e.to_string())?;
    let asked = crate::direct::Asked::default();
    let bytes = crate::direct::bytes(&url, &url, &asked, opts, PICTURE)
        .await
        .map_err(|e| e.to_string())?;
    let kind = picture_kind(&bytes).ok_or("it isn't a picture a song can hold")?;
    Ok(Picture { bytes, kind })
}

/// A file of DDM's own in the system's folder for such, removed with the value.
pub(super) struct Scratch(pub(super) PathBuf);

impl Scratch {
    /// A new one holding `bytes`: never over, or through, what is there already.
    pub(super) fn with(ext: &str, bytes: &[u8]) -> std::io::Result<Scratch> {
        use std::io::Write;
        use std::sync::atomic::AtomicU64;
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let name = format!(".ddm-extra-{}-{n}.{ext}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let s = Scratch(path);
        f.write_all(bytes)?;
        Ok(s)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// `ffmpeg` with the words every run of it starts with.
pub(super) fn ffmpeg_on(ffmpeg: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.stdin(std::process::Stdio::null());
    cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y"]);
    cmd
}

/// What a file of type `ext` can be given.
struct Holds {
    chapters: bool,
    cover: bool,
}

fn holds(ext: &str) -> Holds {
    Holds {
        chapters: matches!(
            ext,
            "mp4" | "m4v" | "mov" | "mkv" | "webm" | "mka" | "m4a" | "mp3" | "opus"
        ),
        cover: crate::resolve::cover_in(ext),
    }
}

/// ffmpeg's words after `file`, its first input, for a file of type `ext`: `metadata` (the
/// chapters, an Ogg file's cover) is its second input when there, `picture` the next one.
fn words(
    ext: &str,
    chapters: bool,
    metadata: bool,
    picture: bool,
    tags: &[(String, String)],
    sounds: &[String],
) -> Vec<String> {
    let s = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
    let mut out = if picture {
        let n = 1 + usize::from(metadata);
        let mut out = s(&["-map", "0:a:0", "-map", &format!("{n}:v:0"), "-c", "copy"]);
        out.extend(s(&["-disposition:v:0", "attached_pic"]));
        out.extend(s(&["-metadata:s:v:0", "title=Album cover"]));
        out.extend(s(&["-metadata:s:v:0", "comment=Cover (front)"]));
        out
    } else {
        // Every picture, sound and subtitle of it (timed data has no place in an MP4).
        s(&["-map", "0", "-dn", "-ignore_unknown", "-c", "copy"])
    };
    // An Ogg file's cover is one of its tags: they come from there.
    let cover_in_tags = ext == "opus" && metadata;
    out.extend(s(&["-map_metadata", if cover_in_tags { "1" } else { "0" }]));
    if chapters {
        out.extend(s(&["-map_chapters", "1"]));
    }
    for (key, value) in tags {
        out.extend(["-metadata".to_owned(), format!("{key}={value}")]);
    }
    for (i, language) in sounds.iter().enumerate() {
        out.extend([format!("-metadata:s:a:{i}"), format!("language={language}")]);
    }
    match ext {
        "mp3" => out.extend(s(&["-id3v2_version", "3"])),
        "mp4" | "m4v" | "mov" | "m4a" => out.extend(s(&["-movflags", "+faststart"])),
        _ => {}
    }
    out
}

/// `file`, finished, given what its page has for it and it can hold (`extras`), and its index if it
/// has none. One pass, or none when there is nothing to give.
pub(super) fn give(file: &Path, extras: &Extras, after: &After) {
    let Some(ffmpeg) = after.ffmpeg.as_deref() else {
        return;
    };
    let engine = after.engine.as_ref();
    let cover = engine
        .filter(|_| holds(&ext_of(file)).cover)
        .and_then(|e| extras.cover(e, &after.stop));
    put(file, extras, cover, ffmpeg, &after.stop);
}

pub(super) fn ext_of(file: &Path) -> String {
    let ext = file.extension().unwrap_or_default();
    ext.to_string_lossy().to_ascii_lowercase()
}

/// `file` as one file per chapter too, when that was asked for and its page lists any: said in
/// the download's log, as is why not.
pub(super) fn per_chapter(file: &Path, extras: &Extras, after: &After, progress: &Mutex<Progress>) {
    let Some(ffmpeg) = after.ffmpeg.as_deref() else {
        return;
    };
    if !after.per_chapter || extras.chapters.is_empty() {
        return;
    }
    match super::parts::cut(file, &extras.chapters, ffmpeg, &after.stop) {
        Ok(Some((folder, n))) => note(
            progress,
            format!(
                "Saved as {n} files too, one per chapter, in {}",
                folder.display()
            ),
        ),
        Ok(None) => {}
        Err(why) => {
            tracing::warn!("video: not cut into its chapters: {why}");
            note(
                progress,
                format!("It couldn't be cut into its chapters: {why}"),
            );
        }
    }
}

/// [`give`], the cover at hand.
fn put(file: &Path, extras: &Extras, cover: Option<Picture>, ffmpeg: &Path, stop: &AtomicBool) {
    let ext = ext_of(file);
    let can = holds(&ext);
    let cover = cover.and_then(|p| {
        p.readable(ffmpeg, stop)
            .inspect_err(|why| tracing::info!("video: saved without its cover: {why}"))
            .ok()
    });
    let chapters = can.chapters && !extras.chapters.is_empty() && !extras.inside;
    // Only a song is given tags: a video's name is its file's.
    let tags = if can.cover { &extras.tags[..] } else { &[] };
    let in_tags = cover.as_ref().filter(|_| ext == "opus");
    // A song has one sound.
    let sounds = if can.cover { &[] } else { &extras.sounds[..] };
    if !chapters && cover.is_none() && tags.is_empty() && sounds.is_empty() {
        return with_index(file, Some(ffmpeg), stop);
    }
    let given = || -> Result<(), String> {
        let metadata = (chapters || in_tags.is_some())
            .then(|| {
                let only = Extras {
                    chapters: if chapters {
                        extras.chapters.clone()
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                };
                Scratch::with("txt", only.metadata(in_tags).as_bytes())
            })
            .transpose()
            .map_err(|e| e.to_string())?;
        let picture = cover
            .as_ref()
            .filter(|_| in_tags.is_none())
            .map(|p| {
                let ext = match p.kind {
                    PictureKind::Png => "png",
                    _ => "jpg",
                };
                Scratch::with(ext, &p.bytes)
            })
            .transpose()
            .map_err(|e| e.to_string())?;
        let mut cmd = ffmpeg_on(ffmpeg);
        cmd.arg("-i").arg(file);
        if let Some(m) = &metadata {
            cmd.args(["-f", "ffmetadata", "-i"]).arg(&m.0);
        }
        if let Some(p) = &picture {
            cmd.arg("-i").arg(&p.0);
        }
        cmd.args(words(
            &ext,
            chapters,
            metadata.is_some(),
            picture.is_some(),
            tags,
            sounds,
        ));
        rewritten(file, cmd, stop)
    };
    let t = Instant::now();
    match given() {
        Ok(()) => tracing::info!(
            "video: given {} chapters{} in {} ms",
            if chapters { extras.chapters.len() } else { 0 },
            if cover.is_some() { " and a cover" } else { "" },
            t.elapsed().as_millis()
        ),
        Err(why) => {
            tracing::warn!("video: saved without its chapters or its cover: {why}");
            // It may still need its index.
            with_index(file, Some(ffmpeg), stop);
        }
    }
}

/// The helper that joins and converts, for the checks with the real one (`MDM_TEST_FFMPEG`, as
/// tests/convert_e2e.rs): without it they say so and pass.
#[cfg(test)]
pub(super) fn real() -> Option<PathBuf> {
    let it = std::env::var_os("MDM_TEST_FFMPEG").map(PathBuf::from);
    it.filter(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chapter(start: u64, end: u64, title: &str) -> Chapter {
        Chapter {
            start,
            end,
            title: title.into(),
        }
    }

    fn talk() -> Value {
        json!({"duration": 600.0, "chapters": [
            {"start_time": 0.0, "end_time": 60.5, "title": "Opening"},
            {"start_time": 60.5, "title": "Why = how; #1\nand\\more"},
            {"start_time": 300, "end_time": 600.0}]})
    }

    #[test]
    fn a_pages_chapters_are_read() {
        let all = chapters(&talk(), None);
        assert_eq!(
            all,
            [
                chapter(0, 60_500, "Opening"),
                chapter(60_500, 300_000, "Why = how; #1 and\\more"),
                chapter(300_000, 600_000, ""),
            ]
        );
        // The whole video as one chapter says nothing; odd ones are left out, never a failure.
        let one =
            json!({"duration": 9.0, "chapters": [{"start_time": 0, "end_time": 9, "title": "x"}]});
        assert!(chapters(&one, None).is_empty());
        for odd in [
            json!({"chapters": null}),
            json!({"chapters": "x"}),
            json!({"chapters": [{"start_time": -4, "end_time": 2}, {"start_time": "0"}, 7]}),
            json!({"chapters": [{"start_time": 5, "end_time": 5}, {"start_time": 9, "end_time": 2}]}),
        ] {
            assert!(chapters(&odd, None).is_empty(), "{odd}");
        }
        // One that starts before the one it follows would make a file players refuse.
        let back = json!({"chapters": [
            {"start_time": 0, "end_time": 5, "title": "a"},
            {"start_time": 5, "end_time": 9, "title": "b"},
            {"start_time": 2, "end_time": 4, "title": "c"}]});
        assert_eq!(chapters(&back, None).len(), 2);
    }

    /// A part of a video keeps the chapters it holds, counted from its own start.
    #[test]
    fn a_part_keeps_its_chapters() {
        let part = |start, end| chapters(&talk(), Some(Section { start, end }));
        assert_eq!(
            part(30, Some(330)),
            [
                chapter(0, 30_500, "Opening"),
                chapter(30_500, 270_000, "Why = how; #1 and\\more"),
                chapter(270_000, 300_000, ""),
            ]
        );
        assert_eq!(part(290, None).len(), 2);
        // Within one chapter: none to tell apart.
        assert!(part(70, Some(90)).is_empty());
    }

    #[test]
    fn chapters_are_written_as_ffmpeg_reads_them() {
        let extras = Extras::of(&talk(), None);
        assert_eq!(
            extras.metadata(None),
            ";FFMETADATA1\n\
             [CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=60500\ntitle=Opening\n\
             [CHAPTER]\nTIMEBASE=1/1000\nSTART=60500\nEND=300000\ntitle=Why \\= how\\; \\#1 and\\\\more\n\
             [CHAPTER]\nTIMEBASE=1/1000\nSTART=300000\nEND=600000\ntitle=\n"
        );
        let f = extras.chapters_file().unwrap();
        let at = f.0.clone();
        assert!(at.is_file());
        drop(f);
        assert!(!at.exists());
        assert!(Extras::default().chapters_file().is_none());
    }

    #[test]
    fn the_picture_shown_comes_first() {
        let info = json!({
            "thumbnail": "https://pics.example/shown.jpg",
            "thumbnails": [
                {"url": "https://pics.example/small.jpg", "preference": -9, "width": 120, "height": 90},
                {"url": "https://pics.example/large.webp", "width": 1280, "height": 720},
                {"url": "https://pics.example/shown.jpg", "width": 640, "height": 480},
                {"url": "file:///etc/hosts", "preference": 9},
                {"url": "https://pics.example/middle.jpg", "width": 320, "height": 180}]});
        assert_eq!(
            pictures(&info),
            [
                "https://pics.example/shown.jpg",
                "https://pics.example/large.webp",
                "https://pics.example/middle.jpg"
            ]
        );
        assert!(pictures(&json!({"thumbnail": 5, "thumbnails": [1, {"url": null}]})).is_empty());
    }

    #[test]
    fn a_songs_tags_are_the_pages_own() {
        assert!(tags(&json!({"title": "A talk", "artist": "Somebody"})).is_empty());
        assert_eq!(
            tags(&json!({"track": " Prelude ", "artist": "A\nband", "album": ""})),
            [
                ("title".to_owned(), "Prelude".to_owned()),
                ("artist".to_owned(), "A band".to_owned())
            ]
        );
    }

    #[test]
    fn what_each_type_is_given() {
        let has = |words: &[String], these: &[&str]| words.windows(these.len()).any(|w| w == these);
        let video = words("mp4", true, true, false, &[], &["deu".into(), "eng".into()]);
        assert!(has(&video, &["-map", "0"]), "{video:?}");
        assert!(has(&video, &["-map_chapters", "1"]));
        assert!(has(&video, &["-movflags", "+faststart"]));
        assert!(has(&video, &["-metadata:s:a:1", "language=eng"]));
        // A song with chapters and a cover: the picture is the third input.
        let song = words(
            "mp3",
            true,
            true,
            true,
            &[("title".into(), "Prelude".into())],
            &[],
        );
        assert!(has(&song, &["-map", "2:v:0"]), "{song:?}");
        assert!(has(&song, &["-metadata", "title=Prelude"]));
        assert!(has(&song, &["-disposition:v:0", "attached_pic"]));
        assert!(has(
            &words("m4a", false, false, true, &[], &[]),
            &["-map", "1:v:0"]
        ));
        // An Ogg file's cover is a tag, and its other tags stay with its sound.
        let opus = words("opus", false, true, false, &[], &[]);
        assert!(has(&opus, &["-map_metadata", "1"]), "{opus:?}");
        assert!(!opus.iter().any(|w| w == "-map_chapters"));
        assert!(!holds("webm").cover && !holds("flac").chapters && !holds("ts").chapters);
    }

    /// A file with several sounds names their languages, by the formats it was made of.
    #[test]
    fn several_sounds_say_their_languages() {
        let info = json!({"formats": [
            {"format_id": "140-0", "vcodec": "none", "language": "de-DE"},
            {"format_id": "140-1", "vcodec": "none", "language": "en"},
            {"format_id": "137", "vcodec": "avc1", "acodec": "none", "language": "en"},
            {"format_id": "140-2", "vcodec": "none"}]});
        let of = |quality: Option<&str>| {
            let mut e = Extras::of(&info, None);
            e.heard(quality);
            e.sounds
        };
        assert_eq!(of(Some("137+140-1+140-0 1920x1080")), ["eng", "deu"]);
        assert!(of(Some("137+140-0 1920x1080")).is_empty(), "one sound");
        assert!(of(None).is_empty());
    }

    #[test]
    fn a_cover_in_an_ogg_files_tags() {
        let p = Picture {
            bytes: vec![0xff, 0xd8, 0xff, 1, 2],
            kind: picture_kind(&[0xff, 0xd8, 0xff, 1, 2]).unwrap(),
        };
        let raw = base64::engine::general_purpose::STANDARD
            .decode(p.block())
            .unwrap();
        assert_eq!(&raw[..8], [0, 0, 0, 3, 0, 0, 0, 10]);
        assert_eq!(&raw[8..18], b"image/jpeg");
        assert_eq!(&raw[38..], [0, 0, 0, 5, 0xff, 0xd8, 0xff, 1, 2]);
        assert_eq!(
            picture_kind(b"RIFF\0\0\0\0WEBPVP8 "),
            Some(PictureKind::Webp)
        );
        assert_eq!(picture_kind(b"<html>"), None);
    }

    /// A video's chapters, a song's cover and its tags are in the file, as the real helper reads
    /// them back, and its picture and sound as they were.
    #[test]
    fn what_is_given_is_there() {
        let Some(ff) = real() else {
            eprintln!("no MDM_TEST_FFMPEG: not checked");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let never = AtomicBool::new(false);
        let make = |name: &str, words: &[&str]| {
            let out = dir.path().join(name);
            let mut cmd = ffmpeg_on(&ff);
            cmd.args(words).arg(&out);
            proc::output_until(cmd, "ffmpeg", Duration::from_secs(60), None).unwrap();
            out
        };
        let told = |file: &Path| {
            let mut cmd = std::process::Command::new(&ff);
            cmd.args(["-hide_banner", "-i"]).arg(file);
            let out = cmd.output().unwrap();
            String::from_utf8_lossy(&out.stderr).into_owned()
        };
        let picture = [
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x180:rate=10:duration=6",
        ];
        let tone = ["-f", "lavfi", "-i", "sine=frequency=440:duration=6"];
        let extras = Extras::of(
            &json!({"duration": 6.0, "track": "A = tone", "artist": "Nobody", "chapters": [
                {"start_time": 0, "end_time": 2, "title": "One"},
                {"start_time": 2, "end_time": 6, "title": "Two; #2"}]}),
            None,
        );
        for name in ["v.mp4", "v.mkv"] {
            let v = make(
                name,
                &[&picture[..], &tone, &["-c:v", "mpeg4", "-c:a", "aac"]].concat(),
            );
            put(&v, &extras, None, &ff, &never);
            let t = told(&v);
            assert!(
                t.contains("Two; #2") && t.contains("start 2.000000, end 6.000000"),
                "{t}"
            );
            assert!(
                t.contains("Video: mpeg4") && t.contains("Audio: aac"),
                "{t}"
            );
            assert!(
                !t.contains("A = tone"),
                "a video's tags are left alone: {t}"
            );
        }
        let bytes = std::fs::read(make("p.png", &[&picture[..], &["-frames:v", "1"]].concat()));
        let bytes = bytes.unwrap();
        for (name, coder) in [
            ("s.mp3", "libmp3lame"),
            ("s.m4a", "aac"),
            ("s.flac", "flac"),
            ("s.opus", "libopus"),
        ] {
            let s = make(name, &[&tone[..], &["-c:a", coder]].concat());
            let cover = Picture {
                kind: picture_kind(&bytes).unwrap(),
                bytes: bytes.clone(),
            };
            put(&s, &extras, Some(cover), &ff, &never);
            let t = told(&s);
            assert!(t.contains("attached pic"), "{name}: {t}");
            assert!(
                t.contains("A = tone") && t.contains("Nobody"),
                "{name}: {t}"
            );
            assert_eq!(t.contains("Two; #2"), name != "s.flac", "{name}: {t}");
        }
        let left = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(left, 7, "nothing left beside them");
    }
}
