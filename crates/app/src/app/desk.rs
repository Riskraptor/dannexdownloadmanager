//! The window's side of crate::desk: finished downloads told in one window or later, windows that
//! open by themselves waiting while a program fills the screen, and the windows' places kept.

use super::*;

use crate::desk::finish::{Later, Open, Spent, Told};
use crate::desk::hold::Busy;
use crate::dialogs::{CompleteMany, ManyAct, places};

/// A finished download as its window tells it.
pub(super) fn told(i: &Item) -> Told {
    let url = i.file_address();
    let page = i.web_page().filter(|p| i.video.is_some() && *p != url);
    Told {
        id: i.id,
        url,
        page,
        path: i.dest.clone(),
        size: i.size.unwrap_or(i.downloaded),
        notices: i.notices.clone(),
        spent: i.spent,
        failed: None,
    }
}

impl App {
    /// At every tick, window or not: what DDM's windows keep.
    pub(super) fn desk_tick(&mut self, ctx: &egui::Context) {
        self.when_done_tick(ctx);
        self.small_window_tick(ctx);
        self.show_key_tick(ctx);
        if let Some(kept) = places::changed() {
            self.settings.desk.places = kept;
            self.dirty = true;
        }
    }

    /// Whether a window that opens by itself waits now (crate::desk::hold). Never in a test copy,
    /// whose windows nobody looks at, but for one told to pretend.
    pub(super) fn windows_wait(&mut self) -> bool {
        self.desk.hold.waits(
            Instant::now(),
            self.settings.desk.wait,
            self.main_focused,
            || {
                if crate::offscreen() {
                    return None;
                }
                #[cfg(windows)]
                return crate::win32::person_busy();
                #[cfg(unix)]
                crate::unix::person_busy()
            },
        )
    }

    /// Whether the window `name`, which comes by itself, may show now that there is one
    /// (`there`): once it has opened it stays.
    pub(super) fn may_open(&mut self, name: &'static str, there: bool) -> bool {
        if !there {
            self.desk.open.remove(name);
            return false;
        }
        if !self.desk.open.contains(name) {
            if self.windows_wait() {
                self.ui_ctx.request_repaint_after(Duration::from_secs(1));
                return false;
            }
            self.desk.open.insert(name);
        }
        true
    }

    /// Download `id` finished: its window opens at the next pass, or when nothing holds it.
    pub(super) fn tell_finished(&mut self, id: u64) {
        let Some(told) = self.items.iter().find(|i| i.id == id).map(told) else {
            return;
        };
        let busy = self.windows_wait().then(|| self.desk.hold.busy()).flatten();
        self.desk.finished.push(told, busy);
    }

    /// Download `id` failed while windows wait: listed with those that finished meanwhile (the
    /// list shows it in red all the same, and one that fails before the person's eyes needs no
    /// more than that). None of a batch's or a queue's, which end without a window.
    pub(super) fn tell_failed(&mut self, id: u64) {
        if !self.settings.show_complete || self.batch_quiet(id) || !self.windows_wait() {
            return;
        }
        let busy = self.desk.hold.busy();
        if let Some(i) = self.items.iter().find(|i| i.id == id) {
            let why = i.error.clone().unwrap_or_else(|| i.status_text());
            let failed = Some(why);
            self.desk.finished.push(Told { failed, ..told(i) }, busy);
        }
    }

    /// A finished download's file went to `to`: the windows that tell of it follow.
    pub(super) fn finished_moved(&mut self, id: u64, to: &std::path::Path) {
        for c in self.complete.iter_mut().filter(|c| c.id == id) {
            c.path = to.to_owned();
        }
        for t in self.desk.each_finished().filter(|t| t.id == id) {
            t.path = to.to_owned();
        }
    }

    /// `text` beside finished download `id` in the window that tells of it; false when none does.
    pub(super) fn finished_note(&mut self, id: u64, text: &str) -> bool {
        let box_ = self.complete.iter_mut().find(|c| c.id == id);
        if let Some(c) = box_ {
            c.notices.push(text.to_owned());
            return true;
        }
        match self.desk.each_finished().find(|t| t.id == id) {
            Some(t) => {
                t.notices.push(text.to_owned());
                true
            }
            None => false,
        }
    }

    /// Download complete: IDM's box for one download, one window for several (crate::desk::
    /// finish), nothing while a program fills the screen, and what was put off when it is due.
    pub(super) fn complete_answer(&mut self, ctx: &egui::Context) {
        let now = chrono::Utc::now().timestamp();
        let due = self.desk.finished.due(&mut self.settings.desk.later, now);
        if !due.is_empty() {
            self.dirty = true;
        }
        for id in due {
            // Deleted or downloaded again meanwhile: nothing to tell.
            let still = self
                .items
                .iter()
                .find(|i| i.id == id && i.status == Status::Complete);
            if let Some(t) = still.map(told) {
                self.desk.finished.push(t, None);
            }
        }
        self.open_finished();
        self.complete_box(ctx);
        self.complete_list(ctx);
    }

    fn open_finished(&mut self) {
        if self.desk.finished.is_empty() {
            return;
        }
        if let Some(later) = &mut self.settings.desk.later {
            self.dirty |= self.desk.finished.put_off(later);
            return;
        }
        if let Some(many) = &mut self.desk.many {
            let (rows, _) = self.desk.finished.take();
            rows.into_iter().for_each(|t| many.add(t));
            return;
        }
        if self.windows_wait() {
            self.ui_ctx.request_repaint_after(Duration::from_secs(1));
            return;
        }
        // One that failed while windows waited and runs again, or came after all.
        let items = &self.items;
        self.desk.finished.keep(|t| {
            t.failed.is_none()
                || items
                    .iter()
                    .any(|i| i.id == t.id && i.status == Status::Error)
        });
        let during = self.desk.finished.during();
        match self.desk.finished.next(!self.complete.is_empty()) {
            Open::Nothing => {}
            Open::One(t) => self.complete.push(Complete::new(t)),
            Open::Many(rows) => self.desk.many = Some(CompleteMany::new(rows, during)),
        }
    }

    /// IDM's box, one at a time at one place, as Download File Info is: downloads that finish
    /// behind it never cover the screen or fill the taskbar. It says how many, with Show all.
    fn complete_box(&mut self, ctx: &egui::Context) {
        let behind = self.complete.len().saturating_sub(1) + self.desk.finished.len();
        let Some(c) = self.complete.first_mut() else {
            return;
        };
        c.more = behind;
        let stays = matches!(c.show(ctx), Outcome::Open);
        #[cfg(windows)]
        if std::mem::take(&mut c.drag) {
            let file = c.path.clone();
            // The window's title as the system has it (dialog_window).
            let title = crate::i18n::window_title(crate::i18n::t("Download complete"));
            self.drag_files_out(&title, vec![file]);
        }
        if stays {
            return;
        }
        let c = self.complete.remove(0);
        if c.dont_show {
            self.no_more_windows();
        } else if c.show_all {
            let boxes = std::iter::once(c).chain(self.complete.drain(..));
            let mut rows: Vec<Told> = boxes.map(Complete::told).collect();
            let (waiting, during) = self.desk.finished.take();
            rows.extend(waiting);
            self.desk.many = Some(CompleteMany::new(rows, during));
        }
        ctx.request_repaint();
    }

    fn complete_list(&mut self, ctx: &egui::Context) {
        let Some(many) = &mut self.desk.many else {
            return;
        };
        let Some(act) = many.show(ctx) else {
            return;
        };
        let dont_show = many.dont_show;
        match act {
            ManyAct::Again(id) => {
                many.forget(id);
                if many.rows.is_empty() {
                    self.desk.many = None;
                }
                self.start(id, true);
                return;
            }
            ManyAct::Close => {}
            ManyAct::Later(minutes) => {
                let mut ids: Vec<u64> = Vec::new();
                ids.extend(
                    many.rows
                        .iter()
                        .filter(|t| t.failed.is_none())
                        .map(|t| t.id),
                );
                let at = minutes.map_or(0, |m| chrono::Utc::now().timestamp() + 60 * m);
                self.settings.desk.later = Some(Later { at, ids });
                self.dirty = true;
            }
        }
        self.desk.many = None;
        if dont_show {
            self.no_more_windows();
        }
        ctx.request_repaint();
    }

    /// "Don't show this again": none of the others either.
    fn no_more_windows(&mut self) {
        self.settings.show_complete = false;
        self.dirty = true;
        self.complete.clear();
        self.desk.finished.clear();
        self.settings.desk.later = None;
    }

    /// `/show` names of these windows, with made-up downloads in a test copy; false for another
    /// name.
    pub(super) fn show_desk(&mut self, name: &str, ctx: &egui::Context) -> bool {
        if !crate::offscreen() {
            return false;
        }
        let (window, tab) = name.split_once(':').unwrap_or((name, ""));
        match window {
            // What a program full screen does to them: `busy:film`, `busy:locked`, `busy:`.
            "busy" => {
                self.desk.hold.pretend = match tab {
                    "film" => Some(Busy::FullScreen),
                    "talk" => Some(Busy::Presentation),
                    "locked" => Some(Busy::Away),
                    _ => None,
                }
            }
            // What comes once all is done: `when-done:wait`, `when-done:files` (what it waits
            // for), `when-done:off`, `when-done:sleep`, `when-done:close` (the countdown).
            "when-done" => {
                use crate::desk::when_done::{CHOICES, Going, Then};
                self.desk.pretend = match tab {
                    "wait" => Going {
                        downloads: 2,
                        files: false,
                    },
                    "files" => Going {
                        downloads: 0,
                        files: true,
                    },
                    _ => Going::default(),
                };
                let choice = match tab {
                    "close" => 1,
                    "sleep" => 3,
                    _ => 2,
                };
                self.desk.then = CHOICES[choice].map(Then::asked);
            }
            "complete" => {
                self.complete.clear();
                let mut rows = sample(&self.settings);
                let first = if tab == "video" {
                    let mut video = rows.remove(1);
                    video.page = Some("https://videos.example.com/watch/harbour-timelapse".into());
                    video
                } else {
                    rows.remove(0)
                };
                self.complete.push(Complete::new(first));
                if tab == "more" {
                    rows.into_iter()
                        .take(3)
                        .for_each(|t| self.desk.finished.push(t, None));
                }
            }
            "complete-many" => {
                let during = match tab {
                    "film" => Some(Busy::FullScreen),
                    "talk" => Some(Busy::Presentation),
                    "locked" => Some(Busy::Away),
                    _ => None,
                };
                self.desk.many = Some(CompleteMany::new(sample(&self.settings), during));
            }
            _ => return false,
        }
        ctx.request_ui_pass(egui::ViewportId::ROOT);
        true
    }
}

/// Made-up finished downloads for the pictures.
fn sample(settings: &Settings) -> Vec<Told> {
    let home = settings.category_dir(Category::General, &PathBuf::from("Downloads"));
    let told =
        |id: u64, name: &str, folder: &str, size: u64, secs: u64, failed: Option<&str>| Told {
            id: u64::MAX - id,
            url: format!("https://files.example.com/{name}"),
            page: None,
            path: home.join(folder).join(name),
            size,
            notices: Vec::new(),
            spent: Spent {
                ms: secs * 1000,
                bytes: size,
            },
            failed: failed.map(str::to_owned),
        };
    let gone = crate::i18n::t("Error");
    vec![
        told(
            1,
            "Field recordings, spring.zip",
            "Compressed",
            734_003_200,
            82,
            None,
        ),
        told(
            2,
            "Harbour timelapse 4K.mp4",
            "Video",
            1_932_735_283,
            341,
            None,
        ),
        told(
            3,
            "Chamber music, side A.flac",
            "Music",
            248_512_512,
            27,
            None,
        ),
        told(4, "Trail map 2026.pdf", "Documents", 18_874_368, 3, None),
        told(
            5,
            "Weather archive.tar.gz",
            "Compressed",
            5_368_709,
            2,
            Some(gone),
        ),
    ]
}
