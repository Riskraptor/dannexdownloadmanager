//! The sound alone of a live broadcast's recording, when its choice asked for nothing else: an
//! MP3, an Opus or a FLAC, or the sound as the site has it. A broadcast seldom ends by itself, so
//! DDM makes that file here however the recording ended, stopped or over.
//!
//! First each run's sound is taken out of what it recorded, nothing encoded, then the runs follow
//! each other, then that is made into the file. Each step is checked before the next, and what
//! was recorded goes only at the very end: whatever fails before leaves every part where it was,
//! for [`super::keep`] to keep as it keeps any recording.

use super::*;
use crate::convert::Audio;
use crate::resolve::{AudioOut, audio_conversion, sound_only};

/// What a recording's choice saves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::video) enum Holds {
    /// The picture and its sound.
    #[default]
    All,
    /// The sound alone, made into this; None: as the site has it.
    Sound(Option<AudioOut>),
}

impl Holds {
    /// What choice `selector` saves, its file of type `ext` (empty: not known).
    pub(in crate::video) fn of(selector: &str, ext: &str) -> Holds {
        match audio_conversion(selector) {
            Some(out) => Holds::Sound(Some(out)),
            None if sound_only(selector, ext) => Holds::Sound(None),
            None => Holds::All,
        }
    }
}

/// How `out` is called, in the download's log.
pub(super) fn called(out: Option<&AudioOut>) -> &'static str {
    match out.map(|o| o.format) {
        Some("mp3") => "an MP3",
        Some("opus") => "an Opus file",
        Some(_) => "a FLAC",
        None => "a file of the sound alone",
    }
}

/// The file type a sound is saved in as it is.
fn own_type(codec: &str) -> &'static str {
    match codec {
        "aac" | "alac" => "m4a",
        "mp3" => "mp3",
        "opus" => "opus",
        "vorbis" => "ogg",
        "flac" => "flac",
        // Holds any sound.
        _ => "mka",
    }
}

/// Whether `sound` is what `out` asks for already: then it is never encoded a second time. An MP3
/// is at the bitrate chosen or below it (encoding it higher adds nothing but size).
fn is_already(out: &AudioOut, sound: &Audio) -> bool {
    let most = (out.quality.as_deref())
        .and_then(|q| q.trim_end_matches(['K', 'k']).parse::<u32>().ok())
        .filter(|k| *k > 0);
    sound.codec == out.format
        && most.is_none_or(|most| sound.bitrate.is_none_or(|is| is <= most + 8))
}

/// The type of the file `sound` becomes for `out`, and the arguments that make it.
pub(super) fn made_as(out: Option<&AudioOut>, sound: &Audio) -> (&'static str, Vec<String>) {
    let (ext, mut args) = match out {
        Some(out) if !is_already(out, sound) => {
            let mut args = out.encoded();
            // Neither holds every layout of more than two speakers.
            if out.format != "flac" && sound.channels.is_some_and(|c| c > 2) {
                args.extend(["-ac".into(), "2".into()]);
            }
            (out.format, args)
        }
        Some(out) => (out.format, vec!["-c:a".into(), "copy".into()]),
        None => (own_type(&sound.codec), vec!["-c:a".into(), "copy".into()]),
    };
    let muxer = match ext {
        "m4a" => {
            args.extend(["-movflags".into(), "+faststart".into()]);
            "ipod"
        }
        "mka" => "matroska",
        other => other,
    };
    args.extend(["-f".into(), muxer.into()]);
    (ext, args)
}

/// Files being made: taken away again, but those put in place meanwhile.
#[derive(Default)]
struct Making(Vec<PathBuf>);

impl Making {
    fn file(&mut self, at: PathBuf) -> PathBuf {
        self.0.push(at.clone());
        at
    }
}

impl Drop for Making {
    fn drop(&mut self) {
        remove(&self.0);
    }
}

/// The sound of one run, taken out of its `parts` into `to` as it is. None: they have none, or
/// more than one, or it didn't all get there.
fn taken_out(ffmpeg: &Path, parts: &[PathBuf], to: &Path) -> Option<()> {
    let with_sound: Vec<(&PathBuf, Media)> = parts
        .iter()
        .filter_map(|p| Some((p, probe(ffmpeg, p).ok()?)))
        .filter(|(_, m)| m.audio.is_some())
        .collect();
    let [(part, of)] = with_sound.as_slice() else {
        return None;
    };
    let made = run_ffmpeg(ffmpeg, |cmd| {
        cmd.arg("-i")
            .arg(part)
            .args(["-map", "0:a:0", "-c", "copy", "-f", "matroska"])
            .arg(to);
    });
    let is = made.then(|| probe(ffmpeg, to).ok())??;
    let long = is
        .duration
        .zip(of.duration)
        .is_some_and(|(is, of)| as_long(Some(is), Some(of), 0, 0));
    // A sound's own file says how long it would have been, not how much of it came: by its size.
    let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    let all_there = of.video.is_none() && size(to) * 10 >= size(part) * 8;
    (is.audio.is_some() && (long || all_there)).then_some(())
}

/// `sound` made into `out` as `<at>.<type>`. None: it couldn't be, or not as long.
fn made_into(
    ffmpeg: &Path,
    sound: &Path,
    out: Option<&AudioOut>,
    at: impl FnOnce(&str) -> PathBuf,
) -> Option<(PathBuf, &'static str)> {
    let of = probe(ffmpeg, sound).ok()?;
    let (ext, args) = made_as(out, of.audio.as_ref()?);
    let to = at(ext);
    let made = run_ffmpeg(ffmpeg, |cmd| {
        cmd.arg("-i")
            .arg(sound)
            .args(["-map", "0:a:0"])
            .args(args)
            .arg(&to);
    });
    let is = made.then(|| probe(ffmpeg, &to).ok())??;
    let long = is
        .duration
        .zip(of.duration)
        .is_some_and(|(is, of)| is > 0.0 && as_long(Some(is), Some(of), 0, 0));
    (is.audio.is_some() && is.video.is_none() && long).then_some((to, ext))
}

/// The sound of what was recorded of `<stem>` in `dir`, as [`super::keep`] is asked for it
/// (`ended`, `how`), made into `out`. None: it couldn't be, and what was recorded is still there.
pub(super) fn kept(
    dir: &Path,
    stem: &str,
    ffmpeg: &Path,
    ended: Option<&Path>,
    how: Runs,
    out: Option<&AudioOut>,
) -> Option<Kept> {
    let mut runs = earlier(dir, stem);
    let last: Vec<PathBuf> = match ended {
        Some(file) => vec![file.to_owned()],
        None => recorded(dir, stem).into_iter().map(|(p, _)| p).collect(),
    };
    if !last.is_empty() {
        runs.push(last);
    }
    let mut making = Making::default();
    let mut sounds: Vec<PathBuf> = Vec::new();
    for (n, parts) in runs.iter().enumerate() {
        let to = making.file(dir.join(format!("{stem}.ddm-recording{}.mka", n + 1)));
        taken_out(ffmpeg, parts, &to)?;
        sounds.push(to);
    }
    let count = sounds.len();
    if count > 1 && how == Runs::Follow {
        let all = making.file(dir.join(format!("{stem}.ddm-recording0.mka")));
        if one_after_another(ffmpeg, &sounds, &all) {
            sounds = vec![all];
        }
    }
    let mut made = Vec::new();
    for (n, sound) in sounds.iter().enumerate() {
        let (file, ext) = made_into(ffmpeg, sound, out, |ext| {
            making.file(dir.join(format!("{stem}.ddm-recording-sound{n}.{ext}")))
        })?;
        made.push((file, ext));
    }
    let (last, before) = made.split_last()?;
    let mut kept = Kept::default();
    for (n, (file, ext)) in before.iter().enumerate() {
        let to = free_name(dir, &format!("{stem} (recording {})", n + 1), ext);
        rename(file, &to).ok()?;
        kept.beside.push(to);
    }
    // In the place of the file the broadcast ended with, when that has its name already.
    let (file, ext) = last;
    let to = match ended {
        Some(e) if e.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) => e.to_owned(),
        _ => free_name(dir, stem, ext),
    };
    rename(file, &to).ok()?;
    for part in runs.iter().flatten().filter(|p| **p != to) {
        remove(std::slice::from_ref(part));
    }
    kept.file = to;
    kept.notes.push(match out {
        Some(_) => format!("Only its sound was asked for: made into {}", called(out)),
        None => "Only its sound was asked for: kept as the site has it".into(),
    });
    if !kept.beside.is_empty() {
        kept.notes
            .push(format!("What was recorded is in {count} files"));
    } else if count > 1 {
        kept.notes
            .push(format!("Recorded in {count} parts, joined into one file"));
    }
    Some(kept)
}

#[cfg(test)]
mod tests;
