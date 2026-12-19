//! Downloads dragged from the list: onto a queue of the Categories pane (they go to it, in the
//! list's order), onto a category (they become its, their files with them), or, on Windows, out
//! of DDM's window: the finished ones' files then go where they are let go, as from Explorer.

use super::*;

/// How long the pointer rests on a shut branch before it opens, as a tree's do under a drag.
const OPENS_AFTER: Duration = Duration::from_millis(700);

/// What a node of the tree does with downloads let go on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Onto {
    Queue(usize),
    Category(Category),
}

impl Onto {
    fn of(view: View) -> Option<Onto> {
        match view {
            View::Queue(q) => Some(Onto::Queue(q)),
            View::Cat(c) | View::Unfinished(Some(c)) | View::Finished(Some(c)) => {
                Some(Onto::Category(c))
            }
            _ => None,
        }
    }
}

/// Rows on their way, until the button is let go.
pub struct RowDrag {
    /// The selection when the drag began.
    ids: Vec<u64>,
    /// What is under the pointer that takes at least one of them, found at each frame's tree.
    over: Option<Onto>,
    /// The shut branch under the pointer, and since when.
    opening: Option<(Branch, Instant)>,
}

/// Whether the queue takes the download: it isn't there yet, and finished files go to
/// synchronization queues only.
fn queue_takes(q: &Queue, i: &Item) -> bool {
    !q.items.contains(&i.id) && (q.sync || i.status != Status::Complete)
}

/// Whether the download can become the category's: torrents stay in theirs, which holds nothing
/// else.
fn category_takes(c: Category, i: &Item) -> bool {
    let torrent = |c| c == Category::Torrents;
    i.category != c
        && !torrent(c)
        && !torrent(i.category)
        && i.torrent.is_none()
        && i.remote.is_none()
}

/// `ids` as the list shows them (`shown`), those it doesn't show at the end.
fn as_shown(ids: &[u64], shown: &[u64]) -> Vec<u64> {
    let wanted: std::collections::HashSet<u64> = ids.iter().copied().collect();
    let mut out: Vec<u64> = shown
        .iter()
        .copied()
        .filter(|id| wanted.contains(id))
        .collect();
    let there: std::collections::HashSet<u64> = out.iter().copied().collect();
    out.extend(ids.iter().copied().filter(|id| !there.contains(id)));
    out
}

impl App {
    /// The list's rows `ids` began to move.
    pub(super) fn begin_row_drag(&mut self, ids: Vec<u64>) {
        if !ids.is_empty() {
            self.desk.rows = Some(RowDrag {
                ids,
                over: None,
                opening: None,
            });
        }
    }

    /// How many of `ids` would go there.
    fn takes(&self, onto: Onto, ids: &[u64]) -> usize {
        ids.iter()
            .filter_map(|id| self.items.iter().find(|i| i.id == *id))
            .filter(|i| match onto {
                Onto::Queue(q) => self.queues.get(q).is_some_and(|q| queue_takes(q, i)),
                Onto::Category(c) => category_takes(c, i),
            })
            .count()
    }

    /// The tree's rows that take what is dragged; none while nothing is.
    pub(super) fn drop_rows(&self, rows: &[(TreeRow<'_>, Option<View>, Branch)]) -> Vec<bool> {
        let Some(drag) = &self.desk.rows else {
            return Vec::new();
        };
        rows.iter()
            .map(|(_, view, _)| {
                view.and_then(Onto::of)
                    .is_some_and(|onto| self.takes(onto, &drag.ids) > 0)
            })
            .collect()
    }

    /// The tree's row `over` is under the pointer: where a drop would go, and a shut branch
    /// opening after a moment.
    pub(super) fn drag_over_tree(
        &mut self,
        ctx: &egui::Context,
        rows: &[(TreeRow<'_>, Option<View>, Branch)],
        over: Option<usize>,
    ) {
        let takes = self.drop_rows(rows);
        let Some(drag) = &mut self.desk.rows else {
            return;
        };
        let at = over.and_then(|k| rows.get(k).map(|row| (k, row)));
        drag.over = at
            .filter(|(k, _)| takes.get(*k).copied().unwrap_or(false))
            .and_then(|(_, (_, view, _))| view.and_then(Onto::of));
        let shut = at
            .filter(|(_, (row, ..))| row.expander == Some(false))
            .map(|(_, (_, _, branch))| *branch);
        let Some(branch) = shut else {
            drag.opening = None;
            return;
        };
        let since = match drag.opening {
            Some((b, since)) if b == branch => since,
            _ => Instant::now(),
        };
        drag.opening = Some((branch, since));
        let rested = since.elapsed();
        if rested < OPENS_AFTER {
            ctx.request_repaint_after(OPENS_AFTER - rested);
        } else {
            drag.opening = None;
            self.toggle(branch);
        }
    }

    /// The drag at each frame, until the button is let go or Escape gives it up.
    pub(super) fn follow_row_drag(&mut self, ctx: &egui::Context, shown: &[u64]) {
        let Some(drag) = &self.desk.rows else { return };
        let (down, at, escape) = ctx.input(|i| {
            (
                i.pointer.primary_down(),
                i.pointer.latest_pos(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if escape {
            self.desk.rows = None;
            return;
        }
        if !down {
            if let Some(RowDrag {
                ids,
                over: Some(onto),
                ..
            }) = self.desk.rows.take()
            {
                let ids = as_shown(&ids, shown);
                match onto {
                    Onto::Queue(q) => self.move_to_queue(&ids, q),
                    Onto::Category(c) => self.move_to_category(&ids, c),
                }
            }
            return;
        }
        // The window system says where the pointer is past the window's edge while the button is
        // held; "gone", for a moment as it leaves, is not yet out.
        if at.is_some_and(|p| !ctx.viewport_rect().contains(p)) && cfg!(windows) {
            let ids = as_shown(&drag.ids, shown);
            self.desk.rows = None;
            self.drag_out(&ids);
            return;
        }
        let names: Vec<&str> = drag
            .ids
            .iter()
            .filter_map(|id| self.items.iter().find(|i| i.id == *id))
            .map(|i| i.file_name.as_str())
            .collect();
        let tip = match drag.over {
            Some(onto) => {
                let name = match onto {
                    Onto::Queue(q) => self
                        .queues
                        .get(q)
                        .map_or(String::new(), |q| crate::i18n::t(&q.name).to_owned()),
                    Onto::Category(c) => c.shown(),
                };
                crate::i18n::fmt(
                    &crate::i18n::tn(
                        self.takes(onto, &drag.ids) as u64,
                        // i18n: beside the pointer while downloads are dragged onto a queue or a category at the left: what letting go does; {place} = its name
                        "Move {n} download to {place}",
                        "Move {n} downloads to {place}",
                    ),
                    &[("place", &crate::i18n::isolate(&name))],
                )
            }
            None => match names[..] {
                [one] => crate::i18n::isolate(one),
                _ => crate::i18n::tn(names.len() as u64, "{n} download", "{n} downloads"),
            },
        };
        // Over the rest of the window nothing would happen, as a drag in Windows says it.
        let list = self.list.rows_at;
        if drag.over.is_none() && !at.is_some_and(|p| list.contains(p)) {
            ctx.set_cursor_icon(egui::CursorIcon::NoDrop);
        }
        egui::Tooltip::always_open(
            ctx.clone(),
            egui::LayerId::background(),
            egui::Id::unique("row-drag"),
            egui::PopupAnchor::Pointer,
        )
        .show(|ui| ui.label(tip));
    }

    /// The finished ones' files out of the window, as from Explorer's list: the system's own
    /// drag takes over. Windows only: Linux and macOS have no such drag built yet
    /// (dialogs/complete.rs' handle says the same).
    fn drag_out(&mut self, ids: &[u64]) {
        let files: Vec<PathBuf> = ids
            .iter()
            .filter_map(|id| self.items.iter().find(|i| i.id == *id))
            .filter(|i| i.status == Status::Complete && !i.missing)
            .map(|i| i.dest.clone())
            .collect();
        // Never from a test copy: the system's drag follows the person's own pointer.
        if files.is_empty() || crate::offscreen() {
            return;
        }
        #[cfg(windows)]
        if let Err(e) = crate::win32::drag_files_out(crate::MAIN_TITLE, files) {
            tracing::warn!("drag out: {e}");
        }
    }

    /// "Move to queue": the downloads the queue takes leave the one they were in.
    pub(super) fn move_to_queue(&mut self, ids: &[u64], q: usize) {
        let Some(queue) = self.queues.get(q) else {
            return;
        };
        let going: Vec<u64> = ids
            .iter()
            .copied()
            .filter(|id| {
                let item = self.items.iter().find(|i| i.id == *id);
                item.is_some_and(|i| queue_takes(queue, i))
            })
            .collect();
        for (k, queue) in self.queues.iter_mut().enumerate() {
            if k == q {
                queue.items.extend(&going);
            } else {
                queue.items.retain(|id| !going.contains(id));
            }
        }
        self.dirty |= !going.is_empty();
    }

    /// The downloads become category `c`'s. A file in its old category's folder goes to the new
    /// one's, where it would have been saved; one the person put elsewhere stays there.
    fn move_to_category(&mut self, ids: &[u64], c: Category) {
        let mut files = Vec::new();
        for id in ids {
            let Some(item) = self.items.iter_mut().find(|i| i.id == *id) else {
                continue;
            };
            if !category_takes(c, item) {
                continue;
            }
            let old = self.settings.category_dir(item.category, &self.downloads);
            if can_move(item) && item.dest.parent() == Some(old.as_path()) {
                files.push(*id);
            }
            item.category = c;
            self.dirty = true;
        }
        if !files.is_empty() {
            let dir = self.settings.category_dir(c, &self.downloads);
            self.move_many_to(files, dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, category: Category) -> Item {
        Item::new(
            id,
            format!("https://a.example/{id}.zip").parse().unwrap(),
            format!("{id}.zip").into(),
            category,
        )
    }

    #[test]
    fn a_queue_takes_what_is_not_there_and_not_done() {
        let mut q = Queue::new("Later", false);
        q.items.push(1);
        let mut two = item(2, Category::Compressed);
        assert!(!queue_takes(&q, &item(1, Category::Compressed)));
        assert!(queue_takes(&q, &two));
        two.status = Status::Complete;
        assert!(!queue_takes(&q, &two));
        q.sync = true;
        assert!(queue_takes(&q, &two));
    }

    #[test]
    fn a_torrent_stays_in_its_category() {
        let zip = item(1, Category::Compressed);
        assert!(category_takes(Category::Documents, &zip));
        assert!(!category_takes(Category::Compressed, &zip));
        assert!(!category_takes(Category::Torrents, &zip));
        assert!(!category_takes(
            Category::Video,
            &item(2, Category::Torrents)
        ));
    }

    #[test]
    fn they_go_in_the_lists_order() {
        assert_eq!(as_shown(&[5, 9, 2], &[2, 3, 5, 7]), [2, 5, 9]);
    }

    #[test]
    fn only_queues_and_categories_take_a_drop() {
        assert_eq!(Onto::of(View::Queue(1)), Some(Onto::Queue(1)));
        assert_eq!(
            Onto::of(View::Finished(Some(Category::Music))),
            Some(Onto::Category(Category::Music))
        );
        assert_eq!(Onto::of(View::Unfinished(None)), None);
        assert_eq!(Onto::of(View::All), None);
        assert_eq!(Onto::of(View::Library), None);
    }
}
