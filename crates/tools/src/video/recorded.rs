//! What a live broadcast's recording left on the disk, made into the file a person gets, so that
//! nothing recorded is ever lost:
//!
//! - A run that starts again (DDM was closed or fell over, the connection dropped, Resume) would
//!   record over what came before: what an earlier run left is put aside first ([`put_aside`]) as
//!   `<stem>.recording<N>.<ext>.part`, and joined with the rest at the end.
//! - Each recording is put in an MP4 without encoding anything, and what was recorded is only
//!   deleted once the MP4 is as long ([`as_long`]); else it is kept beside it, or in its place.
//! - A choice of the sound alone gets that and no picture ([`sound`]), under the same rule.

use super::*;
use crate::convert::{Media, probe};

mod sound;
pub(super) use sound::Holds;

/// Making the file reads and writes hours of video once or twice.
const MAKING: Duration = Duration::from_secs(3600);

/// The file a recording became.
#[derive(Clone, Debug, Default)]
pub(super) struct Kept {
    pub(super) file: PathBuf,
    /// What is kept beside it: recordings that couldn't be joined, the originals of an MP4 that
    /// came out short.
    pub(super) beside: Vec<PathBuf>,
    /// What the download's log says of it.
    pub(super) notes: Vec<String>,
    /// Its streams are those recorded, none left out and none encoded again.
    pub(super) as_it_was: bool,
}

/// The number of `first`, the first part of a name after `<stem>.`, when it marks an earlier
/// run's recording (`recording2`).
pub(super) fn session(first: &str) -> Option<usize> {
    first
        .strip_prefix("recording")
        .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))?
        .parse()
        .ok()
}

/// The name of a file of `<stem>` after its stem: `f299.mp4.part`.
fn rest_of<'a>(path: &'a Path, stem: &str) -> Option<&'a str> {
    let name = path.file_name()?.to_str()?;
    name.get(stem.len()..)?.strip_prefix('.')
}

fn session_of(path: &Path, stem: &str) -> Option<usize> {
    session(&rest_of(path, stem)?.split('.').next()?.to_ascii_lowercase())
}

/// The parts recorded for `<stem>` in `dir`, with their sizes, largest first: yt-dlp's `.part`
/// files of a media type, not a piece being fetched (`.part-Frag<N>`), its resume notes, or DDM's
/// own files. `all`: those of earlier runs too.
fn parts(dir: &Path, stem: &str, all: bool) -> Vec<(PathBuf, u64)> {
    let mut parts: Vec<(PathBuf, u64)> = own_files(dir, stem, false)
        .into_iter()
        .filter(|p| {
            let name = p.to_string_lossy().to_lowercase();
            name.ends_with(".part") && !name.contains(".part-frag") && !name.contains(".ddm.")
        })
        .filter(|p| all || session_of(p, stem).is_none())
        .filter_map(|p| {
            let len = std::fs::metadata(&p).ok()?.len();
            (len > 0).then_some((p, len))
        })
        .collect();
    parts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    parts
}

/// The parts this run records.
fn recorded(dir: &Path, stem: &str) -> Vec<(PathBuf, u64)> {
    parts(dir, stem, false)
}

/// Every byte recorded, earlier runs' too. None: no file at all yet (one still empty counts: the
/// recording has begun).
pub(super) fn bytes(dir: &Path, stem: &str) -> Option<u64> {
    let all = parts(dir, stem, true);
    if all.is_empty() {
        let begun = own_files(dir, stem, false)
            .iter()
            .any(|p| p.extension().is_some_and(|e| e == "part"));
        return begun.then_some(0);
    }
    Some(all.iter().map(|(_, n)| n).sum())
}

/// What earlier runs recorded, put aside, oldest first.
fn earlier(dir: &Path, stem: &str) -> Vec<Vec<PathBuf>> {
    let mut by_run: std::collections::BTreeMap<usize, Vec<PathBuf>> = Default::default();
    for (p, _) in parts(dir, stem, true) {
        if let Some(run) = session_of(&p, stem) {
            by_run.entry(run).or_default().push(p);
        }
    }
    by_run.into_values().collect()
}

/// Whether yt-dlp goes on with `part` itself: a broadcast recorded from its start leaves notes of
/// the pieces it has (`<file>.ytdl`), one recorded from now doesn't and is begun anew.
fn continued(part: &Path) -> bool {
    std::fs::read(part.with_extension("ytdl"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .is_some_and(|v| v.is_object())
}

/// `std::fs::rename`, tried for a few seconds: Windows holds a file a moment after the program
/// that wrote it has ended.
fn rename(from: &Path, to: &Path) -> Result<(), String> {
    let mut last = Ok(());
    for _ in 0..20 {
        last = std::fs::rename(from, to);
        if last.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    last.map_err(|e| format!("Cannot keep the recording: {e}"))
}

/// The number the next recording put aside gets.
fn next_run(dir: &Path, stem: &str) -> usize {
    let runs = parts(dir, stem, true);
    let last = runs.iter().filter_map(|(p, _)| session_of(p, stem)).max();
    last.unwrap_or(0) + 1
}

/// The streams yt-dlp merged its file of, left beside it ([`ARGS`]): `<stem>.f299.mp4`.
fn streams_of(dir: &Path, stem: &str) -> Vec<PathBuf> {
    own_files(dir, stem, false)
        .into_iter()
        .filter(|p| {
            rest_of(p, stem).is_some_and(|r| r.starts_with(['f', 'F']) && r.split('.').count() == 2)
        })
        .collect()
}

/// Before a run starts recording `<stem>` in `dir`: what an earlier one left, and this one would
/// record over, named as a recording of its own. How many files; Err when one can't be (recording
/// over it would lose it).
pub(super) fn put_aside(dir: &Path, stem: &str) -> Result<usize, String> {
    let left = recorded(dir, stem);
    if left.is_empty() || left.iter().all(|(p, _)| continued(p)) {
        return Ok(0);
    }
    let next = next_run(dir, stem);
    for (p, _) in &left {
        let Some(rest) = rest_of(p, stem) else {
            continue;
        };
        rename(p, &dir.join(format!("{stem}.recording{next}.{rest}")))?;
        let _ = std::fs::remove_file(p.with_extension("ytdl"));
    }
    Ok(left.len())
}

/// `file`, which a run finished though its broadcast goes on, put aside as that run's recording:
/// the streams it was merged of, left beside it ([`ARGS`]), else the file itself.
pub(super) fn finished_aside(dir: &Path, stem: &str, file: &Path) -> Result<(), String> {
    let next = next_run(dir, stem);
    let aside = |p: &Path| {
        let rest = rest_of(p, stem).unwrap_or("mp4");
        rename(p, &dir.join(format!("{stem}.recording{next}.{rest}.part")))
    };
    let streams = streams_of(dir, stem);
    if streams.is_empty() {
        return aside(file);
    }
    for p in &streams {
        aside(p)?;
    }
    remove(&[file.to_owned()]);
    Ok(())
}

/// Whether a file made of recordings holds all of them: as long in time, a little less allowed
/// (the last pieces cut by the stop, a sound ending before its picture); by its size when a
/// length isn't known.
fn as_long(made: Option<f64>, of: Option<f64>, bytes: u64, of_bytes: u64) -> bool {
    match (made, of) {
        (Some(made), Some(of)) => made + (of * 0.01).max(3.0) >= of,
        _ => bytes.saturating_mul(2) >= of_bytes,
    }
}

/// How long the longest of `files` is, and their bytes.
fn length(ffmpeg: &Path, files: &[PathBuf]) -> (Option<f64>, u64) {
    let longest = files
        .iter()
        .filter_map(|p| probe(ffmpeg, p).ok()?.duration)
        .reduce(f64::max);
    let bytes = files
        .iter()
        .filter_map(|p| std::fs::metadata(p).ok())
        .map(|m| m.len())
        .sum();
    (longest, bytes)
}

/// Whether `made` holds all of `of`, streams beside each other.
fn whole(ffmpeg: &Path, made: &Path, of: &[PathBuf]) -> bool {
    let (made_for, made_bytes) = length(ffmpeg, &[made.to_owned()]);
    let (of_for, of_bytes) = length(ffmpeg, of);
    made_bytes > 0 && as_long(made_for, of_for, made_bytes, of_bytes)
}

fn run_ffmpeg(ffmpeg: &Path, args: impl FnOnce(&mut std::process::Command)) -> bool {
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.stdin(std::process::Stdio::null());
    cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y"]);
    args(&mut cmd);
    proc::output(cmd, "ffmpeg", MAKING).is_ok()
}

/// `parts` (a picture's and a sound's, or one stream) put in the MP4 `to` as they are. Whether
/// that holds all of them; it is taken away again if not.
fn in_an_mp4(ffmpeg: &Path, parts: &[PathBuf], to: &Path) -> bool {
    let made = run_ffmpeg(ffmpeg, |cmd| {
        for p in parts {
            cmd.arg("-i").arg(p);
        }
        // The pictures and sounds only (a transport stream's timed data can't be in an MP4).
        for i in 0..parts.len() {
            cmd.args(["-map", &format!("{i}:v?"), "-map", &format!("{i}:a?")]);
        }
        cmd.args(["-c", "copy"]).arg(to);
    }) && whole(ffmpeg, to, parts);
    if !made {
        let _ = std::fs::remove_file(to);
    }
    made
}

/// Whether two recordings can follow each other in one file as they are.
fn alike(a: &Media, b: &Media) -> bool {
    let picture = |m: &Media| {
        m.video
            .as_ref()
            .map(|v| (v.codec.clone(), v.width, v.height))
    };
    let sound = |m: &Media| m.audio.as_ref().map(|a| (a.codec.clone(), a.channels));
    picture(a) == picture(b) && sound(a) == sound(b)
}

/// `files`, one after another, in the MP4 `to`. Whether that holds all of them; it is taken away
/// again if not.
fn one_after_another(ffmpeg: &Path, files: &[PathBuf], to: &Path) -> bool {
    let media: Vec<Media> = files.iter().filter_map(|f| probe(ffmpeg, f).ok()).collect();
    if media.len() != files.len() || !media.windows(2).all(|w| alike(&w[0], &w[1])) {
        return false;
    }
    let list = to.with_extension("txt");
    let lines: String = files
        .iter()
        .map(|f| format!("file '{}'\n", f.to_string_lossy().replace('\'', r"'\''")))
        .collect();
    let made = std::fs::write(&list, lines).is_ok()
        && run_ffmpeg(ffmpeg, |cmd| {
            cmd.args(["-f", "concat", "-safe", "0", "-i"])
                .arg(&list)
                .args(["-map", "0:v?", "-map", "0:a?", "-c", "copy"])
                .arg(to);
        })
        && {
            let all: Option<f64> = media.iter().map(|m| m.duration).sum();
            let (made_for, made_bytes) = length(ffmpeg, &[to.to_owned()]);
            as_long(made_for, all, made_bytes, length(ffmpeg, files).1)
        };
    let _ = std::fs::remove_file(&list);
    if !made {
        let _ = std::fs::remove_file(to);
    }
    made
}

/// A name in `dir` no file has: `<stem>.<ext>`, else `<stem> (2).<ext>`…
fn free_name(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    (1..1000)
        .map(|n| match n {
            1 => dir.join(format!("{stem}.{ext}")),
            n => dir.join(format!("{stem} ({n}).{ext}")),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{stem}.recorded.{ext}")))
}

/// `part` as a file of its own: `<stem>.<ext>`, its `.part` taken off, named for what it holds.
fn as_a_file(dir: &Path, stem: &str, part: &Path) -> Result<PathBuf, String> {
    let name = part.file_name().unwrap_or_default().to_string_lossy();
    let inner = name.strip_suffix(".part").unwrap_or(&name);
    let ext = inner
        .rsplit_once('.')
        .map_or("mp4", |(_, e)| e)
        .to_ascii_lowercase();
    let to = free_name(dir, stem, &ext);
    rename(part, &to)?;
    Ok(named_for_content(to))
}

fn remove(files: &[PathBuf]) {
    for p in files {
        let _ = std::fs::remove_file(p);
    }
}

/// One run's recording, as far as it was made into a file.
struct Made {
    /// Its MP4; or the largest part it has.
    file: PathBuf,
    /// `file` is the broadcast's own already (yt-dlp finished it), not one to be named.
    named: bool,
    /// Its parts, when `file` was made of them: deleted once the last file is there.
    of: Vec<PathBuf>,
    /// The others, when its parts couldn't be put together: each stays a file of its own.
    apart: Vec<PathBuf>,
    /// It couldn't be made whole: what was recorded stays as it came.
    as_it_came: bool,
}

/// `parts` (largest first) made into one file, `temp`.
fn made_of(ffmpeg: Option<&Path>, parts: Vec<PathBuf>, temp: PathBuf) -> Option<Made> {
    if parts.is_empty() {
        return None;
    }
    if ffmpeg.is_some_and(|f| in_an_mp4(f, &parts, &temp)) {
        return Some(Made {
            file: temp,
            named: false,
            of: parts,
            apart: Vec::new(),
            as_it_came: false,
        });
    }
    let mut parts = parts.into_iter();
    Some(Made {
        file: parts.next()?,
        named: false,
        of: Vec::new(),
        apart: parts.collect(),
        as_it_came: true,
    })
}

/// This run's recording once its broadcast ended: `file` as yt-dlp made it, checked against the
/// streams it was merged of (left beside it, [`ARGS`]); one stream alone is put in an MP4 here.
fn made_by_yt_dlp(
    ffmpeg: Option<&Path>,
    dir: &Path,
    stem: &str,
    file: PathBuf,
    temp: &Path,
) -> Made {
    let made = |file: PathBuf, apart: Vec<PathBuf>, as_it_came: bool| Made {
        file,
        named: true,
        of: Vec::new(),
        apart,
        as_it_came,
    };
    let Some(ffmpeg) = ffmpeg else {
        return made(named_for_content(file), Vec::new(), true);
    };
    let streams = streams_of(dir, stem);
    if streams.is_empty() {
        // One stream as it came: a transport stream, or its sound, under an MP4's name.
        if content_of(&file).is_none() {
            return made(file, Vec::new(), false);
        }
        let to = match file.extension() {
            Some(e) if e.eq_ignore_ascii_case("m4a") => file.clone(),
            _ => file.with_extension("mp4"),
        };
        if in_an_mp4(ffmpeg, std::slice::from_ref(&file), temp) && rename(temp, &to).is_ok() {
            if to != file {
                remove(&[file]);
            }
            return made(to, Vec::new(), false);
        }
        return made(named_for_content(file), Vec::new(), true);
    }
    // Short: once more from the streams themselves, else they stay beside it.
    if whole(ffmpeg, &file, &streams)
        || (in_an_mp4(ffmpeg, &streams, temp) && rename(temp, &file).is_ok())
    {
        remove(&streams);
        return made(file, Vec::new(), false);
    }
    made(file, streams, true)
}

/// How the runs of a recording go together ([`keep`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Runs {
    /// Each recorded what was on the air meanwhile: one after another.
    Follow,
    /// The last holds what the others do (the broadcast recorded from its start, or all of it
    /// put online afterwards): the others stay beside it.
    LastHoldsAll,
}

/// What was recorded of `<stem>` in `dir`, by this run and the ones before it, made into one file
/// that plays, holding what its choice asked for (`holds`). `ended`: the file yt-dlp made of this
/// run's when the broadcast ended by itself ([`ARGS`] keep what it made it of); None: stopped, its
/// parts as they are. With `ffmpeg`, in an MP4 as they are, or the sound alone; without it, or for
/// what it can't put there whole, the originals, each a file of its own.
pub(super) fn keep(
    dir: &Path,
    stem: &str,
    ffmpeg: Option<&Path>,
    ended: Option<PathBuf>,
    how: Runs,
    holds: &Holds,
) -> Result<Kept, String> {
    let Holds::Sound(out) = holds else {
        return keep_all(dir, stem, ffmpeg, ended, how);
    };
    let out = out.as_ref();
    let made = ffmpeg.and_then(|f| sound::kept(dir, stem, f, ended.as_deref(), how, out));
    if let Some(kept) = made {
        tidy(dir, stem);
        return Ok(kept);
    }
    let mut kept = keep_all(dir, stem, ffmpeg, ended, how)?;
    let why = match ffmpeg {
        Some(_) => "",
        None => " without the part that converts",
    };
    kept.notes.insert(
        0,
        format!(
            "The recording couldn't be made into {}{why}: all that came is kept",
            sound::called(out)
        ),
    );
    Ok(kept)
}

/// [`keep`] with the picture and its sound.
fn keep_all(
    dir: &Path,
    stem: &str,
    ffmpeg: Option<&Path>,
    ended: Option<PathBuf>,
    how: Runs,
) -> Result<Kept, String> {
    let temp = |n: usize| dir.join(format!("{stem}.ddm-recording{n}.mp4"));
    let mut runs: Vec<Made> = Vec::new();
    for parts in earlier(dir, stem) {
        runs.extend(made_of(ffmpeg, parts, temp(runs.len() + 1)));
    }
    let mine = temp(runs.len() + 1);
    match ended {
        Some(file) => runs.push(made_by_yt_dlp(ffmpeg, dir, stem, file, &mine)),
        None => {
            let parts = recorded(dir, stem).into_iter().map(|(p, _)| p).collect();
            runs.extend(made_of(ffmpeg, parts, mine));
        }
    }
    let mut kept = Kept {
        as_it_was: true,
        ..Default::default()
    };
    if ffmpeg.is_some() && runs.iter().any(|m| m.as_it_came) {
        kept.notes.push(
            "What was recorded couldn't be put in an MP4 whole: it is kept as it came".into(),
        );
    }
    let count = runs.len();
    let joined = temp(0);
    let together = count > 1
        && how == Runs::Follow
        && runs.iter().all(|m| !m.as_it_came)
        && ffmpeg.is_some_and(|f| {
            let files: Vec<PathBuf> = runs.iter().map(|m| m.file.clone()).collect();
            one_after_another(f, &files, &joined)
        });
    let Some(last) = runs.pop() else {
        return Err("nothing was recorded".into());
    };
    if together {
        // In the place of the last run's file when that has the download's name already.
        let to = match last.named {
            true => last.file.clone(),
            false => free_name(dir, stem, "mp4"),
        };
        rename(&joined, &to)?;
        for m in runs.into_iter().chain([last]) {
            remove(&m.of);
            if m.file != to {
                remove(&[m.file]);
            }
        }
        kept.notes
            .push(format!("Recorded in {count} parts, joined into one file"));
        kept.file = to;
    } else {
        // Each a file of its own, the earlier ones numbered.
        for (i, m) in runs.into_iter().enumerate() {
            let stem = format!("{stem} (recording {})", i + 1);
            for p in std::iter::once(&m.file).chain(&m.apart) {
                kept.beside.push(as_a_file(dir, &stem, p)?);
            }
            remove(&m.of);
        }
        kept.file = match last.named {
            true => last.file,
            false => as_a_file(dir, stem, &last.file)?,
        };
        let stem = format!("{stem} (as recorded)");
        for p in &last.apart {
            kept.beside.push(as_a_file(dir, &stem, p)?);
        }
        remove(&last.of);
        if !kept.beside.is_empty() {
            let files = kept.beside.len() + 1;
            kept.notes
                .push(format!("What was recorded is in {files} files"));
        }
    }
    tidy(dir, stem);
    Ok(kept)
}

/// The pieces a stopped run was still fetching, and its notes of them, taken away.
fn tidy(dir: &Path, stem: &str) {
    for p in own_files(dir, stem, false) {
        let n = p.to_string_lossy().to_lowercase();
        if n.contains(".part-frag") || n.ends_with(".ytdl") {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// `ours` without the sound's conversion: DDM makes the file a recording's choice asked for
/// itself, however the recording ends.
pub(super) fn unconverted(ours: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(ours.len());
    let mut args = ours.into_iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "-x" => {}
            "--audio-format" | "--audio-quality" => drop(args.next()),
            _ => out.push(a),
        }
    }
    out
}

/// yt-dlp's arguments for a recording whose file DDM finishes: what it merges stays until the
/// file made of it was checked, and the one stream it recorded is put in an MP4 by [`keep`].
pub(super) const ARGS: [&str; 3] = ["--keep-video", "--fixup", "never"];

/// Whether a run failed because the broadcast is over: what was recorded of it is all there is.
pub(super) fn broadcast_over(error: &str) -> bool {
    let e = error.to_ascii_lowercase();
    [
        "event has ended",
        "stream has ended",
        "broadcast has ended",
        "live has ended",
        "is offline",
        "not currently live",
        "no longer live",
        "isn't live",
        on_air::OVER,
    ]
    .iter()
    .any(|w| e.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file a run finished while its broadcast went on is that run's recording; the streams it
    /// was merged of are, when they are there.
    #[test]
    fn a_finished_run_is_put_aside_too() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::fs::write(d.join("Live.mp4"), ts(2)).unwrap();
        finished_aside(d, "Live", &d.join("Live.mp4")).unwrap();
        assert_eq!(names(d), ["Live.recording1.mp4.part"]);
        for n in ["Live.f299.mp4", "Live.f140.m4a", "Live.mp4"] {
            std::fs::write(d.join(n), ts(3)).unwrap();
        }
        finished_aside(d, "Live", &d.join("Live.mp4")).unwrap();
        assert_eq!(
            names(d),
            [
                "Live.recording1.mp4.part",
                "Live.recording2.f140.m4a.part",
                "Live.recording2.f299.mp4.part"
            ]
        );
        assert_eq!(earlier(d, "Live").len(), 2);
    }

    fn ts(packets: usize) -> Vec<u8> {
        let mut out = vec![0u8; 188 * packets];
        for i in 0..packets {
            out[i * 188] = 0x47;
        }
        out
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        all.sort();
        all
    }

    /// Without ffmpeg, a recording from its start (a picture's and a sound's parts) keeps both,
    /// the picture's as the file, named for what it holds; the piece being fetched goes, another
    /// stem's files and a finished file of the same name stay.
    #[test]
    fn a_stopped_recording_is_kept_whole() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::fs::write(d.join("Live.f299.mp4.part"), ts(4)).unwrap();
        std::fs::write(d.join("Live.f140.m4a.part"), [1u8; 100]).unwrap();
        std::fs::write(d.join("Live.f299.mp4.part-Frag12"), [2u8; 10]).unwrap();
        std::fs::write(d.join("Other.mp4.part"), [3u8; 999]).unwrap();
        std::fs::write(d.join("Live.mp4"), [4u8; 5]).unwrap();
        assert_eq!(
            recorded(d, "Live")
                .iter()
                .map(|(p, n)| (p.file_name().unwrap().to_string_lossy().into_owned(), *n))
                .collect::<Vec<_>>(),
            [
                ("Live.f299.mp4.part".to_owned(), 752),
                ("Live.f140.m4a.part".to_owned(), 100)
            ]
        );
        let kept = keep(d, "Live", None, None, Runs::LastHoldsAll, &Holds::All).unwrap();
        assert_eq!(kept.file.file_name().unwrap(), "Live (2).ts");
        assert_eq!(std::fs::read(&kept.file).unwrap(), ts(4));
        assert_eq!(kept.beside, [d.join("Live (as recorded).m4a")]);
        assert!(d.join("Other.mp4.part").exists());
        assert_eq!(std::fs::read(d.join("Live.mp4")).unwrap(), [4u8; 5]);
        assert_eq!(names(d).len(), 4, "{:?}", names(d));
        // Nothing recorded yet: said so.
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(
            keep(empty.path(), "Live", None, None, Runs::Follow, &Holds::All).unwrap_err(),
            "nothing was recorded"
        );
    }

    /// A run that starts again puts what the one before recorded aside, again and again; nothing
    /// is recorded over, and every recording is a file at the end.
    #[test]
    fn an_earlier_recording_is_put_aside() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(put_aside(d, "Live"), Ok(0));
        for n in 1..=3u8 {
            std::fs::write(d.join("Live.mp4.part"), [&ts(3)[..], &[n]].concat()).unwrap();
            if n < 3 {
                assert_eq!(put_aside(d, "Live"), Ok(1));
                assert!(!d.join("Live.mp4.part").exists());
            }
        }
        assert_eq!(recorded(d, "Live").len(), 1, "this run's alone");
        assert_eq!(bytes(d, "Live"), Some(3 * (3 * 188 + 1)));
        let kept = keep(d, "Live", None, None, Runs::Follow, &Holds::All).unwrap();
        assert_eq!(kept.file, d.join("Live.ts"));
        assert_eq!(*std::fs::read(&kept.file).unwrap().last().unwrap(), 3);
        for (i, f) in kept.beside.iter().enumerate() {
            assert_eq!(*f, d.join(format!("Live (recording {}).ts", i + 1)));
            assert_eq!(
                *std::fs::read(f).unwrap().last().unwrap() as usize,
                i + 1,
                "in their order"
            );
        }
        assert_eq!(names(d).len(), 3, "{:?}", names(d));
    }

    /// A broadcast recorded from its start is gone on with by yt-dlp itself, from its notes; with
    /// notes it can't read it would begin anew.
    #[test]
    fn a_recording_yt_dlp_continues_stays() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let part = d.join("Live.f299.mp4.part");
        let notes = d.join("Live.f299.mp4.ytdl");
        std::fs::write(&part, ts(3)).unwrap();
        std::fs::write(
            &notes,
            r#"{"downloader": {"current_fragment": {"index": 9}}}"#,
        )
        .unwrap();
        assert_eq!(put_aside(d, "Live"), Ok(0));
        assert!(part.exists());
        std::fs::write(&notes, r#"{"downloader": {"curr"#).unwrap();
        assert_eq!(put_aside(d, "Live"), Ok(1));
        assert!(d.join("Live.recording1.f299.mp4.part").exists() && !notes.exists());
    }

    #[test]
    fn an_empty_file_says_it_has_begun() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(bytes(d, "Live"), None);
        std::fs::write(d.join("Live.mp4.part"), b"").unwrap();
        assert_eq!(bytes(d, "Live"), Some(0));
    }

    /// Hours lost are noticed, a last piece cut isn't taken for them; by the size when a length
    /// isn't known.
    #[test]
    fn a_short_file_is_not_the_whole_recording() {
        let hours = |h: f64| Some(h * 3600.0);
        assert!(as_long(hours(3.0), hours(3.0), 0, 0));
        assert!(as_long(hours(2.99), hours(3.0), 0, 0));
        assert!(!as_long(hours(1.0), hours(3.0), 0, 0));
        assert!(as_long(Some(8.0), Some(10.0), 0, 0));
        assert!(!as_long(Some(4.0), Some(10.0), 0, 0));
        assert!(as_long(None, hours(3.0), 90, 100));
        assert!(!as_long(None, hours(3.0), 10, 100));
        assert!(!as_long(hours(3.0), None, 0, 100));
    }

    #[test]
    fn a_broadcast_that_is_over_is_told_from_a_failure() {
        assert!(broadcast_over(
            "yt-dlp failed: [youtube] x: This live event has ended."
        ));
        assert!(broadcast_over(
            "ERROR: [twitch:stream] The channel is offline"
        ));
        assert!(!broadcast_over("HTTP Error 500: Internal Server Error"));
    }
}
