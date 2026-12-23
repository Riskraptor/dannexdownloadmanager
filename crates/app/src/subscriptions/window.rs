//! The Subscriptions window (Tasks → Subscriptions…): an address and Subscribe; the
//! subscriptions with their site, last check and new items; Check now, Pause, Edit, Remove; the
//! selected one's items with their state; how often they are checked. It edits the app's store
//! in place and says what the app must do (`Act`).

use std::collections::{HashMap, HashSet};

use egui::{Pos2, Ui, pos2};

use super::model::{Kind, Problem, State, Sub};
use super::store::Store;
use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r, text};

/// What the window asks of the app.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    /// The store changed: save it.
    Saved,
    /// Check these now (empty: every one).
    Check(Vec<u64>),
    /// Subscribe to this address (its settings asked).
    New(String),
    Edit(u64),
    /// Download this item now (one the subscription didn't take).
    Download(u64, String),
    Remove(u64),
    /// Resumed: what it found meanwhile is downloaded.
    Resumed(u64),
}

/// How an item's download goes, as the list says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dl {
    Waiting,
    Running(Option<f64>),
    Stopped,
    Failed,
    Done,
}

const W: f32 = 780.0;
const H: f32 = 520.0;
const ROW: f32 = 20.0;
/// The subscriptions' columns (English x within a row): name, site, last check, new.
const COL_SITE: f32 = 330.0;
const COL_CHECK: f32 = 460.0;
/// The items' columns: title, published, state.
const COL_DATE: f32 = 450.0;
const COL_STATE: f32 = 560.0;

pub struct SubsWindow {
    address: String,
    subs: winui::RowList,
    items: winui::RowList,
    minutes: String,
    /// The subscription selected, by id (its row follows it as the list changes).
    selected: Option<u64>,
}

impl SubsWindow {
    pub fn new(store: &Store) -> Self {
        let mut w = SubsWindow {
            address: String::new(),
            subs: Default::default(),
            items: Default::default(),
            minutes: store.minutes.to_string(),
            selected: None,
        };
        if let Some(s) = store.subs.first() {
            w.select(store, s.id);
        }
        w
    }

    /// Select subscription `id`.
    pub fn select(&mut self, store: &Store, id: u64) {
        self.selected = Some(id);
        self.subs.selected = store.subs.iter().position(|s| s.id == id);
        if let Some(i) = self.subs.selected {
            self.subs.show_row(i, 7);
        }
        self.items = Default::default();
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        store: &mut Store,
        busy: &HashSet<u64>,
        dl: &HashMap<u64, Dl>,
    ) -> Outcome<Act> {
        // What the app must do goes out after the pass, the window still open (a dialog's Done
        // would close it, #353).
        let mut asked = None;
        let out = window(
            ctx,
            "subscriptions",
            // i18n: window title (Tasks → Subscriptions…): channels, playlists and podcasts whose new items download by themselves
            "Subscriptions",
            [W, H],
            true,
            winui::BG(),
            |ui, o| {
                asked = self.body(ui, o, store, busy, dl);
                let close = winui::button(
                    ui,
                    r(o, W - 99.0, H - 33.0, 87.0, 21.0),
                    "Close",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if close || winui::escape_pressed(ui) {
                    Outcome::<()>::Closed
                } else {
                    Outcome::Open
                }
            },
        );
        match out {
            Outcome::Closed => Outcome::Closed,
            _ => asked.map_or(Outcome::Open, Outcome::Done),
        }
    }

    fn body(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        store: &mut Store,
        busy: &HashSet<u64>,
        dl: &HashMap<u64, Dl>,
    ) -> Option<Act> {
        let p = ui.painter().clone();
        let mut act = None;
        // The address and Subscribe, as wide as its label in this language.
        // i18n: Subscriptions window: label before the box where a channel's, playlist's or podcast's address is pasted
        let label = crate::i18n::t("Address:");
        text(&p, o.x + 12.0, o.y + 27.0, label, winui::TEXT());
        let box_x = 12.0 + winui::text_width(&p, label).ceil() + 8.0;
        let (sub_x, sub_w) =
            winui::buttons_to_right(&p, W - 12.0, 8.0, &[("Subscribe", 96.0)], 200.0)[0];
        let edit = winui::edit(
            ui,
            r(o, box_x, 12.0, sub_x - 8.0 - box_x, 22.0),
            &mut self.address,
            true,
            false,
        );
        let enter = edit.has_focus() && winui::enter_pressed(ui);
        let subscribe = winui::button(
            ui,
            r(o, sub_x, 12.0, sub_w, 22.0),
            // i18n: Subscriptions window: button that follows the channel, playlist or podcast whose address is pasted
            "Subscribe",
            if self.address.trim().is_empty() {
                ButtonKind::Disabled
            } else {
                ButtonKind::Default
            },
            false,
            None,
        )
        .clicked();
        if (subscribe || enter) && !self.address.trim().is_empty() {
            act = Some(Act::New(self.address.trim().to_owned()));
            self.address.clear();
        }
        // The subscriptions.
        let heads = [
            (26.0, crate::i18n::t("Name")),
            // i18n: Subscriptions window: column title, the site a subscription follows (YouTube, Podcast...)
            (COL_SITE, crate::i18n::t("Site")),
            // i18n: Subscriptions window: column title, when a subscription was last checked for new items
            (COL_CHECK, crate::i18n::t("Last check")),
        ];
        let list_y = 46.0;
        for (x, h) in heads {
            text(&p, o.x + 12.0 + x, o.y + list_y + 10.0, h, winui::MUTED());
        }
        // i18n: Subscriptions window: column title, how many new items a subscription brought since it was last looked at
        let new_head = crate::i18n::t("New");
        winui::text_right(
            &p,
            o.x + W - 20.0,
            o.y + list_y + 10.0,
            new_head,
            winui::MUTED(),
        );
        self.subs.name = crate::i18n::t("Subscriptions");
        // The row of the subscription selected, wherever it is now.
        if let Some(id) = self.selected {
            let at = store.subs.iter().position(|s| s.id == id);
            if at != self.subs.selected {
                self.subs.selected = at;
            }
        }
        let rows: Vec<SubRow> = store.subs.iter().map(|s| sub_row(s, busy)).collect();
        let ev = winui::row_list(
            ui,
            "subs-list",
            r(o, 12.0, list_y + 16.0, W - 24.0, 7.0 * ROW + 4.0),
            rows.len(),
            ROW,
            &mut self.subs,
            |ui, clip, i, row, look| {
                let s = &rows[i];
                look.name = format!("{}, {}, {}", s.name, s.site, s.check);
                crate::fileicons::paint_at(
                    ui,
                    clip,
                    crate::fileicons::Kind::File(s.icon),
                    pos2(row.left() + 4.0, row.top() + 2.0),
                    16.0,
                );
                let base = row.top() + 14.0;
                let dim = |c| if look.selected { look.ink } else { c };
                let name_ink = if s.paused {
                    dim(winui::MUTED())
                } else {
                    look.ink
                };
                winui::text_fit(
                    clip,
                    row.left() + 26.0,
                    base,
                    &s.name,
                    name_ink,
                    row.left() + COL_SITE - 8.0,
                );
                winui::text_fit(
                    clip,
                    row.left() + COL_SITE,
                    base,
                    &s.site,
                    dim(winui::MUTED()),
                    row.left() + COL_CHECK - 8.0,
                );
                let check_ink = if s.trouble {
                    dim(winui::ERROR())
                } else {
                    dim(winui::MUTED())
                };
                winui::text_fit(
                    clip,
                    row.left() + COL_CHECK,
                    base,
                    &s.check,
                    check_ink,
                    row.right() - 60.0,
                );
                if s.new > 0 {
                    let n = crate::i18n::integer(u64::from(s.new));
                    winui::text_right(clip, row.right() - 8.0, base, &n, look.ink);
                }
            },
        );
        if ev.picked.is_some() {
            self.items = Default::default();
        }
        let sel = self.subs.selected.filter(|i| *i < store.subs.len());
        self.selected = sel.map(|i| store.subs[i].id);
        // Looked at: its new items are no longer new.
        if let Some(i) = sel
            && store.subs[i].unseen > 0
            && ev.picked.is_some()
        {
            store.subs[i].unseen = 0;
            act = act.or(Some(Act::Saved));
        }
        // Check now, Pause / Resume, Edit..., Remove.
        let paused = sel.is_some_and(|i| store.subs[i].paused);
        let pause_label = if paused {
            // i18n: Subscriptions window: button that resumes the selected subscription (checks and downloads again)
            "Resume"
        } else {
            // i18n: Subscriptions window: button that pauses the selected subscription (no checks, no downloads)
            "Pause"
        };
        let bar_y = list_y + 16.0 + 7.0 * ROW + 4.0 + 8.0;
        let places = winui::buttons_from_left(
            &p,
            12.0,
            8.0,
            &[
                ("Check now", 96.0),
                (pause_label, 80.0),
                ("Edit...", 80.0),
                ("Remove", 80.0),
            ],
            180.0,
        );
        let kind = |on: bool| {
            if on {
                ButtonKind::Normal
            } else {
                ButtonKind::Disabled
            }
        };
        let any = !store.subs.is_empty();
        // i18n: Subscriptions window: button that checks the selected subscription (or all of them, none selected) for new items now
        if winui::button(
            ui,
            r(o, places[0].0, bar_y, places[0].1, 21.0),
            "Check now",
            kind(any && !paused),
            false,
            None,
        )
        .clicked()
        {
            act = Some(Act::Check(
                sel.map(|i| vec![store.subs[i].id]).unwrap_or_default(),
            ));
        }
        if winui::button(
            ui,
            r(o, places[1].0, bar_y, places[1].1, 21.0),
            pause_label,
            kind(sel.is_some()),
            false,
            None,
        )
        .clicked()
            && let Some(i) = sel
        {
            let s = &mut store.subs[i];
            s.paused = !s.paused;
            act = Some(if s.paused {
                Act::Saved
            } else {
                Act::Resumed(s.id)
            });
        }
        let edit_clicked = winui::button(
            ui,
            r(o, places[2].0, bar_y, places[2].1, 21.0),
            "Edit...",
            kind(sel.is_some()),
            false,
            None,
        )
        .clicked();
        if (edit_clicked || ev.double_clicked.is_some())
            && let Some(i) = sel
        {
            act = Some(Act::Edit(store.subs[i].id));
        }
        let remove = winui::button(
            ui,
            r(o, places[3].0, bar_y, places[3].1, 21.0),
            "Remove",
            kind(sel.is_some()),
            false,
            None,
        )
        .clicked();
        if (remove || ev.delete.is_some())
            && let Some(i) = sel
        {
            let id = store.subs[i].id;
            act = Some(Act::Remove(id));
            let left = store.subs.len() - 1;
            self.subs.selected = (left > 0).then(|| i.min(left - 1));
            let next = self.subs.selected.map(|k| if k >= i { k + 1 } else { k });
            self.selected = next.and_then(|k| store.subs.get(k)).map(|s| s.id);
            self.items = Default::default();
        }
        // The selected subscription's state, in a few plain words.
        let after_buttons = places[3].0 + places[3].1 + 16.0;
        let (line, ink) = match sel.map(|i| &store.subs[i]) {
            Some(s) => status(s, busy.contains(&s.id), store.minutes),
            None => (String::new(), winui::MUTED()),
        };
        if store.subs.is_empty() {
            winui::empty_hint(
                &p,
                r(o, 12.0, list_y + 16.0, W - 24.0, 7.0 * ROW + 4.0),
                // i18n: Subscriptions window: shown while there are no subscriptions
                crate::i18n::t("Paste a channel, playlist or podcast address."),
            );
        }
        winui::fit(
            ui,
            &p,
            o.x + after_buttons,
            o.y + bar_y + 15.0,
            &line,
            ink,
            o.x + W - 12.0,
            "subs-status",
        );
        // Its items.
        let items_y = bar_y + 32.0;
        let item_heads = [
            (26.0, crate::i18n::t("Title")),
            // i18n: Subscriptions window: column title, when an item was published
            (COL_DATE, crate::i18n::t("Published")),
            // i18n: Subscriptions window: column title, what became of an item (downloaded, queued...)
            (COL_STATE, crate::i18n::t("State")),
        ];
        for (x, h) in item_heads {
            text(&p, o.x + 12.0 + x, o.y + items_y + 10.0, h, winui::MUTED());
        }
        let entries: Vec<ItemRow> = sel
            .map(|i| {
                store.subs[i]
                    .entries
                    .iter()
                    .map(|e| item_row(e, dl))
                    .collect()
            })
            .unwrap_or_default();
        let list_h = H - 45.0 - (items_y + 16.0) - 8.0;
        self.items.name = crate::i18n::t("Items");
        let iev = winui::row_list(
            ui,
            "subs-items",
            r(o, 12.0, items_y + 16.0, W - 24.0, list_h),
            entries.len(),
            ROW,
            &mut self.items,
            |ui, clip, k, row, look| {
                let e = &entries[k];
                look.name = format!("{}, {}, {}", e.title, e.date, e.state);
                crate::fileicons::paint_at(
                    ui,
                    clip,
                    crate::fileicons::Kind::File(e.icon),
                    pos2(row.left() + 4.0, row.top() + 2.0),
                    16.0,
                );
                let base = row.top() + 14.0;
                let ink = if e.muted && !look.selected {
                    winui::MUTED()
                } else {
                    look.ink
                };
                winui::text_fit(
                    clip,
                    row.left() + 26.0,
                    base,
                    &e.title,
                    ink,
                    row.left() + COL_DATE - 8.0,
                );
                winui::text_fit(
                    clip,
                    row.left() + COL_DATE,
                    base,
                    &e.date,
                    ink,
                    row.left() + COL_STATE - 8.0,
                );
                let state_ink = if e.failed && !look.selected {
                    winui::ERROR()
                } else {
                    ink
                };
                winui::text_fit(
                    clip,
                    row.left() + COL_STATE,
                    base,
                    &e.state,
                    state_ink,
                    row.right() - 6.0,
                );
            },
        );
        // An item not taken (older, outside the dates) can be downloaded by hand.
        let picked = sel.zip(self.items.selected).and_then(|(i, k)| {
            let key = entries.get(k)?.key.clone();
            Some((store.subs[i].id, key))
        });
        let can = picked.as_ref().is_some_and(|(id, key)| {
            store.get(*id).and_then(|s| s.entry(key)).is_some_and(|e| {
                matches!(e.state, State::Skipped | State::Removed | State::Deleted)
            })
        });
        let bottom = H - 33.0;
        let (dl_x, dl_w) =
            winui::buttons_to_right(&p, W - 99.0 - 8.0, 8.0, &[("Download", 96.0)], 180.0)[0];
        let download = winui::button(
            ui,
            r(o, dl_x, bottom, dl_w, 21.0),
            // i18n: Subscriptions window: download the selected item now (one the subscription didn't take: older, or outside its dates)
            "Download",
            kind(can),
            false,
            None,
        )
        .clicked();
        if (download || (can && iev.double_clicked.is_some()))
            && can
            && let Some((id, key)) = picked
        {
            act = Some(Act::Download(id, key));
        }
        // How often they are checked, and whether new items say so.
        // i18n: Subscriptions window, at the bottom: "Check every [30] minutes"
        let every = crate::i18n::t("Check every");
        text(&p, o.x + 12.0, o.y + bottom + 15.0, every, winui::TEXT());
        let x = 12.0 + winui::text_width(&p, every).ceil() + 6.0;
        winui::edit_right(ui, r(o, x, bottom, 44.0, 21.0), &mut self.minutes, true);
        self.minutes.retain(|c| c.is_ascii_digit());
        self.minutes.truncate(4);
        // i18n: Subscriptions window: the unit after the minutes box
        let unit = crate::i18n::t("minutes");
        text(&p, o.x + x + 50.0, o.y + bottom + 15.0, unit, winui::TEXT());
        if let Ok(m) = self.minutes.parse::<u32>()
            && m >= super::model::MIN_MINUTES
            && m != store.minutes
        {
            store.minutes = m;
            act = act.or(Some(Act::Saved));
        }
        let notify_x = x + 50.0 + winui::text_width(&p, unit).ceil() + 20.0;
        let mut notify = store.notify;
        // i18n: Subscriptions window: checkbox, a notification when new items arrive
        winui::checkbox_until(
            ui,
            pos2(o.x + notify_x, o.y + bottom + 4.0),
            &mut notify,
            "Notify",
            true,
            Some(o.x + dl_x - 8.0),
        );
        if notify != store.notify {
            store.notify = notify;
            act = act.or(Some(Act::Saved));
        }
        act
    }
}

/// A subscription's row, as drawn.
struct SubRow {
    name: String,
    site: String,
    check: String,
    new: u32,
    icon: &'static str,
    paused: bool,
    trouble: bool,
}

fn sub_row(s: &Sub, busy: &HashSet<u64>) -> SubRow {
    let trouble = s.problem.is_some_and(|p| p != Problem::NoTools);
    let check = if busy.contains(&s.id) {
        // i18n: Subscriptions window, Last check column: being checked now
        crate::i18n::t("Checking...").to_owned()
    } else if s.paused {
        // i18n: Subscriptions window, Last check column: the subscription is paused
        crate::i18n::t("Paused").to_owned()
    } else if let Some(p) = s.problem {
        problem_word(p, s.failures).to_owned()
    } else {
        s.checked.map(when).unwrap_or_default()
    };
    SubRow {
        name: s.shown_name().to_owned(),
        site: s.source.site(),
        check,
        new: s.unseen,
        icon: if s.source.videos() {
            "video.mp4"
        } else {
            "episode.mp3"
        },
        paused: s.paused,
        trouble,
    }
}

/// A failure in a word or two, for the Last check column.
fn problem_word(p: Problem, failures: u32) -> &'static str {
    match p {
        // i18n: Subscriptions window, Last check column: the last check found no connection
        Problem::Offline => crate::i18n::t("Offline"),
        // i18n: Subscriptions window, Last check column: the site refused the check (too many requests, a sign-in)
        Problem::Refused => crate::i18n::t("Refused"),
        // i18n: Subscriptions window, Last check column: the address no longer works, several checks in a row
        Problem::Gone if failures >= 3 => crate::i18n::t("Site changed"),
        // i18n: Subscriptions window, Last check column: the address wasn't found
        Problem::Gone => crate::i18n::t("Not found"),
        Problem::Changed => crate::i18n::t("Site changed"),
        // i18n: Subscriptions window, Last check column: waiting for the video tools DDM is getting
        Problem::NoTools => crate::i18n::t("Waiting"),
        // i18n: Subscriptions window, Last check column: the last check failed
        Problem::Failed => crate::i18n::t("Failed"),
    }
}

/// The selected subscription's state in a line: when it was checked and will be, or what went
/// wrong and what happens next.
fn status(s: &Sub, checking: bool, minutes: u32) -> (String, egui::Color32) {
    let next = super::schedule::next_at(s, minutes).map(when);
    if checking {
        return (crate::i18n::t("Checking...").to_owned(), winui::MUTED());
    }
    if s.paused {
        // i18n: Subscriptions window: the selected subscription is paused
        return (
            crate::i18n::t("Paused: no checks, no downloads.").to_owned(),
            winui::MUTED(),
        );
    }
    let with_next = |line: &str| match &next {
        Some(n) => crate::i18n::fmt(line, &[("time", n)]),
        None => crate::i18n::fmt(line, &[("time", "")]),
    };
    let (line, ink) = match s.problem {
        // i18n: Subscriptions window: the last check found no connection; {time} is when it tries again
        Some(Problem::Offline) => (
            with_next(crate::i18n::t("No connection. Next try {time}.")),
            winui::ERROR(),
        ),
        // i18n: Subscriptions window: the site refused the check; {time} is when it tries again
        Some(Problem::Refused) => (
            with_next(crate::i18n::t("The site refused. Next try {time}.")),
            winui::ERROR(),
        ),
        // i18n: Subscriptions window: several checks in a row found the address gone
        Some(Problem::Gone) if s.failures >= 3 => (
            crate::i18n::t("This address no longer works. Edit or remove it.").to_owned(),
            winui::ERROR(),
        ),
        // i18n: Subscriptions window: the address wasn't found; {time} is when it tries again
        Some(Problem::Gone) => (
            with_next(crate::i18n::t("Not found. Next try {time}.")),
            winui::ERROR(),
        ),
        // i18n: Subscriptions window: the site answered something DDM can't read any more
        Some(Problem::Changed) => (
            crate::i18n::t("The site changed: DDM can't read it.").to_owned(),
            winui::ERROR(),
        ),
        // i18n: Subscriptions window: a check waits for the video tools DDM is getting
        Some(Problem::NoTools) => (
            crate::i18n::t("Waiting for the video tools.").to_owned(),
            winui::MUTED(),
        ),
        Some(Problem::Failed) => (
            crate::i18n::fmt(
                // i18n: Subscriptions window: the last check failed, with why
                crate::i18n::t("Check failed: {error}"),
                &[(
                    "error",
                    &mdm_tools::words::own(s.detail.as_deref().unwrap_or("")),
                )],
            ),
            winui::ERROR(),
        ),
        None => match s.checked {
            // i18n: Subscriptions window: the selected subscription hasn't been checked yet
            None => (
                crate::i18n::t("Not checked yet.").to_owned(),
                winui::MUTED(),
            ),
            Some(t) => (
                crate::i18n::fmt(
                    // i18n: Subscriptions window: when the selected subscription was checked, and when it will be next; {items} is "12 items", {last} and {next} a time of day (14:30) or a day
                    crate::i18n::t("{items} · checked {last} · next {next}"),
                    &[
                        (
                            "items",
                            // Kept together in a right-to-left line.
                            &crate::i18n::isolate(&crate::i18n::tn(
                                s.entries.len() as u64,
                                "{n} item",
                                "{n} items",
                            )),
                        ),
                        ("last", &when(t)),
                        ("next", next.as_deref().unwrap_or("")),
                    ],
                ),
                winui::MUTED(),
            ),
        },
    };
    (line, ink)
}

/// An item's row, as drawn.
struct ItemRow {
    key: String,
    title: String,
    date: String,
    state: String,
    icon: &'static str,
    muted: bool,
    failed: bool,
}

fn item_row(e: &super::model::Entry, dl: &HashMap<u64, Dl>) -> ItemRow {
    let live = e.download.and_then(|id| dl.get(&id)).copied();
    let state = match (e.state, live) {
        // i18n: Subscriptions window, State column: a new item being added to the list
        (State::New, _) => crate::i18n::t("Adding").to_owned(),
        // i18n: Subscriptions window, State column: an item the subscription didn't take (older than it, outside its dates)
        (State::Skipped, _) => crate::i18n::t("Not downloaded").to_owned(),
        // i18n: Subscriptions window, State column: a live stream not over, or a premiere to come
        (State::Upcoming, _) => crate::i18n::t("Upcoming").to_owned(),
        (State::Queued, Some(Dl::Running(f))) => match f {
            Some(f) => crate::i18n::fmt(
                // i18n: Subscriptions window, State column: downloading, {percent} done (45%)
                crate::i18n::t("Downloading {percent}"),
                &[("percent", &crate::i18n::percent(f, 0))],
            ),
            None => crate::i18n::t("Downloading").to_owned(),
        },
        // i18n: Subscriptions window, State column: its download was stopped
        (State::Queued, Some(Dl::Stopped)) => crate::i18n::t("Stopped").to_owned(),
        (State::Queued, Some(Dl::Failed)) => crate::i18n::t("Failed").to_owned(),
        // i18n: Subscriptions window, State column: downloaded
        (State::Queued, Some(Dl::Done)) | (State::Done, _) => crate::i18n::t("Done").to_owned(),
        // i18n: Subscriptions window, State column: waiting in the queue
        (State::Queued, _) => crate::i18n::t("Queued").to_owned(),
        // i18n: Subscriptions window, State column: its download was taken off the list
        (State::Removed, _) => crate::i18n::t("Removed").to_owned(),
        // i18n: Subscriptions window, State column: deleted to keep the subscription's last files
        (State::Deleted, _) => crate::i18n::t("Deleted").to_owned(),
    };
    ItemRow {
        key: e.key.clone(),
        title: e.title.clone(),
        date: e
            .date
            .and_then(crate::clock::local_at)
            .map(|d| crate::regional::short_date(d.date_naive()))
            .unwrap_or_default(),
        state,
        icon: match (e.kind, e.ext.as_deref()) {
            (Kind::File, Some(x)) if ["mp4", "m4v", "mov", "webm", "mkv"].contains(&x) => {
                "episode.mp4"
            }
            (Kind::File, _) => "episode.mp3",
            (Kind::Video, _) => "video.mp4",
        },
        muted: matches!(
            e.state,
            State::Skipped | State::Removed | State::Deleted | State::Upcoming
        ),
        failed: live == Some(Dl::Failed),
    }
}

/// A moment as the window writes it: the time today, else the day.
fn when(t: i64) -> String {
    let Some(d) = crate::clock::local_at(t) else {
        return String::new();
    };
    let today = crate::clock::now().date_naive();
    let s = if d.date_naive() == today {
        crate::regional::short_time(d.time())
    } else {
        crate::regional::short_date(d.date_naive())
    };
    crate::i18n::ltr(&s)
}
