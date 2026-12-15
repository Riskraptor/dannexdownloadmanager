//! The Library's side of the main window (crate::library): its node in the Categories tree
//! (how many wait in Continue watching), its view in the list's place, its look at the
//! downloads at every tick, and its commands: play from where it was left with what follows it
//! (its show's episodes, its album's tracks), from the start, the watched marks, its folder.

use super::*;

use crate::library::{LibCmd, Media};

impl App {
    /// At every tick: the Library's look at the downloads and the player's memory (never in a
    /// run without a window).
    pub(super) fn library_tick(&mut self) {
        if self.headless {
            return;
        }
        self.library_take_recheck();
        let shown = self.view == View::Library && !self.hidden;
        self.library.tick(&self.ui_ctx, &self.items, shown);
    }

    /// The Library's node, after Finished: its count is how many wait in Continue watching.
    pub(super) fn library_tree_row(
        &self,
        rows: &mut Vec<(TreeRow<'static>, Option<View>, Branch)>,
    ) {
        let n = self.library.resume_count();
        rows.push((
            TreeRow {
                level: 0,
                // i18n: the Categories tree's node of the finished videos and music (Continue watching, series, movies, albums)
                label: crate::i18n::mark("Library").into(),
                expander: None,
                selected: self.view == View::Library,
                icon: IconKey::Themed("cat-video", "film"),
                badge: None,
                count: (n > 0).then_some(n),
            },
            Some(View::Library),
            Branch::Leaf,
        ));
    }

    /// The Library in the list's place (`outer`, English), the status strip under it.
    pub(super) fn library_paint(
        &mut self,
        ui: &mut Ui,
        outer: egui::Rect,
        frame: (Pos2, f32, f32),
        chosen: &mut Option<(Cmd, Option<u64>)>,
    ) {
        let (o, w, h) = frame;
        // No download is selected behind it (Delete, Move/Rename act on none).
        self.selection.retain(&[]);
        if let Some(c) = self.library.paint(ui, outer) {
            *chosen = Some((Cmd::Library(c), None));
        }
        let snap = self.library.snapshot();
        if !snap.media.is_empty() {
            crate::instant::result_once("the Library's tiles drawn");
        }
        let downloads = snap.downloads;
        if self.status_strip(ui, o, w, h, downloads) {
            *chosen = Some((Cmd::ClearFilters, None));
        }
    }

    /// A command of the Library's.
    pub(super) fn library_cmd(&mut self, c: LibCmd) {
        let snap = self.library.snapshot();
        let media = |id: u64| snap.get(id).cloned();
        match c {
            LibCmd::Open => self.view = View::Library,
            LibCmd::Play(id) => {
                if let Some(at) = snap.by_id.get(&id).copied() {
                    self.library_play(&snap, at, false);
                }
            }
            LibCmd::StartOver(id) => {
                if let Some(at) = snap.by_id.get(&id).copied() {
                    self.library_play(&snap, at, true);
                }
            }
            LibCmd::Watched(id, on) => {
                if let Some(m) = media(id) {
                    self.library.mark(&m.key, on);
                }
            }
            LibCmd::Forget(id) => {
                if let Some(m) = media(id) {
                    self.library.forget(&m.key);
                }
            }
            LibCmd::Folder(id) => {
                if let Some(m) = media(id) {
                    crate::dialogs::show_in_folder(&m.path);
                }
            }
        }
    }

    /// Play media `at` of `snap` in the Dannex Player from where it was left (`fresh`: from its
    /// start, its place forgotten first), with what follows it. Its file is looked at beside the
    /// window first: one gone is said, and the Library looks at its files again.
    pub(super) fn library_play(&mut self, snap: &crate::library::Snapshot, at: usize, fresh: bool) {
        let (list, start) = snap.playlist_for(at);
        let first = &snap.media[at];
        let entries: Vec<player::Entry> = list.iter().map(|&i| entry(&snap.media[i])).collect();
        let (item, path, key) = (first.item, first.path.clone(), first.key.clone());
        let label = first.name();
        tracing::info!(
            "library: plays {} file(s), from the {} ({})",
            entries.len(),
            if start == 0 { "first" } else { "middle" },
            if fresh {
                "from its start"
            } else {
                "where it was left"
            }
        );
        let ctx = self.ui_ctx.clone();
        let gone_tx = self.library_recheck_sender();
        crate::launch::blocking(&self.rt, move || {
            if !path.is_file() {
                player::failed(
                    item,
                    // i18n: message when the Library's Play finds the file gone from the disk (moved or deleted)
                    crate::i18n::t("The file is gone.").to_owned(),
                    &ctx,
                );
                gone_tx();
                return;
            }
            if fresh && let Some(dir) = player::memory::folder() {
                let _ = player::memory::Memory::edit(&dir, |m| {
                    m.places.remove(&key);
                });
            }
            player::play(
                player::Plan {
                    item,
                    label,
                    entries,
                    start,
                    torrent: None,
                    remote: None,
                    watch: false,
                },
                &ctx,
            );
        });
    }

    /// What tells the Library, from any thread, that a file was found gone: the next tick asks
    /// it to look at its files again.
    fn library_recheck_sender(&self) -> impl FnOnce() + Send + 'static {
        let ctx = self.ui_ctx.clone();
        move || {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("library-recheck"), true));
            ctx.request_repaint();
        }
    }

    /// A file found gone since the last tick: the Library looks at its files again.
    fn library_take_recheck(&mut self) {
        let asked = self
            .ui_ctx
            .data_mut(|d| d.remove_temp::<bool>(egui::Id::unique("library-recheck")))
            .unwrap_or(false);
        if asked {
            self.library.recheck();
        }
    }

    /// `/show library` (`:sample` with made-up entries; `:movies`, `:series`, `:music`,
    /// `:videos`, `:podcasts` the All view filtered so; `:resume` Continue watching whole; `:show`
    /// the first show's page; off-screen test copies: `:play`, Continue watching's first played).
    pub(super) fn library_show(&mut self, tab: &str) {
        use crate::library::{Filter, Page};
        self.view = View::Library;
        let filter = match tab {
            "sample" => {
                self.library.show_sample();
                None
            }
            // Its loading states (screenshots): before its first look, the sample's thumbnails
            // on their way, the player starting the first file of Continue watching.
            "looking" | "thumbs" | "starting" => {
                self.library.show_loading(tab);
                None
            }
            "all" => Some(Filter::All),
            "movies" => Some(Filter::Movies),
            "series" => Some(Filter::Series),
            "music" => Some(Filter::Music),
            "videos" => Some(Filter::Videos),
            "podcasts" => Some(Filter::Podcasts),
            "resume" => {
                self.library.go(Page::Resume);
                None
            }
            "show" => {
                let snap = self.library.snapshot();
                if let Some(s) = snap.shelves.series.first() {
                    self.library.go(Page::Show(s.key.clone()));
                }
                None
            }
            "play" if crate::offscreen() => {
                let snap = self.library.snapshot();
                match snap.shelves.resume.first() {
                    Some(&at) => self.library_play(&snap, at, false),
                    None => tracing::warn!("library: nothing in Continue watching to play"),
                }
                None
            }
            _ => None,
        };
        if let Some(f) = filter {
            self.library.filter(f);
        }
    }
}

/// The player's entry for `m`: from the disk, with a torrent's subtitle files.
fn entry(m: &Media) -> player::Entry {
    player::Entry {
        from: player::From::Disk(m.path.clone()),
        name: m.name(),
        key: m.key.clone(),
        video: m.video,
        subs: m
            .subs
            .iter()
            .map(|p| player::Sub {
                from: player::From::Disk(p.clone()),
                name: player::sub_name(p),
            })
            .collect(),
    }
}
