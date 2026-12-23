//! Links of the browser's open tabs (its Download links from all open tabs), all in the one list:
//! a row over each tab's links, how many of the tabs have been read, and those whose links were
//! taken, which the browser then closes if asked to.
//!
//! Beside what a tab's page links to, the page itself may be what the person opened it for: a
//! video's page, a file's page at a service DDM downloads from ([`Imported::own`]). The videos
//! such a page only links to (the site's suggestions) are listed, and left unticked.

use std::sync::Arc;
use std::time::{Duration, Instant};

use mdm_ipc::TabLinks;

use super::Grabber;
use super::link::Link;
use crate::transfer::Imported;

/// The browser says nothing more for this long: it was closed, or the tabs left can't be read.
const SILENT: Duration = Duration::from_secs(60);

/// The open tab a link was found in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tab {
    /// The gathering of tabs it is part of, and its number in its browser.
    pub batch: String,
    pub id: i64,
    /// Its title, else its page's site.
    pub title: String,
    /// The page's site.
    pub site: String,
    /// The person chose the sites whose tabs are read. Without a choice the links are of whatever
    /// happens to be open (a mailbox, a shop): only those named as files are asked about.
    pub chosen: bool,
}

/// One gathering of open tabs, as far as its browser got.
struct Gathering {
    batch: String,
    done: u32,
    of: u32,
    closes: bool,
    heard: Instant,
}

#[derive(Default)]
pub(super) struct Tabs {
    gathered: Vec<Gathering>,
    /// Asked of the browsers from this window, until one answers.
    asked: Option<Instant>,
}

impl Link {
    /// Found in an open tab.
    pub(super) fn tab(&self) -> Option<&Arc<Tab>> {
        self.found.tab.as_ref()
    }

    /// Of a tab that happened to be open, and not named as a file: not asked about.
    pub(super) fn passed_over(&self) -> bool {
        !self.found.own && !self.file_named && self.tab().is_some_and(|t| !t.chosen)
    }

    /// A video an open tab only links to (the site's suggestions beside the one opened).
    pub(super) fn suggested(&self) -> bool {
        self.video() && self.tab().is_some() && !self.found.own
    }
}

impl Grabber {
    /// A tab of the browser's was read (its links, if any, come with [`Grabber::add`]).
    pub fn tab_read(&mut self, t: &TabLinks) {
        self.tabs.asked = None;
        let heard = Instant::now();
        match self.tabs.gathered.iter_mut().find(|g| g.batch == t.batch) {
            Some(g) => {
                g.done = g.done.max(t.done);
                g.of = t.of;
                g.closes = t.closes;
                g.heard = heard;
            }
            None => {
                self.tabs.gathered.push(Gathering {
                    batch: t.batch.clone(),
                    done: t.done,
                    of: t.of,
                    closes: t.closes,
                    heard,
                });
                // Which tab a link is from is what tells thirty pages' links apart.
                self.grouped = true;
            }
        }
        self.changed();
    }

    /// Some links here are open tabs'.
    pub fn has_tabs(&self) -> bool {
        !self.tabs.gathered.is_empty()
    }

    /// The gatherings here: once this window closes, what they still send isn't wanted.
    pub fn gatherings(&self) -> impl Iterator<Item = &str> {
        self.tabs.gathered.iter().map(|g| g.batch.as_str())
    }

    /// The browsers are asked for their open tabs' links now.
    pub fn tabs_asked(&mut self) {
        self.tabs.asked = Some(Instant::now());
    }

    /// Tabs are being read: more links may come.
    pub fn reading_tabs(&self) -> bool {
        let waits = |t: Instant| t.elapsed() < SILENT;
        let under_way = |g: &Gathering| g.done < g.of && waits(g.heard);
        self.tabs.asked.is_some_and(waits) || self.tabs.gathered.iter().any(under_way)
    }

    /// Where the tabs' links came from, as the window says it.
    pub(super) fn tabs_source(&self) -> Option<String> {
        if !self.has_tabs() {
            return None;
        }
        let count = |n: fn(&Gathering) -> u32| -> u64 {
            (self.tabs.gathered.iter()).map(|g| u64::from(n(g))).sum()
        };
        let (done, of) = (count(|g| g.done), count(|g| g.of));
        Some(if self.reading_tabs() {
            crate::i18n::fmt(
                // i18n: Link grabber, after "Source:": the browser's open tabs are being read for their links, {n} of {total} so far
                crate::i18n::t("open tabs, {n} of {total} read"),
                &[
                    ("n", &crate::i18n::integer(done)),
                    ("total", &crate::i18n::integer(of)),
                ],
            )
        } else {
            // i18n: Link grabber, after "Source:": the links are those of {n} tabs open in the browser
            let text = crate::i18n::tn(done, "{n} open tab", "{n} open tabs");
            crate::i18n::fmt(&text, &[("n", &crate::i18n::integer(done))])
        })
    }

    /// The browser can close the tabs from here.
    pub fn can_close_tabs(&self) -> bool {
        self.tabs.gathered.iter().any(|g| g.closes)
    }

    /// The tabs to close once the ticked links are taken: those of them some of these links are
    /// from, by gathering; none unless "Close these tabs afterwards" is ticked.
    pub fn tabs_to_close(&mut self) -> Vec<(String, Vec<i64>)> {
        if !self.close_tabs {
            return Vec::new();
        }
        self.shown();
        let mut out: Vec<(String, Vec<i64>)> = Vec::new();
        for l in &self.links {
            let Some(t) = l.tab().filter(|_| l.on && self.shows(l)) else {
                continue;
            };
            if !(self.tabs.gathered.iter()).any(|g| g.closes && g.batch == t.batch) {
                continue;
            }
            match out.iter_mut().find(|(batch, _)| *batch == t.batch) {
                Some((_, ids)) if ids.contains(&t.id) => {}
                Some((_, ids)) => ids.push(t.id),
                None => out.push((t.batch.clone(), vec![t.id])),
            }
        }
        out
    }

    /// `d` is what its tab was opened for, and a link of another tab's to it is here already, at
    /// `at`: that row is this tab's now.
    pub(super) fn is_a_tabs_own(&mut self, at: usize, d: Imported) {
        let Some(tab) = d.tab.clone() else { return };
        let site = self.tab_index(&tab);
        let l = &mut self.links[at];
        if l.found.own {
            return;
        }
        l.site = site;
        l.found.tab = Some(tab);
        l.found.own = true;
        l.found.referer = d.referer;
        l.found.cookies = d.cookies;
        if let Some(key) = l.video.clone()
            && !d.text.is_empty()
        {
            l.name = super::videos::name(&d.text, &key);
            l.found.text = d.text;
            l.renamed();
        }
        self.changed();
    }

    /// Tab `tab`'s row.
    pub(super) fn tab_index(&mut self, tab: &Arc<Tab>) -> usize {
        let its = |s: &super::Site| {
            (s.tab.as_ref()).is_some_and(|t| t.id == tab.id && t.batch == tab.batch)
        };
        if let Some(k) = self.sites.iter().position(its) {
            return k;
        }
        self.sites.push(super::Site {
            name: tab.title.clone(),
            open: true,
            tab: Some(tab.clone()),
        });
        self.sites.len() - 1
    }
}
