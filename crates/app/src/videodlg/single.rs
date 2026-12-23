//! Download video for the one quality chosen in the browser (laid out as Download File Info),
//! and the subtitles' choices both forms offer.

use super::*;

/// The client height of the window for one quality chosen in the browser ([`VideoDialog::picked`]).
pub(super) const SINGLE_HEIGHT: f32 = 199.0;

impl VideoDialog {
    /// Shown as Download File Info: the browser's choice, its video known (or being found, or
    /// failed to be: said there), no playlist.
    pub(crate) fn is_single(&self) -> bool {
        self.single
            && self.list.is_none()
            && (self.video.is_some() || self.waiting.is_some() || self.error.is_some())
    }

    /// The window for the browser's quality menu's choice, as Download File Info shows a
    /// download: the page, the quality (another can be chosen), the category, Save to, the file
    /// name, and Download Later, Start Download and Cancel. Enter starts it.
    pub(super) fn single_body(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<()> {
        let p = ui.painter().clone();
        let labels = [
            crate::i18n::t("URL"),
            crate::i18n::t("Quality"),
            crate::i18n::t("Category"),
            crate::i18n::t("Save to"),
            crate::i18n::t("File name"),
        ];
        let widest = labels
            .iter()
            .map(|l| winui::text_width(&p, l))
            .fold(0.0, f32::max);
        let bx = (11.0 + widest + 8.0).clamp(70.0, 150.0);
        let label = |ui: &Ui, y: f32, s: &str| {
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                o.y + y,
                s,
                winui::TEXT(),
                o.x + bx - 5.0,
                ("video-single-label", y as i32),
            );
        };
        label(ui, 22.0, labels[0]);
        winui::fit(
            ui,
            &p,
            o.x + bx,
            o.y + 22.0,
            self.page.trim(),
            winui::TEXT(),
            o.x + 489.0,
            "video-single-url",
        );

        // The quality: as chosen in the browser, another of the video's in the list.
        label(ui, 46.0, labels[1]);
        let items: Vec<String> = self
            .video
            .as_ref()
            .map(|(_, choices)| {
                choices
                    .iter()
                    .map(|c| match c.size {
                        Some(s) => format!(
                            "{}  ({})",
                            choice_label(&c.label),
                            crate::model::approx_size(crate::dialogs::dialog_size(s), c.approx)
                        ),
                        None => choice_label(&c.label),
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        // Still finding the video: said where its quality will be.
        let items = if self.waiting.is_some() && items.is_empty() {
            vec![crate::i18n::t("Getting the video's address...").to_owned()]
        } else {
            items
        };
        let shown: Vec<&str> = items.iter().map(String::as_str).collect();
        if let Some(i) = winui::combo_light(
            ui,
            r(o, bx, 33.0, 489.0 - bx, 21.0),
            &shown,
            self.chosen.min(shown.len().saturating_sub(1)),
            !shown.is_empty() && self.waiting.is_none(),
            "video-single-quality",
        ) && i != self.chosen
        {
            self.chosen = i;
            self.name_from_choice();
        }

        label(ui, 74.0, labels[2]);
        let category = self.category().shown();
        text(&p, o.x + bx, o.y + 74.0, &category, winui::TEXT());
        self.waiting_note(ui, o, 74.0, bx + winui::text_width(&p, &category) + 12.0);

        label(ui, 101.0, labels[3]);
        winui::edit(
            ui,
            r(o, bx, 88.0, 459.0 - bx, 21.0),
            &mut self.folder,
            true,
            false,
        );
        if winui::button(
            ui,
            r(o, 467.0, 88.0, 22.0, 21.0),
            "...",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked()
        {
            let from = self.folder.clone();
            winui::start_pick(ui.ctx(), "video-folder", move || {
                rfd::FileDialog::new().set_directory(from).pick_folder()
            });
        }
        if let Some(d) = winui::picked(ui.ctx(), "video-folder") {
            self.folder = d.display().to_string();
        }

        label(ui, 132.0, labels[4]);
        winui::edit(
            ui,
            r(o, bx, 119.0, 489.0 - bx, 21.0),
            &mut self.name,
            true,
            false,
        );

        if let Some(e) = &self.error {
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                o.y + 160.0,
                e,
                winui::ERROR(),
                o.x + 489.0,
                "video-single-error",
            );
        }

        let ready =
            self.video.as_ref().is_some_and(|(_, c)| !c.is_empty()) && !self.name.trim().is_empty();
        let kind = |default: bool| match (ready, default) {
            (false, _) => ButtonKind::Disabled,
            (true, true) => ButtonKind::Default,
            (true, false) => ButtonKind::Normal,
        };
        let row = roomy(
            &p,
            [
                ("Download Later", 109.0),
                ("Start Download", 109.0),
                ("Cancel", 73.0),
            ],
            200.0,
            478.0,
        );
        let [later_at, start_at, cancel_at] =
            winui::buttons_to_right(&p, 489.0, 8.0, &row, 200.0)[..]
        else {
            unreachable!("three buttons")
        };
        let y = SINGLE_HEIGHT - 32.0;
        let later = winui::button(
            ui,
            r(o, later_at.0, y, later_at.1, 21.0),
            "Download Later",
            kind(false),
            false,
            None,
        )
        .clicked();
        let start = winui::button(
            ui,
            r(o, start_at.0, y, start_at.1, 21.0),
            "Start Download",
            kind(true),
            true,
            None,
        )
        .clicked()
            || (ready && winui::enter_pressed(ui));
        let cancel = winui::button(
            ui,
            r(o, cancel_at.0, y, cancel_at.1, 21.0),
            "Cancel",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        if cancel || winui::escape_pressed(ui) {
            return Outcome::Closed;
        }
        if ready && (start || later) {
            self.start_now = Some(start);
            return Outcome::Done(());
        }
        Outcome::Open
    }
}

impl VideoDialog {
    /// Subtitles (#68): the languages the video has, from the uploader or the site's automatic
    /// captions, as many as are ticked (onehack.st, 2026-12-03), saved beside the video
    /// (`<name>.<language>.srt`) or put into it (ffmpeg). The list starts at `bx`, after the
    /// labels' column; true when it can be chosen from (its label is greyed otherwise).
    pub(super) fn subtitles_row(&mut self, ui: &mut Ui, o: Pos2, bx: f32, ffmpeg: bool) -> bool {
        let choice = self
            .video
            .as_ref()
            .and_then(|(_, c)| c.get(self.chosen))
            .cloned();
        let audio = choice.as_ref().is_some_and(mdm_tools::resolve::is_audio);
        let on = !self.subs.is_empty() && !audio;
        let mut items = sub_items(&self.subs, self.video.is_some());
        // The rest of the languages the site translates them into: a window of their own.
        let more = (self.translated.iter())
            .any(|t| !self.subs.iter().any(|s| s.code == t.code))
            .then(|| {
                items.push(crate::i18n::mark("More languages...").to_owned());
                items.len() - 1
            });
        let shown: Vec<&str> = items.iter().map(String::as_str).collect();
        if std::mem::take(&mut self.open_subs) {
            winui::open_combo_checks(ui, "video-subs");
        }
        let picks: &[usize] = if on { &self.sub_picks } else { &[] };
        let checked: Vec<bool> = (0..shown.len())
            .map(|i| picks.contains(&i) || (picks.is_empty() && i == 0))
            .collect();
        let clicked = winui::combo_checks(
            ui,
            r(o, bx, 315.0, 200.0, 21.0),
            &shown,
            &checked,
            &sub_face(&shown, picks),
            on,
            "video-subs",
        );
        if clicked.is_some() && clicked == more {
            winui::close_combo_checks(ui, "video-subs");
            self.open_languages();
        } else if let Some(i) = clicked {
            self.sub_picks = toggled(&self.sub_picks, i, all_offered(&self.subs));
            self.tick_for_words();
        }
        if choice.as_ref().is_some_and(mdm_tools::resolve::holds_cover) {
            cover_box(ui, o, bx, &mut self.covers, ffmpeg);
            return on;
        }
        let chosen = on && !self.sub_picks.is_empty();
        let holds = choice
            .as_ref()
            .is_some_and(mdm_tools::resolve::holds_subtitles);
        let mut embed = self.embed && chosen && ffmpeg && holds;
        let resp = winui::checkbox_until(
            ui,
            pos2(o.x + bx + 212.0, o.y + 319.0),
            &mut embed,
            // i18n: checkbox in Download video: subtitles go inside the video file instead of a separate .srt file beside it
            "Put them into the video",
            chosen && ffmpeg && holds,
            Some(o.x + 489.0),
        );
        let resp = winui::why_disabled(
            resp,
            chosen && !ffmpeg,
            // i18n: why "Put them into the video" is greyed: the video converter (a free helper program, offered above) is not installed
            "This needs the video converter",
        );
        winui::why_disabled(
            resp,
            chosen && ffmpeg && !holds,
            // i18n: why "Put them into the video" is greyed: the chosen file type can't hold subtitles
            "Only MP4 and MKV videos can hold subtitles",
        );
        if chosen && ffmpeg && holds {
            self.embed = embed;
        }
        on
    }
}

impl VideoDialog {
    /// "More languages..." opened: every language the site translates this video's subtitles
    /// into, those ticked already first.
    pub(super) fn open_languages(&mut self) {
        let chosen = self.chosen_subs();
        let rows = self
            .translated
            .iter()
            .map(|t| {
                crate::sublangs::LangRow::new(
                    t.code.clone(),
                    t.name.clone(),
                    translated_from(t),
                    chosen.langs.contains(&t.code),
                )
            })
            .collect();
        self.more_subs = Some(crate::sublangs::LangList::new(rows));
    }

    /// That window, while it is open (its own, beside this one): the languages ticked in it are
    /// the translations wanted, in the Subtitles list from then on.
    pub(super) fn more_languages(&mut self, ctx: &egui::Context) {
        let Some(w) = &mut self.more_subs else { return };
        match w.show(ctx) {
            Outcome::Open => {}
            Outcome::Closed => self.more_subs = None,
            Outcome::Done(codes) => {
                self.more_subs = None;
                self.take_languages(&codes);
            }
        }
    }

    /// The translations `codes` ticked, and no others of them; the rest of the list as it was.
    pub(super) fn take_languages(&mut self, codes: &[String]) {
        for t in &self.translated {
            if codes.contains(&t.code) && !self.subs.iter().any(|s| s.code == t.code) {
                self.subs.push(t.clone());
            }
        }
        let first = 1 + usize::from(all_offered(&self.subs));
        let theirs = |i: usize| self.subs.get(i - first).is_some_and(|s| s.translated);
        // "All the uploader's" stands alone.
        self.sub_picks
            .retain(|p| *p >= first && !theirs(*p) || *p < first && codes.is_empty());
        for (i, s) in self.subs.iter().enumerate() {
            if s.translated && codes.contains(&s.code) {
                self.sub_picks.push(i + first);
            }
        }
        self.sub_picks.sort_unstable();
        self.sub_picks.dedup();
    }
}

/// With the sound alone, in the place of "Put them into the video": the song's cover. For a video
/// as for a whole list; `on` is remembered.
pub(crate) fn cover_box(ui: &mut Ui, o: Pos2, bx: f32, on: &mut bool, ffmpeg: bool) {
    let mut shown = *on && ffmpeg;
    let resp = winui::checkbox_until(
        ui,
        pos2(o.x + bx + 212.0, o.y + 319.0),
        &mut shown,
        // i18n: checkbox in Download video when only the sound is saved: the picture the site shows for the video goes into the song's file, as its cover
        "The video's picture as its cover",
        ffmpeg,
        Some(o.x + 489.0),
    );
    winui::why_disabled(resp, !ffmpeg, "This needs the video converter");
    if ffmpeg {
        *on = shown;
    }
}

/// What a translation is made from, after its language: "auto-translated from French".
fn translated_from(s: &SubChoice) -> String {
    match &s.from {
        Some(original) => crate::i18n::fmt(
            // i18n: after a subtitle language's name in a list: the site's machine translation; {original} = the language it is made from
            crate::i18n::t("auto-translated from {original}"),
            &[("original", original)],
        ),
        // i18n: after a subtitle language's name in a list: the site's machine translation
        None => crate::i18n::t("auto-translated").to_owned(),
    }
}

/// The entries of the Subtitles list ticked at first, for the preferred languages `pref`: each
/// in what this video has for it (`mdm_tools::resolve::sub_for`), added to `subs` when the list
/// hasn't it. Nothing preferred: none.
pub(super) fn first_picks(v: &Video, subs: &mut Vec<SubChoice>, pref: &Subs) -> Vec<usize> {
    if !pref.wanted {
        return picks_for(subs, pref);
    }
    let automatic: &[_] = if pref.automatic { &v.automatic } else { &[] };
    let mut found: Vec<usize> = Vec::new();
    for lang in &pref.langs {
        let Some(c) =
            mdm_tools::resolve::sub_for(lang, &v.subtitles, automatic, v.language.as_deref())
        else {
            continue;
        };
        let at = match subs
            .iter()
            .position(|s| s.code == c.code && s.automatic == c.automatic)
        {
            Some(i) => i,
            None => {
                subs.push(c);
                subs.len() - 1
            }
        };
        if !found.contains(&at) {
            found.push(at);
        }
    }
    // After the list is whole: whether it has "All the uploader's" moves every place.
    let first = 1 + usize::from(all_offered(subs));
    let mut picks: Vec<usize> = found.into_iter().map(|i| i + first).collect();
    picks.sort_unstable();
    picks
}

/// "All the uploader's" is offered when they gave two languages or more.
pub(super) fn all_offered(subs: &[SubChoice]) -> bool {
    subs.iter().filter(|s| !s.automatic).count() >= 2
}

/// The Subtitles list (English where it is DDM's words; combo_light shows them translated):
/// None, All the uploader's, then each language, the automatic ones marked.
pub(super) fn sub_items(subs: &[SubChoice], looked_up: bool) -> Vec<String> {
    let mut out = vec![if looked_up && subs.is_empty() {
        // i18n: in the Subtitles list of Download video: the video has no subtitles
        crate::i18n::mark("None on this page").to_owned()
    } else {
        // i18n: in the Subtitles list of Download video: download no subtitles
        crate::i18n::mark("None").to_owned()
    }];
    if all_offered(subs) {
        // i18n: in the Subtitles list of Download video: every language the video's uploader gave
        out.push(crate::i18n::mark("All the uploader's").to_owned());
    }
    for s in subs {
        out.push(if s.translated {
            crate::i18n::fmt(
                // i18n: in the Subtitles list of Download video: {language} = a language's name; {how} = "auto-translated from French" (YouTube may refuse it; the original ones are then saved instead)
                crate::i18n::t("{language} ({how})"),
                &[("language", &s.name), ("how", &translated_from(s))],
            )
        } else if s.automatic {
            crate::i18n::fmt(
                // i18n: in the Subtitles list of Download video: {language} = a language's name; the site made these subtitles automatically (speech recognition)
                crate::i18n::t("{language}, automatic"),
                &[("language", &s.name)],
            )
        } else {
            s.name.clone()
        });
    }
    out
}

/// The entries of the Subtitles list that `pref` (the last video's choice) stands for in this
/// video's: each of its languages found (the uploader's before the automatic one, unless only
/// automatic ones were chosen, then any variant of it: `pt` for `pt-BR`), every uploader's
/// language again, or none.
pub(super) fn picks_for(subs: &[SubChoice], pref: &Subs) -> Vec<usize> {
    let all = all_offered(subs);
    let first = 1 + usize::from(all);
    if pref.langs.first().is_some_and(|l| l == ALL_UPLOADERS) {
        return if all {
            vec![1]
        } else {
            subs.iter()
                .position(|s| !s.automatic)
                .map(|i| vec![i + first])
                .unwrap_or_default()
        };
    }
    let base = |c: &str| c.split(['-', '_']).next().unwrap_or(c).to_ascii_lowercase();
    let automatic = pref.automatic && !pref.with_uploaders;
    let mut out: Vec<usize> = Vec::new();
    for want in &pref.langs {
        let at = subs
            .iter()
            .position(|s| s.code == *want && s.automatic == automatic)
            .or_else(|| subs.iter().position(|s| s.code == *want))
            .or_else(|| subs.iter().position(|s| base(&s.code) == base(want)));
        if let Some(i) = at.map(|i| i + first)
            && !out.contains(&i)
        {
            out.push(i);
        }
    }
    out.sort_unstable();
    out
}

/// The Subtitles list's ticks once its entry `i` is clicked: None unticks every language; All
/// the uploader's (entry 1, when offered: `all`) stands alone; a language is ticked or unticked
/// beside the others.
pub(super) fn toggled(picks: &[usize], i: usize, all: bool) -> Vec<usize> {
    if i == 0 {
        return Vec::new();
    }
    if all && i == 1 {
        return if picks == [1] { Vec::new() } else { vec![1] };
    }
    let mut out: Vec<usize> = picks
        .iter()
        .copied()
        .filter(|p| !(all && *p == 1))
        .collect();
    match out.iter().position(|p| *p == i) {
        Some(at) => {
            out.remove(at);
        }
        None => {
            out.push(i);
            out.sort_unstable();
        }
    }
    out
}

/// What the closed Subtitles list shows: the entries ticked (None when none), one after
/// another.
pub(super) fn sub_face(items: &[&str], picks: &[usize]) -> String {
    if picks.is_empty() {
        return crate::i18n::t(items.first().copied().unwrap_or("")).to_owned();
    }
    picks
        .iter()
        .filter_map(|i| items.get(*i))
        .map(|s| crate::i18n::t(s))
        .collect::<Vec<_>>()
        .join(", ")
}

/// What the Subtitles list's ticked entries `picks` ask yt-dlp for (none: none; then "All the
/// uploader's" when offered, then `subs` in order), put into the video when `embed`. Languages of
/// both kinds ask for both: a language's uploader's subtitles are then yt-dlp's choice over its
/// automatic captions.
pub(super) fn subs_at(subs: &[SubChoice], picks: &[usize], embed: bool) -> Subs {
    let all = all_offered(subs);
    if all && picks.contains(&1) {
        return Subs {
            langs: vec![ALL_UPLOADERS.into()],
            embed,
            ..Default::default()
        };
    }
    let first = 1 + usize::from(all);
    let chosen: Vec<&SubChoice> = picks
        .iter()
        .filter_map(|i| i.checked_sub(first).and_then(|i| subs.get(i)))
        .collect();
    let mut langs: Vec<String> = Vec::new();
    for c in &chosen {
        if !langs.contains(&c.code) {
            langs.push(c.code.clone());
        }
    }
    let automatic = chosen.iter().any(|c| c.automatic);
    Subs {
        langs,
        automatic,
        with_uploaders: automatic && chosen.iter().any(|c| !c.automatic),
        embed,
        ..Default::default()
    }
}

/// The subtitles saved with choice `c`, from the Subtitles list's choice `chosen`: none for a
/// sound-only choice; into the video only where its file type holds them (and with ffmpeg,
/// which VideoJob checks).
pub(crate) fn subs_for_choice(c: &Choice, chosen: &Subs) -> Subs {
    if mdm_tools::resolve::is_audio(c) {
        Subs::default()
    } else {
        Subs {
            embed: chosen.embed && mdm_tools::resolve::holds_subtitles(c),
            ..chosen.clone()
        }
    }
}
