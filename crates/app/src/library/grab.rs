//! Thumbnails made on a thread of their own, one at a time at background priority, the newest
//! asked first (the tiles in view): a video's frame a tenth of the way in (ffmpeg's pick of the
//! liveliest of a second's frames), a song's cover (its own, else its folder's
//! cover.jpg/folder.jpg). Kept in the data folder (`library/thumbs`, named by the file's path,
//! size and date: a changed file gets a new one); a file ffmpeg can't read is noted, never
//! tried again. Without ffmpeg nothing is made (looked for again a minute later). While the
//! system is short of memory none is made either (ffmpeg would ask for more of it): asked again a
//! minute later, as one whose ffmpeg couldn't start; neither is noted as unreadable.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant, UNIX_EPOCH};

use crate::launch::Ran;

/// A thumbnail asked for.
pub struct Want {
    pub id: u64,
    pub path: PathBuf,
    /// A song's: its square cover, not a frame.
    pub music: bool,
}

/// A thumbnail made (None: none can be), and the file's length when ffmpeg said it.
pub struct Made {
    pub id: u64,
    pub image: Option<egui::ColorImage>,
    pub duration: Option<f64>,
}

/// A video's frame: 16:9, cropped to fill.
const VIDEO_VF: &str =
    "thumbnail=24,scale=320:180:force_original_aspect_ratio=increase,crop=320:180";

/// A cover: square, cropped to fill.
const COVER_VF: &str = "scale=240:240:force_original_aspect_ratio=increase,crop=240:240";

/// The longest one ffmpeg run may take (a broken file never holds the others up).
const LIMIT: Duration = Duration::from_secs(20);

/// The names a folder's cover goes by.
const COVERS: &[&str] = &[
    "cover",
    "folder",
    "front",
    "album",
    "albumart",
    "albumartsmall",
];

/// The thread's state.
struct Grabber {
    /// `<data>/library/thumbs`.
    dir: Option<PathBuf>,
    /// ffmpeg as last looked for, and when.
    ffmpeg: Option<(Option<PathBuf>, Instant)>,
}

/// Start the thumbnails' thread, beside the window's (#11): its asks' sender and its answers'
/// receiver. A thread the system never gives (it is out of memory) drops their other ends, which
/// the window sees: asked again later.
pub fn start(ctx: &egui::Context) -> (Sender<Want>, Receiver<Made>) {
    let (want_tx, want_rx) = std::sync::mpsc::channel::<Want>();
    let (made_tx, made_rx) = std::sync::mpsc::channel();
    let ctx = ctx.clone();
    crate::launch::spawn("library-thumbs", move || {
        #[cfg(windows)]
        crate::win32::background_thread();
        #[cfg(unix)]
        crate::unix::background_thread();
        let mut g = Grabber {
            dir: mdm_ipc::data_dir().map(|d| d.join("library").join("thumbs")),
            ffmpeg: None,
        };
        // Asked, not made yet: the newest last (made first).
        let mut stack: Vec<Want> = Vec::new();
        let mut asked: HashSet<u64> = HashSet::new();
        loop {
            if stack.is_empty() {
                match want_rx.recv() {
                    Ok(w) => {
                        asked.insert(w.id);
                        stack.push(w);
                    }
                    Err(_) => return,
                }
            }
            while let Ok(w) = want_rx.try_recv() {
                if asked.insert(w.id) {
                    stack.push(w);
                } else if let Some(at) = stack.iter().position(|s| s.id == w.id) {
                    // Asked again (in view again): to the top.
                    let again = stack.remove(at);
                    stack.push(again);
                }
            }
            let Some(w) = stack.pop() else { continue };
            asked.remove(&w.id);
            let made = g.make(&w);
            if made_tx.send(made).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
    (want_tx, made_rx)
}

impl Grabber {
    /// ffmpeg, looked for at most once a minute (DDM's tools folder, the person's own, the
    /// system's on Linux and macOS).
    fn ffmpeg(&mut self) -> Option<PathBuf> {
        if let Some((exe, at)) = &self.ffmpeg
            && at.elapsed() < Duration::from_secs(60)
        {
            return exe.clone();
        }
        let exe = mdm_tools::tools_dir()
            .and_then(|d| mdm_tools::ffmpeg::installed(&d))
            .map(|i| i.exe);
        self.ffmpeg = Some((exe.clone(), Instant::now()));
        exe
    }

    fn make(&mut self, w: &Want) -> Made {
        let none = Made {
            id: w.id,
            image: None,
            duration: None,
        };
        let (Some(dir), Ok(meta)) = (self.dir.clone(), std::fs::metadata(&w.path)) else {
            return none;
        };
        let name = cache_name(&w.path, meta.len(), modified(&meta), w.music);
        let png = dir.join(format!("{name}.png"));
        let failed = dir.join(format!("{name}.none"));
        let length = dir.join(format!("{name}.len"));
        let read_length = || {
            std::fs::read_to_string(&length)
                .ok()
                .and_then(|s| s.trim().parse().ok())
        };
        if let Some(image) = read_png(&png) {
            return Made {
                id: w.id,
                image: Some(image),
                duration: read_length(),
            };
        }
        if failed.exists() {
            return Made {
                duration: read_length(),
                ..none
            };
        }
        // The system short of memory: none made now (the tile asks again a minute later).
        if crate::lowmem::short().is_some() {
            return Made {
                duration: read_length(),
                ..none
            };
        }
        let Some(ffmpeg) = self.ffmpeg() else {
            return none;
        };
        if std::fs::create_dir_all(&dir).is_err() {
            return none;
        }
        let tmp = dir.join(format!("{name}.tmp.png"));
        let probed = mdm_tools::convert::probe(&ffmpeg, &w.path).ok();
        let duration = probed.as_ref().and_then(|p| p.duration);
        if let Some(d) = duration {
            let _ = std::fs::write(&length, format!("{d:.1}"));
        }
        let ran = if w.music {
            cover(
                &ffmpeg,
                &w.path,
                probed.as_ref().and_then(|p| p.cover),
                &tmp,
            )
        } else {
            let stream = match probed.as_ref() {
                Some(p) if p.cover == Some(0) && p.video.is_some() => 1,
                _ => 0,
            };
            frame(&ffmpeg, &w.path, stream, duration, &tmp)
        };
        if ran == Ran::Done
            && std::fs::rename(&tmp, &png).is_ok()
            && let Some(image) = read_png(&png)
        {
            return Made {
                id: w.id,
                image: Some(image),
                duration,
            };
        }
        let _ = std::fs::remove_file(&tmp);
        // ffmpeg couldn't start, or the system ran short of memory meanwhile: the file may be
        // fine, tried again later.
        if ran == Ran::NotStarted || crate::lowmem::short().is_some() {
            return Made { duration, ..none };
        }
        // Never tried again (the file's next change makes a new name).
        let _ = std::fs::write(&failed, b"");
        Made { duration, ..none }
    }
}

/// The thumbnail's name: the file's path, size and date, and what it shows.
pub fn cache_name(path: &Path, len: u64, modified: u64, music: bool) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(path.to_string_lossy().as_bytes());
    h.update(format!("|{len}|{modified}|{}|1", if music { "m" } else { "v" }).as_bytes());
    hex::encode(&h.finalize()[..10])
}

fn modified(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

fn read_png(path: &Path) -> Option<egui::ColorImage> {
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

/// ffmpeg, quiet, its window never shown, below normal priority.
fn ffmpeg_cmd(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS.
        cmd.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    cmd
}

/// `first`, else `second` when `first` ran and made nothing (one that couldn't start says so).
fn or_else(first: Ran, second: impl FnOnce() -> Ran) -> Ran {
    match first {
        Ran::Failed => second(),
        done_or_not_started => done_or_not_started,
    }
}

/// One ffmpeg run that writes `out`: done only when `out` is there.
fn run_to(cmd: &mut Command, out: &Path) -> Ran {
    match crate::launch::run_for(cmd, LIMIT) {
        Ran::Done if !out.is_file() => Ran::Failed,
        ran => ran,
    }
}

/// A video's frame a tenth of the way in (from its start when that gives none).
fn frame(exe: &Path, path: &Path, stream: usize, duration: Option<f64>, out: &Path) -> Ran {
    let at = duration.map_or(20.0, |d| (d * 0.1).clamp(1.0, 600.0));
    let run = |seek: Option<f64>| {
        let mut cmd = ffmpeg_cmd(exe);
        if let Some(s) = seek {
            cmd.arg("-ss").arg(format!("{s:.1}"));
        }
        cmd.arg("-i").arg(path);
        cmd.args(["-map", &format!("0:v:{stream}"), "-an", "-sn", "-dn"]);
        cmd.args(["-frames:v", "1", "-vf", VIDEO_VF, "-threads", "2"]);
        cmd.arg(out);
        run_to(&mut cmd, out)
    };
    or_else(run(Some(at)), || run(None))
}

/// A song's cover: its own picture (`cover`: its place among the file's pictures), else its
/// folder's.
fn cover(exe: &Path, path: &Path, own: Option<usize>, out: &Path) -> Ran {
    let from = |input: &Path, map: Option<String>| {
        let mut cmd = ffmpeg_cmd(exe);
        cmd.arg("-i").arg(input);
        if let Some(m) = map {
            cmd.args(["-map", &m]);
        }
        cmd.args(["-frames:v", "1", "-vf", COVER_VF]);
        cmd.arg(out);
        run_to(&mut cmd, out)
    };
    let own = own.map_or(Ran::Failed, |n| from(path, Some(format!("0:v:{n}"))));
    or_else(own, || {
        folder_cover(path).map_or(Ran::Failed, |art| from(&art, None))
    })
}

/// The cover beside a song (cover.jpg, folder.png...).
fn folder_cover(path: &Path) -> Option<PathBuf> {
    let dir = path.parent()?;
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let ext = p
                .extension()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            COVERS.contains(&stem.as_str()) && matches!(ext.as_str(), "jpg" | "jpeg" | "png")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_file_gets_a_new_name() {
        let p = Path::new("/v/a.mkv");
        let n = cache_name(p, 100, 5, false);
        assert_eq!(n.len(), 20);
        assert_eq!(n, cache_name(p, 100, 5, false));
        assert_ne!(n, cache_name(p, 101, 5, false));
        assert_ne!(n, cache_name(p, 100, 6, false));
        assert_ne!(n, cache_name(p, 100, 5, true));
        assert_ne!(n, cache_name(Path::new("/v/b.mkv"), 100, 5, false));
    }

    /// A file is noted unreadable only when ffmpeg ran on it and made nothing: one that couldn't
    /// start (the system out of memory) is no answer about the file.
    #[test]
    fn a_program_that_could_not_start_is_no_answer_about_the_file() {
        assert_eq!(or_else(Ran::Failed, || Ran::Done), Ran::Done);
        assert_eq!(or_else(Ran::Done, || Ran::Failed), Ran::Done);
        assert_eq!(or_else(Ran::NotStarted, || Ran::Done), Ran::NotStarted);
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.png");
        let mut missing = Command::new(dir.path().join("no-such-program.exe"));
        assert_eq!(run_to(&mut missing, &out), Ran::NotStarted);
    }

    /// With a real ffmpeg (MDM_TEST_FFMPEG): a frame from a made-up clip, cached; a file it
    /// can't read is noted and not tried again.
    #[test]
    #[ignore = "needs ffmpeg (MDM_TEST_FFMPEG)"]
    fn a_frame_from_a_clip_cached_and_a_broken_file_noted() {
        let Some(exe) = std::env::var_os("MDM_TEST_FFMPEG").map(PathBuf::from) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("clip.mkv");
        let ok = Command::new(&exe)
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=30:size=640x360:rate=25")
            .args(["-c:v", "mpeg4", "-y"])
            .arg(&clip)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "ffmpeg made the clip");
        let mut g = Grabber {
            dir: Some(dir.path().join("thumbs")),
            ffmpeg: Some((Some(exe.clone()), Instant::now())),
        };
        let started = Instant::now();
        let made = g.make(&Want {
            id: 1,
            path: clip.clone(),
            music: false,
        });
        let first = started.elapsed();
        let image = made.image.expect("a frame");
        assert_eq!(image.size, [320, 180]);
        assert!((made.duration.unwrap() - 30.0).abs() < 1.0);
        // Again: from the cache, at once.
        let started = Instant::now();
        assert!(
            g.make(&Want {
                id: 1,
                path: clip,
                music: false
            })
            .image
            .is_some()
        );
        let cached = started.elapsed();
        assert!(cached < first, "{cached:?} >= {first:?}");
        let broken = dir.path().join("broken.mkv");
        std::fs::write(&broken, b"not a video").unwrap();
        let w = Want {
            id: 2,
            path: broken,
            music: false,
        };
        assert!(g.make(&w).image.is_none());
        let noted = std::fs::read_dir(dir.path().join("thumbs"))
            .unwrap()
            .flatten()
            .any(|e| e.path().extension().is_some_and(|x| x == "none"));
        assert!(noted);
        println!("thumbnail: made in {first:?}, from the cache in {cached:?}");
    }
}
