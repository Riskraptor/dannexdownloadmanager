//! The Scheduler's Files in the queue tab: the queue's downloads in order, moved up, down
//! or out, and how many run at once.

use super::*;

impl Scheduler {
    pub(super) fn files_page(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        icons: &mut ShellIcons,
        items: &[Item],
    ) {
        let p = ui.painter().clone();
        // i18n: Scheduler: how many of the queue's downloads run together; {files} is a number box (with up/down arrows), drawn where it stands in the translation
        let sentence = crate::i18n::t("Run {files} downloads at once");
        // The box right after the words before it (none: at the line's start).
        let lead_w = match winui::sentence_pieces(sentence, &["files"])
            .first()
            .and_then(|l| l.first())
        {
            Some(winui::Piece::Text(s)) if !s.is_empty() => winui::text_width(&p, s).ceil() + 6.0,
            _ => 0.0,
        };
        let boxes = winui::sentence(
            ui,
            &p,
            sentence,
            &[winui::SentenceLine {
                lead: winui::Lead::Left(o.x + 242.0),
                lead_baseline: o.y + 66.0,
                boxes: o + vec2(242.0 + lead_w, 53.0),
                gap: 6.0,
                baseline: o.y + 66.0,
            }],
            &[("files", vec2(39.0, 23.0))],
            |p, x, baseline, s| {
                text(p, x, baseline, s, LIGHT_TEXT());
            },
        );
        let f = &mut self.forms[self.selected];
        // A spin box: the number and its arrows, one control.
        winui::spin_box(
            ui,
            boxes[0],
            &mut f.files_at_once,
            1,
            99,
            true,
            "files-at-once",
        );

        // The queue's files: File Name, Size, Status, Time left.
        let list = r(o, 229.0, 82.0, 396.0, 294.0 + DY);
        crate::options::list_frame(&p, list);
        fill(
            &p,
            o.x + 230.0,
            o.y + 83.0,
            o.x + 624.0,
            o.y + 106.0,
            winui::LIST_HEADER(),
        );
        let cols = [
            (crate::i18n::mark("File Name"), 230.0, 421.0),
            // i18n: column title: the file's size
            (crate::i18n::mark("Size"), 421.0, 488.0),
            // i18n: column title: the download's state
            (crate::i18n::mark("Status"), 488.0, 540.0),
            (crate::i18n::mark("Time left"), 540.0, 607.0),
        ];
        let grid = winui::GRID();
        for (title, x0, x1) in cols {
            let title = crate::i18n::t(title);
            text(&p, o.x + x0 + 6.0, o.y + 99.0, title, LIGHT_TEXT());
            fill(
                &p,
                o.x + x1,
                o.y + 83.0,
                o.x + x1,
                o.y + 106.0,
                winui::HEADER_LINE(),
            );
        }
        // The rows: the shared row list under the header (its frame on the list's).
        let body = Rect::from_min_max(o + vec2(230.0, 108.0), o + vec2(624.0, 375.0 + DY));
        let ids = self.queues[self.selected].items.clone();
        // Looked up once a frame (a long queue in a long list was slow to draw).
        let by_id: std::collections::HashMap<u64, &Item> =
            items.iter().map(|i| (i.id, i)).collect();
        let rows: Vec<&Item> = ids.iter().filter_map(|id| by_id.get(id).copied()).collect();
        // Named for screen readers (#102), as its tab reads.
        self.files_rows.name = crate::i18n::t("Files in the queue");
        let ev = winui::row_list(
            ui,
            "sched-files",
            winui::rect(body.expand(1.0)),
            rows.len(),
            17.0,
            &mut self.files_rows,
            |ui, clip, k, row, look| {
                let item = rows[k];
                let top = row.top();
                fill(clip, row.left(), top + 16.0, row.right(), top + 16.0, grid);
                look.name = [
                    item.file_name.clone(),
                    item.size.map(model::size).unwrap_or_default(),
                    item.status_text(),
                ]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(", ");
                let cells = [
                    // Its own direction (an Arabic name right to left in any window).
                    crate::i18n::isolate(&item.file_name),
                    item.size.map(model::size).unwrap_or_default(),
                    item.status_text(),
                    item.time_left(),
                ];
                for (c, ((_, x0, x1), cell)) in cols.iter().zip(&cells).enumerate() {
                    fill(clip, o.x + x1, top, o.x + x1, top + 16.0, grid);
                    let cell_clip = clip.with_clip_rect(
                        winui::rect(Rect::from_min_max(
                            pos2(o.x + x0, top),
                            pos2(o.x + x1 - 1.0, top + 16.0),
                        ))
                        .intersect(clip.clip_rect()),
                    );
                    // The name column: the file's type icon, then its name.
                    let mut tx = o.x + x0 + 6.0;
                    if c == 0 {
                        crate::fileicons::paint_at(
                            ui,
                            &cell_clip,
                            crate::fileicons::Kind::File(&item.file_name),
                            pos2(o.x + x0 + 4.0, top),
                            16.0,
                        );
                        tx = o.x + x0 + 4.0 + crate::fileicons::INDENT;
                    }
                    winui::fit(
                        ui,
                        &cell_clip,
                        tx,
                        top + 12.0,
                        cell,
                        look.ink,
                        o.x + x1 - 3.0,
                        ("sched-cell", k, *x0 as i32),
                    );
                }
            },
        );
        // Delete on a file: Remove from the queue.
        let delete_key = ev.delete.is_some();
        if ev.focused {
            self.files_rows
                .type_to(ui, "sched-files", rows.len(), |i| rows[i].file_name.clone());
        }

        // Move down, move up, remove from the queue.
        let sel = self.files_rows.selected;
        let n = rows.len();
        let buttons = [
            // i18n: tooltip of an icon button in the Scheduler's list of files
            (
                "arrow_down",
                233.0,
                sel.is_some_and(|s| s + 1 < n),
                crate::i18n::mark("Move down"),
            ),
            // i18n: tooltip of an icon button in the Scheduler's list of files
            (
                "arrow_up",
                263.0,
                sel.is_some_and(|s| s > 0),
                crate::i18n::mark("Move up"),
            ),
            // i18n: tooltip of an icon button in the Scheduler's list of files
            (
                "cross",
                290.0,
                sel.is_some(),
                crate::i18n::mark("Remove from the queue"),
            ),
        ];
        for (icon, x, enabled, tip) in buttons {
            let rc = r(o, x, 387.0 + DY, 19.0, 21.0);
            let clicked = winui::icon_button_light(ui, rc, icon, enabled, tip).clicked()
                || (icon == "cross" && delete_key);
            // English, as the icon and its wash take it.
            let img = winui::rect(rc).min + vec2(2.0, 2.0);
            // The theme's icon set may draw them (move up, move down, remove).
            let need = match icon {
                "arrow_up" => "misc-up",
                "arrow_down" => "misc-down",
                _ => "misc-remove",
            };
            icons.paint(ui, IconKey::Themed(need, icon), img);
            if !enabled {
                // Disabled: wash the icon out.
                fill(&p, img.x, img.y, img.x + 15.0, img.y + 15.0, {
                    // The dialog's colour over the icon: greyed.
                    let b = LIGHT_BG();
                    Color32::from_rgba_unmultiplied(b.r(), b.g(), b.b(), 170)
                });
            }
            if !(clicked && enabled) {
                continue;
            }
            let (Some(s), q) = (sel, &mut self.queues[self.selected]) else {
                continue;
            };
            // Positions in `rows` map to the queue's ids in order (missing items are skipped).
            let id = rows[s].id;
            let Some(pos) = q.items.iter().position(|x| *x == id) else {
                continue;
            };
            match icon {
                "arrow_down" => {
                    let next = rows[s + 1].id;
                    let npos = q.items.iter().position(|x| *x == next).unwrap_or(pos);
                    q.items.swap(pos, npos);
                    self.files_rows.selected = Some(s + 1);
                }
                "arrow_up" => {
                    let prev = rows[s - 1].id;
                    let ppos = q.items.iter().position(|x| *x == prev).unwrap_or(pos);
                    q.items.swap(pos, ppos);
                    self.files_rows.selected = Some(s - 1);
                }
                _ => {
                    q.items.remove(pos);
                    self.files_rows.selected = None;
                }
            }
        }
    }
}
