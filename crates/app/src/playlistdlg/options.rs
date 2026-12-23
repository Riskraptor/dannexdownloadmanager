//! What is chosen for all of a list's videos at once: the quality, the subtitles, whether the
//! files are numbered, and whether the list is followed from then on.

use mdm_tools::video::Subs;

use super::*;

impl PlaylistView {
    /// The Quality drop-down (where a single video has its File name).
    pub fn quality_row(&mut self, ui: &mut Ui, rc: egui::Rect, merge: bool) {
        let picks = picks(merge);
        let labels: Vec<&str> = picks.iter().map(|p| p.label.as_str()).collect();
        let pick = self.pick.min(labels.len().saturating_sub(1));
        if let Some(i) = winui::combo_light(ui, rc, &labels, pick, true, "playlist-quality") {
            self.pick = i;
        }
        if let Some(p) = picks.get(self.pick.min(picks.len().saturating_sub(1))) {
            self.ext = p.ext;
            let sound = p.sound_only();
            if std::mem::replace(&mut self.sound, sound) != sound {
                self.follow_there();
            }
        }
    }

    /// The Subtitles drop-down from `bx` on, and "Put them into the video" beside it: the
    /// languages wanted on every video, each video's own list differing. True when they can be
    /// chosen (not for the sound alone): the label is greyed otherwise.
    pub fn subtitles_row(&mut self, ui: &mut Ui, o: Pos2, bx: f32, merge: bool) -> bool {
        let on = !self.sound;
        self.subs
            .show(ui, r(o, bx, 315.0, 200.0, 21.0), on, "playlist-subs");
        if self.sound && mdm_tools::resolve::cover_in(self.ext) {
            crate::videodlg::cover_box(ui, o, bx, &mut self.covers, merge);
            return on;
        }
        let chosen = on && self.subs.any();
        let mut embed = self.embed && chosen && merge;
        let resp = winui::checkbox_until(
            ui,
            pos2(o.x + bx + 212.0, o.y + 319.0),
            &mut embed,
            "Put them into the video",
            chosen && merge,
            Some(o.x + 489.0),
        );
        winui::why_disabled(resp, chosen && !merge, "This needs the video converter");
        if chosen && merge {
            self.embed = embed;
        }
        on
    }

    /// "Number the files" and "Keep it up to date", under the subtitles (neither for links
    /// ticked one by one).
    pub fn options_row(&mut self, ui: &mut Ui, o: Pos2) {
        if self.given {
            return;
        }
        let offered = self.numbers_offered();
        let mut numbers = self.numbers && offered;
        let resp = winui::checkbox_until(
            ui,
            pos2(o.x + 11.0, o.y + 350.0),
            &mut numbers,
            // i18n: checkbox in Download video for a playlist: the files' names begin with each video's place in the list (01 - Title, 02 - Title)
            "Number the files by their place in the list",
            offered,
            Some(o.x + 285.0),
        );
        winui::why_disabled(
            resp,
            !offered,
            // i18n: why "Number the files by their place in the list" is greyed: the list is a channel's newest videos, whose places change with each new one
            "A channel's videos have no fixed places",
        );
        if offered {
            self.numbers = numbers;
        }
        let resp = winui::checkbox_until(
            ui,
            pos2(o.x + 300.0, o.y + 350.0),
            &mut self.follow,
            // i18n: checkbox in Download video for a playlist or a channel: subscribe to it as well (its new videos download by themselves as they come)
            "Keep it up to date",
            true,
            Some(o.x + 489.0),
        );
        resp.on_hover_text(crate::i18n::t(
            // i18n: on hover over "Keep it up to date" in Download video for a playlist or a channel; "Tasks → Subscriptions" names the menu and its item
            "Subscribes to it: new videos are downloaded as they come (Tasks → Subscriptions).",
        ));
    }

    /// A video's place means something: a list whose size is known, or a channel's playlists.
    pub(super) fn numbers_offered(&self) -> bool {
        self.channel.is_some() || !(self.paged || self.given)
    }

    /// The subtitles each video is asked for; none with the sound alone.
    pub(super) fn chosen_subs(&self, merge: bool) -> Subs {
        if self.sound {
            Subs::default()
        } else {
            self.subs.subs(self.embed && merge)
        }
    }
}
