//! Pages given to Link grabber (pasted, dropped, from a list file): an address that turns out to
//! lead to a web page is read, and the page's links are listed, as the browser's "Download all
//! links" sends them. Only the pages given are read, and only when they are a few: a long list of
//! addresses is a list, and a whole site is the site grabber's. The pages they link to never are.

use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};

use url::Url;

use super::{Grabber, LinkState};
use crate::transfer::Imported;

/// Given together, more pages than this are links like others.
const GIVEN_MAX: usize = 20;
/// Pages read at once.
const READS: usize = 4;
/// The most links listed of one page.
const LINKS_MAX: usize = 20_000;

/// A page read: its link's index, and its links; None when it couldn't be read.
pub type PageRead = (usize, Option<Vec<Imported>>);

/// The pages given, those that wait to be read, and the answers of those being read.
pub(super) struct Pages {
    given: HashSet<usize>,
    waiting: VecDeque<usize>,
    reading: usize,
    answers: (Sender<PageRead>, Receiver<PageRead>),
}

impl Default for Pages {
    fn default() -> Self {
        Pages {
            given: HashSet::new(),
            waiting: VecDeque::new(),
            reading: 0,
            answers: channel(),
        }
    }
}

impl Grabber {
    /// The links from number `first` on were given by the person (not a page's in the browser):
    /// those that lead to web pages are read, when they are a few.
    pub fn may_read(&mut self, first: usize) {
        let new = first.min(self.links.len())..self.links.len();
        let pages: Vec<usize> = new
            .filter(|&i| self.links[i].waits() && self.links[i].page())
            .collect();
        if pages.len() <= GIVEN_MAX {
            self.pages.given.extend(pages);
        }
    }

    /// Link `i` was looked up: one given that leads to a web page waits to be read.
    pub(super) fn looked_at_page(&mut self, i: usize) {
        if self.pages.given.remove(&i) && self.links[i].state == LinkState::Page {
            self.pages.waiting.push_back(i);
        }
    }

    /// The pages to read now, each with the request its link came with; their answers come on
    /// [`Grabber::page_answers`].
    pub fn next_pages(&mut self) -> Vec<(usize, Url, Imported)> {
        let mut out = Vec::new();
        while self.pages.reading < READS {
            let Some(i) = self.pages.waiting.pop_front() else {
                break;
            };
            let Some(l) = self.links.get(i).filter(|l| !l.removed) else {
                continue;
            };
            out.push((i, l.url.clone(), l.found.clone()));
            self.pages.reading += 1;
        }
        out
    }

    /// Where a page's reading sends its answer.
    pub fn page_answers(&self) -> Sender<PageRead> {
        self.pages.answers.0.clone()
    }

    /// The links of the pages read since, to add, with the name of the site each page is on.
    pub fn take_pages(&mut self) -> Vec<(Vec<Imported>, String)> {
        let mut out = Vec::new();
        while let Ok((i, read)) = self.pages.answers.1.try_recv() {
            self.pages.reading = self.pages.reading.saturating_sub(1);
            let (Some(l), Some(found)) = (self.links.get(i), read) else {
                continue;
            };
            tracing::info!(
                "link grabber: {} links on the page given, on {}",
                found.len(),
                super::link::site_of(&l.url)
            );
            if !found.is_empty() {
                out.push((found, super::link::site_of(&l.url)));
            }
        }
        if !out.is_empty() {
            self.changed();
        }
        out
    }

    /// Whether links given are still looked up, which may lead to pages.
    pub fn looks_at_given(&self) -> bool {
        let given = |i: &usize| self.links.get(*i).is_some_and(|l| !l.removed);
        self.look_up && self.pages.given.iter().any(given)
    }

    /// How many pages are being read, or will be.
    pub fn pages_to_read(&self) -> usize {
        self.pages.reading + self.pages.waiting.len()
    }
}

/// The links of the page at `page`, read with its link's request (`headers`, `opts`); `given`:
/// its link, whose cookies go on only to the page's own site. None: it couldn't be read.
pub async fn read_page(
    page: Url,
    headers: reqwest::header::HeaderMap,
    opts: mdm_engine::Options,
    given: Imported,
) -> Option<Vec<Imported>> {
    let (at, html) = crate::refresh::fetch_page(&page, &page, &headers, &opts).await?;
    Some(links_on(&html, &at, &given))
}

/// The links of `html`, the page at `page`, with the words it shows for each.
pub(super) fn links_on(html: &str, page: &Url, given: &Imported) -> Vec<Imported> {
    let read = mdm_sitegrab::shown::links(html, LINKS_MAX);
    let base = read.base.as_deref().and_then(|b| page.join(b).ok());
    let base = base.unwrap_or_else(|| page.clone());
    let mut own = page.clone();
    own.set_fragment(None);
    read.links
        .into_iter()
        .filter_map(|l| {
            let url = mdm_sitegrab::extract::resolve(&base, &l.href).filter(|u| *u != own)?;
            let cookies = crate::refresh::same_site(&url, page).then(|| given.cookies.clone());
            Some(Imported {
                url: url.into(),
                referer: Some(page.to_string()),
                cookies: cookies.flatten(),
                user_agent: given.user_agent.clone(),
                private: given.private,
                text: l.text,
            })
        })
        .collect()
}
