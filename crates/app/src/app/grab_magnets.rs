//! Link grabber's magnet links: what each holds is asked of its peers, a few at a time, then it
//! is added whole, as Add torrent would with everything ticked. Those nobody answers for, or
//! whose files are there already, are told together at the end.

use std::collections::VecDeque;
use std::path::PathBuf;

use super::*;
use crate::grabber::PickedLink;

/// Asked about at once: each looks for peers of its own.
const AT_ONCE: usize = 4;

struct Wanted {
    link: String,
    name: String,
    /// "Save all to"'s folder; None: its category's.
    folder: Option<PathBuf>,
    /// The queue it waits in; None: started as soon as it is known.
    queue: Option<usize>,
}

/// The magnet links on their way into the list.
#[derive(Default)]
pub struct Magnets {
    waiting: VecDeque<Wanted>,
    looking: Vec<(Wanted, crate::remote::Slot)>,
    /// Their folders being looked at (`Beside::Magnet`).
    checking: usize,
    /// Those that couldn't be added, and why.
    missed: Vec<(String, String)>,
}

impl Magnets {
    /// How many are still to come.
    pub fn left(&self) -> usize {
        self.waiting.len() + self.looking.len() + self.checking
    }

    /// The status strip's words while some are.
    pub fn note(&self) -> Option<String> {
        let n = self.left() as u64;
        (n > 0).then(|| {
            // i18n: status strip: magnet links added from Link grabber: DDM asks other computers which files each torrent has
            crate::i18n::tn(n, "Looking up {n} torrent", "Looking up {n} torrents")
        })
    }

    fn miss(&mut self, name: String, why: String) {
        self.missed.push((name, why));
    }

    /// All answered for and some missed: the message's text, once.
    fn told(&mut self) -> Option<String> {
        if self.left() > 0 || self.missed.is_empty() {
            return None;
        }
        const SHOWN: usize = 6;
        let missed = std::mem::take(&mut self.missed);
        let n = missed.len() as u64;
        // i18n: Link grabber's magnet links: over a list of the torrents' names, each with why
        let head = crate::i18n::tn(
            n,
            "{n} torrent was not added:",
            "{n} torrents were not added:",
        );
        let mut lines = vec![head];
        for (name, why) in missed.iter().take(SHOWN) {
            lines.push(crate::i18n::fmt(
                // i18n: a line of a list: a torrent's name, and why it was not added
                crate::i18n::t("{name}: {why}"),
                &[("name", &crate::i18n::isolate(name)), ("why", why)],
            ));
        }
        if let Some(more) = missed.len().checked_sub(SHOWN).filter(|n| *n > 0) {
            lines.push(crate::i18n::tn(more as u64, "+{n} more", "+{n} more"));
        }
        Some(lines.join("\n"))
    }
}

impl App {
    pub(super) fn add_magnets(
        &mut self,
        links: Vec<PickedLink>,
        folder: Option<&PathBuf>,
        queue: Option<usize>,
    ) {
        self.desk
            .magnets
            .waiting
            .extend(links.into_iter().map(|l| Wanted {
                link: l.found.url,
                name: l.name,
                folder: folder.cloned(),
                queue,
            }));
        self.magnets_tick();
    }

    /// At every tick: answers taken, the next ones asked about, the end told.
    pub(super) fn magnets_tick(&mut self) {
        if self.desk.magnets.left() == 0 && self.desk.magnets.missed.is_empty() {
            return;
        }
        let mut answered = Vec::new();
        let looking = std::mem::take(&mut self.desk.magnets.looking);
        for (wanted, slot) in looking {
            let answer = slot.lock().ok().and_then(|mut s| s.take());
            match answer {
                Some(answer) => answered.push((wanted, answer)),
                None => self.desk.magnets.looking.push((wanted, slot)),
            }
        }
        for (wanted, answer) in answered {
            match answer {
                Ok(meta) => self.magnet_known(wanted, meta),
                Err(why) => self.desk.magnets.miss(wanted.name, why),
            }
        }
        while self.desk.magnets.looking.len() < AT_ONCE
            && let Some(wanted) = self.desk.magnets.waiting.pop_front()
        {
            let Some(source) = mdm_torrent::Source::magnet(&wanted.link) else {
                continue;
            };
            let slot = crate::remote::Slot::default();
            let (out, host) = (slot.clone(), self.torrent_host.clone());
            let (known, ctx) = (self.session_hashes(), self.ui_ctx.clone());
            self.rt.spawn(async move {
                let answer = match host.session(known).await {
                    Ok(t) => t
                        .metadata(&source, crate::torrentdlg::METADATA_WAIT, None)
                        .await
                        .map_err(|e| crate::errors::torrent(&e)),
                    Err(e) => Err(e),
                };
                if let Ok(mut out) = out.lock() {
                    *out = Some(answer);
                }
                ctx.request_repaint();
            });
            self.desk.magnets.looking.push((wanted, slot));
        }
        if self.notice.is_none()
            && let Some(text) = self.desk.magnets.told()
        {
            self.notice = Some((crate::i18n::mark("Link grabber"), text));
        }
    }

    /// What a magnet link holds is known: its folder is looked at beside the window (#743),
    /// then it is added ([`Self::magnet_checked`]).
    fn magnet_known(&mut self, wanted: Wanted, meta: mdm_torrent::Meta) {
        if self.torrent_hashes().contains(&meta.info_hash) {
            return;
        }
        let category = crate::torrentdlg::category_of(&meta);
        let dir = match wanted.folder {
            Some(dir) => dir,
            None => self.settings.category_dir(category, &self.downloads),
        };
        let add = crate::torrentdlg::TorrentAdd {
            meta,
            dir,
            files: None,
            category,
            start_now: wanted.queue.is_none(),
            from_magnet: true,
            in_order: false,
            queue: wanted.queue,
            quiet: true,
            name: None,
        };
        let through_account = self.torrent_account().is_some();
        self.desk.magnets.checking += 1;
        self.ask_beside(move || {
            let there = !add.meta.existing_in(&add.dir).is_empty();
            let preexisting = !there && torrent_preexisting(&add, through_account);
            Beside::Magnet {
                add: Box::new(add),
                there,
                preexisting,
            }
        });
    }

    /// The magnet's torrent added, unless files of its names are in its folder already: DDM
    /// writes into none unasked.
    pub(super) fn magnet_checked(
        &mut self,
        add: crate::torrentdlg::TorrentAdd,
        there: bool,
        preexisting: bool,
    ) {
        self.desk.magnets.checking = self.desk.magnets.checking.saturating_sub(1);
        if there {
            // i18n: why a torrent from Link grabber was not added
            let why = crate::i18n::t("files with its names are in the folder already");
            self.desk.magnets.miss(add.meta.name, why.to_owned());
        } else if !self.torrent_hashes().contains(&add.meta.info_hash) {
            self.add_torrent_with(add, Some(preexisting));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_missed_is_told_once_when_all_have_answered() {
        let mut m = Magnets::default();
        assert_eq!(m.told(), None);
        m.checking = 1;
        for k in 0..8 {
            m.miss(format!("t{k}"), "no answer".into());
        }
        assert_eq!(m.told(), None, "one is still to come");
        assert!(m.note().is_some());
        m.checking = 0;
        let text = m.told().unwrap();
        assert_eq!(text.lines().count(), 8, "{text}");
        assert!(text.ends_with("+2 more"), "{text}");
        assert_eq!(m.told(), None);
        assert_eq!(m.note(), None);
    }
}
