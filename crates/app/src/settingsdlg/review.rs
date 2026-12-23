//! Tasks → Import → DDM settings, the file read: every setting it would change, page by page,
//! each with how it is now and how it would be, to tick. Once changed, the window says what it
//! changed and takes it back on Undo.

use egui::{Pos2, Rect, Ui, pos2, vec2};

use super::Coming;
use crate::dialogs::{Outcome, sized_window};
use crate::i18n::{fmt, t, tn};
use crate::settings::Settings;
use crate::settingsfile::lock::Closed;
use crate::settingsfile::names::as_listed;
use crate::settingsfile::{self, Change, Doubt, File};
use crate::winui::{self, ButtonKind, ERROR, LIGHT_BG, LIGHT_TEXT, MUTED, RowList, r, text};

crate::theme::themed! {
    LIST_HEAD => header;
    LIST_LINE => table_line;
}

const SIZE: [f32; 2] = [700.0, 470.0];
const MIN: [f32; 2] = [520.0, 320.0];
const ROW: f32 = 20.0;
/// The titles above the list.
const HEAD: f32 = 20.0;

/// A locked part opened: the file with it, and the changes then.
type Opened = Result<(File, Vec<Change>), Closed>;

/// What the window asks of the app: these settings in place of those they were made from (what
/// changed elsewhere meanwhile is kept, `Settings::merge_changes`).
pub enum Ask {
    Put {
        from: Box<Settings>,
        to: Box<Settings>,
    },
    Close,
}

enum Row {
    Page(&'static str),
    /// `changes[i]`.
    Change(usize),
}

pub struct Review {
    /// The file's name, as the window says it.
    name: String,
    file: File,
    /// The settings the changes were found against.
    live: Box<Settings>,
    changes: Vec<Change>,
    rows: Vec<Row>,
    list: RowList,
    password: String,
    /// The locked part being opened.
    opening: Option<Coming<Opened>>,
    wrong: Option<Closed>,
    /// Taken over: the settings as they became, for Undo.
    taken: Option<Box<Settings>>,
}

impl Review {
    /// File `name` as read, `changes` those it would make in `live`.
    pub fn new(name: String, file: File, changes: Vec<Change>, live: Box<Settings>) -> Review {
        let mut review = Review {
            name,
            file,
            live,
            changes,
            rows: Vec::new(),
            list: RowList::default(),
            password: String::new(),
            opening: None,
            wrong: None,
            taken: None,
        };
        review.arrange();
        review
    }

    /// The rows: each page's name, and its changes under it.
    fn arrange(&mut self) {
        self.rows.clear();
        let mut page = "";
        for (i, c) in self.changes.iter().enumerate() {
            if c.named.page != page {
                page = c.named.page;
                self.rows.push(Row::Page(page));
            }
            self.rows.push(Row::Change(i));
        }
        self.list.selected = (!self.rows.is_empty()).then_some(0);
    }

    /// The settings were taken over and are now `now`: what was changed stays listed.
    pub fn took(&mut self, now: &Settings) {
        self.changes.retain(|c| c.taken);
        self.taken = Some(Box::new(now.clone()));
        self.arrange();
    }

    fn ticked(&self) -> usize {
        self.changes.iter().filter(|c| c.taken).count()
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<Ask> {
        let mut ask = None;
        let outcome = sized_window(
            ctx,
            "settings-import",
            // i18n: title of the window listing what a file of DDM's settings would change
            "Import DDM settings",
            SIZE,
            MIN,
            LIGHT_BG(),
            |ui, o, size| self.body(ui, o, size, &mut ask),
        );
        match outcome {
            Outcome::Open => ask,
            _ => Some(Ask::Close),
        }
    }

    /// The line above the list.
    fn head(&self) -> String {
        let n = self.changes.len() as u64;
        if self.taken.is_some() {
            // i18n: Import DDM settings, once done: how many settings were changed
            return tn(n, "{n} setting changed.", "{n} settings changed.");
        }
        if n == 0 {
            // i18n: Import DDM settings: the file's settings are those DDM has already (its locked passwords may differ)
            return t("Nothing in this file differs from DDM's settings here.").to_owned();
        }
        let line = tn(
            n,
            // i18n: Import DDM settings: how many settings the file would change; {file} is its name
            "{n} setting in {file} differs from here. Tick it to change it.",
            "{n} settings in {file} differ from here. Tick those to change.",
        );
        fmt(&line, &[("file", &crate::i18n::isolate(&self.name))])
    }

    /// Why some aren't ticked, when some of them weren't at first, and the lines to keep for it
    /// (the first reason is a line and more in a long language).
    fn doubts(&self) -> Option<(String, usize)> {
        if self.taken.is_some() {
            return None;
        }
        let why = [
            (
                Doubt::AskFirst,
                // i18n: Import DDM settings: why some settings in the list aren't ticked: {reasons} of "Not ticked by itself: {reasons}."
                t(
                    "what lets other devices or programs in, changes the way to the internet or runs a program",
                ),
            ),
            (
                Doubt::NoSuchPlace,
                // i18n: Import DDM settings: why some settings in the list aren't ticked: {reasons} of "Not ticked by itself: {reasons}."
                t("folders this computer doesn't have"),
            ),
            (
                Doubt::NoLogin,
                // i18n: Import DDM settings: why some settings in the list aren't ticked: {reasons} of "Not ticked by itself: {reasons}."; the address was saved without the user name and password in it
                t("addresses whose login isn't in the file"),
            ),
        ];
        let reasons: Vec<&str> = why
            .iter()
            .filter(|(d, _)| self.changes.iter().any(|c| c.doubt == Some(*d)))
            .map(|(_, why)| *why)
            .collect();
        if reasons.is_empty() {
            return None;
        }
        // i18n: Import DDM settings: why some settings in the list aren't ticked; {reasons} is one or more, like "folders this computer doesn't have"
        let note = t("Not ticked by itself: {reasons}.");
        let lines = reasons.len().max(2);
        Some((fmt(note, &[("reasons", &reasons.join("; "))]), lines))
    }

    fn body(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        size: egui::Vec2,
        ask: &mut Option<Ask>,
    ) -> Outcome<()> {
        let p = ui.painter().clone();
        let (w, h) = (size.x, size.y);
        let right = o.x + w - 14.0;
        let head = self.head();
        let x = o.x + 14.0;
        winui::fit(ui, &p, x, o.y + 24.0, &head, LIGHT_TEXT(), right, "set-in");
        if let Some(origin) = settingsfile::origin(&self.file) {
            winui::fit(ui, &p, x, o.y + 41.0, &origin, MUTED(), right, "set-from");
        }

        // From the bottom up: the buttons, the locked part's password, the note.
        let mut bottom = h - 46.0;
        let locked = self.file.locked.is_some() && self.taken.is_none();
        if locked {
            bottom -= 32.0;
            self.locked(ui, o, bottom + 4.0, w);
        }
        if let Some((note, lines)) = self.doubts() {
            bottom -= 6.0 + 15.0 * lines as f32;
            winui::paragraph(&p, x, o.y + bottom + 17.0, &note, MUTED(), right, 15.0);
        }
        let rc = Rect::from_min_max(o + vec2(14.0, 52.0), o + vec2(w - 14.0, bottom - 6.0));
        self.listed(ui, rc);
        self.buttons(ui, o, size, ask)
    }

    /// The titles and the rows, in English rectangle `rc`.
    fn listed(&mut self, ui: &mut Ui, rc: Rect) {
        let p = ui.painter().clone();
        let name_x = rc.left() + 24.0;
        // The names take what is left of them: they are the longest.
        let each = ((rc.width() - 24.0) * 0.27).round();
        let then_x = rc.right() - 8.0 - each;
        let now_x = then_x - each;
        let done = self.taken.is_some();
        let (first, second) = if done {
            (
                // i18n: Import DDM settings, once done, column title: how the setting was
                t("Before"),
                // i18n: Import DDM settings, column title: how the setting is on this computer
                t("Now"),
            )
        } else {
            (
                t("Now"),
                // i18n: Import DDM settings, column title: how the setting would be, as the file has it
                t("New"),
            )
        };
        let head = Rect::from_min_size(rc.min, vec2(rc.width(), HEAD));
        p.rect_filled(winui::rect(head), 0.0, LIST_HEAD());
        let base = head.top() + 14.0;
        // i18n: Import DDM settings, column title: the setting's name
        winui::text_fit(&p, name_x, base, t("Setting"), LIGHT_TEXT(), now_x - 8.0);
        winui::text_fit(&p, now_x, base, first, LIGHT_TEXT(), then_x - 8.0);
        winui::text_fit(&p, then_x, base, second, LIGHT_TEXT(), rc.right());
        self.list.name = t("Import DDM settings");
        let body = Rect::from_min_max(pos2(rc.left(), head.bottom()), rc.max);
        let (rows, changes) = (&self.rows, &self.changes);
        let mut toggle = None;
        let ev = winui::row_list(
            ui,
            "settings-import",
            winui::rect(body),
            rows.len(),
            ROW,
            &mut self.list,
            |ui, clip, k, row, look| {
                let base = row.top() + 14.0;
                let glyph = pos2(row.left() + 6.0, row.top() + 3.0);
                let i = match rows[k] {
                    Row::Change(i) => i,
                    Row::Page(page) => {
                        let shown = as_listed(page);
                        if done {
                            text(clip, glyph.x, base, &shown, look.ink);
                        } else {
                            let of = |c: &&Change| c.named.page == page;
                            let all = changes.iter().filter(of).count();
                            let on = changes.iter().filter(of).filter(|c| c.taken).count();
                            let mut ticked = on == all;
                            if winui::row_check(ui, clip, glyph, &mut ticked, &shown, ("set", k)) {
                                toggle = Some(k);
                            }
                            if on > 0 && on < all {
                                winui::row_check_mixed(clip, glyph);
                            }
                            text(clip, name_x, base, &shown, look.ink);
                        }
                        let (from, to) = (row.left() + 4.0, row.right() - 4.0);
                        let line = row.bottom() - 1.0;
                        winui::fill_l(clip, from, line, to, line, LIST_LINE());
                        look.name = shown;
                        return;
                    }
                };
                let c = &changes[i];
                let name = as_listed(c.named.name);
                let quiet = if look.selected { look.ink } else { MUTED() };
                // Doubtful and not ticked: its value stands out.
                let new = match c.doubt {
                    Some(Doubt::NoSuchPlace) if !look.selected && !done => ERROR(),
                    _ => look.ink,
                };
                let mut left = glyph.x + 12.0;
                if !done {
                    let mut on = c.taken;
                    let at = glyph + vec2(18.0, 0.0);
                    if winui::row_check(ui, clip, at, &mut on, &name, ("set", k)) {
                        toggle = Some(k);
                    }
                    left = at.x + 19.0;
                }
                let key = c.named.key;
                winui::fit(ui, clip, left, base, &name, look.ink, now_x - 8.0, (key, 0));
                winui::fit(ui, clip, now_x, base, &c.now, quiet, then_x - 8.0, (key, 1));
                let end = row.right() - 4.0;
                winui::fit(ui, clip, then_x, base, &c.then, new, end, (key, 2));
                look.name = format!("{name}: {}, {}", c.now, c.then);
            },
        );
        if ev.focused {
            let rows = &self.rows;
            let changes = &self.changes;
            self.list
                .type_to(ui, "settings-import", rows.len(), |k| match rows[k] {
                    Row::Page(page) => as_listed(page),
                    Row::Change(i) => as_listed(changes[i].named.name),
                });
        }
        if done {
            return;
        }
        if let Some(k) = toggle.or(ev.space).or(ev.double_clicked) {
            self.toggle(k);
        }
    }

    /// Row `k`'s tick: a page's is all of its settings'.
    fn toggle(&mut self, k: usize) {
        match self.rows.get(k) {
            Some(Row::Change(i)) => self.changes[*i].taken = !self.changes[*i].taken,
            Some(Row::Page(page)) => {
                let page = *page;
                let of = |c: &&mut Change| c.named.page == page;
                let on = self
                    .changes
                    .iter()
                    .any(|c| c.named.page == page && !c.taken);
                for c in self.changes.iter_mut().filter(of) {
                    c.taken = on;
                }
            }
            None => {}
        }
    }

    /// The file's locked part: its password, in a line at English `y`.
    fn locked(&mut self, ui: &mut Ui, o: Pos2, y: f32, w: f32) {
        let p = ui.painter().clone();
        // i18n: Import DDM settings: label before a password box: the file also has passwords, locked with the password chosen when it was saved
        let label = t("Its passwords and sign-ins are locked. Password:");
        // i18n: Import DDM settings: button: opens the file's locked passwords with the password typed
        let unlock = crate::i18n::mark("Unlock");
        let (button_x, room) =
            winui::button_row(&p, &[(unlock, w - 94.0, 80.0)], 10.0, 14.0, 130.0)[0];
        let box_w = 150.0;
        let (label, ink) = match self.wrong {
            // i18n: Import DDM settings: the password typed doesn't open the file's locked part
            Some(Closed::WrongPassword) => (t("Wrong password. Type it again:"), ERROR()),
            // i18n: Import DDM settings: the file's locked passwords are damaged or written in another way
            Some(Closed::Unreadable) => (t("DDM can't read the locked passwords."), ERROR()),
            None => (label, LIGHT_TEXT()),
        };
        let box_x = button_x - 8.0 - box_w;
        let end = o.x + box_x - 8.0;
        winui::fit(
            ui,
            &p,
            o.x + 14.0,
            o.y + y + 15.0,
            label,
            ink,
            end,
            "set-lock",
        );
        let free = self.opening.is_none() && self.wrong != Some(Closed::Unreadable);
        let rc = r(o, box_x, y, box_w, 21.0);
        let typed = winui::password_light(ui, rc, &mut self.password, free);
        if typed.changed() {
            self.wrong = None;
        }
        let kind = if free && !self.password.is_empty() {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        let rc = r(o, button_x, y - 1.0, room, 23.0);
        let pressed = winui::button_light(ui, rc, unlock, kind, false).clicked();
        // Enter in the box opens the lock, not the dialog's button.
        let entered = (typed.has_focus() || typed.lost_focus())
            && !self.password.is_empty()
            && winui::take_key(ui, egui::Key::Enter);
        if free && (pressed || entered) {
            let (file, live) = (self.file.clone(), self.live.clone());
            let password = self.password.clone();
            self.opening = Some(Coming::ask(ui.ctx(), move || {
                let file = file.open(&password)?;
                let changes = settingsfile::changes(&live, &file);
                Ok((file, changes))
            }));
        }
        if let Some(answer) = self
            .opening
            .as_ref()
            .and_then(|c| c.get(|| Err(Closed::Unreadable)))
        {
            self.opening = None;
            match answer {
                Ok((file, changes)) => self.opened(file, changes),
                Err(e) => {
                    self.wrong = Some(e);
                    typed.request_focus();
                }
            }
        }
    }

    /// The locked part is open: its settings join the list, the ticks made so far kept.
    fn opened(&mut self, file: File, changes: Vec<Change>) {
        let was = std::mem::replace(&mut self.changes, changes);
        for c in &mut self.changes {
            if let Some(w) = was.iter().find(|w| w.named.key == c.named.key) {
                c.taken = w.taken;
            }
        }
        self.file = file;
        self.password.clear();
        self.wrong = None;
        self.arrange();
    }

    fn buttons(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        size: egui::Vec2,
        ask: &mut Option<Ask>,
    ) -> Outcome<()> {
        let p = ui.painter().clone();
        let (w, top) = (size.x, size.y - 36.0);
        let at = |(x, w): (f32, f32)| r(o, x, top, w, 23.0);
        if let Some(now) = &self.taken {
            // i18n: button in Import DDM settings, once done: the settings go back to what they were
            let undo = crate::i18n::mark("Undo");
            let [undo_at, close_at] = winui::button_row(
                &p,
                &[
                    (undo, w - 14.0 - 90.0 - 10.0 - 90.0, 90.0),
                    ("Close", w - 14.0 - 90.0, 90.0),
                ],
                10.0,
                14.0,
                200.0,
            )[..] else {
                unreachable!("two buttons")
            };
            if winui::button_light(ui, at(undo_at), undo, ButtonKind::Normal, false).clicked() {
                *ask = Some(Ask::Put {
                    from: now.clone(),
                    to: self.live.clone(),
                });
            }
            let close = at(close_at);
            let close = winui::button_light(ui, close, "Close", ButtonKind::Default, false);
            if close.clicked() || winui::enter_pressed(ui) || winui::escape_pressed(ui) {
                return Outcome::Closed;
            }
            return Outcome::Open;
        }
        let n = self.ticked();
        // i18n: button in Import DDM settings: takes over the settings ticked; {n} is how many
        let change = tn(n as u64, "Change {n} setting", "Change {n} settings");
        let all = self.ticked() == self.changes.len() && n > 0;
        let tick = if all {
            // i18n: button in a list with check boxes: unticks all of them
            crate::i18n::mark("Untick all")
        } else {
            crate::i18n::mark("Tick all")
        };
        let [tick_at, change_at, cancel_at] = winui::button_row(
            &p,
            &[
                (tick, 14.0, 90.0),
                (&change, w - 14.0 - 90.0 - 10.0 - 150.0, 150.0),
                ("Cancel", w - 14.0 - 90.0, 90.0),
            ],
            10.0,
            14.0,
            240.0,
        )[..] else {
            unreachable!("three buttons")
        };
        let some = |yes: bool, kind| if yes { kind } else { ButtonKind::Disabled };
        let kind = some(!self.changes.is_empty(), ButtonKind::Normal);
        if winui::button_light(ui, at(tick_at), tick, kind, false).clicked() {
            for c in &mut self.changes {
                c.taken = !all;
            }
        }
        let kind = some(n > 0 && self.opening.is_none(), ButtonKind::Default);
        let pressed = winui::button_light(ui, at(change_at), &change, kind, false).clicked();
        let enter = winui::enter_pressed(ui);
        if (pressed || enter) && kind != ButtonKind::Disabled {
            *ask = Some(Ask::Put {
                from: self.live.clone(),
                to: Box::new(settingsfile::with(&self.live, &self.changes)),
            });
        }
        let cancel = at(cancel_at);
        let cancel = winui::button_light(ui, cancel, "Cancel", ButtonKind::Normal, false);
        if cancel.clicked() || winui::escape_pressed(ui) {
            return Outcome::Closed;
        }
        Outcome::Open
    }

    /// Whether the settings were taken over (the next Put is their undoing).
    pub fn is_done(&self) -> bool {
        self.taken.is_some()
    }

    /// The settings a put replaces are `live` now (they may have changed since the file was
    /// read): what Undo goes back to.
    pub fn replaces(&mut self, live: &Settings) {
        *self.live = live.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn review() -> Review {
        let there = Settings {
            max_connections: 4,
            dns_mode: 2,
            ftp_passive: !Settings::default().ftp_passive,
            extract_auto: true,
            ..Settings::default()
        };
        let text = settingsfile::export(&there, None).unwrap();
        let file = settingsfile::read(&text).unwrap();
        let live = Box::new(Settings::default());
        let changes = settingsfile::changes(&live, &file);
        Review::new("ddm-settings.json".into(), file, changes, live)
    }

    #[test]
    fn a_page_ticks_its_settings() {
        let mut v = review();
        // The DNS waits to be ticked; its page's box ticks it with the rest, then none.
        let page = |v: &Review| {
            v.rows
                .iter()
                .position(|r| matches!(r, Row::Page("Connection")))
                .unwrap()
        };
        let on = |v: &Review| -> Vec<bool> {
            v.changes
                .iter()
                .filter(|c| c.named.page == "Connection")
                .map(|c| c.taken)
                .collect()
        };
        assert_eq!(on(&v), [true, false]);
        let k = page(&v);
        v.toggle(k);
        assert_eq!(on(&v), [true, true]);
        v.toggle(k);
        assert_eq!(on(&v), [false, false]);
        assert_eq!(v.ticked(), 2);
        assert!(v.doubts().is_some());
    }

    #[test]
    fn what_was_changed_stays_listed() {
        let mut v = review();
        let n = v.ticked();
        let now = settingsfile::with(&v.live, &v.changes);
        v.took(&now);
        assert!(v.is_done());
        assert_eq!(v.changes.len(), n);
        assert_eq!(now.dns_mode, Settings::default().dns_mode);
        assert!(now.extract_auto);
    }
}
