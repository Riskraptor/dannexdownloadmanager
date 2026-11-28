//! How each target is made from what a file holds: the streams copied when they can be (a
//! remux), else encoded, scaled to fit, with an estimate of the new file's size.

use super::encoders::Encoder;
use super::media::{Media, Video};
use super::{ConvertError, Target};

/// How a file is made: ffmpeg's arguments between the input and the output.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub args: Vec<String>,
    /// Arguments before `-i` (a device for the encoder).
    pub before: Vec<String>,
    /// Streams copied, nothing encoded (seconds, whatever the length).
    pub remux: bool,
    /// The video encoder used, when video is encoded.
    pub encoder: Option<Encoder>,
    /// About how large the new file will be, in bytes (for the disk's free space).
    pub estimate: Option<u64>,
}

/// The largest side of a phone MP4 and of a smaller video.
const PHONE_SIDE: u32 = 1920;
const SMALL_SIDE: u32 = 1280;

/// The pixel formats, profiles and codecs every phone plays as they are.
fn phone_ready(v: &Video) -> bool {
    v.codec == "h264"
        && v.pix_fmt
            .as_deref()
            .is_none_or(|p| p == "yuv420p" || p == "yuvj420p")
        && v.profile.as_deref().is_none_or(|p| {
            matches!(
                p,
                "Baseline" | "Constrained Baseline" | "Main" | "High" | "Progressive High"
            )
        })
        && v.width.max(v.height) <= PHONE_SIDE
}

/// The bitrate (kbps) for an encoder that takes one: by the picture's size after scaling and
/// its frames per second, `bpp` bits per pixel.
fn bitrate_for(v: &Video, side: u32, bpp: f64) -> u32 {
    let (w, h) = fit(v.width.max(1), v.height.max(1), side);
    let fps = v.fps.unwrap_or(30.0).clamp(10.0, 60.0);
    ((f64::from(w) * f64::from(h) * fps * bpp) / 1000.0).clamp(300.0, 12_000.0) as u32
}

/// A picture of `w`×`h` fitted inside `side`×`side`, even sides.
fn fit(w: u32, h: u32, side: u32) -> (u32, u32) {
    let scale = (f64::from(side) / f64::from(w.max(h))).min(1.0);
    let even = |x: f64| ((x / 2.0).round() as u32 * 2).max(2);
    (even(f64::from(w) * scale), even(f64::from(h) * scale))
}

/// The video filter scaling a picture to fit `side` (never up), even sides; VA-API's frames
/// then go to the card.
fn scale_filter(side: u32, encoder: Encoder) -> String {
    let scale = format!(
        "scale=w='min({side},iw)':h='min({side},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"
    );
    if encoder == Encoder::Vaapi {
        format!("{scale},format=nv12,hwupload")
    } else {
        scale
    }
}

/// How `target` is made from `media` with `encoder` (when video is encoded).
pub fn plan(target: Target, media: &Media, encoder: Encoder) -> Result<Plan, ConvertError> {
    let s = |v: &[&str]| v.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
    let seconds = media.duration.unwrap_or(0.0).max(0.0);
    let bytes_at = |kbps: u32| (seconds * f64::from(kbps) * 1000.0 / 8.0 * 1.03) as u64 + 65_536;
    match target {
        Target::Mp3(kbps) => {
            let a = media.audio.as_ref().ok_or(ConvertError::NoAudio)?;
            let mut args = s(&["-map", "0:a:0"]);
            // A cover goes with it (an MP3's or M4A's picture), as ID3's.
            let cover = media.cover.filter(|_| media.video.is_none());
            if let Some(n) = cover {
                args.extend(s(&["-map", &format!("0:v:{n}"), "-c:v", "copy"]));
            }
            // An MP3 at this bitrate or lower: copied as it is.
            let copy = a.codec == "mp3" && a.bitrate.is_none_or(|b| b <= kbps + 8);
            if copy {
                args.extend(s(&["-c:a", "copy"]));
            } else {
                args.extend(s(&["-c:a", "libmp3lame", "-b:a", &format!("{kbps}k")]));
                if a.channels.is_some_and(|c| c > 2) {
                    args.extend(s(&["-ac", "2"]));
                }
            }
            args.extend(s(&["-id3v2_version", "3", "-map_metadata", "0"]));
            Ok(Plan {
                args,
                before: Vec::new(),
                remux: copy,
                encoder: None,
                estimate: Some(bytes_at(if copy {
                    a.bitrate.unwrap_or(kbps)
                } else {
                    kbps
                })),
            })
        }
        Target::M4a => {
            let a = media.audio.as_ref().ok_or(ConvertError::NoAudio)?;
            let mut args = s(&["-map", "0:a:0"]);
            let cover = media.cover.filter(|_| media.video.is_none());
            if let Some(n) = cover {
                args.extend(s(&[
                    "-map",
                    &format!("0:v:{n}"),
                    "-c:v",
                    "copy",
                    "-disposition:v:0",
                    "attached_pic",
                ]));
            }
            let copy = a.codec == "aac";
            if copy {
                args.extend(s(&["-c:a", "copy"]));
            } else {
                args.extend(s(&["-c:a", "aac", "-b:a", "192k"]));
            }
            args.extend(s(&["-movflags", "+faststart", "-map_metadata", "0"]));
            Ok(Plan {
                args,
                before: Vec::new(),
                remux: copy,
                encoder: None,
                estimate: Some(bytes_at(if copy { a.bitrate.unwrap_or(192) } else { 192 })),
            })
        }
        Target::Phone | Target::Smaller => {
            let v = media.video.as_ref().ok_or(ConvertError::NoVideo)?;
            let phone = target == Target::Phone;
            let mut args = s(&["-map", "0:v:0", "-map", "0:a:0?", "-sn", "-dn"]);
            let copy_video = phone && phone_ready(v);
            let (side, q, bpp, audio_kbps) = if phone {
                (PHONE_SIDE, 23, 0.10, 160)
            } else {
                (SMALL_SIDE, 28, 0.06, 128)
            };
            let video_kbps = bitrate_for(v, side, bpp);
            let mut before = Vec::new();
            if copy_video {
                args.extend(s(&["-c:v", "copy", "-tag:v", "avc1"]));
            } else {
                before = encoder.input_args();
                args.extend(s(&["-vf", &scale_filter(side, encoder)]));
                args.extend(encoder.args(q, video_kbps));
            }
            // The sound: copied when it is AAC (and not too large for a smaller file).
            let copy_audio = media.audio.as_ref().is_some_and(|a| {
                a.codec == "aac" && (phone || a.bitrate.is_none_or(|b| b <= audio_kbps + 32))
            });
            if copy_audio {
                args.extend(s(&["-c:a", "copy"]));
            } else if media.audio.is_some() {
                args.extend(s(&[
                    "-c:a",
                    "aac",
                    "-b:a",
                    &format!("{audio_kbps}k"),
                    "-ac",
                    "2",
                ]));
            }
            args.extend(s(&["-movflags", "+faststart", "-map_metadata", "0"]));
            let remux = copy_video && (copy_audio || media.audio.is_none());
            let estimate = if copy_video {
                media.bitrate.map(|b| bytes_at(b + 64))
            } else {
                Some(bytes_at(video_kbps + audio_kbps))
            };
            Ok(Plan {
                args,
                before,
                remux,
                encoder: (!copy_video).then_some(encoder),
                estimate,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::encoders::{PREFERENCE, VAAPI_DEVICE};
    use super::super::media::parse_media;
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

    fn has(args: &[String], pair: &[&str]) -> bool {
        args.windows(pair.len())
            .any(|w| w.iter().zip(pair).all(|(a, b)| a == b))
    }

    #[test]
    fn mp3_is_encoded_or_copied() {
        let video = parse_media(MP4);
        let p = plan(Target::Mp3(192), &video, Encoder::X264).unwrap();
        assert!(!p.remux && p.encoder.is_none());
        assert!(has(&p.args, &["-map", "0:a:0"]));
        assert!(has(&p.args, &["-c:a", "libmp3lame", "-b:a", "192k"]));
        assert!(
            !p.args.iter().any(|a| a == "0:v:0"),
            "no picture from a video"
        );
        // ~63.5 s at 192 kbps is about 1.5 MB.
        let est = p.estimate.unwrap();
        assert!((1_500_000..1_700_000).contains(&est), "{est}");
        // An MP3 at 320 to 320: copied, with its cover.
        let song = parse_media(MP3);
        let p = plan(Target::Mp3(320), &song, Encoder::X264).unwrap();
        assert!(p.remux && has(&p.args, &["-c:a", "copy"]));
        assert!(has(&p.args, &["-map", "0:v:0", "-c:v", "copy"]));
        // 320 to 128: encoded.
        let p = plan(Target::Mp3(128), &song, Encoder::X264).unwrap();
        assert!(!p.remux && has(&p.args, &["-b:a", "128k"]));
        // Surround sound is folded to stereo for an MP3.
        let p = plan(Target::Mp3(320), &parse_media(WEBM), Encoder::X264).unwrap();
        assert!(has(&p.args, &["-ac", "2"]));
        // No sound: said.
        let silent = Media {
            video: video.video.clone(),
            ..Default::default()
        };
        assert_eq!(
            plan(Target::Mp3(320), &silent, Encoder::X264),
            Err(ConvertError::NoAudio)
        );
    }

    #[test]
    fn m4a_copies_aac() {
        let p = plan(Target::M4a, &parse_media(MP4), Encoder::X264).unwrap();
        assert!(p.remux && has(&p.args, &["-c:a", "copy"]));
        assert!(has(&p.args, &["-movflags", "+faststart"]));
        let p = plan(Target::M4a, &parse_media(WEBM), Encoder::X264).unwrap();
        assert!(!p.remux && has(&p.args, &["-c:a", "aac", "-b:a", "192k"]));
    }

    #[test]
    fn phone_remuxes_what_phones_play_and_encodes_the_rest() {
        // H.264 High 1080p and AAC: copied into the MP4, nothing encoded.
        let p = plan(Target::Phone, &parse_media(MP4), Encoder::Nvenc).unwrap();
        assert!(p.remux && p.encoder.is_none());
        assert!(has(&p.args, &["-c:v", "copy"]) && has(&p.args, &["-c:a", "copy"]));
        assert!(!p.args.iter().any(|a| a == "-vf"));
        // VP9 4K and Opus 5.1: encoded on the card, scaled to 1920, the sound to stereo AAC.
        let p = plan(Target::Phone, &parse_media(WEBM), Encoder::Nvenc).unwrap();
        assert!(!p.remux && p.encoder == Some(Encoder::Nvenc));
        assert!(has(&p.args, &["-c:v", "h264_nvenc"]));
        assert!(has(&p.args, &["-cq", "23"]));
        let vf = &p.args[p.args.iter().position(|a| a == "-vf").unwrap() + 1];
        assert!(vf.contains("min(1920,iw)") && vf.contains("force_divisible_by=2"));
        assert!(has(&p.args, &["-c:a", "aac", "-b:a", "160k", "-ac", "2"]));
        assert!(
            has(&p.args, &["-map", "0:a:0?"]),
            "a silent video converts too"
        );
        // Every encoder writes 8-bit 4:2:0 High profile, which every phone plays.
        for e in PREFERENCE {
            let p = plan(Target::Phone, &parse_media(WEBM), e).unwrap();
            assert!(has(&p.args, &["-c:v", e.name()]), "{e:?}");
            assert!(has(&p.args, &["-profile:v", "high"]), "{e:?}");
        }
        // VA-API: its device before the input, the frames uploaded after scaling.
        let p = plan(Target::Phone, &parse_media(WEBM), Encoder::Vaapi).unwrap();
        assert_eq!(p.before, ["-vaapi_device", VAAPI_DEVICE]);
        let vf = &p.args[p.args.iter().position(|a| a == "-vf").unwrap() + 1];
        assert!(vf.ends_with(",format=nv12,hwupload"));
        // 10-bit H.264 isn't for phones: encoded.
        let mut hi10 = parse_media(MP4);
        hi10.video.as_mut().unwrap().pix_fmt = Some("yuv420p10le".into());
        hi10.video.as_mut().unwrap().profile = Some("High 10".into());
        assert!(!plan(Target::Phone, &hi10, Encoder::X264).unwrap().remux);
        // No picture: said.
        let song = parse_media(MP3);
        assert_eq!(
            plan(Target::Phone, &song, Encoder::X264),
            Err(ConvertError::NoVideo)
        );
    }

    #[test]
    fn smaller_always_encodes_at_720p() {
        let p = plan(Target::Smaller, &parse_media(MP4), Encoder::X264).unwrap();
        assert!(!p.remux);
        assert!(has(&p.args, &["-crf", "28"]));
        let vf = &p.args[p.args.iter().position(|a| a == "-vf").unwrap() + 1];
        assert!(vf.contains("min(1280,iw)"));
        // Its AAC at 128 kbps is copied; a bitrate taker gets one sized for 720p.
        assert!(has(&p.args, &["-c:a", "copy"]));
        let p = plan(Target::Smaller, &parse_media(MP4), Encoder::MediaFoundation).unwrap();
        let rate = &p.args[p.args.iter().position(|a| a == "-b:v").unwrap() + 1];
        let kbps: u32 = rate.trim_end_matches('k').parse().unwrap();
        assert!((1500..2500).contains(&kbps), "{kbps}");
    }

    #[test]
    fn pictures_fit_with_even_sides() {
        assert_eq!(fit(3840, 2160, 1920), (1920, 1080));
        assert_eq!(fit(1080, 1920, 1280), (720, 1280));
        assert_eq!(fit(640, 360, 1920), (640, 360), "never scaled up");
        assert_eq!(fit(1001, 563, 1000), (1000, 562));
    }
}
