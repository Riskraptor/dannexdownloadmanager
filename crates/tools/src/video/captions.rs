//! The subtitles chosen of a stream DDM downloads by itself (`crate::direct::Caption`): fetched
//! while its pieces come, then put into the finished video or saved beside it, named as a page's
//! are (`<stem>.<language>.srt`). One that can't be had never costs the video: it is said.

use super::extras::{Scratch, ffmpeg_on};
use super::indexed::rewritten;
use super::*;
use crate::direct::{Asked, Caption, Refused};
use crate::subtitles_find::langs;

/// How long a finished video waits for subtitles that are still coming.
const WAIT: Duration = Duration::from_secs(180);

/// Those of `has` that `subs` asks for, and the languages it has nothing in.
pub(super) fn chosen(subs: &Subs, has: &[Caption]) -> (Vec<Caption>, Vec<SubProblem>) {
    if subs.langs.iter().any(|l| l == ALL_UPLOADERS) {
        return (has.to_vec(), Vec::new());
    }
    let tracks: Vec<crate::resolve::Track> = has.iter().map(Caption::track).collect();
    let (mut out, mut missing) = (Vec::<Caption>::new(), Vec::new());
    for lang in &subs.langs {
        let code = match subs.wanted {
            true => crate::resolve::sub_for(lang, &tracks, &[], None).map(|s| s.code),
            false => Some(lang.clone()),
        };
        match has.iter().find(|c| Some(&c.code) == code.as_ref()) {
            Some(c) if out.contains(c) => {}
            Some(c) => out.push(c.clone()),
            None => missing.push(SubProblem {
                code: lang.clone(),
                name: langs::of_site(lang)
                    .map_or(lang.as_str(), langs::native)
                    .into(),
                reason: SubReason::NotThere,
                beside: false,
                instead: None,
            }),
        }
    }
    (out, missing)
}

/// What came of each language.
pub(super) type Had = Vec<(Caption, Result<String, Refused>)>;

/// Subtitles on their way. Dropped (the video stopped or failed), they stop coming.
pub(super) struct Coming(tokio::task::JoinHandle<Had>);

impl Drop for Coming {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Asks for `captions` of the stream at `manifest`, one language after another.
pub(super) fn ask(
    captions: Vec<Caption>,
    manifest: url::Url,
    asked: Asked,
    engine: &crate::streams::Engine,
) -> Option<Coming> {
    if captions.is_empty() {
        return None;
    }
    let opts = engine.opts.clone();
    Some(Coming(engine.handle.spawn(async move {
        let mut out = Vec::new();
        for c in captions {
            let mut got = c.srt(&manifest, &asked, &opts).await;
            // Addresses that died since the stream was read: today's, from its manifest.
            if matches!(got, Err(Refused::Dead(_)))
                && let Ok(read) = crate::direct::read(&manifest, &asked, &opts).await
                && let Some(now) = read.captions.iter().find(|n| n.code == c.code)
                && now.url != c.url
            {
                got = now.srt(&manifest, &asked, &opts).await;
            }
            out.push((c, got));
        }
        out
    })))
}

impl Coming {
    /// What came, waited for a while; None when stopped, or when they take too long.
    pub(super) fn wait(
        mut self,
        handle: &tokio::runtime::Handle,
        stop: &AtomicBool,
    ) -> Option<Had> {
        let end = Instant::now() + WAIT;
        while !self.0.is_finished() {
            if stop.load(Ordering::SeqCst) || Instant::now() > end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        handle.block_on(&mut self.0).ok()
    }
}

/// How `video`'s subtitles ended.
#[derive(Default)]
pub(super) struct Ended {
    /// Saved beside it.
    pub(super) beside: Vec<PathBuf>,
    pub(super) problems: Vec<SubProblem>,
    pub(super) notes: Vec<String>,
}

/// The subtitles that came (`had`, None: they didn't in time) given to `video`: into it
/// (`embed`, with `ffmpeg` there, when its type holds them), else beside it.
pub(super) fn give_to(
    video: &Path,
    had: Option<Had>,
    embed: bool,
    ffmpeg: Option<&Path>,
    stop: &AtomicBool,
) -> Ended {
    let mut end = Ended::default();
    let Some(had) = had else {
        end.notes
            .push("The subtitles took too long: the video is saved without them".into());
        return end;
    };
    let mut good: Vec<(Caption, String)> = Vec::new();
    for (c, got) in had {
        match got {
            Ok(srt) => good.push((c, srt)),
            Err(e) => {
                end.notes.push(format!("No subtitles in {}: {e}", c.code));
                end.problems.push(SubProblem {
                    reason: SubReason::Other(e.to_string()),
                    code: c.code,
                    name: c.name,
                    beside: false,
                    instead: None,
                });
            }
        }
    }
    if good.is_empty() {
        return end;
    }
    let codes: Vec<&str> = good.iter().map(|(c, _)| c.code.as_str()).collect();
    let codes = codes.join(", ");
    if embed && let Some(ffmpeg) = ffmpeg {
        match put_in(video, &good, ffmpeg, stop) {
            Ok(()) => {
                end.notes.push(format!("Subtitles put into it: {codes}"));
                return end;
            }
            Err(why) => end
                .notes
                .push(format!("Its subtitles are beside it, not in it: {why}")),
        }
    }
    for (c, srt) in &good {
        match put_beside(video, &c.code, srt) {
            Ok(f) => end.beside.push(f),
            Err(e) => end.problems.push(SubProblem {
                code: c.code.clone(),
                name: c.name.clone(),
                reason: SubReason::Other(e.to_string()),
                beside: false,
                instead: None,
            }),
        }
    }
    if !end.beside.is_empty() {
        end.notes
            .push(format!("Subtitles saved beside it: {codes}"));
    }
    end
}

/// `srt` saved beside `video`, never over a file that is there.
fn put_beside(video: &Path, code: &str, srt: &str) -> std::io::Result<PathBuf> {
    use std::io::Write;
    let stem = video.file_stem().unwrap_or_default().to_string_lossy();
    let mut last = None;
    for n in 1..100 {
        let mark = if n == 1 {
            String::new()
        } else {
            format!(" ({n})")
        };
        let path = video.with_file_name(format!("{stem}.{code}{mark}.srt"));
        let new = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        match new {
            Ok(mut f) => {
                f.write_all(srt.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::ErrorKind::AlreadyExists.into()))
}

/// How a video of type `ext` holds subtitles, in ffmpeg's word; None when it holds none.
fn held_as(ext: &str) -> Option<&'static str> {
    match ext {
        "mp4" | "m4v" | "mov" => Some("mov_text"),
        "mkv" => Some("srt"),
        _ => None,
    }
}

/// `subs` put into `video`, each saying its language, nothing else of it touched.
fn put_in(
    video: &Path,
    subs: &[(Caption, String)],
    ffmpeg: &Path,
    stop: &AtomicBool,
) -> Result<(), String> {
    let ext = super::extras::ext_of(video);
    let kind = held_as(&ext).ok_or("its type holds none")?;
    let files: Vec<Scratch> = (subs.iter())
        .map(|(_, srt)| Scratch::with("srt", srt.as_bytes()))
        .collect::<std::io::Result<_>>()
        .map_err(|e| e.to_string())?;
    let mut cmd = ffmpeg_on(ffmpeg);
    cmd.arg("-i").arg(video);
    for f in &files {
        cmd.arg("-i").arg(&f.0);
    }
    cmd.args(["-map", "0", "-dn", "-ignore_unknown"]);
    for i in 1..=files.len() {
        cmd.args(["-map", &format!("{i}:s:0")]);
    }
    cmd.args(["-c", "copy", "-c:s", kind]);
    for (i, (c, _)) in subs.iter().enumerate() {
        if let Some(lang) = langs::of_site(&c.code).and_then(langs::alpha3) {
            cmd.arg(format!("-metadata:s:s:{i}"));
            cmd.arg(format!("language={lang}"));
        }
        cmd.arg(format!("-metadata:s:s:{i}"));
        cmd.arg(format!("title={}", c.name));
    }
    if kind == "mov_text" {
        cmd.args(["-movflags", "+faststart"]);
    }
    rewritten(video, cmd, stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caption(code: &str, name: &str) -> Caption {
        Caption {
            code: code.into(),
            name: name.into(),
            url: url::Url::parse("https://v.example/s.m3u8").unwrap(),
            listed: true,
        }
    }

    #[test]
    fn the_languages_asked_for_are_found_in_the_stream_s_list() {
        let has = [
            caption("en", "English"),
            caption("pt-BR", "Português"),
            caption("de", "Deutsch"),
        ];
        let codes = |s: &Subs| {
            let (c, m) = chosen(s, &has);
            let codes: Vec<String> = c.into_iter().map(|c| c.code).collect();
            let missing: Vec<String> = m.into_iter().map(|m| m.code).collect();
            (codes.join(" "), missing.join(" "))
        };
        // Those ticked in the window, by their codes.
        let ticked = Subs {
            langs: vec!["de".into(), "en".into()],
            ..Default::default()
        };
        assert_eq!(codes(&ticked), ("de en".into(), String::new()));
        // The ones wanted on any video, found by language; what isn't there is said.
        let wanted = Subs::wanted(&["pt-br".into(), "hr".into()], true, false);
        assert_eq!(codes(&wanted), ("pt-BR".into(), "hr".into()));
        let all = Subs {
            langs: vec![ALL_UPLOADERS.into()],
            ..Default::default()
        };
        assert_eq!(codes(&all).0, "en pt-BR de");
        assert_eq!(codes(&Subs::default()), Default::default());
    }

    #[test]
    fn subtitles_go_beside_a_video_and_never_over_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("A talk.mp4");
        std::fs::write(dir.path().join("A talk.en.srt"), "mine").unwrap();
        let f = put_beside(&video, "en", "new").unwrap();
        assert_eq!(f, dir.path().join("A talk.en (2).srt"));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("A talk.en.srt")).unwrap(),
            "mine"
        );
        assert_eq!(std::fs::read_to_string(f).unwrap(), "new");
        assert_eq!(held_as("ts"), None);
    }
}
