//! Saved searches: words (and the filters with them) the person wants to be told about. DDM looks
//! for them in its own index on this computer now and then, nothing asked of the network, and says
//! how many it found since they were last looked at: a notification, and a count beside each on
//! the search's first page. Nothing is added or downloaded by itself.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Rect, Sense, Ui, pos2, vec2};
use mdm_search::{Filters, Index, Order};
use serde::{Deserialize, Serialize};

use crate::winui;

use super::filters::Chosen;
use super::words;

/// How often the index is looked through for them.
const EVERY: Duration = Duration::from_secs(15 * 60);

/// As many as one page shows; more would only be forgotten.
pub const MOST: usize = 30;

const ROW_H: f32 = 24.0;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub words: String,
    #[serde(default)]
    pub chosen: Chosen,
    /// When its results were last looked at (Unix seconds).
    pub looked: i64,
    /// Found since then.
    #[serde(default)]
    pub fresh: usize,
}

impl Saved {
    fn is(&self, words: &str, chosen: Chosen) -> bool {
        self.chosen == chosen && self.words.eq_ignore_ascii_case(words.trim())
    }

    /// Only what was found since it was looked at.
    fn filters(&self, adult: bool, now: i64) -> Filters {
        let mut f = self.chosen.filters(adult, now);
        f.since = f.since.max(self.looked + 1);
        f
    }
}

/// What the index is asked for them all.
pub type Wanted = Vec<(String, Filters)>;

/// How many each finds (in the same order), `index` being read off the window's thread.
pub fn count(index: &Arc<Index>, wanted: &Wanted) -> Vec<usize> {
    wanted
        .iter()
        .map(|(words, f)| {
            index
                .search(words, f, Order::Added, true)
                .map_or(0, |r| r.hits.len())
        })
        .collect()
}

/// They, as kept in `<data>/search/saved.json`.
#[derive(Default)]
pub struct List {
    pub list: Vec<Saved>,
    file: Option<PathBuf>,
    asked: Option<(Instant, Wanted)>,
}

impl List {
    pub fn load(dir: &Path) -> List {
        let file = dir.join("saved.json");
        let list = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        List {
            list,
            file: Some(file),
            asked: None,
        }
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        let write = || -> std::io::Result<()> {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let json = serde_json::to_vec_pretty(&self.list).map_err(std::io::Error::other)?;
            craft_atomic::atomic_write(file, &json)
        };
        if let Err(e) = write() {
            tracing::warn!("search: the saved searches can't be written: {e}");
        }
    }

    pub fn has(&self, words: &str, chosen: Chosen) -> bool {
        self.list.iter().any(|s| s.is(words, chosen))
    }

    /// In the list, or out of it.
    pub fn toggle(&mut self, words: &str, chosen: Chosen, now: i64) {
        let before = self.list.len();
        self.list.retain(|s| !s.is(words, chosen));
        if self.list.len() == before && !words.trim().is_empty() {
            self.list.insert(
                0,
                Saved {
                    words: words.trim().to_owned(),
                    chosen,
                    looked: now,
                    fresh: 0,
                },
            );
            self.list.truncate(MOST);
        }
        self.asked = None;
        self.save();
    }

    /// Its results are on the screen: what was new isn't any more.
    pub fn looked(&mut self, words: &str, chosen: Chosen, now: i64) {
        let Some(s) = self
            .list
            .iter_mut()
            .find(|s| s.is(words, chosen) && s.fresh > 0)
        else {
            return;
        };
        (s.looked, s.fresh) = (now, 0);
        self.asked = None;
        self.save();
    }

    /// What to ask the index now, when it is time (None: not yet, or nothing is saved).
    pub fn due(&mut self, adult: bool, now: i64) -> Option<Wanted> {
        if self.list.is_empty()
            || self
                .asked
                .as_ref()
                .is_some_and(|(t, _)| t.elapsed() < EVERY)
        {
            return None;
        }
        let wanted: Wanted = self
            .list
            .iter()
            .map(|s| (s.words.clone(), s.filters(adult, now)))
            .collect();
        self.asked = Some((Instant::now(), wanted.clone()));
        Some(wanted)
    }

    /// The index's answer to `wanted`. What to tell: those that had nothing new before.
    pub fn answered(&mut self, wanted: &Wanted, found: &[usize]) -> Vec<(String, usize)> {
        // The list changed since: asked again at the next tick.
        if self.asked.as_ref().is_none_or(|(_, w)| w != wanted) {
            return Vec::new();
        }
        let mut news = Vec::new();
        let mut changed = false;
        for (s, n) in self.list.iter_mut().zip(found) {
            if *n > 0 && s.fresh == 0 {
                news.push((s.words.clone(), *n));
            }
            changed |= s.fresh != *n;
            s.fresh = *n;
        }
        if changed {
            self.save();
        }
        news
    }
}

/// A notification's title and text about `news` (at least one).
pub fn told(news: &[(String, usize)]) -> (String, String) {
    let n: usize = news.iter().map(|(_, n)| n).sum();
    let title = crate::i18n::tn(
        n as u64,
        // i18n: notification's title: a saved torrent search found something new; {n} how many torrents
        "{n} new torrent for a saved search",
        "{n} new torrents for your saved searches",
    );
    let names: Vec<&str> = news.iter().map(|(w, _)| w.as_str()).collect();
    (title, names.join(", "))
}

/// What the first page's list asks.
pub enum Asked {
    Run(Saved),
    Remove(Saved),
}

/// The saved searches on the search's first page, in `rc` (English): each runs when clicked.
pub fn show(ui: &mut Ui, rc: Rect, list: &[Saved]) -> Option<Asked> {
    let c = crate::theme::colors();
    let p = ui.painter().clone();
    let mut asked = None;
    // i18n: Search: heading of the searches the person saved (DDM tells when it finds new torrents for them)
    let head = crate::i18n::t("Saved searches");
    winui::text_font(
        &p,
        winui::tahoma_bold(),
        rc.left(),
        rc.top() + 14.0,
        head,
        c.text,
    );
    let mut y = rc.top() + 24.0;
    for s in list {
        if y + ROW_H > rc.bottom() {
            break;
        }
        let row = Rect::from_min_size(pos2(rc.left() - 8.0, y), vec2(rc.width() + 8.0, ROW_H));
        let id = ui.scope_id().with(("saved-search", &s.words, s.chosen));
        let resp = ui
            .interact(winui::rect(row), id, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        winui::expose(&resp, egui::Role::Button, &s.words, true, None);
        // The cross at its far end, while the row is under the pointer or has the keys.
        let x_rc = Rect::from_min_size(
            pos2(row.right() - ROW_H, y + 2.0),
            vec2(ROW_H - 4.0, ROW_H - 4.0),
        );
        if resp.hovered() || resp.has_focus() || ui.rect_contains_pointer(winui::rect(row)) {
            p.rect_filled(winui::rect(row), 4.0, c.subtle_hot);
            // i18n: Search: a saved search's cross: DDM stops telling about it
            let tip = crate::i18n::t("Remove");
            let at = winui::rect(x_rc);
            let x = ui
                .interact(at, id.with("x"), Sense::click())
                .on_hover_text(tip);
            winui::expose(&x, egui::Role::Button, tip, true, None);
            let ink = egui::Stroke::new(1.2, if x.hovered() { c.text } else { c.muted });
            let m = at.center();
            p.line_segment([m + vec2(-4.0, -4.0), m + vec2(4.0, 4.0)], ink);
            p.line_segment([m + vec2(-4.0, 4.0), m + vec2(4.0, -4.0)], ink);
            if x.clicked() {
                asked = Some(Asked::Remove(s.clone()));
            }
        }
        let base = y + 16.0;
        let new = (s.fresh > 0).then(|| {
            crate::i18n::tn(
                s.fresh as u64,
                // i18n: Search: beside a saved search: how many torrents were found since it was last opened
                "{n} new",
                "{n} new",
            )
        });
        let end = x_rc.left() - 8.0;
        let nw = new.as_deref().map_or(0.0, |n| winui::text_width(&p, n));
        let mut line = s.words.clone();
        if s.chosen.kind > 0 {
            line = format!(
                "{line}  \u{00b7}  {}",
                words::kind(s.chosen.filters(false, 0).kinds[0])
            );
        }
        winui::text_fit(&p, rc.left(), base, &line, winui::LINK(), end - nw - 12.0);
        if let Some(n) = &new {
            winui::text_right(&p, end, base, n, c.accent);
        }
        if resp.clicked() && asked.is_none() {
            asked = Some(Asked::Run(s.clone()));
        }
        y += ROW_H;
    }
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn one_is_told_once_until_it_is_looked_at() {
        let mut l = List::default();
        assert!(l.due(false, NOW).is_none());
        let video = Chosen {
            kind: 1,
            ..Default::default()
        };
        l.toggle(" Big Buck Bunny ", video, NOW);
        l.toggle("sintel", Chosen::default(), NOW);
        assert!(l.has("big buck bunny", video) && !l.has("big buck bunny", Chosen::default()));
        let w = l.due(false, NOW + 9).unwrap();
        assert_eq!(w[1].0, "Big Buck Bunny");
        assert_eq!(w[1].1.since, NOW + 1);
        assert_eq!(w[1].1.kinds, vec![mdm_search::Kind::Video]);
        // Asked, and not due again so soon.
        assert!(l.due(false, NOW + 9).is_none());
        assert_eq!(l.answered(&w, &[0, 2]), [("Big Buck Bunny".to_owned(), 2)]);
        // More of the same isn't told again before it is looked at.
        assert!(l.answered(&w, &[0, 3]).is_empty());
        assert_eq!(l.list[1].fresh, 3);
        l.looked("big buck bunny", video, NOW + 99);
        assert_eq!((l.list[1].fresh, l.list[1].looked), (0, NOW + 99));
        // An answer to the questions before that counts for nothing.
        assert!(l.answered(&w, &[4, 4]).is_empty());
        assert_eq!(l.list[1].fresh, 0);
        l.toggle("SINTEL", Chosen::default(), NOW);
        assert_eq!(l.list.len(), 1);
    }

    #[test]
    fn they_are_kept() {
        let dir = std::env::temp_dir().join(format!("ddm-saved-{}", std::process::id()));
        let mut l = List::load(&dir);
        l.toggle("sintel", Chosen::default(), NOW);
        assert_eq!(List::load(&dir).list, l.list);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
