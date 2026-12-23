//! The disk, asked beside the window (#743) whether each link's file is there already: a file
//! there is marked "On disk" and left unticked.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use super::Grabber;
use crate::model::{Category, category_folder};

/// The thread that looks at the disk, and its answers.
pub(super) struct Disk {
    ask: Sender<(usize, PathBuf)>,
    answers: Receiver<(usize, PathBuf, bool)>,
}

impl Disk {
    fn new(wake: Option<egui::Context>) -> Disk {
        let (ask, questions) = channel::<(usize, PathBuf)>();
        let (tell, answers) = channel();
        let started = std::thread::Builder::new()
            .name("ddm-grabber-disk".into())
            .spawn(move || {
                // Ends when the window is gone (its sender with it).
                while let Ok((i, path)) = questions.recv() {
                    let there = path.is_file();
                    if tell.send((i, path, there)).is_err() {
                        break;
                    }
                    if let Some(ctx) = &wake {
                        ctx.request_repaint();
                    }
                }
            });
        if let Err(e) = started {
            tracing::warn!("link grabber: the disk can't be asked: {e}");
        }
        Disk { ask, answers }
    }
}

impl Grabber {
    /// The category link `i`'s download goes in: its split archive's (one folder for all its
    /// volumes), else its own file type's.
    pub(super) fn category_of(&self, i: usize) -> Category {
        let l = &self.links[i];
        l.set
            .and_then(|s| self.sets.get(s))
            .map(|s| s.category)
            .or_else(|| l.sited())
            .unwrap_or_else(|| Category::of(&l.name))
    }

    /// "Save all to"'s folder, when it is on and has one.
    pub(super) fn save_all_folder(&self) -> Option<PathBuf> {
        let typed = self.save_to.trim();
        (self.save_all && !typed.is_empty()).then(|| crate::dialogs::resolve_path(typed))
    }

    /// Asks the disk about each link whose file may now be elsewhere (its name, its category or
    /// "Save all to" changed), and takes what it answered.
    pub(super) fn ask_disk(&mut self, wake: Option<&egui::Context>) {
        if self.disk_due {
            self.disk_due = false;
            if self.disk.is_none() {
                self.disk = Some(Disk::new(wake.cloned()));
            }
            let all = self.save_all_folder();
            let mut folders: HashMap<Category, PathBuf> = HashMap::new();
            for i in 0..self.links.len() {
                let l = &self.links[i];
                if l.removed || l.known || l.name.is_empty() {
                    continue;
                }
                let dir = match &all {
                    Some(dir) => dir.clone(),
                    None => {
                        // A folder's files stay together, whatever kind each is.
                        let cat = match l.found.inside {
                            Some(_) => Category::General,
                            None => self.category_of(i),
                        };
                        folders
                            .entry(cat)
                            .or_insert_with(|| category_folder(cat, &self.downloads, &self.dirs))
                            .clone()
                    }
                };
                let path = l.found.under(&dir).join(&l.name);
                if l.disk_path.as_ref() != Some(&path) {
                    let l = &mut self.links[i];
                    l.on_disk = None;
                    l.disk_path = Some(path.clone());
                    if let Some(disk) = &self.disk {
                        let _ = disk.ask.send((i, path));
                    }
                }
            }
        }
        let Some(disk) = &self.disk else { return };
        let mut any = false;
        while let Ok((i, path, there)) = disk.answers.try_recv() {
            if let Some(l) = self.links.get_mut(i)
                && l.disk_path.as_ref() == Some(&path)
            {
                l.on_disk = Some(there);
                any = true;
            }
        }
        if any {
            self.changed();
        }
    }
}
