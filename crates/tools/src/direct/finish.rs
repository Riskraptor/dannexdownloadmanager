//! The finished file of a download's streams: one stream renamed into place, named for what it
//! holds (whatever its pieces were called), an fMP4 given its index (`video::with_index`); a picture and its sound joined by ffmpeg (into an MP4,
//! else an MKV, which takes any codecs); the sound made an MP3, Opus or FLAC by ffmpeg.

use std::sync::atomic::AtomicBool;

use super::*;

/// The type `head` (a file's first bytes) holds: `ts`, `aac`, `mp3`, `mp4` (`m4a` when it is a
/// sound, `audio`), `webm`; None when it doesn't say.
pub fn content_type(head: &[u8], audio: bool) -> Option<&'static str> {
    // ID3v2 tags first (HLS sound's pieces start with one).
    let mut at = 0usize;
    while head.len() >= at + 10 && &head[at..at + 3] == b"ID3" {
        let size = head[at + 6..at + 10]
            .iter()
            .fold(0usize, |n, b| (n << 7) | usize::from(b & 0x7f));
        let footer = if head[at + 5] & 0x10 != 0 { 10 } else { 0 };
        at += 10 + size + footer;
    }
    let rest = head.get(at..)?;
    if rest.len() >= 2 && rest[0] == 0xff && rest[1] & 0xf6 == 0xf0 {
        return Some("aac");
    }
    if rest.len() >= 2 && rest[0] == 0xff && rest[1] & 0xe0 == 0xe0 {
        return Some("mp3");
    }
    if at == 0 && head.first() == Some(&0x47) && (head.len() < 189 || head[188] == 0x47) {
        return Some("ts");
    }
    if rest.len() >= 8
        && [b"ftyp", b"styp", b"moof", b"moov", b"sidx"]
            .contains(&&rest[4..8].try_into().unwrap_or([0u8; 4]))
    {
        return Some(if audio { "m4a" } else { "mp4" });
    }
    if rest.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return Some("webm");
    }
    None
}

/// `want` (`dir/<stem>.<ext>`) with extension `ext`, or a free numbered name beside it (`<stem>
/// (2).<ext>`) when another file has it.
fn free(want: &Path, ext: &str) -> PathBuf {
    let stem = want
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "video".into());
    (1..1000)
        .map(|n| match n {
            1 => want.with_file_name(format!("{stem}.{ext}")),
            n => want.with_file_name(format!("{stem} ({n}).{ext}")),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| want.with_extension(ext))
}

/// How finishing failed.
#[derive(Debug)]
pub enum Unfinished {
    Stopped,
    /// Its English words.
    Failed(String),
}

fn head_of(path: &Path) -> Vec<u8> {
    use std::io::Read;
    let mut head = Vec::with_capacity(8192);
    let _ = std::fs::File::open(path).and_then(|f| f.take(8192).read_to_end(&mut head));
    head
}

/// The finished file of `saved`'s streams, each whole on the disk; their files removed once it
/// is made. `ffmpeg` joins and converts; `stop` ends it.
pub fn finish(
    saved: &Saved,
    ffmpeg: Option<&Path>,
    stop: &AtomicBool,
) -> Result<PathBuf, Unfinished> {
    let first = saved
        .streams
        .first()
        .ok_or_else(|| Unfinished::Failed("no stream".into()))?;
    // One MPEG-TS put in an MP4 as it is (the sound's ADTS frames made MP4's); kept as the TS
    // it is when there is no ffmpeg or it can't.
    if saved.finish == Finish::Remux {
        match remux(&first.path, &saved.output, ffmpeg, stop) {
            Ok(to) => return Ok(to),
            Err(Unfinished::Stopped) => return Err(Unfinished::Stopped),
            Err(Unfinished::Failed(_)) => {}
        }
    }
    match &saved.finish {
        Finish::One | Finish::Remux => {
            let audio = saved
                .output
                .extension()
                .is_some_and(|e| crate::resolve::sound_only("", &e.to_string_lossy()))
                || first.path.to_string_lossy().contains(".fddm-audio.");
            let named = content_type(&head_of(&first.path), audio)
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    first
                        .path
                        .extension()
                        .map_or_else(|| "mp4".into(), |e| e.to_string_lossy().into_owned())
                });
            let to = free(&saved.output, &named);
            std::fs::rename(&first.path, &to)
                .map_err(|e| Unfinished::Failed(format!("Cannot put the file in place: {e}")))?;
            // One made of fragments (an fMP4 stream) gets the index players move about with.
            if matches!(named.as_str(), "mp4" | "m4a") {
                crate::video::with_index(&to, ffmpeg, stop);
            }
            Ok(to)
        }
        Finish::Merge => {
            let ffmpeg = ffmpeg.ok_or_else(|| {
                Unfinished::Failed(
                    "the helper that joins the picture and the sound isn't there".into(),
                )
            })?;
            let video = &first.path;
            let audio = &saved
                .streams
                .get(1)
                .ok_or_else(|| Unfinished::Failed("no sound to join".into()))?
                .path;
            let mut last = String::new();
            for ext in ["mp4", "mkv"] {
                let temp = saved.output.with_file_name(format!(
                    "{}.ddm-joining.{ext}",
                    saved
                        .output
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                ));
                let mut cmd = std::process::Command::new(ffmpeg);
                cmd.stdin(std::process::Stdio::null());
                cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y", "-i"])
                    .arg(video)
                    .arg("-i")
                    .arg(audio)
                    .args(["-map", "0:v?", "-map", "1:a:0?", "-c", "copy"]);
                if ext == "mp4" {
                    // A TS's ADTS sound in an MP4 (ffmpeg would refuse it otherwise).
                    cmd.args(["-bsf:a", "aac_adtstoasc"]);
                }
                cmd.arg(&temp);
                match crate::proc::output_until(
                    cmd,
                    "ffmpeg",
                    Duration::from_secs(3600),
                    Some(stop),
                ) {
                    Ok(_) => {
                        let to = free(&saved.output, ext);
                        std::fs::rename(&temp, &to).map_err(|e| {
                            Unfinished::Failed(format!("Cannot put the file in place: {e}"))
                        })?;
                        let _ = std::fs::remove_file(video);
                        let _ = std::fs::remove_file(audio);
                        return Ok(to);
                    }
                    Err(crate::proc::ProcError::Stopped(_)) => {
                        let _ = std::fs::remove_file(&temp);
                        return Err(Unfinished::Stopped);
                    }
                    Err(e) => {
                        let _ = std::fs::remove_file(&temp);
                        last = e.to_string();
                    }
                }
            }
            Err(Unfinished::Failed(format!(
                "the picture and the sound couldn't be joined: {last}"
            )))
        }
        Finish::Convert(selector) => {
            let ffmpeg = ffmpeg.ok_or_else(|| {
                Unfinished::Failed("the helper that converts the sound isn't there".into())
            })?;
            let out = crate::resolve::audio_conversion(selector)
                .ok_or_else(|| Unfinished::Failed("no such conversion".into()))?;
            let source = &first.path;
            let codec: Vec<String> = match out.format {
                "mp3" => match out.quality.as_deref() {
                    Some("0") | None => vec![
                        "-c:a".into(),
                        "libmp3lame".into(),
                        "-q:a".into(),
                        "0".into(),
                    ],
                    Some(k) => vec![
                        "-c:a".into(),
                        "libmp3lame".into(),
                        "-b:a".into(),
                        k.trim_end_matches(['K', 'k']).to_owned() + "k",
                    ],
                },
                // Opus as it is when it already is; else encoded.
                "opus" => vec![
                    "-c:a".into(),
                    "libopus".into(),
                    "-b:a".into(),
                    "160k".into(),
                ],
                _ => vec!["-c:a".into(), "flac".into()],
            };
            let temp = saved.output.with_file_name(format!(
                "{}.ddm-converting.{}",
                saved
                    .output
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy(),
                out.format
            ));
            let mut cmd = std::process::Command::new(ffmpeg);
            cmd.stdin(std::process::Stdio::null());
            cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y", "-i"])
                .arg(source)
                .args(["-vn", "-map", "0:a:0"])
                .args(&codec)
                .arg(&temp);
            match crate::proc::output_until(cmd, "ffmpeg", Duration::from_secs(3600), Some(stop)) {
                Ok(_) => {
                    let to = free(&saved.output, out.format);
                    std::fs::rename(&temp, &to).map_err(|e| {
                        Unfinished::Failed(format!("Cannot put the file in place: {e}"))
                    })?;
                    let _ = std::fs::remove_file(source);
                    Ok(to)
                }
                Err(crate::proc::ProcError::Stopped(_)) => {
                    let _ = std::fs::remove_file(&temp);
                    Err(Unfinished::Stopped)
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&temp);
                    Err(Unfinished::Failed(format!(
                        "the sound couldn't be converted: {e}"
                    )))
                }
            }
        }
    }
}

/// `ts` (one whole MPEG-TS) put in an MP4 beside `output` by `ffmpeg`, nothing encoded again;
/// the TS removed once it is. `stop` ends it.
fn remux(
    ts: &Path,
    output: &Path,
    ffmpeg: Option<&Path>,
    stop: &AtomicBool,
) -> Result<PathBuf, Unfinished> {
    let ffmpeg = ffmpeg.ok_or_else(|| {
        Unfinished::Failed("the helper that puts it in an MP4 isn't there".into())
    })?;
    let temp = output.with_file_name(format!(
        "{}.ddm-joining.mp4",
        output.file_stem().unwrap_or_default().to_string_lossy()
    ));
    let mut last = String::new();
    // AAC sound's ADTS frames made MP4's; a sound of another kind (MP3) goes in as it is.
    for bsf in [&["-bsf:a", "aac_adtstoasc"][..], &[]] {
        let mut cmd = std::process::Command::new(ffmpeg);
        cmd.stdin(std::process::Stdio::null());
        cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y", "-i"])
            .arg(ts)
            .args(["-map", "0:v?", "-map", "0:a?", "-c", "copy"])
            .args(bsf)
            .args(["-movflags", "+faststart"])
            .arg(&temp);
        match crate::proc::output_until(cmd, "ffmpeg", Duration::from_secs(3600), Some(stop)) {
            Ok(_) => {
                let to = free(output, "mp4");
                std::fs::rename(&temp, &to).map_err(|e| {
                    Unfinished::Failed(format!("Cannot put the file in place: {e}"))
                })?;
                let _ = std::fs::remove_file(ts);
                return Ok(to);
            }
            Err(crate::proc::ProcError::Stopped(_)) => {
                let _ = std::fs::remove_file(&temp);
                return Err(Unfinished::Stopped);
            }
            Err(e) => {
                let _ = std::fs::remove_file(&temp);
                last = e.to_string();
            }
        }
    }
    Err(Unfinished::Failed(last))
}
