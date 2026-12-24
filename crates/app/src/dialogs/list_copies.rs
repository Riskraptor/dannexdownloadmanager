//! "Earlier copy of the list" (Tasks → Import → Earlier copy of the list...): the copies DDM keeps
//! of the download list (`store::copies`), by when each was saved and how many downloads it has.
//! Bring back adds the downloads of one that aren't in the list now; nothing in the list changes.

use super::*;
use crate::store::Earlier;

pub const LIST_COPIES: &str = "list-copies";
const WIDTH: f32 = 420.0;
const ROW_H: f32 = 19.0;
const ROWS: usize = 9;
const LIST_H: f32 = ROWS as f32 * ROW_H + 5.0;

pub struct ListCopies {
    /// None: being looked for.
    copies: Option<Vec<Earlier>>,
    rows: winui::RowList,
    /// The tick: a copy a day is kept.
    pub keep: bool,
    /// The chosen copy's downloads are being read.
    pub reading: bool,
}

/// What its buttons ask for.
pub enum CopyAsk {
    BringBack(PathBuf),
    Delete(PathBuf),
    /// The tick changed.
    Keep(bool),
}

/// When a copy was saved, as the list's columns show a time.
fn when(c: &Earlier) -> String {
    let t: chrono::DateTime<chrono::Local> = c.when.into();
    crate::i18n::ltr(&crate::regional::short_date_time(t.naive_local()))
}

fn holds(c: &Earlier) -> String {
    crate::i18n::tn(c.downloads as u64, "{n} download", "{n} downloads")
}

impl ListCopies {
    pub fn new(keep: bool) -> Self {
        ListCopies {
            copies: None,
            rows: winui::RowList::default(),
            keep,
            reading: false,
        }
    }

    /// The copies there are, the newest first.
    pub fn found(&mut self, copies: Vec<Earlier>) {
        self.rows.selected = (!copies.is_empty()).then_some(0);
        self.copies = Some(copies);
    }

    /// A copy was deleted: no more in the list.
    fn forget(&mut self, file: &Path) {
        if let Some(all) = &mut self.copies {
            all.retain(|c| c.file != file);
            let last = all.len().checked_sub(1);
            self.rows.selected = self.rows.selected.zip(last).map(|(s, l)| s.min(l));
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<CopyAsk> {
        let extra = grow_extra(ctx, LIST_COPIES);
        let top = 31.0 + extra;
        let tick_y = top + LIST_H + 9.0;
        let foot = tick_y + 13.0 + 14.0;
        let out = window(
            ctx,
            LIST_COPIES,
            // i18n: window title (Tasks → Import → Earlier copy of the list...): brings downloads back from a copy of the download list DDM kept
            "Earlier copy of the list",
            [WIDTH, foot + 21.0 + 11.0],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                // i18n: Earlier copy of the list: the line above the copies, each with its date and how many downloads it has
                let intro = crate::i18n::t(
                    "Choose a copy: its downloads that aren't in the list now are added to it. Nothing in the list is changed or removed.",
                );
                let lines = winui::paragraph(
                    &p,
                    o.x + 11.0,
                    o.y + 21.0,
                    intro,
                    winui::LIGHT_TEXT(),
                    o.x + WIDTH - 11.0,
                    13.0,
                );
                grow_to(ui.ctx(), LIST_COPIES, lines, 1);
                let list = winui::r(o, 11.0, top, WIDTH - 22.0, LIST_H);
                // i18n: Earlier copy of the list: what a screen reader calls the list of copies
                self.rows.name = crate::i18n::t("Copies of the list");
                let copies: &[Earlier] = self.copies.as_deref().unwrap_or_default();
                let ev = winui::row_list(
                    ui,
                    LIST_COPIES,
                    list,
                    copies.len(),
                    ROW_H,
                    &mut self.rows,
                    |_, clip, i, row, look| {
                        let c = &copies[i];
                        let (at, n) = (when(c), holds(c));
                        winui::text(clip, row.left() + 7.0, row.top() + 13.0, &at, look.ink);
                        winui::text(clip, row.left() + 190.0, row.top() + 13.0, &n, look.ink);
                        look.name = format!("{at}, {n}");
                    },
                );
                match &self.copies {
                    None => {
                        if crate::loading::shown(ui, egui::Id::unique(LIST_COPIES), true).is_some()
                        {
                            crate::loading::spinner(ui, winui::rect(list).center(), 9.0);
                        }
                    }
                    Some(c) if c.is_empty() => {
                        winui::paragraph(
                            &p,
                            o.x + 21.0,
                            o.y + top + 18.0,
                            // i18n: Earlier copy of the list: no copy has been kept yet
                            crate::i18n::t("No copy yet: DDM keeps one each day from now on."),
                            winui::LIGHT_DISABLED(),
                            o.x + WIDTH - 21.0,
                            13.0,
                        );
                    }
                    Some(_) => {}
                }
                let chosen = self.rows.selected.and_then(|i| copies.get(i)).cloned();
                let mut keep = self.keep;
                winui::checkbox_light_until(
                    ui,
                    o + vec2(11.0, tick_y),
                    &mut keep,
                    // i18n: Earlier copy of the list: check box: DDM keeps a copy of the download list each day (those of the last week, then one a week for a month)
                    "Keep a copy of the list every day",
                    true,
                    Some(o.x + WIDTH - 11.0),
                );
                let on = |yes: bool, kind| if yes { kind } else { ButtonKind::Disabled };
                let ready = chosen.is_some() && !self.reading;
                let dated = chosen.as_ref().is_some_and(|c| c.dated) && !self.reading;
                let buttons = winui::buttons_light_right(
                    ui,
                    o,
                    WIDTH - 11.0,
                    foot,
                    &[
                        // i18n: button: puts the downloads of the chosen copy of the list back in the download list
                        (
                            crate::i18n::mark("Bring back"),
                            on(ready, ButtonKind::Default),
                        ),
                        // i18n: button: deletes the chosen copy of the download list
                        (
                            crate::i18n::mark("Delete copy"),
                            on(dated, ButtonKind::Normal),
                        ),
                        ("Close", ButtonKind::Normal),
                    ],
                );
                if keep != self.keep {
                    self.keep = keep;
                    return Outcome::Done(CopyAsk::Keep(keep));
                }
                let enter = winui::enter_pressed(ui) || ev.double_clicked.is_some();
                if let Some(c) = &chosen {
                    if ready && (buttons[0].clicked() || enter) {
                        return Outcome::Done(CopyAsk::BringBack(c.file.clone()));
                    }
                    if dated && (buttons[1].clicked() || ev.delete.is_some()) {
                        return Outcome::Done(CopyAsk::Delete(c.file.clone()));
                    }
                }
                if buttons[2].clicked() || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        );
        if let Outcome::Done(CopyAsk::Delete(file)) = &out {
            self.forget(file);
        }
        out
    }
}
