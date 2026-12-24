//! The list as Download video shows it: how far it is listed, its rows to tick, the buttons
//! under them.

use super::*;

/// What is said of a list longer than DDM lists.
pub(crate) fn first_only() -> String {
    crate::i18n::fmt(
        // i18n: in Download video, a list longer than DDM lists: only its first {n} videos are shown
        crate::i18n::t("Only the first {n} videos are listed."),
        &[(
            "n",
            &crate::i18n::integer(mdm_tools::playlist::MAX_ENTRIES as u64),
        )],
    )
}

impl PlaylistView {
    /// Listing (a spinner, how far) or listed (the title, how many).
    pub(super) fn status_line(&self, ui: &mut Ui, o: Pos2, right: f32) {
        let p = ui.painter().clone();
        let line_y = o.y + 70.0;
        if self.listing.is_some() {
            crate::loading::spinner(ui, pos2(winui::mx(o.x + 18.0), line_y - 4.0), 6.0);
        }
        let status = self.status();
        let x = if self.listing.is_some() { 31.0 } else { 11.0 };
        let rc = winui::fit(
            ui,
            &p,
            o.x + x,
            line_y,
            &status,
            winui::TEXT(),
            o.x + right,
            "playlist-status",
        );
        // How far the listing is, or where it stopped, is read out too.
        winui::readable(ui, rc, "playlist-status", &status);
    }

    /// How far the listing is, or the title and how many it has.
    fn status(&self) -> String {
        let n = self.entries.len() as u64;
        if self.channel.is_some() {
            let n = self.entries.iter().filter(|e| e.index > 0).count() as u64;
            if self.listing.is_some() {
                return crate::i18n::fmt(
                    // i18n: in Download video, while a channel's playlists are listed: {n} playlists so far
                    crate::i18n::t("Listing the playlists: {n}"),
                    &[("n", &crate::i18n::integer(n))],
                );
            }
            // i18n: in Download video: a channel's name then how many playlists it has ({count})
            let count =
                crate::i18n::tn(n, "{title}: {count} playlist", "{title}: {count} playlists");
            return crate::i18n::fmt(
                &count,
                &[
                    ("title", &crate::i18n::isolate(&self.title)),
                    ("count", &crate::i18n::integer(n)),
                ],
            );
        }
        if self.listing.is_some() {
            return match self.total {
                Some(t) => crate::i18n::fmt(
                    // i18n: in Download video, while a playlist is listed: {n} videos listed so far, {total} in all
                    crate::i18n::t("Listing the videos: {n} of {total}"),
                    &[
                        ("n", &crate::i18n::integer(n)),
                        ("total", &crate::i18n::integer(t)),
                    ],
                ),
                None => crate::i18n::fmt(
                    // i18n: in Download video, while a channel is listed: {n} videos listed so far
                    crate::i18n::t("Listing the videos: {n}"),
                    &[("n", &crate::i18n::integer(n))],
                ),
            };
        }
        if let Some(t) = self.total.filter(|_| self.short()) {
            // Stopped short (Stop listing, a failure, a channel's pages): never shown as whole.
            // The form follows {total}; the numbers are written as the interface writes them.
            // i18n: in Download video: a playlist title, then how many of its videos are listed so far ({listed}) of how many ({total})
            let count = crate::i18n::tn(
                t,
                "{title}: {listed} of {total} video listed",
                "{title}: {listed} of {total} videos listed",
            );
            return crate::i18n::fmt(
                &count,
                &[
                    ("title", &crate::i18n::isolate(&self.title)),
                    ("listed", &crate::i18n::integer(n)),
                    ("total", &crate::i18n::integer(t)),
                ],
            );
        }
        // i18n: in Download video: a playlist title then how many videos it has ({count})
        let count = crate::i18n::tn(n, "{title}: {count} video", "{title}: {count} videos");
        crate::i18n::fmt(
            &count,
            &[
                ("title", &crate::i18n::isolate(&self.title)),
                ("count", &crate::i18n::integer(n)),
            ],
        )
    }

    /// Why nothing is listed, or that the list was cut at the most DDM lists.
    pub(super) fn notes(&self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let (text, color) = if let Some(e) = &self.error {
            (e.clone(), winui::ERROR())
        } else if self.capped {
            (first_only(), winui::MUTED())
        } else {
            return;
        };
        let rc = winui::fit(
            ui,
            &p,
            o.x + 11.0,
            o.y + 86.0,
            &text,
            color,
            o.x + 489.0,
            "playlist-note",
        );
        winui::readable(ui, rc, "playlist-note", &text);
    }

    /// What row `i` says at its end: a video's length, or that it is downloaded already; how
    /// many videos a channel's list has.
    fn row_end(&self, i: usize) -> String {
        let e = &self.entries[i];
        if e.list {
            return self.size(i).map_or(String::new(), |n| {
                // i18n: in Download video for a channel, at the end of a playlist's row: how many videos it has
                let text = crate::i18n::tn(n, "{count} video", "{count} videos");
                crate::i18n::fmt(&text, &[("count", &crate::i18n::integer(n))])
            });
        }
        if self.is_there(i) {
            // i18n: in Download video for a playlist, at the end of a video's row: it was downloaded before, and its file is still there
            return crate::i18n::t("Downloaded already").to_owned();
        }
        e.duration
            .map(mdm_tools::playlist::clock)
            .unwrap_or_default()
    }

    /// The checklist: only the rows in view are drawn, whatever the list's length.
    pub(super) fn checklist(&mut self, ui: &mut Ui, o: Pos2) {
        let n = self.entries.len();
        // The rows read the list while the list box keeps its own place.
        let mut rows = std::mem::take(&mut self.rows);
        // i18n: what a screen reader calls the list of a playlist's videos
        rows.name = crate::i18n::t("Videos");
        let this = &*self;
        // Each video after the icon of the file it will give (the quality chosen's type).
        let file = format!("video.{}", this.ext);
        let mut toggle = None;
        let ev = winui::row_list(
            ui,
            "playlist-rows",
            r(o, 11.0, 94.0, 478.0, 120.0),
            n,
            17.0,
            &mut rows,
            |ui, clip, i, row, look| {
                let e = &this.entries[i];
                let glyph = pos2(row.left() + 5.0, row.top() + 2.0);
                let mut on = this.checked[i];
                let len = this.row_end(i);
                look.name = if len.is_empty() {
                    e.title.clone()
                } else {
                    format!("{}, {len}", e.title)
                };
                if !e.unavailable
                    && winui::row_check(ui, clip, glyph, &mut on, &e.title, ("playlist-row", i))
                {
                    toggle = Some(i);
                }
                let ink = if e.unavailable {
                    winui::TEXT_DISABLED()
                } else {
                    look.ink
                };
                let len_w = winui::text_width(clip, &len);
                let name = crate::i18n::isolate(&e.title);
                let kind = if e.list {
                    crate::fileicons::Kind::Folder
                } else {
                    crate::fileicons::Kind::File(&file)
                };
                crate::fileicons::paint_at(ui, clip, kind, pos2(glyph.x + 18.0, row.top()), 16.0);
                winui::fit(
                    ui,
                    clip,
                    glyph.x + 18.0 + crate::fileicons::INDENT,
                    row.top() + 12.0,
                    &name,
                    ink,
                    row.right() - 10.0 - len_w - 10.0,
                    ("playlist-title", i),
                );
                winui::text_right(clip, row.right() - 6.0, row.top() + 12.0, &len, ink);
            },
        );
        self.rows = rows;
        if let Some(i) = ev.space.or(ev.double_clicked) {
            toggle = Some(i);
        }
        if let Some(i) = toggle
            && !self.entries[i].unavailable
        {
            self.by_hand.insert(i);
            self.checked[i] = !self.checked[i];
            if self.checked[i] {
                self.chosen += 1;
            } else {
                self.chosen -= 1;
            }
        }
    }

    /// Select all or none of them, by hand.
    pub(super) fn select_all(&mut self, all: bool) {
        self.chosen = 0;
        self.by_hand = (0..self.entries.len()).collect();
        for (c, e) in self.checked.iter_mut().zip(&self.entries) {
            *c = all && !e.unavailable;
            self.chosen += usize::from(*c);
        }
    }

    /// Select all, Select none; Stop listing, Load more or Choose videos...; how many are
    /// chosen.
    pub(super) fn buttons(&mut self, ui: &mut Ui, o: Pos2, n: usize) {
        let p = ui.painter().clone();
        // i18n: button in Download video for a channel: list its next videos
        let load_more = crate::i18n::mark("Load more");
        // i18n: button in Download video: go on listing a playlist from where it stopped
        let list_rest = crate::i18n::mark("List the rest");
        // i18n: button in Download video: stop listing a playlist's videos (those listed stay)
        let stop = crate::i18n::mark("Stop listing");
        // i18n: button in Download video for a channel whose playlists are listed: list its videos themselves instead, to tick them one by one
        let choose = crate::i18n::mark("Choose videos...");
        let third = if self.listing.is_some() {
            stop
        } else if self.channel.is_some() {
            choose
        } else if self.paged {
            load_more
        } else {
            list_rest
        };
        let chosen = crate::i18n::fmt(
            // i18n: in Download video for a playlist: how many videos are ticked, of how many
            crate::i18n::t("{n} of {total} chosen"),
            &[
                ("n", &crate::i18n::integer(self.chosen as u64)),
                ("total", &crate::i18n::integer(n as u64)),
            ],
        );
        // Each as wide as its label in this language (#172), side by side from the left, short
        // of how many are chosen.
        let row = crate::videodlg::roomy(
            &p,
            [("Select all", 90.0), ("Select none", 90.0), (third, 100.0)],
            150.0,
            478.0 - 8.0 - winui::text_width(&p, &chosen),
        );
        let [all_at, none_at, third_at] = winui::buttons_from_left(&p, 11.0, 8.0, &row, 150.0)[..]
        else {
            unreachable!("three buttons")
        };
        let all = winui::button(
            ui,
            r(o, all_at.0, 222.0, all_at.1, 21.0),
            // i18n: button in Download video for a playlist: tick every video
            "Select all",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        let none = winui::button(
            ui,
            r(o, none_at.0, 222.0, none_at.1, 21.0),
            // i18n: button in Download video for a playlist: untick every video
            "Select none",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        if all || none {
            self.select_all(all);
        }
        let offered = self.listing.is_some() || self.more || self.channel.is_some();
        if offered
            && winui::button(
                ui,
                r(o, third_at.0, 222.0, third_at.1, 21.0),
                third,
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked()
        {
            self.third_clicked();
        }
        // Never over the last button, however long its label.
        let last = if offered { third_at } else { none_at };
        let (rc, cut) = winui::text_right_within(
            &p,
            o.x + 489.0,
            o.y + 236.0,
            &chosen,
            winui::MUTED(),
            o.x + last.0 + last.1 + 8.0,
        );
        if cut {
            winui::full_on_hover(ui, rc, "playlist-chosen", &chosen);
        }
    }

    /// The third button, by what it says now.
    fn third_clicked(&mut self) {
        if let Some(l) = self.listing.take() {
            l.cancel();
            // Those listed stay, and the listing can go on from there.
            self.more = self.entries.len() < mdm_tools::playlist::MAX_ENTRIES
                && (self.paged || self.short());
        } else if self.channel.is_some() {
            self.choose_videos();
        } else {
            // On from the last one listed (a page stopped part-way goes on from there).
            let next = self.entries.last().map_or(1, |e| e.index + 1);
            self.list_from(next);
        }
    }
}
