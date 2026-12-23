//! Download video's part of a video (beyond IDM, as Ghost Downloader and others offer): From / To
//! under the qualities, cut at the nearest keyframes or exactly ("Exact cut (slower)"), the file
//! name marked with the part; for a live broadcast in their place, where its recording begins
//! (From the start / From now). yt-dlp downloads either itself (`mdm_tools::video::Take`).

use super::*;
use mdm_tools::video::{LiveFrom, SectionError, Take};

/// The part's row: how far it moves the rows below it down.
pub(super) const PART_ROW: f32 = 31.0;

impl VideoDialog {
    /// What of the video the window's choices take: a live broadcast from its start or now, the
    /// part From / To say (within the video's length), else the whole video.
    pub(crate) fn take(&self) -> Result<Take, SectionError> {
        let Some((v, _)) = &self.video else {
            return Ok(Take::default());
        };
        if v.live {
            let from = if self.live_start {
                LiveFrom::Start
            } else {
                LiveFrom::Now
            };
            return Ok(Take {
                live: Some(from),
                ..Default::default()
            });
        }
        // A stream DDM reads itself is saved whole, and so are the subtitles alone.
        if self.direct.is_some() || self.words_alone() {
            return Ok(Take::default());
        }
        let section = mdm_tools::video::section(&self.part_from, &self.part_to, v.duration)?;
        Ok(Take {
            exact: self.exact_cut && section.is_some(),
            section,
            live: None,
            sounds: self.sound_pick.asked(self.sound_alone()),
            per_chapter: self.per_chapter && self.in_chapters(),
        })
    }

    /// The video has chapters: it can be saved as a file for each of them as well.
    pub(super) fn in_chapters(&self) -> bool {
        self.direct.is_none()
            && (self.video.as_ref()).is_some_and(|(v, _)| v.chapters > 0 && !v.live)
    }

    /// "One file per chapter too", at `at` of the window that starts at `o`.
    pub(super) fn chapters_box(&mut self, ui: &mut Ui, at: Pos2, ffmpeg: bool, o: Pos2) {
        let mut on = self.per_chapter && ffmpeg;
        let resp = winui::checkbox_until(
            ui,
            at,
            &mut on,
            // i18n: checkbox in Download video, for a video with chapters (an album, a long talk): besides the whole file, each chapter is saved as a file of its own, in a folder beside it
            "One file per chapter too",
            ffmpeg,
            Some(o.x + 489.0),
        );
        winui::why_disabled(resp, !ffmpeg, "This needs the video converter");
        if ffmpeg {
            self.per_chapter = on;
        }
    }

    /// The choice made saves only the subtitles.
    pub(super) fn words_alone(&self) -> bool {
        let choice = self.video.as_ref().and_then(|(_, c)| c.get(self.chosen));
        choice.is_some_and(|c| mdm_tools::resolve::subtitles_alone(&c.selector))
    }

    /// With the subtitles alone chosen, one language at least is ticked: the first listed, when
    /// none is.
    pub(super) fn tick_for_words(&mut self) {
        if self.words_alone() && self.sub_picks.is_empty() && !self.subs.is_empty() {
            self.sub_picks = vec![1 + usize::from(all_offered(&self.subs))];
        }
    }

    /// The choice made saves only the sound.
    pub(super) fn sound_alone(&self) -> bool {
        let choice = self.video.as_ref().and_then(|(_, c)| c.get(self.chosen));
        choice.is_some_and(mdm_tools::resolve::is_audio)
    }

    /// From / To as a new video's: its start and its end (the whole of it).
    pub(super) fn reset_part(&mut self) {
        let duration = self.video.as_ref().and_then(|(v, _)| v.duration);
        self.part_from = "0:00".into();
        self.part_to = duration
            .filter(|d| d.is_finite() && *d > 0.0)
            .map(|d| mdm_tools::video::clock(d.ceil() as u64))
            .unwrap_or_default();
        self.exact_cut = false;
        self.mark = None;
    }

    /// The part's row at the list's foot: From / To and Exact cut, or for a live broadcast
    /// where its recording begins. Whether it can be used (its label's shade).
    pub(super) fn part_row(&mut self, ui: &mut Ui, o: Pos2, bx: f32, ffmpeg: bool) -> bool {
        let p = ui.painter().clone();
        let live = self.video.as_ref().is_some_and(|(v, _)| v.live);
        if live {
            let start = winui::radio_light(
                ui,
                pos2(o.x + bx, o.y + 257.0),
                self.live_start,
                // i18n: Download video, for a live broadcast: record it from its beginning (as far back as the site keeps it)
                "From the start",
                true,
            );
            let after = bx + 16.0 + winui::text_width(&p, crate::i18n::t("From the start")) + 18.0;
            let now = winui::radio_light_until(
                ui,
                pos2(o.x + after, o.y + 257.0),
                !self.live_start,
                // i18n: Download video, for a live broadcast: record it from this moment on
                "From now",
                true,
                Some(o.x + 489.0),
            );
            if start.clicked() {
                self.live_start = true;
            }
            if now.clicked() {
                self.live_start = false;
            }
            return true;
        }
        let on = self.video.is_some() && ffmpeg && self.direct.is_none();
        let from = winui::edit(
            ui,
            r(o, bx, 253.0, 64.0, 21.0),
            &mut self.part_from,
            on,
            false,
        );
        let why = if self.direct.is_some() {
            // i18n: why From / To are greyed in Download video: this stream (read by DDM itself) is saved whole
            Some("This video is saved whole")
        } else if self.video.is_some() && !ffmpeg {
            // i18n: why From / To are greyed in Download video: cutting a part needs the video converter (a free helper program DDM gets by itself)
            Some("This needs the video converter")
        } else {
            None
        };
        if let Some(why) = why {
            winui::why_disabled(from, true, why);
        }
        // i18n: Download video: label between the part's start time and its end time (From 1:00 To 2:30)
        let to_label = crate::i18n::t("To");
        let to_x = bx + 64.0 + 8.0;
        let shade = if on {
            winui::TEXT()
        } else {
            winui::TEXT_DISABLED()
        };
        text(&p, o.x + to_x, o.y + 266.0, to_label, shade);
        let box_x = to_x + winui::text_width(&p, to_label).ceil() + 6.0;
        winui::edit(
            ui,
            r(o, box_x, 253.0, 64.0, 21.0),
            &mut self.part_to,
            on,
            false,
        );
        let part = on && self.take().is_ok_and(|t| t.section.is_some());
        let mut exact = self.exact_cut && part;
        let resp = winui::checkbox_until(
            ui,
            pos2(o.x + box_x + 64.0 + 12.0, o.y + 257.0),
            &mut exact,
            // i18n: checkbox in Download video: cut the part exactly at the times typed (the pictures around the cuts are made again: slower) instead of at the nearest keyframe
            "Exact cut (slower)",
            part,
            Some(o.x + 489.0),
        );
        winui::why_disabled(
            resp,
            on && !part,
            // i18n: why "Exact cut (slower)" is greyed: From / To still take the whole video
            "Type the times of a part first",
        );
        if part {
            self.exact_cut = exact;
        }
        self.follow_mark();
        on
    }

    /// The file name follows the part (` (1m00s-2m30s)` before its extension), as the name the
    /// person typed stays theirs before it.
    pub(super) fn follow_mark(&mut self) {
        let mark = self.take().ok().and_then(|t| t.name_mark());
        if mark != self.mark {
            self.name = remark(&self.name, self.mark.as_deref(), mark.as_deref());
            self.mark = mark;
        }
    }

    /// The sample video with a part chosen, 1:00 to 2:30 cut exactly (`/show video-part`);
    /// `error`: To before From, as the window says it.
    pub fn show_sample_part(&mut self, tab: &str) {
        self.show_sample();
        if tab == "error" {
            self.part_from = "2:30".into();
            self.part_to = "1:00".into();
        } else {
            self.part_from = "1:00".into();
            self.part_to = "2:30".into();
            self.exact_cut = true;
        }
        self.follow_mark();
    }

    /// A video of every kind of picture, heard in three languages (`/show video-kinds`;
    /// `video-kinds:more`: the kinds shown).
    pub fn show_sample_dubbed(&mut self) {
        const SAMPLE: &str = r#"{"title": "A walk around the old harbour", "duration": 754,
            "chapters": [{"start_time": 0, "end_time": 212, "title": "The quay"}, {"start_time": 212, "end_time": 754, "title": "The lighthouse"}], "formats": [
            {"format_id": "140-0", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "language": "fr-FR", "filesize": 12200000},
            {"format_id": "140-1", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "language": "de-DE", "filesize": 12200000},
            {"format_id": "140-2", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "language": "en", "filesize": 12200000},
            {"format_id": "251", "ext": "webm", "vcodec": "none", "acodec": "opus", "language": "en", "filesize": 11900000},
            {"format_id": "134", "ext": "mp4", "height": 360, "fps": 30, "vcodec": "avc1.4d401e", "acodec": "none", "filesize": 31000000},
            {"format_id": "136", "ext": "mp4", "height": 720, "fps": 30, "vcodec": "avc1.4d401f", "acodec": "none", "filesize": 98000000},
            {"format_id": "137", "ext": "mp4", "height": 1080, "fps": 30, "vcodec": "avc1.640028", "acodec": "none", "filesize": 214000000},
            {"format_id": "248", "ext": "webm", "height": 1080, "fps": 30, "vcodec": "vp9", "acodec": "none", "filesize": 143000000},
            {"format_id": "399", "ext": "mp4", "height": 1080, "fps": 30, "vcodec": "av01.0.08M.08", "acodec": "none", "filesize": 112000000},
            {"format_id": "315", "ext": "webm", "height": 2160, "fps": 60, "vcodec": "vp9", "acodec": "none", "filesize": 1420000000},
            {"format_id": "701", "ext": "mp4", "height": 2160, "fps": 60, "vcodec": "av01.0.13M.10", "acodec": "none", "dynamic_range": "HDR10", "filesize": 1130000000}]}"#;
        if let Some(v) = mdm_tools::resolve::parse(SAMPLE.as_bytes()) {
            self.page = "https://video.example/harbour".into();
            self.looked_up = self.page.clone();
            self.auto_look = false;
            self.set_video_with(v, true);
        }
    }

    /// A live broadcast looked up, recorded from its start (`/show video-live`).
    pub fn show_sample_live(&mut self) {
        const SAMPLE: &str = r#"{"title": "Launch day, live from the pad", "is_live": true,
            "live_status": "is_live", "formats": [
            {"format_id": "91", "ext": "mp4", "height": 144, "vcodec": "avc1", "acodec": "mp4a", "protocol": "m3u8_native", "tbr": 290},
            {"format_id": "95", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "mp4a", "protocol": "m3u8_native", "tbr": 2500},
            {"format_id": "96", "ext": "mp4", "height": 1080, "vcodec": "avc1", "acodec": "mp4a", "protocol": "m3u8_native", "tbr": 4500}]}"#;
        if let Some(v) = mdm_tools::resolve::parse(SAMPLE.as_bytes()) {
            self.page = "https://video.example/launch".into();
            self.looked_up = self.page.clone();
            self.auto_look = false;
            self.set_video(v);
            self.live_start = true;
        }
    }
}

/// `name` with the part's mark `old` (when it ends its stem) replaced by `new`, before the
/// extension: `Talk (1m00s-2m30s).mp4`.
pub(crate) fn remark(name: &str, old: Option<&str>, new: Option<&str>) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.contains(' ') => (s, Some(e)),
        _ => (name, None),
    };
    let stem = old.and_then(|o| stem.strip_suffix(o)).unwrap_or(stem);
    let stem = format!("{stem}{}", new.unwrap_or(""));
    match ext {
        Some(e) => format!("{stem}.{e}"),
        None => stem,
    }
}

/// Why the part's times can't be taken, in the interface language.
pub(crate) fn part_error_text(e: SectionError) -> String {
    match e {
        // i18n: Download video, under From: what was typed there isn't a time
        SectionError::Start => {
            crate::i18n::t("From isn't a time: type it as h:mm:ss, m:ss or seconds.").to_owned()
        }
        // i18n: Download video, under To: what was typed there isn't a time
        SectionError::End => {
            crate::i18n::t("To isn't a time: type it as h:mm:ss, m:ss or seconds.").to_owned()
        }
        // i18n: Download video: the part's end time (To) is not after its start time (From)
        SectionError::Order => crate::i18n::t("To must come after From.").to_owned(),
        SectionError::PastEnd(length) => crate::i18n::fmt(
            // i18n: Download video: a time typed in From or To is past the video's end; {length} = the video's length (1:02:03)
            crate::i18n::t("The video is only {length} long."),
            &[("length", &mdm_tools::video::clock(length))],
        ),
    }
}
