//! Converting a finished video or sound file with ffmpeg (DDM's own copy, the person's, or the
//! system's: [`crate::ffmpeg::installed`]): to MP3, to M4A, to an MP4 any phone plays (H.264 and
//! AAC, at most 1920 pixels a side), or to a smaller video (720p).
//!
//! - **Fast first.** Nothing is encoded that can be copied: an M4A from a video whose sound is
//!   AAC, or a phone MP4 from an H.264 and AAC file in another box (an MKV), only moves the
//!   streams into the new file (a remux, seconds for an hour). Video is encoded on the graphics
//!   card when it can (NVENC, Quick Sync, AMF, VideoToolbox, VA-API, Windows' Media Foundation),
//!   each tried once with a tiny test encode ([`encoders`]); the processor's encoder otherwise,
//!   and when the card's fails mid-way the next one takes over.
//! - **Never a half file under the final name.** ffmpeg writes `.ddm-convert-<name>` beside the
//!   original; only a whole file is renamed to its name, never over another file
//!   ([`place`]). A stop, a crash or a full disk leaves at most the temporary file, removed when
//!   the conversion ends.
//! - The disk's free space is looked at first (an estimate of the new file), and ffmpeg's "No
//!   space left on device" said as [`ConvertError::NoSpace`].

mod encoders;
mod media;
mod place;
mod plan;
mod run;

pub use encoders::{Encoder, encoders};
pub use media::{Audio, Media, Video, parse_media, probe};
pub use place::{place, temp_path};
pub use plan::{Plan, plan};
use run::run;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};

/// What a file is converted to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum Target {
    /// MP3 at this many kbps (constant bitrate, as every player reads).
    Mp3(u32),
    /// The sound alone, AAC in an .m4a (copied when it is AAC already).
    M4a,
    /// An MP4 any phone plays: H.264 (High, 8-bit 4:2:0) and AAC, at most 1920 pixels a side,
    /// moov at the front (it plays while it copies).
    Phone,
    /// A smaller H.264 MP4: at most 1280 pixels a side, a lower quality.
    Smaller,
}

/// The MP3 bitrates offered.
pub const MP3_RATES: [u32; 3] = [320, 192, 128];

impl Target {
    /// Every target, in the order menus list them.
    pub fn all() -> Vec<Target> {
        let mut v: Vec<Target> = MP3_RATES.iter().map(|k| Target::Mp3(*k)).collect();
        v.extend([Target::M4a, Target::Phone, Target::Smaller]);
        v
    }

    /// Its key in settings and requests: `mp3-320`, `m4a`, `phone`, `smaller`.
    pub fn key(self) -> String {
        match self {
            Target::Mp3(k) => format!("mp3-{k}"),
            Target::M4a => "m4a".into(),
            Target::Phone => "phone".into(),
            Target::Smaller => "smaller".into(),
        }
    }

    pub fn from_key(key: &str) -> Option<Target> {
        match key {
            "m4a" => Some(Target::M4a),
            "phone" => Some(Target::Phone),
            "smaller" => Some(Target::Smaller),
            k => {
                let kbps: u32 = k.strip_prefix("mp3-")?.parse().ok()?;
                (32..=320).contains(&kbps).then_some(Target::Mp3(kbps))
            }
        }
    }

    /// The new file's extension.
    pub fn ext(self) -> &'static str {
        match self {
            Target::Mp3(_) => "mp3",
            Target::M4a => "m4a",
            Target::Phone | Target::Smaller => "mp4",
        }
    }

    /// ffmpeg's muxer for it (named, not guessed from the temporary name).
    fn format(self) -> &'static str {
        match self {
            Target::Mp3(_) => "mp3",
            Target::M4a => "ipod",
            Target::Phone | Target::Smaller => "mp4",
        }
    }

    /// Does it need a picture (a video) in the file?
    pub fn video(self) -> bool {
        matches!(self, Target::Phone | Target::Smaller)
    }

    /// The new file's name beside `name` (`clip.mkv` → `clip.mp4`); a name the original has
    /// already gets a word (`clip (phone).mp4`, `clip (smaller).mp4`, `song (192 kbps).mp3`).
    pub fn file_name(self, name: &str) -> String {
        let path = Path::new(name);
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| name.to_owned());
        let same = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(self.ext()));
        let tag = match self {
            Target::Smaller => Some("smaller".to_owned()),
            Target::Phone if same => Some("phone".to_owned()),
            Target::Mp3(k) if same => Some(format!("{k} kbps")),
            Target::M4a if same => Some("AAC".to_owned()),
            _ => None,
        };
        match tag {
            Some(t) => format!("{stem} ({t}).{}", self.ext()),
            None => format!("{stem}.{}", self.ext()),
        }
    }
}

impl From<Target> for String {
    fn from(t: Target) -> String {
        t.key()
    }
}

impl TryFrom<String> for Target {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        Target::from_key(&s).ok_or(s)
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ConvertError {
    #[error("this file has no sound")]
    NoAudio,
    #[error("this file has no picture")]
    NoVideo,
    #[error("not enough free space on the disk")]
    NoSpace,
    #[error("the converted file wasn't smaller: the original is kept as it is")]
    NotSmaller,
    #[error("stopped")]
    Stopped,
    #[error("ffmpeg can't read this file: {0}")]
    Unreadable(String),
    #[error("{0}")]
    Failed(String),
    #[error("disk: {0}")]
    Io(String),
}

impl From<std::io::Error> for ConvertError {
    fn from(e: std::io::Error) -> Self {
        if is_no_space(&e.to_string()) || e.raw_os_error().is_some_and(no_space_code) {
            ConvertError::NoSpace
        } else {
            ConvertError::Io(e.to_string())
        }
    }
}

/// ENOSPC (28) on Unix; ERROR_DISK_FULL (112) and ERROR_HANDLE_DISK_FULL (39) on Windows.
fn no_space_code(code: i32) -> bool {
    if cfg!(windows) {
        code == 112 || code == 39
    } else {
        code == 28
    }
}

/// Does ffmpeg's (or the system's) message say the disk is full?
fn is_no_space(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    t.contains("no space left") || t.contains("disk full") || t.contains("not enough space")
}

/// ffmpeg, its standard input closed.
fn command(ffmpeg: &Path) -> Command {
    let mut cmd = Command::new(ffmpeg);
    cmd.stdin(std::process::Stdio::null());
    cmd
}

/// One conversion.
pub struct Job {
    pub ffmpeg: PathBuf,
    pub input: PathBuf,
    pub target: Target,
    /// Where the new file goes (the original's folder, usually).
    pub dir: PathBuf,
    /// Use the graphics card's encoder when one works.
    pub hardware: bool,
}

/// A conversion done.
#[derive(Debug, PartialEq)]
pub struct Done {
    pub path: PathBuf,
    pub remuxed: bool,
    pub encoder: Option<Encoder>,
}

/// Run `job`: `progress` gets 0.0 to 1.0 as it goes; `stop` ends it (the temporary file
/// removed). The new file is placed under its own name, never over another file.
pub fn convert(job: &Job, progress: &dyn Fn(f32), stop: &AtomicBool) -> Result<Done, ConvertError> {
    let media = probe(&job.ffmpeg, &job.input)?;
    if job.target.video() && media.video.is_none() {
        return Err(ConvertError::NoVideo);
    }
    if !job.target.video() && media.audio.is_none() {
        return Err(ConvertError::NoAudio);
    }
    let name = job.target.file_name(
        &job.input
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".into()),
    );
    // The encoders to try, in turn: the card's when asked and one works, then the
    // processor's. Audio and remuxes need none (the first plan says).
    let mut order: Vec<Encoder> = Vec::new();
    let needs_video = plan(job.target, &media, Encoder::X264)?.encoder.is_some();
    if needs_video {
        let found = encoders(&job.ffmpeg);
        order = found
            .iter()
            .copied()
            .filter(|e| job.hardware || !e.hardware())
            .collect();
        if order.is_empty() {
            // Nothing tried worked (or the list couldn't be read): the processor's, as listed.
            order = vec![Encoder::X264, Encoder::OpenH264];
            if cfg!(windows) {
                order.push(Encoder::MediaFoundation);
            }
        }
    } else {
        order.push(Encoder::X264);
    }
    let first = plan(job.target, &media, order[0])?;
    // The disk's free space for about what the new file takes, and a margin.
    if let (Some(need), Some(vol)) = (first.estimate, mdm_engine::disk::volume_of(&job.dir))
        && vol.free < need + (32 << 20)
    {
        return Err(ConvertError::NoSpace);
    }
    let temp = temp_path(&job.dir, &name);
    let mut last = ConvertError::Failed("ffmpeg could not convert it".into());
    for (k, encoder) in order.iter().enumerate() {
        let plan = plan(job.target, &media, *encoder)?;
        match run(job, &media, &plan, &temp, progress, stop) {
            Ok(()) => {
                if job.target == Target::Smaller {
                    let (old, new) = (size_of(&job.input), size_of(&temp));
                    if new >= old && old > 0 {
                        let _ = std::fs::remove_file(&temp);
                        return Err(ConvertError::NotSmaller);
                    }
                }
                let path = place(&temp, &job.dir, &name)?;
                return Ok(Done {
                    path,
                    remuxed: plan.remux,
                    encoder: plan.encoder,
                });
            }
            Err(e) => {
                let _ = std::fs::remove_file(&temp);
                // A full disk, a stop: no other encoder does better. A remux or audio has no
                // other way.
                let again = matches!(e, ConvertError::Failed(_))
                    && plan.encoder.is_some()
                    && k + 1 < order.len();
                if !again {
                    return Err(e);
                }
                last = e;
            }
        }
    }
    Err(last)
}

fn size_of(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_have_keys_names_and_extensions() {
        for t in Target::all() {
            assert_eq!(Target::from_key(&t.key()), Some(t));
        }
        assert_eq!(Target::from_key("mp3-9999"), None);
        assert_eq!(Target::from_key("flac"), None);
        assert_eq!(Target::Phone.file_name("clip.mkv"), "clip.mp4");
        assert_eq!(Target::Phone.file_name("clip.MP4"), "clip (phone).mp4");
        assert_eq!(Target::Smaller.file_name("clip.mkv"), "clip (smaller).mp4");
        assert_eq!(Target::Mp3(192).file_name("a.b.webm"), "a.b.mp3");
        assert_eq!(
            Target::Mp3(192).file_name("song.mp3"),
            "song (192 kbps).mp3"
        );
        assert_eq!(Target::M4a.file_name("talk.opus"), "talk.m4a");
        let json = serde_json::to_string(&Target::Mp3(320)).unwrap();
        assert_eq!(json, "\"mp3-320\"");
        assert_eq!(
            serde_json::from_str::<Target>("\"phone\"").unwrap(),
            Target::Phone
        );
    }

    #[test]
    fn full_disks_are_named() {
        assert!(is_no_space(
            "av_interleaved_write_frame(): No space left on device"
        ));
        assert!(is_no_space("There is not enough space on the disk."));
        assert!(!is_no_space("Invalid data found when processing input"));
        let e: ConvertError =
            std::io::Error::from_raw_os_error(if cfg!(windows) { 112 } else { 28 }).into();
        assert_eq!(e, ConvertError::NoSpace);
    }
}
