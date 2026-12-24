//! Link grabber on a page of videos (a YouTube channel, a Vimeo showcase): its links lead to the
//! videos' own pages, no files. They are a kind of their own, "Videos", named by their titles
//! and shown whatever "Hide web pages" says; the ticked ones go on to Download video, in one
//! quality with the same subtitles. A page that is itself a playlist's or a channel's is offered
//! whole: the page shows only its first videos, Download video lists them all.

use url::Url;

use super::Grabber;
use super::link::Link;
use crate::transfer::Imported;

/// What tells the video whose page `url` is from others; None: it is no one video's page.
pub(super) fn key(url: &Url) -> Option<String> {
    mdm_tools::lists::is_one_video(url).then(|| mdm_tools::lists::video_key(url.as_str()))
}

/// A word that is a length or a time (`12:34`, `1:02:03`).
fn clock(word: &str) -> bool {
    let parts: Vec<&str> = word.split(':').collect();
    (2..=3).contains(&parts.len())
        && parts
            .iter()
            .all(|p| (1..=2).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether the page's text for a link is a title: a video's picture says only its length
/// (`12:34`, `12:34 Now playing`).
fn title(text: &str) -> bool {
    text.split_whitespace().next().is_some_and(|w| !clock(w))
}

/// A video's name in the list: its title on the page, else what tells it from others.
pub(super) fn name(text: &str, key: &str) -> String {
    if title(text) {
        text.trim().to_owned()
    } else {
        key.strip_prefix("youtube:").unwrap_or(key).to_owned()
    }
}

/// The page the links came from, when it is a list's itself: a playlist's, a channel's, or a
/// video played from a playlist.
pub(super) struct ListPage {
    /// The list's address, with what the browser sent for the page.
    pub(super) found: Imported,
    pub(super) channel: bool,
}

impl ListPage {
    pub(super) fn of(link: &Imported) -> Option<ListPage> {
        let page = Url::parse(link.referer.as_deref()?).ok()?;
        let address = if mdm_tools::lists::is_list_page(&page) {
            page.to_string()
        } else {
            mdm_tools::lists::playlist_of(&page)?
        };
        Some(ListPage {
            channel: mdm_tools::lists::channel(&page).is_some(),
            found: Imported {
                url: address,
                text: String::new(),
                ..link.clone()
            },
        })
    }
}

/// The videos ticked, for Download video, and the page they were on.
#[derive(Default)]
pub struct PickedVideos {
    /// Each one's page and title.
    pub videos: Vec<(Url, String)>,
    /// What the browser sent with them, and where they came from, as the window said it.
    pub found: Imported,
    pub source: String,
}

impl Grabber {
    /// Link `l`'s video here already, under another address (its picture's link and its title's
    /// often differ): the row takes the better name. That row's link, when it was.
    pub(super) fn same_video(&mut self, l: &Link) -> Option<usize> {
        let key = l.video.as_ref()?;
        let Some(&at) = self.videos.get(key) else {
            self.videos.insert(key.clone(), self.links.len());
            return None;
        };
        let here = &mut self.links[at];
        if !title(&here.found.text) && title(&l.found.text) {
            here.found.text.clone_from(&l.found.text);
            here.name.clone_from(&l.name);
            here.renamed();
        }
        Some(at)
    }

    /// The list the page is: Some(true) a channel's, Some(false) a playlist's.
    pub fn list_page(&self) -> Option<bool> {
        self.list.as_ref().map(|l| l.channel)
    }

    /// That list was asked for: the app opens Download video on it
    /// ([`Self::take_list_asked`]).
    pub fn ask_list(&mut self) {
        self.list_asked = self.list.as_ref().map(|l| l.found.clone());
    }

    /// The list asked for since ([`Self::ask_list`]), and whether nothing is left to do here (no link ticked).
    pub fn take_list_asked(&mut self) -> Option<(Imported, bool)> {
        let asked = self.list_asked.take()?;
        Some((asked, self.summary().0 == 0))
    }

    /// How many links "Hide web pages" keeps out of the list.
    pub fn hidden(&mut self) -> usize {
        self.shown().hidden
    }
}
