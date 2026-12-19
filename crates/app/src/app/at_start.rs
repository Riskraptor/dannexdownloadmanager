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
