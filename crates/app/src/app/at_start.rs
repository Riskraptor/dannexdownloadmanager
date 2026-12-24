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
        if !self.hidden {
            let folders = self.folders_saved_in();
            self.ask_beside(move || Beside::NoSaving(cant_save(folders)));
            self.ask_beside(|| Beside::OwnFiles(crate::ownfiles::wrong()));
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

    /// The folders downloads go to, each once: General's first, which the others lie in unless
    /// they have one of their own.
    fn folders_saved_in(&self) -> Vec<(Category, PathBuf)> {
        let mut folders: Vec<(Category, PathBuf)> = Vec::new();
        for c in Category::all() {
            let dir = self.settings.category_dir(c, &self.downloads);
            if !folders.iter().any(|(_, d)| *d == dir) {
                folders.push((c, dir));
            }
        }
        folders
    }

    /// Files of DDM's own are missing or damaged: said once, and again when others are.
    pub(super) fn own_files_wrong(&mut self, wrong: &[PathBuf]) {
        let names: Vec<String> = wrong.iter().map(|f| f.display().to_string()).collect();
        let now = names.join("\n");
        if now == self.settings.files_told {
            return;
        }
        self.settings.files_told = now;
        self.dirty = true;
        if names.is_empty() {
            return;
        }
        tracing::warn!("files of DDM's own are missing or damaged: {names:?}");
        let shown: Vec<String> = names.iter().map(|n| crate::i18n::ltr(n)).collect();
        dialogs::tell(
            // i18n: title of the message at start when some of the files DDM was installed with are gone
            crate::i18n::mark("DDM's files"),
            crate::i18n::fmt(
                // i18n: message at start; {files} = the paths of the files, one per line; {site} = the address of DDM's website
                crate::i18n::t(
                    "Some of the files DDM was installed with are missing or damaged:\n{files}\n\nAn antivirus program may have taken them away, or an update was cut short. Download DDM from {site} and install it again: your downloads and settings stay.",
                ),
                &[
                    ("files", &shown.join("\n")),
                    ("site", &crate::i18n::ltr(crate::help::SITE)),
                ],
            ),
        );
    }

    /// A folder downloads go to takes no files: said at start, with another one to choose, not
    /// when the next download fails.
    pub(super) fn no_saving(&mut self, trouble: Option<(Category, PathBuf, String)>) {
        let Some((category, folder, why)) = trouble else {
            return;
        };
        tracing::warn!("the folder of {category:?} takes no files: {why}");
        let text = crate::i18n::fmt(
            // i18n: question at start: downloads of the category {category} are saved in {folder}, and the system won't let DDM write there; {why} = the system's reason ("Access is denied")
            crate::i18n::t(
                "DDM can't save files in {folder}, the folder of {category}: {why}.\nChoose another folder now?",
            ),
            &[
                ("folder", &crate::i18n::ltr(&folder.display().to_string())),
                ("category", &category.shown()),
                ("why", &why),
            ],
        );
        // i18n: title of the question at start when DDM can't write in the folder downloads go to
        let question = dialogs::Confirm::new(crate::i18n::mark("Can't save downloads"), text);
        self.cant_save = Some((category, Some(question)));
    }

    /// That question's answer, then the folder chosen: the category's from now on.
    pub(super) fn cant_save_answer(&mut self, ctx: &egui::Context) {
        const PICK: &str = "cant-save-folder";
        let Some((category, question)) = &mut self.cant_save else {
            return;
        };
        match question.as_mut().map(|q| q.show(ctx)) {
            Some(Outcome::Open) => return,
            Some(Outcome::Closed) => {
                self.cant_save = None;
                return;
            }
            Some(Outcome::Done(())) => {
                *question = None;
                let title = crate::i18n::t("Select a folder").to_owned();
                crate::winui::start_pick(ctx, PICK, move || {
                    rfd::FileDialog::new().set_title(title).pick_folder()
                });
            }
            None => {}
        }
        if let Some(dir) = crate::winui::picked(ctx, PICK) {
            let dir = dir.display().to_string();
            self.settings.set_category_dir(*category, Some(dir));
            self.cant_save = None;
            self.dirty = true;
        }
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
    let place = |i: &Item| (i.url.to_string(), i.dest.clone());
    let mut there: std::collections::HashSet<_> = items.iter().map(place).collect();
    for mut i in back {
        if !there.insert(place(&i)) {
            continue;
        }
        i.id = *next_id;
        *next_id += 1;
        items.push(i);
    }
}

/// The first of `folders` that takes no files, and why. General's always counts; another's isn't
/// there while its drive isn't connected, which the download says when it comes to that. Asks
/// the drives: beside the window.
pub(super) fn cant_save(folders: Vec<(Category, PathBuf)>) -> Option<(Category, PathBuf, String)> {
    folders.into_iter().find_map(|(c, dir)| {
        let e = mdm_engine::disk::takes_files(&dir).err()?;
        let away = e.kind() == std::io::ErrorKind::NotFound && c != Category::General;
        (!away).then(|| (c, dir, crate::errors::io(&e)))
    })
}
