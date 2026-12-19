//! Downloads complete: the one window for the downloads that finished while DDM's windows waited
//! (crate::desk::hold), or behind the box being read. Each row says what came, where it is, how
//! long it took and how fast; a row opens as the box's buttons do, and "Later" puts them all off.

use super::*;

use egui::{Rect, pos2};

use crate::chrome::{MenuEntry, MenuKind, PopupResult};
use crate::desk::finish::{Spent, Told};
use crate::desk::hold::Busy;

/// The window at first, and the least it is given.
const SIZE: [f32; 2] = [620.0, 366.0];
const MIN: [f32; 2] = [500.0, 226.0];
/// A row: the name and the size, then the folder and the time it took.
const ROW: f32 = 35.0;

/// What its buttons ask of DDM (the rest it does itself).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManyAct {
    Close,
    /// Told again in this many minutes; None: when DDM starts again.
    Later(Option<i64>),
    /// Try the failed download again (its row leaves the window).
    Again(u64),
}

/// "Later"'s choices: in minutes, 0 for DDM's next start.
fn laters() -> Vec<MenuEntry<i64>> {
    vec![
        // i18n: menu of the button Later in Downloads complete: tell of these downloads again after this long
        MenuEntry::Item(crate::i18n::mark("In 30 minutes"), 30, true, false),
        // i18n: menu of the button Later in Downloads complete: tell of these downloads again after this long
        MenuEntry::Item(crate::i18n::mark("In 1 hour"), 60, true, false),
        // i18n: menu of the button Later in Downloads complete: tell of these downloads again after this long
        MenuEntry::Item(crate::i18n::mark("In 8 hours"), 480, true, false),
        MenuEntry::Sep,
        // i18n: menu of the button Later in Downloads complete: tell of these downloads again the next time DDM starts
        MenuEntry::Item(crate::i18n::mark("When DDM starts again"), 0, true, false),
    ]
}

pub struct CompleteMany {
    pub rows: Vec<Told>,
    /// What the windows waited for while these finished, when they did.
    during: Option<Busy>,
    list: winui::RowList,
    pub dont_show: bool,
    /// "Later"'s menu, at this point of the screen.
    menu: Option<Pos2>,
    /// The file being looked for and handed to its program, off the window's thread (#743).
    opening: Option<(PathBuf, crate::launch::Asked<PathBuf, bool>)>,
}

impl CompleteMany {
    pub fn new(rows: Vec<Told>, during: Option<Busy>) -> Self {
        let mut list = winui::RowList::default();
        list.selected = Some(0);
        CompleteMany {
            rows,
            during,
            list,
            dont_show: false,
            menu: None,
            opening: None,
        }
    }

    /// One more finished while the window is open: at the end, so no row moves under the
    /// pointer.
    pub fn add(&mut self, told: Told) {
        self.rows.retain(|t| t.id != told.id);
        self.rows.push(told);
        self.keep_selection();
    }

    /// Download `id` is gone, or runs again.
    pub fn forget(&mut self, id: u64) {
        self.rows.retain(|t| t.id != id);
        self.keep_selection();
    }

    fn keep_selection(&mut self) {
        let last = self.rows.len().checked_sub(1);
        self.list.selected = self.list.selected.or(Some(0)).min(last);
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<ManyAct> {
        let mut act = None;
        let out = sized_notice(
            ctx,
            "complete-many",
            // i18n: window title: several downloads have finished (the window lists them)
            "Downloads complete",
            SIZE,
            MIN,
            winui::BG(),
            |ui, o, size| self.body(ui, o, size, &mut act),
        );
        match out {
            Outcome::Open => act,
            _ => Some(act.unwrap_or(ManyAct::Close)),
        }
    }

    fn body(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        size: egui::Vec2,
        act: &mut Option<ManyAct>,
    ) -> Outcome<()> {
        let p = ui.painter().clone();
        let (w, h) = (size.x, size.y);
        crate::fileicons::paint_at(
            ui,
            &p,
            crate::fileicons::Kind::FolderOpen,
            o + vec2(10.0, 10.0),
            32.0,
        );
        winui::fit(
            ui,
            &p,
            o.x + 51.0,
            o.y + 23.0,
            &head(&self.rows, self.during),
            winui::TEXT(),
            o.x + w - 11.0,
            "many-head",
        );
        let came: u64 = self
            .rows
            .iter()
            .filter(|t| t.failed.is_none())
            .map(|t| t.size)
            .sum();
        let total = crate::i18n::fmt(
            // i18n: Downloads complete: how much came in all of them together; {size} like "1.20 GB"
            crate::i18n::t("{size} in all"),
            &[("size", &dialog_size(came))],
        );
        winui::text(&p, o.x + 51.0, o.y + 37.0, &total, winui::MUTED());

        // The rows.
        self.list.name = crate::i18n::t("Downloads complete");
        let rows = &self.rows;
        let rc = r(o, 11.0, 50.0, w - 22.0, h - 50.0 - 66.0);
        let ev = winui::row_list(
            ui,
            "complete-many",
            rc,
            rows.len(),
            ROW,
            &mut self.list,
            |ui, clip, i, row, look| paint_row(ui, clip, &rows[i], i, row, look),
        );
        if ev.focused {
            self.list
                .type_to(ui, "complete-many", rows.len(), |i| name_of(&rows[i]));
        }
        let picked = self.list.selected.and_then(|i| self.rows.get(i)).cloned();
        let failed = picked.as_ref().is_some_and(|t| t.failed.is_some());

        // Open (Try again on a row that failed), Open folder, Later, Close.
        // i18n: button: downloads again what failed
        let first = if failed {
            crate::i18n::mark("Try again")
        } else {
            crate::i18n::mark("Open")
        };
        // i18n: button in Downloads complete, opening a menu of times: tell of these finished downloads later, not now
        let later = crate::i18n::mark("Later");
        let [open_at, folder_at, later_at, close_at] = winui::button_row_from_left(
            &p,
            &[
                (first, 12.0, 90.0),
                ("Open folder", 115.0, 90.0),
                (later, w - 11.0 - 90.0 - 13.0 - 90.0, 90.0),
                ("Close", w - 11.0 - 90.0, 90.0),
            ],
            13.0,
            w - 11.0,
            200.0,
        )[..] else {
            unreachable!("four buttons")
        };
        let top = h - 54.0;
        let button = |ui: &mut Ui, (x, bw): (f32, f32), label: &str, kind| {
            winui::button(ui, r(o, x, top, bw, 21.0), label, kind, false, Some(0))
        };
        let some = if picked.is_some() {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        let open = button(
            ui,
            open_at,
            first,
            if picked.is_some() {
                ButtonKind::Default
            } else {
                ButtonKind::Disabled
            },
        );
        let folder = button(ui, folder_at, "Open folder", some);
        let later_btn = button(ui, later_at, later, ButtonKind::Normal);
        let close = button(ui, close_at, "Close", ButtonKind::Normal);
        winui::checkbox_until(
            ui,
            o + vec2(12.0, h - 24.0),
            &mut self.dont_show,
            "Don't show this again",
            true,
            None,
        );

        if later_btn.clicked() {
            self.menu = Some(later_btn.rect.left_bottom() + vec2(0.0, 2.0));
        }
        if let Some(at) = self.menu {
            let ctx = ui.ctx().clone();
            match crate::chrome::popup(
                &ctx,
                MenuKind::Context,
                "complete-many-later",
                at,
                &laters(),
                &|_| None,
            ) {
                PopupResult::Open | PopupResult::Neighbor(_) => {}
                PopupResult::Chosen(m) => {
                    self.menu = None;
                    *act = Some(ManyAct::Later((m > 0).then_some(m)));
                    return Outcome::Done(());
                }
                PopupResult::Dismissed => self.menu = None,
            }
        }

        // A file that opened: the window stays (there are the others); one that can't says why.
        if let Some((path, asked)) = &self.opening
            && asked.answer(path).is_some()
        {
            self.opening = None;
        }
        let enter = self.menu.is_none() && winui::enter_pressed(ui);
        let wants = open.clicked() || enter || ev.double_clicked.is_some();
        if let Some(t) = picked.filter(|_| wants) {
            if t.failed.is_some() {
                *act = Some(ManyAct::Again(t.id));
                return Outcome::Open;
            }
            if self.opening.is_none() {
                let asked = crate::launch::Asked::default();
                let _ = asked.get(
                    &t.path,
                    std::time::Duration::MAX,
                    std::time::Duration::ZERO,
                    Some(ui.ctx()),
                    |p| open_file_now(p),
                );
                self.opening = Some((t.path, asked));
            }
        } else if folder.clicked()
            && let Some(t) = self.list.selected.and_then(|i| self.rows.get(i))
        {
            // A failed one's folder all the same: what came of it may be there.
            show_in_folder(&t.path);
        }
        let escape = self.menu.is_none() && winui::escape_pressed(ui);
        if close.clicked() || escape {
            return Outcome::Done(());
        }
        Outcome::Open
    }
}

fn name_of(t: &Told) -> String {
    t.path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| t.url.clone())
}

/// The window's first line: how many finished and what DDM's windows waited for meanwhile.
fn head(rows: &[Told], during: Option<Busy>) -> String {
    let failed = rows.iter().filter(|t| t.failed.is_some()).count() as u64;
    let done = rows.len() as u64 - failed;
    let first = match during {
        Some(Busy::FullScreen) => crate::i18n::tn(
            done,
            // i18n: Downloads complete, first line: these finished while a film, a game or another program filled the screen, so nothing was shown then
            "{n} download finished while a program was full screen",
            "{n} downloads finished while a program was full screen",
        ),
        Some(Busy::Presentation) => crate::i18n::tn(
            done,
            // i18n: Downloads complete, first line: these finished while the person gave a presentation, so nothing was shown then
            "{n} download finished during your presentation",
            "{n} downloads finished during your presentation",
        ),
        Some(Busy::Away) => crate::i18n::tn(
            done,
            // i18n: Downloads complete, first line: these finished while the computer was locked
            "{n} download finished while the computer was locked",
            "{n} downloads finished while the computer was locked",
        ),
        None => crate::i18n::tn(
            done,
            // i18n: Downloads complete, first line: how many finished
            "{n} download finished",
            "{n} downloads finished",
        ),
    };
    if failed == 0 {
        return first;
    }
    let second = crate::i18n::tn(
        failed,
        // i18n: Downloads complete, added to the first line: how many could not be downloaded
        "{n} failed",
        "{n} failed",
    );
    crate::regional::list(&[&first, &second])
}

/// "1 min 22 sec at 2.40 MB/sec": how long a download took and how fast it came.
pub fn spent_text(spent: Spent) -> Option<String> {
    let speed = spent.average()?;
    Some(crate::i18n::fmt(
        // i18n: a finished download: how long it took and its average speed; {time} like "1 min 22 sec", {speed} like "2.40 MB/sec"
        crate::i18n::t("{time} at {speed}"),
        &[
            ("time", &model::time((spent.ms as f64 / 1000.0).max(1.0))),
            ("speed", &model::rate(speed)),
        ],
    ))
}

fn paint_row(
    ui: &mut Ui,
    p: &egui::Painter,
    t: &Told,
    i: usize,
    row: Rect,
    look: &mut winui::RowLook,
) {
    let name = name_of(t);
    let (x, top, right) = (row.left() + 6.0, row.top(), row.right() - 8.0);
    crate::fileicons::paint_at(
        ui,
        p,
        crate::fileicons::Kind::File(&name),
        pos2(x, top + 9.0),
        16.0,
    );
    let tx = x + 24.0;
    let quiet = if look.selected {
        look.ink
    } else {
        winui::MUTED()
    };
    let wrong = if look.selected {
        look.ink
    } else {
        winui::ERROR()
    };
    // The size and the time keep their room at the end; the name and the folder take the rest.
    let side = |p: &egui::Painter, y: f32, s: &str, c| {
        if s.is_empty() {
            right
        } else {
            winui::text_right_within(p, right, y, s, c, tx + 120.0);
            right - winui::text_width(p, s) - 14.0
        }
    };
    let amount = if t.failed.is_some() {
        String::new()
    } else {
        dialog_size(t.size)
    };
    let end = side(p, top + 14.0, &amount, look.ink);
    let shown = crate::i18n::isolate(&name);
    winui::fit(
        ui,
        p,
        tx,
        top + 14.0,
        &shown,
        look.ink,
        end,
        ("many-name", i),
    );
    let took = t
        .failed
        .is_none()
        .then(|| spent_text(t.spent))
        .flatten()
        .unwrap_or_default();
    let end = side(p, top + 28.0, &took, quiet);
    let folder = t.path.parent().map(display_path).unwrap_or_default();
    let (under, ink) = match &t.failed {
        Some(why) => (why.clone(), wrong),
        None if !t.notices.is_empty() => (t.notices.join(" "), wrong),
        None => (crate::i18n::ltr(&folder), quiet),
    };
    winui::fit(ui, p, tx, top + 28.0, &under, ink, end, ("many-under", i));
    look.name = [name, amount, took, under]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(id: u64, failed: bool) -> Told {
        Told {
            id,
            url: "https://example.com/a.zip".into(),
            page: None,
            path: format!("C:/Downloads/{id}.zip").into(),
            size: 10,
            notices: Vec::new(),
            spent: Spent {
                ms: 2000,
                bytes: 4096,
            },
            failed: failed.then(|| "The server said no".to_owned()),
        }
    }

    #[test]
    fn the_first_line_counts_those_that_came_and_those_that_failed() {
        let rows = [told(1, false), told(2, false), told(3, true)];
        assert_eq!(
            head(&rows, Some(Busy::Away)),
            "2 downloads finished while the computer was locked, 1 failed"
        );
        assert_eq!(head(&rows[..1], None), "1 download finished");
    }

    #[test]
    fn a_time_and_a_speed_only_when_there_is_one() {
        assert_eq!(
            spent_text(Spent {
                ms: 2000,
                bytes: 4096
            })
            .as_deref(),
            Some("2 sec at 2.000 KB/sec")
        );
        assert_eq!(spent_text(Spent { ms: 3, bytes: 4096 }), None);
    }

    #[test]
    fn the_selection_stays_on_a_row() {
        let mut w = CompleteMany::new(vec![told(1, false), told(2, false)], None);
        w.list.selected = Some(1);
        w.forget(2);
        assert_eq!(w.list.selected, Some(0));
        w.add(told(3, false));
        assert_eq!(w.rows.len(), 2);
        w.forget(1);
        w.forget(3);
        assert_eq!(w.list.selected, None);
        w.add(told(4, false));
        assert_eq!(w.list.selected, Some(0));
    }
}
