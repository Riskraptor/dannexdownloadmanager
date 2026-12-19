//! What DDM does once with the list it read at start: the unfinished downloads' progress looked up
//! on their drives, those that ran when DDM ended without being asked to gone on with, and what
//! there is to say about the list itself and about the folders. And its earlier copies, which
//! downloads are brought back from.

use super::*;

impl App {
    /// At the first tick. Nothing here waits for a disk: a folder on a network drive that is off
    /// held the window back for 20 s when the list was read with its downloads' progress.
    pub(super) fn after_load(&mut self) {
        let Some(was) = self.interrupted.take() else {
            return;
        };
        for looks in store::looks(&self.items) {
            self.ask_beside(move || Beside::Progress(store::look_up(&looks)));
        }
        // Said where the person sees it: a start into the notification area leaves it for later.
        if !self.hidden
            && let Some(api) = crate::renderer::stopped_before()
        {
            dialogs::tell(
                crate::i18n::mark("Draw with"),
                crate::i18n::fmt(
                    // i18n: message at start after DDM froze or crashed inside the graphics card's driver, or lost the card twice, while drawing its windows with {name} (Direct3D, Vulkan, Metal or OpenGL); "View → Draw with" is a menu
                    crate::i18n::t(
                        "The graphics card's driver stopped while {name} drew DDM's windows, so another way draws them now. A newer driver from the card's maker may help. To go back: View → Draw with.",
                    ),
                    &[("name", api.name())],
                ),
            );
        }
        let now = chrono::Utc::now().timestamp();
        if was.go_on(now) {
            store::going_on(now);
            self.go_on_as_before(&was);
        }
    }

    /// Start the downloads and queues that ran when DDM ended, as they were: quietly, no window
    /// of theirs opened.
    fn go_on_as_before(&mut self, was: &store::Interrupted) {
        tracing::info!(
            "going on with {} download(s) and {} queue(s) that ran when DDM ended",
            was.running.len(),
            was.queues.len()
        );
        for &id in &was.running {
            let Some(item) = self.item(id).filter(|i| i.can_start()) else {
                continue;
            };
            // i18n: a download's log: DDM ended in the middle of it (a crash, a power cut, an update) and, started again, goes on with it by itself
            item.note(crate::i18n::t("DDM started again and goes on with it"));
            self.start(id, false);
        }
        for q in &mut self.queues {
            q.running |= was.queues.contains(&q.name);
        }
        self.dirty = true;
    }

    /// What the drives say of unfinished downloads: the bytes there and the size, for those that
    /// haven't started since.
    pub(super) fn progress_found(&mut self, found: Vec<store::Found>) {
        take_progress(&mut self.items, found);
    }

    /// The window about the list read at start, when there is something to say.
    pub(super) fn list_trouble_answer(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.list_trouble else {
            return;
        };
        match d.show(ctx) {
            Outcome::Open => {}
            Outcome::Closed => {
                if let Some(d) = self.list_trouble.take() {
                    d.leave();
                }
            }
            Outcome::Done(()) => {
                let items = self
                    .list_trouble
                    .take()
                    .map(dialogs::ListTrouble::bring_back)
                    .unwrap_or_default();
                self.bring_back(items);
            }
        }
    }

    /// Downloads of another list, into this one: how many weren't in it.
    fn bring_back(&mut self, items: Vec<Item>) -> usize {
        let before = self.items.len();
        add_back(&mut self.items, &mut self.next_id, items);
        for looks in store::looks(&self.items[before..]) {
            self.ask_beside(move || Beside::Progress(store::look_up(&looks)));
        }
        self.dirty = true;
        self.items.len() - before
    }

    /// Tasks → Import → Earlier copy of the list...
    pub(super) fn open_list_copies(&mut self, ctx: &egui::Context) {
        if self.list_copies.is_some() {
            dialogs::raise(ctx, dialogs::dialog_viewport(dialogs::LIST_COPIES));
            return;
        }
        self.list_copies = Some(dialogs::ListCopies::new(self.settings.list_copies));
        self.ask_beside(|| Beside::ListCopies(store::earlier()));
    }

    pub(super) fn list_copies_answer(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.list_copies else {
            return;
        };
        match d.show(ctx) {
            Outcome::Open => {}
            Outcome::Closed => self.list_copies = None,
            Outcome::Done(dialogs::CopyAsk::Keep(on)) => {
                self.settings.list_copies = on;
                self.dirty = true;
            }
            Outcome::Done(dialogs::CopyAsk::Delete(file)) => {
                crate::launch::spawn("list copy", move || {
                    if let Err(e) = std::fs::remove_file(&file) {
                        tracing::warn!("a copy of the list can't be deleted: {e}");
                    }
                });
            }
            Outcome::Done(dialogs::CopyAsk::BringBack(file)) => {
                d.reading = true;
                self.ask_beside(move || Beside::BroughtBack(store::downloads_of(&file)));
            }
        }
    }

    /// The chosen copy's downloads were read: those missing from the list come back.
    pub(super) fn brought_back(&mut self, items: Option<Vec<Item>>) {
        self.list_copies = None;
        // i18n: title of the message after Tasks → Import → Earlier copy of the list... (the window's own title)
        let title = crate::i18n::mark("Earlier copy of the list");
        let text = match items {
            // i18n: Earlier copy of the list: the chosen copy can't be read
            None => crate::i18n::t("That copy can't be read. Choose another one.").to_owned(),
            Some(items) => match self.bring_back(items) {
                // i18n: Earlier copy of the list: there was nothing to bring back
                0 => {
                    crate::i18n::t("Every download of that copy is in the list already.").to_owned()
                }
                // i18n: Earlier copy of the list: {n} downloads were added to the list
                n => crate::i18n::tn(
                    n as u64,
                    "{n} download is back in the list.",
                    "{n} downloads are back in the list.",
                ),
            },
        };
        self.notice = Some((title, text));
    }
}

pub(super) fn take_progress(items: &mut [Item], found: Vec<store::Found>) {
    let found: HashMap<u64, (u64, Option<u64>)> = found
        .into_iter()
        .map(|(id, done, size)| (id, (done, size)))
        .collect();
    for i in items {
        if i.live.is_none()
            && i.status != Status::Complete
            && let Some(&(done, size)) = found.get(&i.id)
        {
            i.downloaded = done;
            i.size = size.or(i.size);
        }
    }
}

/// `back` at the end of `items`, under numbers of their own; one added again meanwhile isn't
/// there twice.
pub(super) fn add_back(items: &mut Vec<Item>, next_id: &mut u64, back: Vec<Item>) {
    for mut i in back {
        if items.iter().any(|o| o.url == i.url && o.dest == i.dest) {
            continue;
        }
        i.id = *next_id;
        *next_id += 1;
        items.push(i);
    }
}
