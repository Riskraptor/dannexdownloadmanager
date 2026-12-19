//! Pages and folders given to Link grabber (pasted, dropped, from a list file, typed in Add URL).
//! A folder of files (`mdm_sitegrab::folder`: FTP, "Index of", a shared folder, a release) is read
//! whole, its files listed with the folders they are in. An address that turns out to
//! lead to a web page is read, and the page's links are listed, as the browser's "Download all
//! links" sends them. Only the pages given are read, and only when they are a few: a long list of
//! addresses is a list, and a whole site is the site grabber's. The pages they link to never are.

use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};

use mdm_sitegrab::folder::{self, Folder, Place};
use url::Url;

use super::{Grabber, LinkState};
use crate::transfer::{Imported, InFolder};

/// Given together, more pages than this are links like others.
const GIVEN_MAX: usize = 20;
/// Pages read at once.
const READS: usize = 4;
/// The most links listed of one page.
const LINKS_MAX: usize = 20_000;

/// Whether `url` names a folder of files by itself.
pub fn is_folder(url: &Url) -> bool {
    Place::of(url).is_some()
}

/// What a page or a folder given holds.
#[derive(Debug, Default)]
pub struct Read {
    pub links: Vec<Imported>,
    /// It is a folder: its name, and whether there is more in it than was listed.
    pub folder: Option<(String, bool)>,
}

/// A page read: its link's index, and what it holds; None when it couldn't be read.
pub type PageRead = (usize, Option<Read>);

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
    /// those that name folders, or lead to web pages, are read, when they are a few.
    pub fn may_read(&mut self, first: usize) {
        let new = first.min(self.links.len())..self.links.len();
        let (folders, others): (Vec<usize>, Vec<usize>) = new
            .filter(|&i| self.links[i].waits())
            .partition(|&i| is_folder(&self.links[i].url));
        let pages: Vec<usize> = (others.into_iter())
            .filter(|&i| self.links[i].page())
            .collect();
        if folders.len() + pages.len() > GIVEN_MAX {
            return;
        }
        // A folder is known by its address: read at once, whether links are looked up or not.
        for &i in &folders {
            self.links[i].folder = true;
            self.links[i].state = LinkState::Checking;
        }
        self.pages.waiting.extend(folders);
        self.pages.given.extend(pages);
        self.changed();
    }

    /// Link `i` was looked up: one given that leads to a web page waits to be read; so does one
    /// an FTP server has no file for, which may be a folder written without its slash.
    pub(super) fn looked_at_page(&mut self, i: usize) {
        if !self.pages.given.remove(&i) {
            return;
        }
        let l = &self.links[i];
        let ftp = mdm_engine::ftp::is_ftp(&l.url);
        if l.state == LinkState::Page || (ftp && matches!(l.state, LinkState::Failed { .. })) {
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
            let Some(l) = self.links.get_mut(i) else {
                continue;
            };
            let site = super::link::site_of(&l.url);
            let Some(read) = read else {
                // No folder after all, or one that is shut: its look-up says why.
                if l.folder {
                    self.look_up_again(i);
                }
                continue;
            };
            let n = read.links.len();
            let from = match read.folder {
                Some((name, cut)) => {
                    tracing::info!("link grabber: {n} files in the folder given, on {site}");
                    // Its files stand for it.
                    (l.removed, l.on) = (true, false);
                    match cut {
                        // i18n: Link grabber: where its links came from: a folder on a server of which only a part could be listed (it has too many files, or a folder in it can't be opened); {name} = the folder's name
                        true => crate::i18n::fmt(
                            crate::i18n::t("{name} (a part of it)"),
                            &[("name", &name)],
                        ),
                        false => name,
                    }
                }
                None => {
                    tracing::info!("link grabber: {n} links on the page given, on {site}");
                    if std::mem::take(&mut l.folder) {
                        l.state = LinkState::Page;
                    }
                    site
                }
            };
            if n > 0 {
                out.push((read.links, from));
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

/// The links of the page at `page`, or the files of the folder there, read with its link's
/// request (`headers`, `opts`); `given`: its link, whose cookies go on only to the page's own
/// site. None: it couldn't be read.
pub async fn read_page(
    page: Url,
    headers: reqwest::header::HeaderMap,
    opts: mdm_engine::Options,
    given: Imported,
) -> Option<Read> {
    if let Some(place) = Place::of(&page).or_else(|| Place::ftp(&page)) {
        if let Some(found) = folder::read(place, headers.clone(), opts.clone()).await {
            return Some(files_of(found, &page, None, &given));
        }
        // No page to read there instead: FTP has none, Drive's is all scripts.
        if mdm_engine::ftp::is_ftp(&page) || mdm_engine::sites::gdrive::is_drive_host(&page) {
            return None;
        }
    }
    let (at, html) = crate::refresh::fetch_page(&page, &page, &headers, &opts).await?;
    if let Some(found) = folder::indexed(&html, &at, headers, opts).await {
        return Some(files_of(found, &at, Some(&at), &given));
    }
    Some(Read {
        links: links_on(&html, &at, &given),
        folder: None,
    })
}

/// The files of `folder`, read at `at`, as links; `page`: the page that lists them, if one does.
pub(super) fn files_of(folder: Folder, at: &Url, page: Option<&Url>, given: &Imported) -> Read {
    let name = folder.name;
    let links = folder.files.into_iter().map(|file| {
        let (url, inside) = InFolder::new(&name, file);
        let cookies = crate::refresh::same_site(&url, at).then(|| given.cookies.clone());
        Imported {
            url: url.into(),
            referer: page.map(Url::to_string),
            cookies: cookies.flatten(),
            user_agent: given.user_agent.clone(),
            private: given.private,
            text: inside.folders.join("/"),
            inside: Some(inside),
            name: None,
        }
    });
    Read {
        links: links.collect(),
        folder: Some((name, folder.cut)),
    }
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
                inside: None,
                name: None,
            })
        })
        .collect()
}
