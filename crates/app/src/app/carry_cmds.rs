//! An unfinished download taken to another computer (`mdm_engine::carry`): Export unfinished
//! download... writes what came in of it to one file, and Tasks → Import → Unfinished download...
//! there puts it in the list, where Resume goes on with it.

use super::*;
use mdm_engine::carry::{self, NotCarried, Notes, Pack};

/// What is written or read, and its answer to come from its thread.
#[derive(Default)]
pub(super) struct Carrying {
    /// The download whose file the Save As box is asked for.
    asked: Option<u64>,
    /// By the download's number.
    under_way: Vec<(u64, Way, Answer)>,
}

/// How it went, from its thread; why not, else.
type Answer = std::sync::mpsc::Receiver<Result<(), String>>;

enum Way {
    /// Written to this file.
    Out(PathBuf),
    In,
}

impl Carrying {
    pub(super) fn busy(&self) -> bool {
        !self.under_way.is_empty()
    }

    /// Whether download `id`'s data is being written or read now.
    pub(super) fn has(&self, id: u64) -> bool {
        self.under_way.iter().any(|(i, ..)| *i == id)
    }
}

/// A pack chosen: its file, what is in it, and where the download goes; or why it can't be used.
type Chosen = Result<(PathBuf, Pack, PathBuf), String>;

/// Whether what came in of it can be taken along: one file DDM's engine fetches, stopped. What a
/// form answered can't be asked for again without the form.
pub(super) fn can_be_packed(i: &Item) -> bool {
    i.status != Status::Complete
        && i.downloaded > 0
        && i.data_can_move()
        && i.ed2k.is_none()
        && i.context.post.is_none()
        && mdm_engine::supported(&i.url)
}

/// Why it wasn't written or read, in words.
fn said(e: NotCarried) -> String {
    use crate::i18n::t;
    match e {
        // i18n: why an unfinished download couldn't be exported: it is downloading now
        NotCarried::Running => t("it is being downloaded").to_owned(),
        // i18n: why an unfinished download couldn't be imported: another download or file has its name in that folder
        NotCarried::Taken => t("a file of its name is there").to_owned(),
        // i18n: why an unfinished download couldn't be exported: no part of it is on the disk
        NotCarried::Nothing => t("nothing of it has been downloaded").to_owned(),
        NotCarried::NotAPack => {
            // i18n: why a file couldn't be imported: it isn't one that "Export unfinished download..." wrote
            t("it is not a file that DDM exported").to_owned()
        }
        // i18n: why an exported download's file couldn't be imported
        NotCarried::Damaged => t("the file is damaged, or not all of it was copied").to_owned(),
        NotCarried::NoSpace { needed, free } => {
            crate::errors::describe(&mdm_engine::Error::NoSpace { needed, free })
        }
        NotCarried::Io(e) => {
            crate::errors::describe(&mdm_engine::Error::Io(std::sync::Arc::new(e)))
        }
        NotCarried::State(e) => e,
    }
}

impl App {
    /// Export unfinished download...: where its file goes is asked for.
    pub(super) fn export_unfinished(&mut self, id: u64) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        if !can_be_packed(item) || self.waits_for_files(id) {
            return;
        }
        let name = format!("{}.{}", item.file_name, carry::EXTENSION);
        // i18n: title of a file dialog and of messages: what came in of an unfinished download is saved as a file, to go on with it on another computer
        let title = crate::i18n::t("Export unfinished download").to_owned();
        // i18n: the kind of file that holds an unfinished download, in a file dialog
        let kind = crate::i18n::t("Unfinished downloads").to_owned();
        self.carrying.asked = Some(id);
        winui::start_pick(&self.ui_ctx, "app-pack-save", move || {
            // Off-screen test runs have no file dialog to answer.
            if let Some(path) =
                std::env::var_os("MDM_TEST_EXPORT_TO").filter(|_| crate::offscreen())
            {
                return Some(PathBuf::from(path));
            }
            rfd::FileDialog::new()
                .set_title(title)
                .add_filter(kind, &[carry::EXTENSION])
                .set_file_name(name)
                .save_file()
        });
    }

    /// Tasks → Import → Unfinished download...: the file, then the folder it goes to.
    pub(super) fn import_unfinished(&mut self) {
        // i18n: title of file dialogs and of messages: an unfinished download brought from another computer
        let title = crate::i18n::t("Import an unfinished download").to_owned();
        // i18n: title of a folder dialog: where the unfinished download being imported is saved
        let folder = crate::i18n::t("Folder to download it to").to_owned();
        let kind = crate::i18n::t("Unfinished downloads").to_owned();
        let (settings, downloads) = (self.settings.clone(), self.downloads.clone());
        winui::start_pick_for::<Chosen>(&self.ui_ctx, "app-pack-open", move || {
            let test = |name: &str| std::env::var_os(name).filter(|_| crate::offscreen());
            let file = match test("MDM_TEST_IMPORT_FROM") {
                Some(path) => PathBuf::from(path),
                None => rfd::FileDialog::new()
                    .set_title(title)
                    .add_filter(kind, &[carry::EXTENSION])
                    .pick_file()?,
            };
            let pack = match carry::look(&file) {
                Ok(p) => p,
                Err(e) => return Some(Err(said(e))),
            };
            let category = Category::of_download(&pack.name, &[Some(pack.url().as_str())]);
            let usual = settings.category_dir(category, &downloads);
            let dir = match test("MDM_TEST_MOVE_TO") {
                Some(path) => PathBuf::from(path),
                None => rfd::FileDialog::new()
                    .set_title(folder)
                    .set_directory(usual)
                    .pick_folder()?,
            };
            let to = place_in(&dir, &pack.name, &mut Default::default());
            Some(Ok((file, pack, to)))
        });
    }

    /// Those dialogs answered, and what was written or read since.
    pub(super) fn poll_carried(&mut self, ctx: &egui::Context) {
        if let Some(to) = winui::picked(ctx, "app-pack-save")
            && let Some(id) = self.carrying.asked.take()
        {
            self.pack_to(id, to);
        }
        match winui::picked_for::<Chosen>(ctx, "app-pack-open") {
            Some(Ok((file, pack, to))) => self.unpack_from(file, pack, to),
            Some(Err(why)) => self.not_imported(&why),
            None => {}
        }
        let mut done = Vec::new();
        self.carrying
            .under_way
            .retain_mut(|(id, way, rx)| match rx.try_recv() {
                Ok(r) => {
                    done.push((*id, std::mem::replace(way, Way::In), r));
                    false
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => true,
                Err(_) => false,
            });
        for (id, way, r) in done {
            match (way, r) {
                (Way::Out(to), Ok(())) => self.exported(id, &to),
                (Way::Out(_), Err(why)) => {
                    self.notice = Some((
                        crate::i18n::mark("Export unfinished download"),
                        crate::i18n::fmt(
                            // i18n: {error} says why the unfinished download's file wasn't written
                            crate::i18n::t("The download could not be exported: {error}"),
                            &[("error", &why)],
                        ),
                    ));
                }
                (Way::In, Ok(())) => {}
                (Way::In, Err(why)) => {
                    // Nothing of it is here: its row goes again.
                    self.start_moved.remove(&id);
                    self.remove_downloads_as(&[id], |_| None);
                    self.not_imported(&why);
                }
            }
            if let Some(show) = self.start_moved.remove(&id) {
                self.start(id, show);
            }
        }
    }

    fn pack_to(&mut self, id: u64, to: PathBuf) {
        let Some(item) = self.item(id).filter(|i| can_be_packed(i)) else {
            return;
        };
        let notes = Notes {
            referer: item.context.referer.clone(),
            page: item.page.clone(),
            description: item.description.clone(),
        };
        let (dest, name, out) = (item.dest.clone(), item.file_name.clone(), to.clone());
        // i18n: event log entry: what came in of the download is being saved as a file for another computer
        item.note(crate::i18n::t("Exporting what was downloaded..."));
        self.carry(id, Way::Out(to), move || {
            carry::pack(&dest, &name, notes, &out).map_err(said)
        });
    }

    fn exported(&mut self, id: u64, to: &std::path::Path) {
        let at = crate::i18n::ltr(&to.display().to_string());
        if let Some(item) = self.item(id) {
            item.note(crate::i18n::fmt(
                // i18n: event log entry, past tense: what came in of the download was saved as a file for another computer; {path} is that file
                crate::i18n::t("Exported to {path}"),
                &[("path", &at)],
            ));
        }
        dialogs::tell(
            crate::i18n::mark("Export unfinished download"),
            crate::i18n::fmt(
                // i18n: {path} is the file written; "Tasks → Import → Unfinished download" names the menu's items
                crate::i18n::t(
                    "What was downloaded so far is in {path}.\n\nCopy that file to the other computer and choose Tasks → Import → Unfinished download there. Passwords and the browser's sign-ins are not in it: a site that needs them asks there again.",
                ),
                &[("path", &at)],
            ),
        );
    }

    fn not_imported(&mut self, why: &str) {
        self.notice = Some((
            crate::i18n::mark("Import an unfinished download"),
            crate::i18n::fmt(
                // i18n: {error} says why the file of an unfinished download couldn't be used
                crate::i18n::t("The download could not be imported: {error}"),
                &[("error", why)],
            ),
        ));
    }

    /// In the list at once, stopped; one started before its data is here waits for it.
    fn unpack_from(&mut self, file: PathBuf, pack: Pack, to: PathBuf) {
        let url = pack.url().clone();
        let category = Category::of_download(&pack.name, &[Some(url.as_str())]);
        let context = ipc::Command {
            url: Some(url.to_string()),
            referer: pack.notes.referer.clone(),
            ..Default::default()
        };
        let mark = mark_hook(&url, context.referer.as_deref());
        let id = self.push_item(
            url,
            to.clone(),
            category,
            pack.notes.description.clone(),
            Some(pack.size()),
            None,
            context,
            // i18n: where a download came from, after "Added" in its event log: a file exported by DDM on another computer
            crate::i18n::mark("from another computer"),
        );
        if let Some(item) = self.item(id) {
            item.status = Status::Stopped;
            item.downloaded = pack.downloaded();
            // From another computer's file: a page's address or nothing.
            item.page = (pack.notes.page.clone()).filter(|p| model::web_address(p));
        }
        self.selection.set(id);
        self.carry(id, Way::In, move || {
            carry::unpack(&file, &to, Some(&mark))
                .map(|_| ())
                .map_err(said)
        });
    }

    fn carry(
        &mut self,
        id: u64,
        way: Way,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        static LINE: crate::launch::Line = crate::launch::Line::new("carry", 1);
        let (tx, rx) = std::sync::mpsc::channel();
        LINE.add(move || {
            let _ = tx.send(work());
        });
        self.carrying.under_way.push((id, way, rx));
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only what DDM's own engine stopped part-way, and nothing a form answered.
    #[test]
    fn what_can_be_taken_along() {
        let item = |url: &str| {
            let mut i = Item::new(
                1,
                url.parse().unwrap(),
                PathBuf::from("dl").join("a.bin"),
                Category::General,
            );
            i.status = Status::Stopped;
            i.downloaded = 5;
            i
        };
        assert!(can_be_packed(&item("https://files.test/a.bin")));
        assert!(can_be_packed(&item("ftp://files.test/a.bin")));
        let mut none = item("https://files.test/a.bin");
        none.downloaded = 0;
        let mut done = item("https://files.test/a.bin");
        done.status = Status::Complete;
        let mut form = item("https://files.test/a.bin");
        form.context.post = Some("a=1".into());
        for i in [none, done, form] {
            assert!(!can_be_packed(&i));
        }
    }
}
