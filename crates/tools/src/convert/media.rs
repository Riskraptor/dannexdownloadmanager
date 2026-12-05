//! What a file holds, read from ffmpeg's own description of it (`ffmpeg -i`).

use std::path::Path;

use super::{ConvertError, command};

/// What a file holds, from ffmpeg's own description of it (`ffmpeg -i`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    /// Seconds.
    pub duration: Option<f64>,
    /// The first picture stream that isn't a cover.
    pub video: Option<Video>,
    /// The first sound stream.
    pub audio: Option<Audio>,
    /// A cover picture (an MP3's or M4A's), as its place among the picture streams (`0:v:N`).
    pub cover: Option<usize>,
    /// Kilobits per second, the whole file.
    pub bitrate: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Video {
    pub codec: String,
    pub profile: Option<String>,
    pub pix_fmt: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Audio {
    pub codec: String,
    pub channels: Option<u32>,
    pub bitrate: Option<u32>,
}

/// `ffmpeg -i`'s description (its standard error) read into [`Media`].
pub fn parse_media(text: &str) -> Media {
    let mut m = Media::default();
    let mut videos = 0usize;
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("Duration:") {
            let mut parts = rest.split(',').map(str::trim);
            m.duration = parts.next().and_then(clock);
            m.bitrate = parts
                .find_map(|p| p.strip_prefix("bitrate:"))
                .and_then(|b| b.trim().strip_suffix("kb/s"))
                .and_then(|b| b.trim().parse().ok());
            continue;
        }
        if !line.starts_with("Stream #") {
            continue;
        }
        if let Some((_, desc)) = line.split_once(": Video: ") {
            let fields = top_level(desc);
            let cover = line.contains("(attached pic)");
            if cover {
                if m.cover.is_none() {
                    m.cover = Some(videos);
                }
            } else if m.video.is_none() {
                let (codec, profile) = codec_of(fields.first().copied().unwrap_or(""));
                let size = fields.iter().find_map(|f| dims(f));
                m.video = Some(Video {
                    codec,
                    profile,
                    pix_fmt: fields
                        .get(1)
                        .map(|f| f.split('(').next().unwrap_or("").trim().to_owned())
                        .filter(|p| !p.is_empty() && dims(p).is_none()),
                    width: size.map_or(0, |s| s.0),
                    height: size.map_or(0, |s| s.1),
                    fps: fields
                        .iter()
                        .find_map(|f| f.strip_suffix(" fps"))
                        .and_then(|f| f.trim().parse().ok()),
                });
            }
            videos += 1;
        } else if let Some((_, desc)) = line.split_once(": Audio: ")
            && m.audio.is_none()
        {
            let fields = top_level(desc);
            let (codec, _) = codec_of(fields.first().copied().unwrap_or(""));
            let channels = fields.iter().find_map(|f| {
                let f = f.split('(').next().unwrap_or("").trim();
                match f {
                    "mono" => Some(1),
                    "stereo" => Some(2),
                    _ => f
                        .split_once('.')
                        .and_then(|(a, b)| Some(a.parse::<u32>().ok()? + b.parse::<u32>().ok()?))
                        .or_else(|| f.strip_suffix(" channels").and_then(|n| n.parse().ok())),
                }
            });
            m.audio = Some(Audio {
                codec,
                channels,
                bitrate: fields
                    .iter()
                    .find_map(|f| f.split(" (").next().unwrap_or("").strip_suffix(" kb/s"))
                    .and_then(|b| b.trim().parse().ok()),
            });
        }
    }
    m
}

/// `00:01:02.50` → 62.5 seconds.
fn clock(s: &str) -> Option<f64> {
    let mut total = 0.0;
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    for p in parts {
        total = total * 60.0 + p.parse::<f64>().ok()?;
    }
    Some(total)
}

/// A stream description's fields, split at the commas outside parentheses and brackets.
fn top_level(desc: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0i32, 0usize);
    for (i, c) in desc.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(desc[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(desc[start..].trim());
    out
}

/// `h264 (High) (avc1 / 0x31637661)` → (`h264`, `High`).
fn codec_of(field: &str) -> (String, Option<String>) {
    let codec = field.split_whitespace().next().unwrap_or("").to_owned();
    let profile = field
        .split_once('(')
        .and_then(|(_, r)| r.split_once(')'))
        .map(|(p, _)| p.trim().to_owned())
        .filter(|p| !p.contains(" / "));
    (codec, profile)
}

/// `1920x1080 [SAR 1:1 DAR 16:9]` → (1920, 1080).
fn dims(field: &str) -> Option<(u32, u32)> {
    let first = field.split_whitespace().next()?;
    let (w, h) = first.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// What `input` holds (`ffmpeg -i`).
pub fn probe(ffmpeg: &Path, input: &Path) -> Result<Media, ConvertError> {
    let mut cmd = command(ffmpeg);
    cmd.arg("-hide_banner").arg("-i").arg(input);
    cmd.stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| ConvertError::Failed(format!("could not start the converter: {e}")))?;
    let text = String::from_utf8_lossy(&out.stderr);
    let media = parse_media(&text);
    if media.video.is_none() && media.audio.is_none() {
        let why = text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty() && !l.contains("At least one output file"))
            .unwrap_or("no streams")
            .trim()
            .to_owned();
        return Err(ConvertError::Unreadable(why));
    }
    Ok(media)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MP4: &str = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'clip.mp4':
  Duration: 00:01:03.50, start: 0.000000, bitrate: 882 kb/s
  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709, progressive), 1920x1080 [SAR 1:1 DAR 16:9], 801 kb/s, 29.97 fps, 30 tbr, 15360 tbn (default)
  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 44100 Hz, stereo, fltp, 128 kb/s (default)
At least one output file must be specified";

    const WEBM: &str = "Input #0, matroska,webm, from 'clip.webm':
  Duration: 00:00:03.01, start: 0.000000, bitrate: 324 kb/s
  Stream #0:0: Video: vp9 (Profile 0), yuv420p(tv, progressive), 3840x2160, SAR 1:1 DAR 16:9, 60 fps, 60 tbr, 1k tbn
  Stream #0:1: Audio: opus, 48000 Hz, 5.1(side), fltp";

    const MP3: &str = "Input #0, mp3, from 'song.mp3':
  Duration: 00:03:00.00, start: 0.025057, bitrate: 320 kb/s
  Stream #0:0: Audio: mp3 (mp3float), 44100 Hz, stereo, fltp, 320 kb/s
  Stream #0:1: Video: mjpeg (Baseline), yuvj420p(pc, bt470bg/unknown/unknown), 600x600, 90k tbr, 90k tbn (attached pic)";

    #[test]
    fn reads_what_ffmpeg_says() {
        let m = parse_media(MP4);
        assert_eq!(m.duration, Some(63.5));
        assert_eq!(m.bitrate, Some(882));
        let v = m.video.unwrap();
        assert_eq!(
            (v.codec.as_str(), v.profile.as_deref(), v.pix_fmt.as_deref()),
            ("h264", Some("High"), Some("yuv420p"))
        );
        assert_eq!((v.width, v.height, v.fps), (1920, 1080, Some(29.97)));
        let a = m.audio.unwrap();
        assert_eq!(
            (a.codec.as_str(), a.channels, a.bitrate),
            ("aac", Some(2), Some(128))
        );
        let w = parse_media(WEBM);
        assert_eq!(w.video.as_ref().unwrap().codec, "vp9");
        assert_eq!(w.video.as_ref().unwrap().height, 2160);
        assert_eq!(w.audio.as_ref().unwrap().channels, Some(6));
        let s = parse_media(MP3);
        assert!(s.video.is_none(), "a cover isn't a video");
        assert_eq!(s.cover, Some(0));
        assert_eq!(s.audio.unwrap().bitrate, Some(320));
        assert_eq!(parse_media("garbage"), Media::default());
    }
}
