//! The H.264 encoders: the graphics cards' (NVENC, Quick Sync, AMF, VideoToolbox, VA-API,
//! Media Foundation) and the processor's (x264, OpenH264), their arguments, and which of them
//! work on this computer (each tried once with a tiny test encode, at the same time).

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use super::command;

/// A video encoder for H.264, the graphics card's or the processor's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Encoder {
    Nvenc,
    Qsv,
    Amf,
    VideoToolbox,
    Vaapi,
    /// Windows' Media Foundation: the card's own encoder through Windows, else Microsoft's.
    MediaFoundation,
    X264,
    OpenH264,
}

/// The order they are preferred in: the cards' first, the processor's last.
pub(super) const PREFERENCE: [Encoder; 8] = [
    Encoder::Nvenc,
    Encoder::Qsv,
    Encoder::Amf,
    Encoder::VideoToolbox,
    Encoder::Vaapi,
    Encoder::MediaFoundation,
    Encoder::X264,
    Encoder::OpenH264,
];

/// VA-API's device on Linux.
pub(super) const VAAPI_DEVICE: &str = "/dev/dri/renderD128";

impl Encoder {
    /// ffmpeg's name for it.
    pub fn name(self) -> &'static str {
        match self {
            Encoder::Nvenc => "h264_nvenc",
            Encoder::Qsv => "h264_qsv",
            Encoder::Amf => "h264_amf",
            Encoder::VideoToolbox => "h264_videotoolbox",
            Encoder::Vaapi => "h264_vaapi",
            Encoder::MediaFoundation => "h264_mf",
            Encoder::X264 => "libx264",
            Encoder::OpenH264 => "libopenh264",
        }
    }

    /// The graphics card's (fast, light on the processor)?
    pub fn hardware(self) -> bool {
        !matches!(self, Encoder::X264 | Encoder::OpenH264)
    }

    /// Whether this system can have it at all.
    fn on_this_system(self) -> bool {
        match self {
            Encoder::VideoToolbox => cfg!(target_os = "macos"),
            Encoder::Vaapi => cfg!(target_os = "linux"),
            Encoder::MediaFoundation => cfg!(windows),
            Encoder::Nvenc | Encoder::Qsv | Encoder::Amf => !cfg!(target_os = "macos"),
            Encoder::X264 | Encoder::OpenH264 => true,
        }
    }

    /// The arguments before the input (a device to open).
    pub(super) fn input_args(self) -> Vec<String> {
        match self {
            Encoder::Vaapi => vec!["-vaapi_device".into(), VAAPI_DEVICE.into()],
            _ => Vec::new(),
        }
    }

    /// Its arguments for quality `q` (an x264-like CRF: 23 good, 28 small) or `kbps` where it
    /// takes no quality level.
    pub(super) fn args(self, q: u32, kbps: u32) -> Vec<String> {
        let s = |v: &[&str]| v.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
        let rate = format!("{kbps}k");
        let max = format!("{}k", kbps * 2);
        let q = q.to_string();
        let mut a = s(&["-c:v", self.name()]);
        a.extend(match self {
            Encoder::X264 => s(&[
                "-preset",
                "veryfast",
                "-crf",
                &q,
                "-profile:v",
                "high",
                "-pix_fmt",
                "yuv420p",
            ]),
            Encoder::Nvenc => s(&[
                "-preset",
                "p5",
                "-rc",
                "vbr",
                "-cq",
                &q,
                "-b:v",
                "0",
                "-maxrate",
                &max,
                "-bufsize",
                &max,
                "-profile:v",
                "high",
                "-pix_fmt",
                "yuv420p",
            ]),
            Encoder::Qsv => s(&[
                "-global_quality",
                &q,
                "-look_ahead",
                "0",
                "-profile:v",
                "high",
                "-pix_fmt",
                "nv12",
            ]),
            Encoder::Amf => s(&[
                "-quality",
                "balanced",
                "-rc",
                "cqp",
                "-qp_i",
                &q,
                "-qp_p",
                &q,
                "-qp_b",
                &q,
                "-profile:v",
                "high",
                "-pix_fmt",
                "nv12",
            ]),
            Encoder::VideoToolbox => s(&[
                "-b:v",
                &rate,
                "-maxrate",
                &max,
                "-profile:v",
                "high",
                "-pix_fmt",
                "yuv420p",
            ]),
            Encoder::Vaapi => s(&["-qp", &q, "-profile:v", "high"]),
            Encoder::MediaFoundation => s(&[
                "-b:v",
                &rate,
                "-hw_encoding",
                "1",
                "-profile:v",
                "high",
                "-pix_fmt",
                "nv12",
            ]),
            Encoder::OpenH264 => s(&[
                "-b:v",
                &rate,
                "-maxrate",
                &max,
                "-profile:v",
                "high",
                "-pix_fmt",
                "yuv420p",
            ]),
        });
        a
    }
}

/// The encoders `ffmpeg` lists that this system can have (the cards' only where they could
/// be), in [`PREFERENCE`] order.
fn listed(ffmpeg: &Path) -> Vec<Encoder> {
    let mut cmd = command(ffmpeg);
    cmd.args(["-hide_banner", "-encoders"]);
    let text = crate::proc::output(cmd, "ffmpeg", Duration::from_secs(20))
        .map(|o| String::from_utf8_lossy(&o).into_owned())
        .unwrap_or_default();
    let names: Vec<&str> = text
        .lines()
        .filter_map(|l| l.split_whitespace().nth(1))
        .collect();
    PREFERENCE
        .into_iter()
        .filter(|e| e.on_this_system() && names.contains(&e.name()))
        .collect()
}

/// Does `encoder` work here: three frames of a small black picture encoded without error (a
/// card's encoder is listed by every build, whether or not the card is there).
fn works(ffmpeg: &Path, encoder: Encoder) -> bool {
    let mut cmd = command(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error"]);
    cmd.args(encoder.input_args());
    cmd.args(["-f", "lavfi", "-i", "color=c=black:s=320x240:r=30:d=0.2"]);
    if encoder == Encoder::Vaapi {
        cmd.args(["-vf", "format=nv12,hwupload"]);
    }
    cmd.args(encoder.args(23, 1000));
    cmd.args(["-frames:v", "3", "-f", "null", "-"]);
    crate::proc::output(cmd, "ffmpeg", Duration::from_secs(20)).is_ok()
}

/// The encoders that work with `ffmpeg` on this computer, best first: each tried once (at the
/// same time), then kept for the session.
pub fn encoders(ffmpeg: &Path) -> Vec<Encoder> {
    /// Each ffmpeg tried this session, with the encoders that worked.
    type Found = Vec<(PathBuf, Vec<Encoder>)>;
    static FOUND: LazyLock<Mutex<Found>> = LazyLock::new(Default::default);
    if let Some((_, e)) = FOUND.lock().unwrap().iter().find(|(p, _)| p == ffmpeg) {
        return e.clone();
    }
    let candidates = listed(ffmpeg);
    let checks: Vec<_> = candidates
        .iter()
        .map(|&e| {
            let exe = ffmpeg.to_owned();
            std::thread::spawn(move || works(&exe, e).then_some(e))
        })
        .collect();
    let found: Vec<Encoder> = checks
        .into_iter()
        .filter_map(|h| h.join().ok().flatten())
        .collect();
    FOUND
        .lock()
        .unwrap()
        .push((ffmpeg.to_owned(), found.clone()));
    found
}
