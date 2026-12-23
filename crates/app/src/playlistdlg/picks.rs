//! The qualities offered for a whole list, whose videos aren't looked up one by one.

/// One of the qualities offered for a whole list (its videos aren't looked up one by one).
pub(crate) struct Pick {
    pub(crate) label: String,
    pub(crate) selector: String,
    pub(crate) ext: &'static str,
}

impl Pick {
    pub(crate) fn sound_only(&self) -> bool {
        mdm_tools::resolve::sound_only(&self.selector, self.ext)
    }
}

/// The heights offered, as "Up to …p": each video at that height, or the best below it.
const HEIGHTS: [u32; 6] = [2160, 1440, 1080, 720, 480, 360];
/// The one chosen at first: Up to 1080p.
pub(crate) const DEFAULT_PICK: usize = 3;

pub(crate) fn picks(merge: bool) -> Vec<Pick> {
    let mut out = vec![Pick {
        // i18n: a quality in Download video for a whole playlist: each video's best
        label: crate::i18n::t("Best quality").to_owned(),
        selector: if merge { "bv*+ba/b" } else { "b" }.into(),
        ext: "mp4",
    }];
    for h in HEIGHTS {
        out.push(Pick {
            label: crate::i18n::fmt(
                // i18n: a quality in Download video for a whole playlist: each video at this quality or the nearest below; {quality} is 1080p, 720p...
                crate::i18n::t("Up to {quality}"),
                // One value, its p too: left out of it, Arabic showed "p1080".
                &[("quality", &format!("{h}p"))],
            ),
            selector: if merge {
                format!("bv*[height<={h}]+ba/b[height<={h}]")
            } else {
                format!("b[height<={h}]")
            },
            ext: "mp4",
        });
    }
    let (picture, sound) = ("[height<=1080][vcodec^=avc1]", "[acodec^=mp4a]");
    out.push(Pick {
        label: crate::videodlg::choice_label(&format!(
            "{} 1080p MP4",
            mdm_tools::resolve::COMPATIBLE
        )),
        // (A video without one: as any other up to that height.)
        selector: if merge {
            format!("bv*{picture}+ba{sound}/b{picture}{sound}/bv*[height<=1080]+ba/b[height<=1080]")
        } else {
            format!("b{picture}{sound}/b[height<=1080]")
        },
        ext: "mp4",
    });
    out.push(Pick {
        // i18n: a quality in Download video for a whole playlist: only the sound, as the site has it (not converted)
        label: crate::i18n::t("Audio only, original").to_owned(),
        selector: "ba".into(),
        ext: "m4a",
    });
    // MP3 (ffmpeg converts it), as a single video offers it: VBR, then each bitrate.
    if merge {
        use mdm_tools::resolve::{AUDIO_ONLY, MP3, MP3_RATES};
        let vbr = std::iter::once((format!("{AUDIO_ONLY} MP3 VBR"), 0));
        let rates = MP3_RATES
            .into_iter()
            .map(|k| (format!("{AUDIO_ONLY} MP3 {k} kbps"), k));
        for (label, kbps) in vbr.chain(rates) {
            out.push(Pick {
                label: crate::videodlg::choice_label(&label),
                selector: format!("{MP3}{kbps}"),
                ext: "mp3",
            });
        }
        // Opus (YouTube's own moved into an .opus file) and FLAC, as a single video offers
        // them (#70).
        use mdm_tools::resolve::{FLAC, OPUS};
        for (label, selector, ext) in [
            (format!("{AUDIO_ONLY} OPUS"), OPUS, "opus"),
            (format!("{AUDIO_ONLY} FLAC"), FLAC, "flac"),
        ] {
            out.push(Pick {
                label: crate::videodlg::choice_label(&label),
                selector: selector.into(),
                ext,
            });
        }
    }
    out
}
