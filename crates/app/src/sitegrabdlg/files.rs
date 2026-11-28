//! The files found: the filter, the type and size boxes, the sorted list with its ticks, and the
//! queue they go to.

use super::*;

impl SiteGrabDlg {
    // ---- the files found --------------------------------------------------------------------

    /// The rows the filter and the type show, in the order chosen (indexes into the files).
    pub(super) fn shown(&mut self) -> Vec<usize> {
        if let Some(o) = &self.order {
            return o.clone();
        }
        let f = self.filter.trim().to_lowercase();
        let kind = self.kind;
        // The sizes typed (KB); a file of no known size is shown whatever they say.
        let kb = |s: &str| s.trim().parse::<u64>().ok().map(|k| k.saturating_mul(1024));
        let (larger, smaller) = (kb(&self.larger), kb(&self.smaller));
        let found = &self.project.found;
        let mut rows: Vec<usize> = found
            .iter()
            .enumerate()
            .filter(|(_, x)| {
                (f.is_empty()
                    || x.name.to_lowercase().contains(&f)
                    || x.url.to_lowercase().contains(&f))
                    && (kind == 0 || kind_of(&x.name) == kind)
                    && x.size.is_none_or(|s| {
                        larger.is_none_or(|l| s > l) && smaller.is_none_or(|m| s < m)
                    })
            })
            .map(|(i, _)| i)
            .collect();
        if let Some((col, asc)) = self.sort {
            match col {
                Col::Name => rows.sort_by_cached_key(|&i| found[i].name.to_lowercase()),
                Col::Address => rows.sort_by_cached_key(|&i| found[i].url.to_lowercase()),
                Col::Type => rows.sort_by_cached_key(|&i| {
                    (
                        mdm_sitegrab::filter::extension(&found[i].name).unwrap_or_default(),
                        found[i].name.to_lowercase(),
                    )
                }),
                Col::Size => rows.sort_by_key(|&i| found[i].size),
            }
            if !asc {
                rows.reverse();
            }
        }
        self.order = Some(rows.clone());
        rows
    }

    pub(super) fn files_page(&mut self, ui: &mut Ui, o: Pos2, queues: &[String]) {
        let p = ui.painter().clone();
        // i18n: Site grabber: label of the box that filters the files found by name or address
        let filter_label = crate::i18n::t("Filter:");
        // i18n: Site grabber: label of the box that shows only the files found bigger than this many kilobytes
        let larger_label = crate::i18n::t("Larger than (KB):");
        // i18n: Site grabber: label of the box that shows only the files found smaller than this many kilobytes
        let smaller_label = crate::i18n::t("Smaller than (KB):");
        let fx = winui::label_column(&p, 14.0, &[filter_label, larger_label], 60.0);
        winui::text_right(&p, o.x + fx - 7.0, o.y + 80.0, filter_label, LIGHT_TEXT());
        // The sizes shown: more than one, less than the other (KB).
        winui::text_right(&p, o.x + fx - 7.0, o.y + 108.0, larger_label, LIGHT_TEXT());
        let (larger, smaller) = (self.larger.clone(), self.smaller.clone());
        winui::edit_light(
            ui,
            r(o, fx, 94.0, 70.0, 23.0),
            &mut self.larger,
            true,
            false,
        );
        let sx = fx + 70.0 + 14.0;
        winui::text(&p, o.x + sx, o.y + 108.0, smaller_label, LIGHT_TEXT());
        let sbox = sx + winui::text_width(&p, smaller_label) + 6.0;
        winui::edit_light(
            ui,
            r(o, sbox, 94.0, 70.0, 23.0),
            &mut self.smaller,
            true,
            false,
        );
        if self.larger != larger || self.smaller != smaller {
            self.rows = Default::default();
            self.order = None;
        }
        let before = self.filter.clone();
        winui::edit_light(
            ui,
            r(o, fx, 66.0, 150.0, 23.0),
            &mut self.filter,
            true,
            false,
        );
        if self.filter != before {
            self.rows = Default::default();
            self.order = None;
        }
        // The type shown: every type, one group, or the others.
        // i18n: Site grabber: label of the drop-down that shows the files found of one type only
        let type_label = crate::i18n::t("Type:");
        let tx = fx + 150.0 + 14.0;
        winui::text(&p, o.x + tx, o.y + 80.0, type_label, LIGHT_TEXT());
        let cx = tx + winui::text_width(&p, type_label) + 6.0;
        let mut kinds: Vec<&str> = vec![
            // i18n: Site grabber: the Type drop-down's choice that shows every file found
            crate::i18n::t("All types"),
        ];
        kinds.extend(KINDS.iter().map(|g| crate::i18n::t(group_name(*g))));
        // i18n: Site grabber: the Type drop-down's choice for the files of no type listed
        kinds.push(crate::i18n::t("Other files"));
        if let Some(k) = winui::combo_light(
            ui,
            r(o, cx, 66.0, 150.0, 23.0),
            &kinds,
            self.kind,
            true,
            "sitegrab-kind",
        ) {
            self.kind = k;
            self.rows = Default::default();
            self.order = None;
        }
        let shown = self.shown();
        let ticked = self.checked.iter().filter(|c| **c).count();
        let count = crate::i18n::fmt(
            // i18n: Site grabber: how many files are ticked, of how many found
            crate::i18n::t("{n} of {total} chosen"),
            &[
                ("n", &crate::i18n::integer(ticked as u64)),
                (
                    "total",
                    &crate::i18n::integer(self.project.found.len() as u64),
                ),
            ],
        );
        let (rc, cut) = winui::text_right_within(
            &p,
            o.x + RIGHT,
            o.y + 108.0,
            &count,
            LIGHT_TEXT(),
            o.x + sbox + 78.0,
        );
        if cut {
            winui::full_on_hover(ui, rc, "sitegrab-chosen", &count);
        }

        self.list(
            ui,
            Rect::from_min_size(o + vec2(14.0, 126.0), vec2(W - 28.0, 234.0)),
            &shown,
        );

        let [all_at, none_at] = winui::buttons_from_left(
            &p,
            14.0,
            8.0,
            &[("Select all", 90.0), ("Select none", 90.0)],
            150.0,
        )[..] else {
            unreachable!("two buttons")
        };
        let all = winui::button_light(
            ui,
            r(o, all_at.0, 368.0, all_at.1, 21.0),
            // i18n: Site grabber button: tick every file the filter shows
            "Select all",
            ButtonKind::Normal,
            false,
        )
        .clicked();
        let none = winui::button_light(
            ui,
            r(o, none_at.0, 368.0, none_at.1, 21.0),
            // i18n: Site grabber button: untick every file the filter shows
            "Select none",
            ButtonKind::Normal,
            false,
        )
        .clicked();
        if all || none {
            for &i in &shown {
                self.checked[i] = all;
            }
        }
        // The queue they join, and whether it starts.
        // i18n: Site grabber: label of the queue the files are added to
        let queue_label = crate::i18n::t("Add to queue:");
        let cx = RIGHT - 190.0;
        winui::text_right_within(
            &p,
            o.x + cx - 7.0,
            o.y + 384.0,
            queue_label,
            LIGHT_TEXT(),
            o.x + none_at.0 + none_at.1 + 8.0,
        );
        let names: Vec<&str> = queues.iter().map(String::as_str).collect();
        let q = self.project.queue.min(names.len().saturating_sub(1));
        if !names.is_empty()
            && let Some(i) = winui::combo_light(
                ui,
                r(o, cx, 368.0, 190.0, 23.0),
                &names,
                q,
                true,
                "sitegrab-queue",
            )
        {
            self.project.queue = i;
        }
        winui::checkbox_light(
            ui,
            o + vec2(cx, 400.0),
            &mut self.project.start_now,
            // i18n: Site grabber: check box: start the queue once the files are added
            "Start the queue now",
            true,
        );
    }

    fn list(&mut self, ui: &mut Ui, list: Rect, shown: &[usize]) {
        let p = ui.painter().clone();
        winui::solid(&p, winui::rect(list), winui::FIELD_EDGE());
        let inner = list.shrink(1.0);
        p.rect_filled(winui::rect(inner), 0.0, winui::FIELD());
        let head = Rect::from_min_size(inner.min, vec2(inner.width(), 20.0));
        p.rect_filled(winui::rect(head), 0.0, LIST_HEAD());
        winui::fill_l(
            &p,
            head.left(),
            head.bottom() - 1.0,
            head.right() - 1.0,
            head.bottom() - 1.0,
            LIST_LINE(),
        );
        let size_right = head.right() - 12.0;
        let type_x = head.right() - 120.0;
        let addr_x = head.left() + 200.0;
        // The columns' titles: a click sorts by it, a second the other way.
        let titles = [
            // i18n: column title: file name
            (
                Col::Name,
                crate::i18n::t("Name"),
                head.left() + 25.0,
                addr_x,
            ),
            // i18n: column title: Site grabber: the web address a file was found at
            (Col::Address, crate::i18n::t("Address"), addr_x, type_x),
            // i18n: column title: Site grabber: a file's type (its extension: JPG, PDF…)
            (Col::Type, crate::i18n::t("Type"), type_x, size_right - 60.0),
            // i18n: column title: file size
            (
                Col::Size,
                crate::i18n::t("Size"),
                size_right - 60.0,
                head.right(),
            ),
        ];
        for (col, title, x0, x1) in titles {
            let arrow = match self.sort {
                Some((c, true)) if c == col => " \u{25b4}",
                Some((c, false)) if c == col => " \u{25be}",
                _ => "",
            };
            let shown_title = format!("{title}{arrow}");
            if col == Col::Size {
                winui::text_right(
                    &p,
                    size_right,
                    head.top() + 14.0,
                    &shown_title,
                    winui::TEXT(),
                );
            } else {
                winui::fit(
                    ui,
                    &p,
                    x0,
                    head.top() + 14.0,
                    &shown_title,
                    winui::TEXT(),
                    x1 - 6.0,
                    ("sitegrab-col", col as u8),
                );
            }
            let hit = Rect::from_min_max(pos2(x0 - 4.0, head.top()), pos2(x1 - 2.0, head.bottom()));
            let resp = ui
                .interact(
                    winui::rect(hit),
                    ui.scope_id().with(("sitegrab-sort", col as u8)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            winui::expose(&resp, egui::Role::ColumnHeader, title, true, None);
            if resp.clicked() {
                self.sort = match self.sort {
                    Some((c, asc)) if c == col => Some((col, !asc)),
                    _ => Some((col, true)),
                };
                self.order = None;
            }
        }
        let body = Rect::from_min_max(pos2(inner.left(), head.bottom()), inner.max);
        if shown.is_empty() {
            let note = if self.project.found.is_empty() {
                // i18n: Site grabber: the list of files found, when it found none
                crate::i18n::t(
                    "No files were found. Go back to explore further or collect other types.",
                )
            } else {
                // i18n: Site grabber: the list of files found, when the filter hides them all
                crate::i18n::t("No file matches the filter.")
            };
            let w = winui::text_width(&p, note).min(body.width() - 20.0);
            winui::fit(
                ui,
                &p,
                body.center().x - w / 2.0,
                body.center().y + 4.0,
                note,
                winui::MUTED(),
                body.right() - 10.0,
                "sitegrab-empty",
            );
            return;
        }
        // i18n: what a screen reader calls Site grabber's list of files found
        self.rows.name = crate::i18n::t("Files");
        let (found, checked, known) = (&self.project.found, &self.checked, &self.known);
        let mut toggle = None;
        let ev = winui::row_list(
            ui,
            "sitegrab-files",
            winui::rect(body.expand(1.0)),
            shown.len(),
            ROW,
            &mut self.rows,
            |ui, clip, k, row, look| {
                let i = shown[k];
                let f = &found[i];
                let top = row.top();
                let glyph = pos2(row.left() + 6.0, top + 2.0);
                let mut on = checked[i];
                if winui::row_check(ui, clip, glyph, &mut on, &f.name, ("sitegrab-row", i)) {
                    toggle = Some(i);
                }
                let ink = if known.get(i).copied().unwrap_or(false) {
                    winui::MUTED()
                } else {
                    look.ink
                };
                crate::fileicons::paint_at(
                    ui,
                    clip,
                    crate::fileicons::Kind::File(&f.name),
                    pos2(glyph.x + 19.0, top + 1.0),
                    16.0,
                );
                let left = glyph.x + 19.0 + crate::fileicons::INDENT;
                let name = crate::i18n::isolate(&f.name);
                winui::fit(
                    ui,
                    clip,
                    left,
                    top + 13.0,
                    &name,
                    ink,
                    addr_x - 8.0,
                    ("sitegrab-name", i),
                );
                // The address without its scheme, cut in the middle (its end tells files of one
                // name apart: many pages are index.html).
                let address = f
                    .url
                    .split_once("://")
                    .map_or(f.url.as_str(), |(_, rest)| rest);
                winui::fit_middle(
                    ui,
                    clip,
                    addr_x,
                    top + 13.0,
                    &crate::i18n::ltr(address),
                    winui::MUTED(),
                    type_x - 8.0,
                    ("sitegrab-address", i),
                );
                let kind = mdm_sitegrab::filter::extension(&f.name)
                    .map(|e| e.to_uppercase())
                    .unwrap_or_default();
                text(clip, type_x, top + 13.0, &kind, ink);
                let size = f.size.map(crate::model::size).unwrap_or_default();
                winui::text_right(clip, size_right, top + 13.0, &size, ink);
                look.name = if size.is_empty() {
                    f.name.clone()
                } else {
                    crate::regional::list(&[&f.name, &size])
                };
            },
        );
        if let Some(k) = ev.space.or(ev.double_clicked) {
            toggle = shown.get(k).copied();
        }
        if let Some(i) = toggle {
            self.checked[i] = !self.checked[i];
        }
    }
}
