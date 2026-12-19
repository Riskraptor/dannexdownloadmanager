//! The sound alone: the audio choices, what each converts to (MP3, Opus, FLAC), and which choices
//! save only the sound or can hold subtitles.

use super::*;

/// The audio choice's label starts with this (the app translates it).
pub const AUDIO_ONLY: &str = "Audio only";
/// The sound as the site has it, not converted (#70): its label starts with this.
pub const AUDIO_ORIGINAL: &str = "Audio only original";

/// Opus and FLAC choices' selectors (#70): the best sound converted by ffmpeg (Opus as is when
/// it already is Opus: yt-dlp then only moves it into an `.opus` file).
pub const OPUS: &str = "opus:";
pub const FLAC: &str = "flac:";

/// What an audio choice converts to: the file type and yt-dlp's `--audio-quality`, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioOut {
    pub format: &'static str,
    pub quality: Option<String>,
}

impl AudioOut {
    /// The joining helper's arguments that encode a sound so.
    pub(crate) fn encoded(&self) -> Vec<String> {
        let of = |args: &[&str]| args.iter().map(|a| (*a).to_owned()).collect();
        match (self.format, self.quality.as_deref()) {
            ("mp3", Some("0") | None) => of(&["-c:a", "libmp3lame", "-q:a", "0"]),
            ("mp3", Some(kbps)) => {
                let kbps = format!("{}k", kbps.trim_end_matches(['K', 'k']));
                of(&["-c:a", "libmp3lame", "-b:a", &kbps])
            }
            ("opus", _) => of(&["-c:a", "libopus", "-b:a", "160k"]),
            _ => of(&["-c:a", "flac"]),
        }
    }
}

/// The conversion an audio choice's selector asks for (MP3 #32, Opus and FLAC #70); none for a
/// video or the original sound.
pub fn audio_conversion(selector: &str) -> Option<AudioOut> {
    if let Some(q) = mp3_quality(selector) {
        return Some(AudioOut {
            format: "mp3",
            quality: Some(q),
        });
    }
    match selector {
        OPUS => Some(AudioOut {
            format: "opus",
            quality: None,
        }),
        FLAC => Some(AudioOut {
            format: "flac",
            quality: None,
        }),
        _ => None,
    }
}

/// An MP3 choice's selector: `mp3:<kbps>`, the best sound converted to MP3 by ffmpeg at that
/// constant bitrate, or `mp3:0` at its best variable one (`VideoJob::start`; #32).
pub const MP3: &str = "mp3:";

/// The MP3 bitrates offered, best first.
pub const MP3_RATES: [u32; 4] = [320, 256, 192, 128];

/// yt-dlp's `--audio-quality` for an MP3 choice's `<kbps>` (`MP3`): `0` (the best variable
/// bitrate) or a bitrate DDM offers, written exactly (`192`, not `+192` or `0192`); none for
/// anything else.
pub fn mp3_quality(selector: &str) -> Option<String> {
    let kbps = selector.strip_prefix(MP3)?;
    if kbps == "0" {
        return Some("0".into());
    }
    MP3_RATES
        .iter()
        .find(|k| k.to_string() == kbps)
        .map(|k| format!("{k}K"))
}

/// Containers that only ever hold sound.
pub(super) fn audio_container(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "m4a" | "mp3" | "opus" | "aac" | "flac" | "wav" | "weba" | "oga" | "mka"
    )
}

/// A choice that saves only the sound (no picture to show subtitles on, #68).
pub fn is_audio(c: &Choice) -> bool {
    sound_only(&c.selector, &c.ext)
}

/// A selector and file type that save only the sound: a choice ([`is_audio`]) or a playlist's
/// quality (saved in the Music category's folder, #611).
pub fn sound_only(selector: &str, ext: &str) -> bool {
    selector == "ba" || audio_conversion(selector).is_some() || audio_container(ext)
}

/// A choice whose file can hold a cover, the video's picture (MP3, M4A, Opus, FLAC).
pub fn holds_cover(c: &Choice) -> bool {
    is_audio(c) && cover_in(&c.ext)
}

/// A song's file type that holds a cover.
pub fn cover_in(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp3" | "m4a" | "opus" | "flac"
    )
}

/// A choice whose file can hold subtitles put into it (yt-dlp's `--embed-subs` with SRT).
pub fn holds_subtitles(c: &Choice) -> bool {
    matches!(
        c.ext.to_ascii_lowercase().as_str(),
        "mp4" | "mkv" | "mov" | "m4v"
    )
}
