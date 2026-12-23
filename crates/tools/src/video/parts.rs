//! A long recording saved as one file per chapter too (an album's songs, a talk's parts): in a
//! folder of its own beside the whole one, numbered and named after the chapters, nothing
//! encoded again. A picture starts at the keyframe before its chapter, a sound at the chapter.
//!
//! The whole file stays the download: what goes wrong here costs only the parts.

use super::extras::{Chapter, ext_of, ffmpeg_on};
use super::*;
use std::ffi::OsString;

/// The most characters of a chapter's title in its file's name.
const NAME: usize = 100;
/// How long one part may take: it is only copied.
const PART_TIME: Duration = Duration::from_secs(600);

/// The folder of `file`'s parts: its own name, without the type.
fn folder_of(file: &Path) -> Option<PathBuf> {
    let stem = file.file_stem()?.to_string_lossy();
    // Windows drops dots and spaces at a folder's end.
    let name = stem.trim_end_matches(['.', ' ']);
    let same = file.file_name()?.to_string_lossy() == name;
    (!name.is_empty() && !same).then(|| file.with_file_name(name))
}

/// The name of part `n` (from 1) of `all`, of type `ext`: "03 - Opening.mp3".
fn name_of(n: usize, all: usize, title: &str, ext: &str) -> String {
    let digits = all.to_string().len().max(2);
    let title: String = title.chars().take(NAME).collect();
    let title = match title.trim() {
        "" => String::new(),
        t => format!(" - {t}"),
    };
    mdm_engine::naming::sanitize(&format!("{n:0digits$}{title}.{ext}"))
}

/// ffmpeg's words that cut part `n` of `all` out of `file`, of type `ext`.
fn words(file: &Path, ext: &str, c: &Chapter, n: usize, all: usize) -> Vec<OsString> {
    let secs = |ms: u64| format!("{}.{:03}", ms / 1000, ms % 1000);
    let song = crate::resolve::cover_in(ext);
    let mut out: Vec<OsString> = Vec::new();
    let mut add = |words: &[&str]| out.extend(words.iter().map(OsString::from));
    let (from, to) = (secs(c.start), secs(c.end));
    // An Ogg file is cut as it is read: sought in, its times come out wrong.
    if ext != "opus" {
        add(&["-ss", &from, "-to", &to]);
    }
    add(&["-i"]);
    out.push(file.into());
    let mut add = |words: &[&str]| out.extend(words.iter().map(OsString::from));
    if ext == "opus" {
        add(&["-ss", &from, "-to", &to, "-map", "0:a:0", "-c", "copy"]);
    } else if song {
        // The cover comes from the whole song, once more read: cut with it, it would hold the
        // sound back to the chapter's time.
        add(&["-i"]);
        out.push(file.into());
        let mut add = |words: &[&str]| out.extend(words.iter().map(OsString::from));
        add(&["-map", "0:a:0", "-map", "1:v:0?", "-c", "copy"]);
        add(&["-disposition:v:0", "attached_pic", "-map_metadata", "0"]);
        // FLAC says how long it is at its start: written anew, as exact as before.
        if ext == "flac" {
            add(&["-c:a", "flac"]);
        }
    } else {
        add(&["-map", "0", "-dn", "-ignore_unknown", "-c", "copy"]);
        add(&["-avoid_negative_ts", "make_zero"]);
    }
    let mut add = |words: &[&str]| out.extend(words.iter().map(OsString::from));
    add(&["-map_chapters", "-1"]);
    // (An Ogg file's tags are its sound's.)
    let tag = if ext == "opus" {
        "-metadata:s:a:0"
    } else {
        "-metadata"
    };
    if !c.title.is_empty() {
        add(&[tag, &format!("title={}", c.title)]);
    }
    if song {
        add(&[tag, &format!("track={n}/{all}")]);
        if let Some(album) = file.file_stem() {
            add(&[tag, &format!("album={}", album.to_string_lossy())]);
        }
    }
    match ext {
        "mp3" => add(&["-id3v2_version", "3"]),
        "mp4" | "m4v" | "mov" | "m4a" => add(&["-movflags", "+faststart"]),
        _ => {}
    }
    out
}

/// A name in `dir` nothing has: `name`, or "name (2)".
fn free(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let mut at = dir.join(name);
    let mut n = 2;
    while at.exists() {
        at = dir.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    at
}

/// `file` cut into its `chapters`: the folder they are in and how many it holds. None: stopped.
/// Why not, else; the parts made before that stay.
pub(super) fn cut(
    file: &Path,
    chapters: &[Chapter],
    ffmpeg: &Path,
    stop: &AtomicBool,
) -> Result<Option<(PathBuf, usize)>, String> {
    let dir = folder_of(file).ok_or("its name can't be a folder's")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ext = ext_of(file);
    let t = Instant::now();
    for (i, c) in chapters.iter().enumerate() {
        let temp = dir.join(format!(".ddm-part.{ext}"));
        let mut cmd = ffmpeg_on(ffmpeg);
        cmd.args(words(file, &ext, c, i + 1, chapters.len()))
            .arg(&temp);
        let made = match proc::output_until(cmd, "ffmpeg", PART_TIME, Some(stop)) {
            Ok(_) => std::fs::rename(
                &temp,
                free(&dir, &name_of(i + 1, chapters.len(), &c.title, &ext)),
            )
            .map_err(|e| Some(e.to_string())),
            Err(ProcError::Stopped(_)) => Err(None),
            Err(e) => Err(Some(e.to_string())),
        };
        if let Err(why) = made {
            let _ = std::fs::remove_file(&temp);
            // Nothing made: no empty folder left.
            let _ = std::fs::remove_dir(&dir);
            return why.map_or(Ok(None), Err);
        }
    }
    tracing::info!(
        "video: cut into {} chapters in {} ms",
        chapters.len(),
        t.elapsed().as_millis()
    );
    Ok(Some((dir, chapters.len())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chapter(start: u64, end: u64, title: &str) -> Chapter {
        Chapter {
            start,
            end,
            title: title.into(),
        }
    }

    #[test]
    fn parts_are_numbered_and_named() {
        assert_eq!(name_of(3, 9, "Opening", "mp3"), "03 - Opening.mp3");
        assert_eq!(name_of(3, 120, "", "mp4"), "003.mp4");
        let odd = name_of(1, 2, "a/b: \"c\"?", "mp4");
        assert!(!odd.contains(['/', ':', '"', '?']), "{odd}");
        assert!(name_of(1, 2, &"x".repeat(400), "mp4").len() < 130);
        let of = |f: &str| folder_of(&Path::new("d").join(f));
        assert_eq!(of("Talk.mp4"), Some(Path::new("d").join("Talk")));
        assert_eq!(of("Wait....mp4"), Some(Path::new("d").join("Wait")));
        assert_eq!(of("Talk"), None, "the file itself");
    }

    #[test]
    fn a_part_is_asked_for_by_its_times() {
        let of = |ext: &str| -> Vec<String> {
            let file = PathBuf::from(format!("Album.{ext}"));
            words(&file, ext, &chapter(60_500, 300_000, "Two"), 2, 3)
                .iter()
                .map(|w| w.to_string_lossy().into_owned())
                .collect()
        };
        let has = |w: &[String], these: &[&str]| w.windows(these.len()).any(|x| x == these);
        let film = of("mp4");
        assert!(
            has(&film, &["-ss", "60.500", "-to", "300.000", "-i"]),
            "{film:?}"
        );
        assert!(has(&film, &["-metadata", "title=Two"]) && has(&film, &["-map", "0"]));
        assert!(!film.iter().any(|w| w.starts_with("track=")), "{film:?}");
        let song = of("mp3");
        assert!(has(&song, &["-metadata", "track=2/3"]), "{song:?}");
        assert!(has(&song, &["-metadata", "album=Album"]));
        let ogg = of("opus");
        assert_eq!(ogg[0], "-i", "{ogg:?}");
        assert!(has(&ogg, &["-metadata:s:a:0", "title=Two"]));
    }

    /// With the real helper (`MDM_TEST_FFMPEG`; without it the check says so and passes): the
    /// parts are there, as long as their chapters, and the whole file as it was.
    #[test]
    fn a_long_recording_becomes_a_file_per_chapter() {
        let Some(ff) = super::super::extras::real() else {
            eprintln!("no MDM_TEST_FFMPEG: not checked");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let never = AtomicBool::new(false);
        let chapters = [
            chapter(0, 2000, "One"),
            chapter(2000, 5000, "Two: the \"second\""),
            chapter(5000, 6000, ""),
        ];
        for (name, coder) in [
            ("Album.mp3", "libmp3lame"),
            ("Album.m4a", "aac"),
            ("Album.flac", "flac"),
            ("Album.opus", "libopus"),
            ("Film.mp4", "aac"),
            ("Film.mkv", "aac"),
        ] {
            let dir = dir.path().join(name.replace('.', "-"));
            std::fs::create_dir(&dir).unwrap();
            let whole = dir.join(name);
            let mut cmd = ffmpeg_on(&ff);
            cmd.args(["-f", "lavfi", "-i", "sine=frequency=440:duration=6"]);
            if name.starts_with("Film") {
                cmd.args([
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=160x90:rate=10:duration=6",
                ]);
                cmd.args(["-c:v", "mpeg4", "-g", "10"]);
            }
            cmd.args(["-c:a", coder]).arg(&whole);
            proc::output_until(cmd, "ffmpeg", Duration::from_secs(60), None).unwrap();
            let before = std::fs::read(&whole).unwrap();
            let (folder, n) = cut(&whole, &chapters, &ff, &never).unwrap().unwrap();
            assert_eq!(n, 3);
            assert_eq!(std::fs::read(&whole).unwrap(), before, "{name}");
            let mut parts: Vec<PathBuf> = std::fs::read_dir(&folder)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            parts.sort();
            assert_eq!(parts.len(), 3, "{parts:?}");
            for (part, c) in parts.iter().zip(&chapters) {
                let mut cmd = std::process::Command::new(&ff);
                cmd.args(["-hide_banner", "-i"]).arg(part);
                let told = String::from_utf8_lossy(&cmd.output().unwrap().stderr).into_owned();
                let length = told.split("Duration: 00:00:").nth(1).unwrap_or("");
                let length: f64 = length.get(..5).and_then(|t| t.parse().ok()).unwrap_or(0.0);
                let wanted = (c.end - c.start) as f64 / 1000.0;
                assert!((length - wanted).abs() < 0.5, "{part:?}: {length}\n{told}");
                assert!(!told.contains("Chapter #"), "{told}");
                assert!(told.contains(&c.title), "{told}");
            }
            // Cut again: nothing there is written over.
            cut(&whole, &chapters[..1], &ff, &never).unwrap().unwrap();
            assert!(
                folder
                    .join(format!("01 - One (2).{}", ext_of(&whole)))
                    .is_file()
            );
            // Stopped: nothing half made stays.
            let stopped = AtomicBool::new(true);
            assert_eq!(cut(&whole, &chapters, &ff, &stopped), Ok(None));
            assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 4, "{name}");
        }
    }
}
