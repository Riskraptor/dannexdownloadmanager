//! Download video drawn for a page: its address, the look-up, the qualities, the part of the video
//! (From / To) or a live broadcast's start, the subtitles, Save to and the name, Download Now /
//! Later; a playlist's list.

use super::sound::SOUND_ROW;
use super::*;
use crate::autohelpers::getting_ready;

/// A choice's row while the page is looked up: the file's icon, the format, the size.
const VIDEO_BONES: [crate::loading::Col; 3] = [
    crate::loading::Col::icon(5.0, 14.0),
    crate::loading::Col::text(4.0 + crate::fileicons::INDENT, 190.0),
    crate::loading::Col::end(6.0, 52.0),
];

/// The bottom buttons' row.
const BUTTONS_Y: f32 = 358.0 + PART_ROW;

impl VideoDialog {
    pub(super) fn body(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        rt: &tokio::runtime::Handle,
    ) -> Outcome<()> {
        let p = ui.painter().clone();
        // Not known yet (read beside the window a moment after DDM starts, #743): nothing to
        // look up with, and nothing offered, until the answer comes.
        let known = self.tools.is_some();
        let (_, ytdlp, ffmpeg) = self.tools.clone().unwrap_or_default();
        let title = crate::i18n::t("Page address");
        text(&p, o.x + 11.0, o.y + 21.0, title, winui::TEXT());
        self.waiting_note(ui, o, 21.0, 11.0 + winui::text_width(&p, title) + 12.0);
        // Look up is as wide as its label in this language (#172); the address ends 8 px before.
        let look_row = roomy(&p, [("Look up", 90.0)], 160.0, 478.0);
        let (look_x, look_w) = winui::buttons_to_right(&p, 489.0, 8.0, &look_row, 160.0)[0];
        let edit = winui::edit(
            ui,
            r(o, 11.0, 28.0, look_x - 8.0 - 11.0, 21.0),
            &mut self.page,
            true,
            false,
        );
        if !self.focused {
            edit.request_focus();
            self.focused = true;
        }
        let busy = self.lookup.is_some();
        let page_ok =
            url::Url::parse(self.page.trim()).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
        let can_look = page_ok && !busy && ytdlp.is_some();
        let look = winui::button(
            ui,
            r(o, look_x, 28.0, look_w, 21.0),
            "Look up",
            if can_look {
                ButtonKind::Default
            } else {
                ButtonKind::Disabled
            },
            false,
            None,
        )
        .clicked()
            || (edit.has_focus()
                && can_look
                && winui::enter_pressed(ui)
                && winui::take_key(ui, egui::Key::Enter));
        // Opened for a page: look it up as soon as yt-dlp is there.
        let look = look || (can_look && std::mem::take(&mut self.auto_look));
        if look
            && can_look
            && let Some(tool) = &ytdlp
        {
            // A typed or pasted address too (#359); the box shows what is looked up.
            self.page = mdm_tools::pages::video_address(self.page.trim());
            let slot: Slot<Looked> = Arc::new(Mutex::new(None));
            let (out, exe, page, ctx, rt) = (
                slot.clone(),
                tool.exe.clone(),
                self.page.trim().to_owned(),
                ui.ctx().clone(),
                rt.clone(),
            );
            let browser = from_browser(&self.context());
            // What the browser's player loaded itself (its stream, whatever its address).
            let own = self.context().video_src;
            self.looking = Some((exe.clone(), browser.clone()));
            self.direct = None;
            let direct = self.direct_found.clone();
            crate::launch::spawn("video-look", move || {
                // A stream: DDM reads it itself first, with no yt-dlp.
                let res = match read_stream(&page, own, &browser, &rt) {
                    Some(r) => {
                        let v = r.video();
                        *direct.lock().unwrap() = Some(Arc::new(r));
                        Ok(Looked::Video(v))
                    }
                    None => look_up(&exe, &page, &browser, &rt),
                };
                *out.lock().unwrap() = Some(res);
                ctx.request_repaint();
            });
            self.lookup = Some(slot);
            self.looked_up = self.page.trim().to_owned();
            self.video = None;
            // A list being listed stops (dropped).
            self.list = None;
            self.error = None;
            self.whole = None;
        }

        // The status line: a helper coming / looking up / the title. The helpers come by
        // themselves (autohelpers.rs); while one is missing the line says so in generic words,
        // never its name (the owner's wish: modern apps don't explain their parts). Helpers...
        // names them, for whoever opens it.
        let line_y = o.y + 70.0;
        let missing = match (&ytdlp, &ffmpeg) {
            _ if !known => None,
            (None, _) => Some(Tool::YtDlp),
            // DDM gets ffmpeg on Windows only (its builds are Windows ones); elsewhere the
            // system's package manager has it, and the note below says so.
            (Some(_), None) if mdm_tools::needed::installs_ffmpeg() => Some(Tool::Ffmpeg),
            _ => None,
        };
        // How far the one missing is, while DDM downloads it.
        let coming = missing.and_then(|t| {
            crate::autohelpers::downloading()
                .filter(|(h, _)| *h == t.helper())
                .map(|(_, f)| f)
        });
        // It failed last time and DDM waits to try again: Try again tries at once.
        let waiting = missing
            .filter(|t| coming.is_none() && crate::autohelpers::failed(t.helper()).is_some());
        // macOS and Linux: the person installs ffmpeg with the system's packages.
        let system_ffmpeg = (known && ytdlp.is_some() && ffmpeg.is_none() && missing.is_none())
            .then(|| {
                // i18n: in Download video, on macOS and Linux (no button: the system installs it)
                crate::i18n::t(
                    "The best qualities, MP3, Opus and FLAC need ffmpeg: install it with your system's package manager (or Homebrew).",
                )
            });
        // Try again, as wide as its label in this language, and the status line up to 9 px
        // before it (to the window's edge without one).
        let again_at = waiting.map(|_| {
            let again = roomy(&p, [("Try again", 90.0)], 200.0, 478.0);
            winui::buttons_to_right(&p, 489.0, 8.0, &again, 200.0)[0]
        });
        let status_right = again_at.map_or(489.0, |(x, _)| x - 9.0);
        // #351: a page whose better videos need ffmpeg says so in place of its title (still in
        // File name): YouTube without a JavaScript runtime leaves nothing but the sound to offer
        // here, and the list alone gives no reason. Coming by itself: "Getting ready".
        let merges = self
            .video
            .as_ref()
            .is_some_and(|(v, _)| ffmpeg.is_none() && mdm_tools::resolve::needs_merging(v));
        // i18n: Download video, when what it needs for videos couldn't be got yet (offline): it comes by itself once online; the Try again button beside it tries at once
        let not_yet = crate::i18n::t("Almost ready: this finishes by itself once you're online.");
        // Online, and it couldn't be got all the same: what stood in the way.
        let not_yet = waiting
            .filter(|_| !crate::autohelpers::offline())
            .and_then(|t| crate::autohelpers::failed(t.helper()))
            .map_or_else(|| not_yet.to_owned(), |why| part_failed(&why));
        let merge_note = if !merges {
            None
        } else if waiting == Some(Tool::Ffmpeg) {
            Some(not_yet.clone())
        } else if missing == Some(Tool::Ffmpeg) {
            Some(getting_ready(coming.flatten()))
        } else {
            system_ffmpeg.map(str::to_owned)
        };
        if missing == Some(Tool::YtDlp) && waiting.is_none() {
            crate::loading::spinner(ui, pos2(winui::mx(o.x + 18.0), line_y - 4.0), 6.0);
            winui::fit(
                ui,
                &p,
                o.x + 31.0,
                line_y,
                &getting_ready(coming.flatten()),
                winui::TEXT(),
                o.x + 489.0,
                "video-getting-ready",
            );
        } else if self.lookup.is_some() {
            // The choices' rows stand in the list meanwhile (below): no ring here as well.
            let msg = match crate::autohelpers::scripts::downloading() {
                // The page needs a part DDM gets first (`autohelpers::scripts`).
                Some(fraction) => getting_ready(fraction),
                None => crate::i18n::t("Looking the page up...").to_owned(),
            };
            text(&p, o.x + 11.0, line_y, &msg, winui::TEXT());
        } else if self.list.is_some() {
            // The list draws its own (PlaylistView::middle).
        } else if let Some(msg) = &merge_note {
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                line_y,
                msg,
                winui::MUTED(),
                o.x + status_right,
                "video-offer",
            );
        } else if let Some((v, _)) = &self.video {
            let (rect, cut) = winui::text_fit(
                &p,
                o.x + 11.0,
                line_y,
                &v.title,
                winui::TEXT(),
                o.x + status_right,
            );
            if cut {
                winui::full_on_hover(ui, rect, "video-title", &v.title);
            }
        } else if waiting.is_some() {
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                line_y,
                &not_yet,
                winui::MUTED(),
                o.x + status_right,
                "video-offer",
            );
        } else if missing == Some(Tool::Ffmpeg) {
            crate::loading::spinner(ui, pos2(winui::mx(o.x + 18.0), line_y - 4.0), 6.0);
            winui::fit(
                ui,
                &p,
                o.x + 31.0,
                line_y,
                &getting_ready(coming.flatten()),
                winui::TEXT(),
                o.x + 489.0,
                "video-getting-ready",
            );
        } else if let Some(msg) = system_ffmpeg {
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                line_y,
                msg,
                winui::MUTED(),
                o.x + status_right,
                "video-offer",
            );
        }
        if let Some((x, w)) = again_at
            && winui::button(
                ui,
                r(o, x, 57.0, w, 21.0),
                // i18n: button in Download video: try at once to get what it needs for videos (it was offline)
                "Try again",
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked()
        {
            crate::autohelpers::nudge();
            self.error = None;
        }
        // An error too long for its line, with no choices below it: read whole in their place.
        let error_in_list = self.video.is_none()
            && self.list.is_none()
            && self
                .error
                .as_ref()
                .is_some_and(|e| winui::text_width(&p, e) > 478.0);
        // The part's times, as typed: why they can't be taken, in the message line.
        let part_error = self.take().err().map(part_error_text);
        if let Some(e) = self.error.as_ref().filter(|_| !error_in_list) {
            let (rect, cut) =
                winui::text_fit(&p, o.x + 11.0, o.y + 86.0, e, winui::ERROR(), o.x + 489.0);
            if cut {
                winui::full_on_hover(ui, rect, "video-error", e);
            }
        } else if let Some(e) = &part_error {
            let (rect, cut) =
                winui::text_fit(&p, o.x + 11.0, o.y + 86.0, e, winui::ERROR(), o.x + 489.0);
            if cut {
                winui::full_on_hover(ui, rect, "video-part-error", e);
            }
        } else if self
            .video
            .as_ref()
            .and_then(|(_, c)| c.get(self.chosen))
            .is_some_and(|c| c.selector == mdm_tools::resolve::FLAC)
        {
            // The honest word on FLAC (#70): the site's sound is compressed with losses already.
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                o.y + 86.0,
                // i18n: a note in Download video while FLAC is chosen: FLAC keeps the site's (already lossy) sound exactly, it can't make it better, the file is only bigger
                crate::i18n::t(
                    "FLAC keeps the sound exactly, but it can't add quality the site's sound doesn't have: the file is only bigger.",
                ),
                winui::MUTED(),
                o.x + 489.0,
                "video-flac",
            );
        } else if self.list.is_none() {
            self.whole_line(ui, o);
        }

        // A playlist's or a channel's videos (#69), or the video's choices.
        if let Some(list) = &mut self.list {
            // The status line stops short of a Try again button beside it.
            list.middle(ui, o, Some(status_right));
        } else {
            // The choices: the shared row list.
            let sound_row = if self.sound_pick.offered() || self.in_chapters() {
                SOUND_ROW
            } else {
                0.0
            };
            let list = r(o, 11.0, 94.0, 478.0, 150.0 - sound_row);
            let mut picked = None;
            let choices = self.video.as_ref().map_or(&[][..], |(_, c)| c.as_slice());
            self.rows.selected = Some(self.chosen).filter(|c| *c < choices.len());
            // One more row while there are kinds it doesn't show.
            let more = !self.more.is_empty();
            // i18n: the last row of Download video's list of qualities: shows every kind of picture the page has (H.264, VP9, AV1, HDR, frames a second)
            let more_label = crate::i18n::t("More choices...");
            // i18n: what a screen reader calls the list of a video's formats (1080p, 720p, audio only…)
            self.rows.name = crate::i18n::t("Quality");
            let ev = winui::row_list(
                ui,
                "video-choices",
                list,
                choices.len() + usize::from(more),
                17.0,
                &mut self.rows,
                |ui, clip, i, row, look| {
                    let Some(c) = choices.get(i) else {
                        let x = row.left() + 4.0 + crate::fileicons::INDENT;
                        text(clip, x, row.top() + 12.0, more_label, look.ink);
                        look.name = more_label.to_owned();
                        return;
                    };
                    // The icon of the file this choice gives, then the format ("1080p mp4, 60
                    // fps", left to right); its size at the trailing edge.
                    let file = format!("video.{}", c.ext);
                    let kind = crate::fileicons::Kind::File(&file);
                    crate::fileicons::paint_at(
                        ui,
                        clip,
                        kind,
                        pos2(row.left() + 4.0, row.top()),
                        16.0,
                    );
                    let label = choice_label(&c.label);
                    let x = row.left() + 4.0 + crate::fileicons::INDENT;
                    text(clip, x, row.top() + 12.0, &label, look.ink);
                    let size = c
                        .size
                        // i18n: the video's file size is not known
                        .map_or(
                            crate::i18n::t("size unknown").into(),
                            crate::dialogs::dialog_size,
                        );
                    // Read as the format and its size (#95: the choices were blank to a screen reader
                    // and alike to UI Automation), in the user's language, as drawn.
                    look.name = format!("{label}, {size}");
                    winui::text_right(clip, row.right() - 6.0, row.top() + 12.0, &size, look.ink);
                },
            );
            if ev.focused
                && self.rows.type_to(ui, "video-choices", choices.len(), |i| {
                    choices[i].label.clone()
                })
            {
                picked = self.rows.selected;
            }
            if let Some(i) = ev.picked {
                picked = Some(i);
            }
            // Looking the page up: the choices' rows to come, as bones (item 27): a file's
            // icon, its format, its size at the trailing edge.
            let looking = self.lookup.is_some() && choices.is_empty();
            if let Some(i) = picked {
                if i < choices.len() {
                    self.chosen = i;
                    self.name_from_choice();
                } else {
                    self.show_more();
                }
            }
            if let Some(alpha) =
                crate::loading::shown(ui, egui::Id::unique("video-looking"), looking)
            {
                let inner = list.shrink(1.0);
                let area =
                    egui::Rect::from_min_max(pos2(inner.left(), inner.top() + 1.0), inner.max);
                crate::loading::rows(ui, &p, area, 17.0, &VIDEO_BONES, winui::FIELD(), alpha);
            }
            // Wrapped in the empty list (#317).
            if let Some(e) = self.error.as_ref().filter(|_| error_in_list) {
                winui::paragraph(
                    &p.with_clip_rect(list),
                    list.left() + 8.0,
                    list.top() + 18.0,
                    e,
                    winui::ERROR(),
                    list.right() - 8.0,
                    16.0,
                );
            }
        }

        // The labels before the boxes: a column as wide as the longest of them in this
        // language (German's "Speichern unter" is past the English 59 px), up to 150 px, the
        // boxes after it; longer still, a label is cut and shown whole on hover.
        // The rows below the list move down by the part's row (a playlist has none: its options
        // are under the subtitles instead).
        let dy = if self.list.is_some() { 0.0 } else { PART_ROW };
        let live = self.video.as_ref().is_some_and(|(v, _)| v.live);
        let labels = [
            crate::i18n::t("Save to"),
            if self.list.is_some() {
                // i18n: label before the quality chosen for all of a playlist's videos
                crate::i18n::t("Quality")
            } else {
                crate::i18n::t("File name")
            },
            // i18n: label before the list of a video's subtitle languages
            crate::i18n::t("Subtitles"),
            if live {
                // i18n: Download video: label before the choice of where a live broadcast's recording begins (From the start / From now)
                crate::i18n::t("Record")
            } else {
                // i18n: Download video: label before the time the part of the video to save starts at (h:mm:ss); "To" and the end time follow
                crate::i18n::t("From")
            },
            // i18n: Download video: label before the list of languages a video can be heard in (a dubbed one)
            crate::i18n::t("Sound"),
        ];
        let heard = self.list.is_none() && self.sound_pick.offered();
        let widest = labels[..if heard { 5 } else { 4 }]
            .iter()
            .map(|l| winui::text_width(&p, l))
            .fold(0.0, f32::max);
        let bx = (11.0 + widest + 6.0).clamp(70.0, 150.0);
        let label = |ui: &Ui, y: f32, s: &str, color| {
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                o.y + y,
                s,
                color,
                o.x + bx - 5.0,
                ("video-label", y as i32),
            );
        };
        if heard {
            let one = self.sound_alone();
            let rc = r(o, bx, 253.0 - SOUND_ROW, 200.0, 21.0);
            self.sound_pick.show(ui, rc, one);
            label(ui, 266.0 - SOUND_ROW, labels[4], winui::TEXT());
        }
        if self.list.is_none() && self.in_chapters() {
            // Beside the Sound list, or in its place.
            let x = if heard { bx + 212.0 } else { bx };
            self.chapters_box(
                ui,
                pos2(o.x + x, o.y + 257.0 - SOUND_ROW),
                ffmpeg.is_some(),
                o,
            );
        }
        if self.list.is_none() {
            let on = self.part_row(ui, o, bx, ffmpeg.is_some());
            let shade = if on {
                winui::TEXT()
            } else {
                winui::TEXT_DISABLED()
            };
            label(ui, 266.0, labels[3], shade);
        }
        label(ui, 266.0 + dy, labels[0], winui::TEXT());
        winui::edit(
            ui,
            r(o, bx, 253.0 + dy, 459.0 - bx, 21.0),
            &mut self.folder,
            true,
            false,
        );
        if winui::button(
            ui,
            r(o, 467.0, 253.0 + dy, 22.0, 21.0),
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
        label(ui, 297.0 + dy, labels[1], winui::TEXT());
        if let Some(list) = &mut self.list {
            // One quality and the same subtitles for every video; their names are their titles.
            list.quality_row(ui, r(o, bx, 284.0, 489.0 - bx, 21.0), ffmpeg.is_some());
            let on = list.subtitles_row(ui, o, bx, ffmpeg.is_some());
            list.options_row(ui, o);
            let shade = if on {
                winui::TEXT()
            } else {
                winui::TEXT_DISABLED()
            };
            label(ui, 328.0, labels[2], shade);
        } else {
            winui::edit(
                ui,
                r(o, bx, 284.0 + dy, 489.0 - bx, 21.0),
                &mut self.name,
                true,
                false,
            );
            let on = self.subtitles_row(ui, pos2(o.x, o.y + dy), bx, ffmpeg.is_some());
            let shade = if on {
                winui::TEXT()
            } else {
                winui::TEXT_DISABLED()
            };
            label(ui, 328.0 + dy, labels[2], shade);
        }

        // The choices belong to the address looked up: an edited address is looked up first
        // (it downloaded the new page with the old one's format and name).
        let stale =
            (self.video.is_some() || self.list.is_some()) && self.page.trim() != self.looked_up;
        let listing = self.list.as_ref().is_some_and(|l| l.listing());
        let chosen = match &self.list {
            Some(l) => l.chosen() > 0 && !listing,
            None => {
                self.video.as_ref().is_some_and(|(_, c)| !c.is_empty())
                    && !self.name.trim().is_empty()
            }
        };
        let ready = chosen && !busy && !stale && part_error.is_none();
        let kind = |default: bool| match (ready, default) {
            (false, _) => ButtonKind::Disabled,
            (true, true) => ButtonKind::Default,
            (true, false) => ButtonKind::Normal,
        };
        // The bottom row, each button as wide as its label in this language (#172): Helpers at the
        // left, as wide as the room before Download Now allows.
        let [helpers, now, later, cancel] = roomy(
            &p,
            [
                ("Helpers...", 90.0),
                ("Download Now", 105.0),
                ("Later", 73.0),
                ("Cancel", 73.0),
            ],
            160.0,
            478.0,
        );
        let [now_at, later_at, cancel_at] =
            winui::buttons_to_right(&p, 489.0, 8.0, &[now, later, cancel], 160.0)[..]
        else {
            unreachable!("three buttons")
        };
        let helpers_at =
            winui::buttons_from_left(&p, 11.0, 8.0, &[helpers], now_at.0 - 8.0 - 11.0)[0];
        // Where yt-dlp and ffmpeg come from: DDM's own copies or the person's (#51).
        if winui::button(
            ui,
            r(o, helpers_at.0, BUTTONS_Y, helpers_at.1, 21.0),
            // i18n: button in Download video: where DDM takes its helper programs from
            "Helpers...",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked()
        {
            self.open_helpers();
        }
        // A window in front of this one has the keys: the question before adding many, or every
        // subtitle language.
        let asking = self.more_subs.is_some() || self.list.as_ref().is_some_and(|l| l.asking());
        let now = winui::button(
            ui,
            r(o, now_at.0, BUTTONS_Y, now_at.1, 21.0),
            "Download Now",
            kind(true),
            false,
            None,
        );
        // Why it is greyed: the part's times (said above the list too).
        let now = match &part_error {
            Some(e) if chosen && !busy && !stale => winui::why_disabled(now, true, e),
            _ => now,
        };
        // i18n: why Download Now is greyed: the page address was changed after the look-up
        let now = winui::why_disabled(now, stale, "Look up the new address first");
        // i18n: why Download Now is greyed: a playlist's videos are still being listed
        let now = winui::why_disabled(now, listing, "Wait for the list, or stop listing").clicked()
            || (ready && !asking && winui::enter_pressed(ui));
        let later = winui::button(
            ui,
            r(o, later_at.0, BUTTONS_Y, later_at.1, 21.0),
            // i18n: button: add it now, start downloading later
            "Later",
            kind(false),
            false,
            None,
        )
        .clicked();
        let cancel = winui::button(
            ui,
            r(o, cancel_at.0, BUTTONS_Y, cancel_at.1, 21.0),
            "Cancel",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        if cancel || (winui::escape_pressed(ui) && !asking) {
            return Outcome::Closed;
        }
        if ready && (now || later) {
            // A playlist of many asks first; Yes comes back as `confirmed`.
            if let Some(list) = &mut self.list
                && list.ask(now)
            {
                return Outcome::Open;
            }
            self.start_now = Some(now);
            return Outcome::Done(());
        }
        if let Some(now) = self.confirmed.take()
            && ready
        {
            self.start_now = Some(now);
            return Outcome::Done(());
        }
        Outcome::Open
    }
}
