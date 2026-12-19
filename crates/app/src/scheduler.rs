//! The Scheduler (Downloads → Scheduler; notes/ui-spec/scheduler-and-misc.md §1). Light in both
//! modes, as IDM's. Queues on the left; on the right the selected queue's Schedule and Files in
//! the queue, the Download limits page, or the Data plan page (beyond IDM: cheap hours and caps,
//! crate::network). Edits stay in a draft until Apply, Start now or Close.

use chrono::{Datelike, Duration as Days, NaiveDate};
use egui::{Color32, Pos2, Rect, Sense, Ui, pos2, vec2};

use crate::chrome::{IconKey, ShellIcons};
use crate::dialogs::{Outcome, sized_window};
use crate::icons::Icon;
use crate::model::{self, Item};
use crate::queue::{Queue, TurnOff};
use crate::regional::{MONTHS, WEEKDAYS};
use crate::settings::Settings;
// Laid out in English pixels: `fill` makes each one where it is on screen, `text` starts at an
// English pen, and a widget given a screen rect (from `r`) turns it back into its English rect
// (`winui::rect` both ways) before laying out its inside.
use crate::winui::{
    self, ButtonKind, LIGHT_BG, LIGHT_DISABLED, LIGHT_PAGE, LIGHT_TEXT, LightTab, fill_l as fill,
    r, text,
};

// Its pages and controls, a module each (each takes the root's names with `use super::*`).
mod files;
mod limits;
mod naming;
mod pickers;
mod plan;
mod schedule;
#[cfg(test)]
mod tests;

use self::pickers::*;

/// What the app does for the Scheduler.
pub enum Action {
    /// The edited queues (in order; new ones appended, deleted ones gone) and Download limits.
    Apply {
        queues: Vec<Queue>,
        limits: Limits,
    },
    Start(String),
    Stop(String),
}

/// Scheduler → Download limits, and the Data plan page (beyond IDM, crate::network).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    pub on: bool,
    pub mb: u32,
    pub hours: u32,
    pub warn: bool,
    pub plan: crate::network::DataPlan,
}

impl Limits {
    pub fn from_settings(s: &Settings) -> Self {
        Limits {
            on: s.limits_on,
            mb: s.limits_mb,
            hours: s.limits_hours,
            warn: s.limits_warn,
            plan: s.network.plan.clone(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Schedule,
    Files,
}

/// One queue's Schedule tab as edited. Times and numbers keep their values while their
/// checkbox is off, as IDM's pickers do.
#[derive(Clone, PartialEq)]
struct Form {
    start_on_startup: bool,
    start_at_on: bool,
    start_at: (u8, u8, u8),
    once: bool,
    date: NaiveDate,
    days: [bool; 7],
    stop_at_on: bool,
    stop_at: (u8, u8, u8),
    retries_on: bool,
    retries: String,
    open_on: bool,
    open_file: String,
    hang_up: bool,
    exit: bool,
    turn_off_on: bool,
    turn_off: usize,
    force: bool,
    wake: bool,
    files_at_once: String,
}

impl Form {
    fn of(q: &Queue) -> Self {
        let s = &q.schedule;
        let today = crate::clock::now().date_naive();
        Form {
            start_on_startup: s.start_on_startup,
            start_at_on: s.start_at.is_some(),
            start_at: s.start_at.unwrap_or((23, 0, 0)),
            once: s.once.is_some(),
            date: s
                .once
                .and_then(|(y, m, d)| NaiveDate::from_ymd_opt(y, m, d))
                .unwrap_or(today),
            days: s.days,
            stop_at_on: s.stop_at.is_some(),
            stop_at: s.stop_at.unwrap_or((7, 30, 0)),
            retries_on: s.retries.is_some(),
            retries: s.retries.unwrap_or(10).to_string(),
            open_on: s.open_when_done.is_some(),
            open_file: s.open_when_done.clone().unwrap_or_default(),
            hang_up: s.hang_up,
            exit: s.exit_when_done,
            turn_off_on: s.turn_off.is_some(),
            turn_off: s
                .turn_off
                .and_then(|t| TurnOff::ALL.iter().position(|x| *x == t))
                .unwrap_or(0),
            force: s.force_close,
            wake: s.wake,
            files_at_once: q.files_at_once.to_string(),
        }
    }

    /// `q` with this form's settings.
    fn apply_to(&self, q: &mut Queue) {
        let s = &mut q.schedule;
        s.start_on_startup = self.start_on_startup;
        s.start_at = self.start_at_on.then_some(self.start_at);
        // Kept while the start time is off, when it counts for nothing: ticked again, the queue
        // starts on its date and not every day.
        s.once = self
            .once
            .then(|| (self.date.year(), self.date.month(), self.date.day()));
        s.days = self.days;
        s.stop_at = self.stop_at_on.then_some(self.stop_at);
        s.retries = self
            .retries_on
            .then(|| self.retries.parse().unwrap_or(10).max(1));
        s.open_when_done = (self.open_on && !self.open_file.trim().is_empty())
            .then(|| self.open_file.trim().to_owned());
        s.hang_up = self.hang_up;
        s.exit_when_done = self.exit;
        s.turn_off = self.turn_off_on.then(|| TurnOff::ALL[self.turn_off]);
        s.force_close = self.turn_off_on && self.force;
        s.wake = self.wake;
        q.files_at_once = self.files_at_once.parse().unwrap_or(4).clamp(1, 99);
    }
}

/// The picker field being edited: (picker id, field index), with digits typed so far.
#[derive(Default)]
struct Focus {
    at: Option<(&'static str, usize)>,
    typed: String,
}

pub struct Scheduler {
    queues: Vec<Queue>,
    forms: Vec<Form>,
    limits: Limits,
    limits_mb: String,
    limits_hours: String,
    /// The Data plan page's draft.
    plan: self::plan::PlanForm,
    /// What was last applied: Apply is enabled while the draft differs.
    applied: (Vec<Queue>, Limits),
    /// Index into the tree: a queue, `queues.len()` for Download limits, one more for Data plan.
    selected: usize,
    tab: Tab,
    /// The queue list's and the files list's scroll and selection.
    tree_rows: winui::RowList,
    files_rows: winui::RowList,
    /// The downloads chosen in the files list (several at once).
    files_picks: winui::Picks,
    files_chosen: Vec<u64>,
    /// How much larger than at first the window is: the files list and the queues' have it.
    grown: egui::Vec2,
    /// Each queue's downloads as the app last had them ([`Scheduler::sync_items`]).
    base: std::collections::HashMap<String, Vec<u64>>,
    focus: Focus,
    /// The "New queue" prompt (its name), while open.
    naming: Option<String>,
    /// Delete's question, for this queue, while it is asked.
    deleting: Option<(usize, crate::dialogs::Confirm)>,
}

/// How much lower everything under "Start download at" sits than in IDM's window: the room for
/// "Wake the computer to run this queue" and its note (#142).
const DY: f32 = 40.0;

/// How much wider the queue list is than IDM's (a queue's name whole in a longer language,
/// "Haupt-Downloadwarteschlange"): the right pane and the window are as much wider.
const TW: f32 = 44.0;

// i18n: checkbox in the Scheduler, under the start time: wake the computer from sleep shortly before the queue starts, and keep it awake while the queue runs
const WAKE_LABEL: &str = crate::i18n::mark("Wake the computer to run this queue");

// i18n: the Scheduler's page (and checkbox) that caps how much is downloaded in a time
const LIMITS_LABEL: &str = crate::i18n::mark("Download limits");

// i18n: Scheduler: checkbox before the queue's start time (a time box follows)
const START_AT: &str = crate::i18n::mark("Start at");
// i18n: Scheduler: checkbox before the time the queue is stopped if it still runs (a time box follows)
const STOP_AT: &str = crate::i18n::mark("Stop at");
// i18n: Scheduler: checkbox before a number box: how many times a download that fails is tried again before the queue gives up on it
const RETRIES: &str = crate::i18n::mark("Retries for a file that fails:");

/// A new queue's proposed name: "Queue # 3".
fn queue_name(n: usize) -> String {
    crate::i18n::fmt(
        // i18n: the name proposed for a new queue; {n} = its number
        crate::i18n::t("Queue # {n}"),
        &[("n", &crate::i18n::integer(n as u64))],
    )
}

impl Scheduler {
    pub fn new(queues: &[Queue], settings: &Settings) -> Self {
        let mut queues = queues.to_vec();
        for q in &mut queues {
            q.running = false;
        }
        let forms = queues.iter().map(Form::of).collect();
        let base = queues
            .iter()
            .map(|q| (q.name.clone(), q.items.clone()))
            .collect();
        let limits = Limits::from_settings(settings);
        let mut s = Scheduler {
            limits_mb: limits.mb.to_string(),
            limits_hours: limits.hours.to_string(),
            plan: self::plan::PlanForm::of(&limits.plan),
            applied: (Vec::new(), limits.clone()),
            limits,
            forms,
            queues,
            selected: 0,
            tab: Tab::Schedule,
            tree_rows: Default::default(),
            files_rows: Default::default(),
            files_picks: Default::default(),
            files_chosen: Vec::new(),
            grown: egui::Vec2::ZERO,
            focus: Focus::default(),
            naming: None,
            deleting: None,
            base,
        };
        s.applied = s.state();
        s
    }

    /// Show queue `q`: its files (`files`) or its schedule (the queue's right-click menu).
    pub fn show_queue(&mut self, q: usize, files: bool) {
        self.selected = q.min(self.queues.len().saturating_sub(1));
        self.tab = if files { Tab::Files } else { Tab::Schedule };
        self.files_rows.selected = None;
    }

    /// Show the Download limits page (`/show scheduler:limits`, screenshots).
    pub fn show_limits(&mut self) {
        self.selected = self.queues.len();
        self.files_rows.selected = None;
    }

    /// Show the Data plan page (`/show scheduler:plan`, screenshots).
    pub fn show_plan(&mut self) {
        self.selected = self.queues.len() + 1;
        self.files_rows.selected = None;
    }

    /// Ask for a new queue's name (Create new queue in a right-click menu).
    pub fn new_queue(&mut self) {
        self.ask_name();
        self.files_rows.selected = None;
    }

    /// The draft as the app would store it.
    fn state(&self) -> (Vec<Queue>, Limits) {
        let mut queues = self.queues.clone();
        for (q, f) in queues.iter_mut().zip(&self.forms) {
            f.apply_to(q);
        }
        let mut limits = self.limits.clone();
        // A box emptied and not left yet: the number it had.
        limits.mb = self.limits_mb.parse().unwrap_or(limits.mb).max(1);
        limits.hours = self.limits_hours.parse().unwrap_or(limits.hours).max(1);
        limits.plan = self.plan.plan();
        (queues, limits)
    }

    fn apply(&mut self, actions: &mut Vec<Action>) {
        let (queues, limits) = self.state();
        if (&queues, &limits) != (&self.applied.0, &self.applied.1) {
            actions.push(Action::Apply {
                queues: queues.clone(),
                limits: limits.clone(),
            });
            self.applied = (queues, limits);
        }
    }

    /// The queues' downloads as the app has them now (`live`), merged into the draft: added or
    /// deleted in the main window while the Scheduler is open is kept, and so is what the
    /// Scheduler moved or removed itself.
    fn sync_items(&mut self, live: &[Queue]) {
        for (k, q) in self.queues.iter_mut().enumerate() {
            let Some(now) = live.iter().find(|l| l.name == q.name) else {
                continue;
            };
            let base = self
                .base
                .entry(q.name.clone())
                .or_insert_with(|| now.items.clone());
            if *base == now.items {
                continue;
            }
            q.items = merge_items(base, &q.items, &now.items);
            if let Some(a) = self.applied.0.get_mut(k).filter(|a| a.name == q.name) {
                a.items = merge_items(base, &a.items, &now.items);
            }
            *base = now.items.clone();
        }
    }

    /// Draw the dialog. `live` is the app's queues (what runs, their downloads now). Returns
    /// false once closed.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        icons: &mut ShellIcons,
        items: &[Item],
        live: &[Queue],
        wake_error: Option<&str>,
        actions: &mut Vec<Action>,
    ) -> bool {
        self.sync_items(live);
        let running: Vec<String> = live
            .iter()
            .filter(|q| q.running)
            .map(|q| q.name.clone())
            .collect();
        let running = running.as_slice();
        let naming = self.naming.is_some() || self.deleting.is_some();
        let least = [651.0 + TW, 465.0 + DY];
        let outcome = sized_window(
            ctx,
            "scheduler",
            // i18n: noun: the tool that starts and stops queues on time
            "Scheduler",
            least,
            least,
            LIGHT_BG(),
            |ui, o, size| {
                self.grown = (size - egui::Vec2::from(least))
                    .max(egui::Vec2::ZERO)
                    .floor();
                self.body(ui, o, icons, items, running, wake_error, actions, naming)
            },
        );
        if self.naming.is_some() {
            self.name_prompt(ctx);
        }
        // Delete asks first: a queue's schedule can't be had back.
        if let Some((q, ask)) = &mut self.deleting {
            match ask.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.deleting = None,
                Outcome::Done(()) => {
                    let q = *q;
                    self.deleting = None;
                    if q < self.queues.len() {
                        self.queues.remove(q);
                        self.forms.remove(q);
                        self.selected = q - 1;
                        self.files_rows.selected = None;
                    }
                }
            }
        }
        if !matches!(outcome, Outcome::Open) {
            // Closed: the calendar doesn't open again with the next Scheduler.
            close_pickers(ctx, &mut self.focus);
        }
        if matches!(outcome, Outcome::Closed) {
            // Close keeps the changes (as Apply would) [IDM: unknown, lab].
            self.apply(actions);
            return false;
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn body(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        icons: &mut ShellIcons,
        items: &[Item],
        running: &[String],
        wake_error: Option<&str>,
        actions: &mut Vec<Action>,
        modal: bool,
    ) -> Outcome<()> {
        let p = ui.painter().clone();
        // How much wider the right pane is, and how much lower the window's foot.
        let (gx, gy) = (self.grown.x, self.grown.y);
        let foot = 432.0 + DY + gy;

        // ---- left pane ----------------------------------------------------------------
        let clock = r(o, 11.0, 7.0, 32.0, 32.0);
        Icon::Scheduler.image(true).paint_at(ui, clock);
        // i18n: plural noun: label above the list of queues
        let queues_label = crate::i18n::t("Queues");
        // Over the list's middle, clear of the clock.
        let label_x = (11.0 + (173.0 + TW) / 2.0 - winui::text_width(&p, queues_label) / 2.0)
            .max(49.0)
            .round();
        text(&p, o.x + label_x, o.y + 34.0, queues_label, LIGHT_TEXT());
        let tree = r(o, 11.0, 44.0, 173.0 + TW, 379.0 + DY + gy);
        let delete_key = self.tree(ui, icons, tree);
        // The bottom row (the queue's buttons under the tree, the window's beside it), each as
        // wide as its label in this language (#192): a longer one moves its neighbours along.
        let row = winui::button_row(
            &ui.painter().clone(),
            &[
                ("&New queue", 21.0 + TW / 2.0, 73.0),
                ("&Delete", 102.0 + TW / 2.0, 73.0),
                ("&Start now", 216.0 + TW + gx, 73.0),
                ("S&top", 297.0 + TW + gx, 73.0),
                ("&Help", 390.0 + TW + gx, 73.0),
                ("&Apply", 484.0 + TW + gx, 73.0),
                ("&Close", 565.0 + TW + gx, 73.0),
            ],
            8.0,
            21.0,
            200.0,
        );
        let new_queue = winui::button_light(
            ui,
            r(o, row[0].0, foot, row[0].1, 21.0),
            "&New queue",
            ButtonKind::Normal,
            false,
        )
        .clicked();
        let deletable = self.selected >= 2 && self.selected < self.queues.len();
        let delete = winui::button_light(
            ui,
            r(o, row[1].0, foot, row[1].1, 21.0),
            // i18n: verb: delete the queue
            "&Delete",
            if deletable {
                ButtonKind::Normal
            } else {
                ButtonKind::Disabled
            },
            false,
        )
        .clicked();
        // The line between the panes runs down beside the buttons; it stops above them where a
        // longer label takes a button across it.
        let across = row[1].0 + row[1].1 > 197.0 + TW - 4.0 || row[2].0 < 197.0 + TW + 4.0;
        let line_h = if across {
            foot - 6.0 - 11.0
        } else {
            foot + 10.0
        };
        winui::etched_v(&p, o.x + 197.0 + TW, o.y + 11.0, line_h);

        // ---- right pane ---------------------------------------------------------------
        // Laid out as IDM's, from its own origin right of the wider list (the bottom row has its
        // places from the window's, `o0`).
        let o0 = o;
        let o = o + vec2(TW, 0.0);
        let on_queue = self.selected < self.queues.len();
        if on_queue {
            // A built-in queue's name is in the catalog; the user's own stay as typed.
            let name = crate::i18n::t(&self.queues[self.selected].name).to_owned();
            let w = winui::text_width(&p, &name);
            let (rect, cut) = winui::text_fit(
                &p,
                (o.x + 412.0 + gx / 2.0 - w / 2.0).max(o.x + 203.0).round(),
                o.y + 15.0,
                &name,
                LIGHT_TEXT(),
                o.x + 640.0 + gx,
            );
            if cut {
                winui::full_on_hover(ui, rect, "sched-header", &name);
            }
            // Sized to their labels, 8 px either side, as every tab row of DDM's (the progress
            // window's, RSS's): IDM's pixels left "Files in the queue" touching its left edge.
            let english = [
                // i18n: noun: tab title; when the queue starts and stops
                crate::i18n::mark("Schedule"),
                // i18n: tab title: the downloads the queue holds
                crate::i18n::mark("Files in the queue"),
            ];
            let tabs: Vec<LightTab> = winui::tab_row(&p, &english, 215.0, 636.0 + gx, 2.0, 8.0)
                .into_iter()
                .zip(english)
                .map(|((x0, x1, _), label)| LightTab {
                    label,
                    sel: (x0 - 2.0, x1 + 2.0),
                    unsel: (x0, x1),
                })
                .collect();
            let current = if self.tab == Tab::Schedule { 0 } else { 1 };
            let page = r(o, 213.0, 23.0, 428.0 + gx, 403.0 + DY + gy);
            if let Some(t) =
                winui::tabs_light(ui, o, page, &tabs, current).or(winui::tab_keys(ui, 2, current))
            {
                self.tab = if t == 0 { Tab::Schedule } else { Tab::Files };
            }
            match self.tab {
                Tab::Schedule => self.schedule_page(ui, o, wake_error),
                Tab::Files => self.files_page(ui, o, icons, items),
            }
        } else if self.selected == self.queues.len() {
            self.limits_page(ui, o);
        } else {
            self.plan_page(ui, o);
        }

        // ---- bottom buttons -----------------------------------------------------------
        let is_running = on_queue && running.contains(&self.queues[self.selected].name);
        let kind = |on: bool| {
            if on {
                ButtonKind::Normal
            } else {
                ButtonKind::Disabled
            }
        };
        let btn = |ui: &mut Ui, (x, w): (f32, f32), label: &str, k: ButtonKind| {
            winui::button_light(ui, r(o0, x, foot, w, 21.0), label, k, false).clicked()
        };
        // i18n: verb: start the queue now
        let start = btn(
            ui,
            row[2],
            crate::i18n::mark("&Start now"),
            kind(on_queue && !is_running),
        );
        // i18n: verb: stop the queue
        let stop = btn(ui, row[3], crate::i18n::mark("S&top"), kind(is_running));
        // i18n: noun: button that opens the help
        if btn(ui, row[4], crate::i18n::mark("&Help"), ButtonKind::Normal) {
            crate::help::open_page("queues-and-scheduler.md#the-scheduler-window");
        }
        let dirty = {
            let (q, l) = self.state();
            (&q, &l) != (&self.applied.0, &self.applied.1)
        };
        // i18n: verb: save the changes
        let apply = btn(ui, row[5], crate::i18n::mark("&Apply"), kind(dirty));
        // i18n: verb: close the window
        let close = btn(ui, row[6], crate::i18n::mark("&Close"), ButtonKind::Normal);

        if modal {
            return Outcome::Open;
        }
        if new_queue {
            self.ask_name();
        }
        if (delete || delete_key) && deletable {
            let name = crate::i18n::t(&self.queues[self.selected].name).to_owned();
            let text = crate::i18n::fmt(
                // i18n: asked before deleting a queue; its downloads stay in the list
                crate::i18n::t("Delete the queue \"{queue}\"? Its downloads stay in the list."),
                &[("queue", &crate::i18n::isolate(&name))],
            );
            self.deleting = Some((
                self.selected,
                crate::dialogs::Confirm::new(crate::i18n::mark("Delete queue"), text),
            ));
        }
        if apply {
            self.apply(actions);
        }
        if start && on_queue {
            self.apply(actions);
            actions.push(Action::Start(self.queues[self.selected].name.clone()));
        }
        if stop && on_queue {
            actions.push(Action::Stop(self.queues[self.selected].name.clone()));
        }
        // Escape first leaves a selected time or date field, then closes the window.
        if self.focus.at.is_some() && winui::take_key(ui, egui::Key::Escape) {
            self.focus.at = None;
        }
        let escape = winui::escape_pressed(ui);
        if close || escape {
            Outcome::Closed
        } else {
            Outcome::Open
        }
    }

    /// The queue list (a tree view in IDM): queues, then Download limits, in the shared row
    /// list. True when Delete is pressed on it.
    fn tree(&mut self, ui: &mut Ui, icons: &mut ShellIcons, rc: Rect) -> bool {
        let queues = &self.queues;
        let n = queues.len() + 2;
        self.tree_rows.selected = Some(self.selected);
        // Named for screen readers (#102), as the tree's caption reads.
        self.tree_rows.name = crate::i18n::t("Queues");
        let ev = winui::row_list(
            ui,
            "sched-tree",
            rc,
            n,
            16.0,
            &mut self.tree_rows,
            |ui, clip, i, row, look| {
                let (label, icon) = match queues.get(i) {
                    Some(q) => (
                        crate::i18n::t(q.name.as_str()),
                        if q.sync { "folder_link" } else { "folder" },
                    ),
                    None if i == queues.len() => (crate::i18n::t(LIMITS_LABEL), "folder_delete"),
                    None => (crate::i18n::t(self::plan::PLAN_LABEL), "folder_go"),
                };
                look.name = label.to_owned();
                icons.paint_in(
                    ui,
                    clip,
                    IconKey::Silk(icon),
                    pos2(row.left() + 4.0, row.top()),
                );
                winui::fit(
                    ui,
                    clip,
                    row.left() + 24.0,
                    row.top() + 11.0,
                    label,
                    look.ink,
                    row.right() - 3.0,
                    ("sched-tree-full", i),
                );
            },
        );
        let queues = &self.queues;
        if ev.focused
            && self
                .tree_rows
                .type_to(ui, "sched-tree", n, |i| match queues.get(i) {
                    Some(q) => crate::i18n::t(&q.name).to_owned(),
                    None if i == queues.len() => crate::i18n::t(LIMITS_LABEL).to_owned(),
                    None => crate::i18n::t(self::plan::PLAN_LABEL).to_owned(),
                })
            && let Some(i) = self.tree_rows.selected
        {
            self.selected = i;
            self.files_rows = Default::default();
        }
        if let Some(i) = ev.picked {
            self.selected = i;
            self.files_rows = Default::default();
            // Another queue: its own date, not this one's calendar left open over it.
            close_pickers(ui.ctx(), &mut self.focus);
        }
        ev.delete.is_some()
    }
}

/// A queue's downloads after a three-way merge: the draft's order, less what left the list
/// since `base`, plus what was added to the queue since (at the end).
fn merge_items(base: &[u64], draft: &[u64], live: &[u64]) -> Vec<u64> {
    let mut out: Vec<u64> = draft
        .iter()
        .copied()
        .filter(|i| live.contains(i) || !base.contains(i))
        .collect();
    for i in live {
        if !base.contains(i) && !out.contains(i) {
            out.push(*i);
        }
    }
    out
}
