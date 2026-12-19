//! A channel in Download video: its playlists, as many as are ticked downloaded whole, each into
//! a folder of its own, and all its videos (its Shorts, its live streams) as rows of the same
//! list. How many videos each has comes one after another, beside the window.

use mdm_tools::lists::Tab;
use mdm_tools::playlist::Counts;

use super::*;

/// The channel whose playlists are listed.
pub(super) struct Channel {
    of: mdm_tools::lists::Channel,
    /// Its lists of videos, first in the checklist: `entries[i]` is `tabs[i]`.
    tabs: Vec<Tab>,
    /// Its id (`UC…`), by which the sizes of those lists are asked.
    id: Option<String>,
    /// The size of each list, by its row, once known (None: the site doesn't say).
    sizes: HashMap<usize, Option<u64>>,
    counts: Option<Counts>,
}

impl Channel {
    /// The page its playlists are listed from.
    pub(super) fn playlists(&self) -> String {
        self.of.playlists()
    }

    /// Its page of playlists was asked for: they are ticked as they come.
    pub(super) fn ticks_playlists(&self) -> bool {
        self.of.tab == Tab::Playlists
    }
}

/// A list of all of a channel's videos of one kind, as its row says it.
fn name(tab: Tab) -> &'static str {
    match tab {
        // i18n: in Download video for a channel: a row to tick: every video the channel has
        Tab::Videos | Tab::Playlists => crate::i18n::t("All its videos"),
        // i18n: in Download video for a channel: a row to tick: every Short (YouTube's short upright videos) the channel has
        Tab::Shorts => crate::i18n::t("All its Shorts"),
        // i18n: in Download video for a channel: a row to tick: every past live stream the channel has
        Tab::Streams => crate::i18n::t("All its live streams"),
    }
}

/// The playlist YouTube keeps of a channel's videos of one kind, which says how many there are.
fn uploads(id: &str, tab: Tab) -> Option<String> {
    let rest = id.strip_prefix("UC").filter(|r| r.len() == 22)?;
    let kind = match tab {
        Tab::Videos => "UULF",
        Tab::Shorts => "UUSH",
        Tab::Streams => "UULV",
        Tab::Playlists => return None,
    };
    Some(format!(
        "https://www.youtube.com/playlist?list={kind}{rest}"
    ))
}

impl PlaylistView {
    /// When the page looked up (`list`) is a channel's: its lists of videos as the first rows,
    /// its playlists to be listed after them.
    pub(super) fn open_channel(&mut self, list: &ListPage) {
        let Some(of) = url::Url::parse(&self.page)
            .ok()
            .and_then(|u| mdm_tools::lists::channel(&u))
        else {
            return;
        };
        if let Some(name) = &list.channel {
            self.title.clone_from(name);
        }
        self.paged = false;
        self.total = None;
        let mut tabs = list.tabs.clone();
        if tabs.is_empty() {
            tabs.push(Tab::Videos);
        }
        for tab in &tabs {
            let on = of.tab == *tab;
            self.checked.push(on);
            self.chosen += usize::from(on);
            self.entries.push(Entry {
                index: 0,
                url: mdm_tools::lists::Channel {
                    page: of.page.clone(),
                    tab: *tab,
                }
                .videos(),
                title: name(*tab).to_owned(),
                duration: None,
                unavailable: false,
                list: true,
            });
        }
        self.channel = Some(Channel {
            of,
            tabs,
            id: list.channel_id.clone(),
            sizes: HashMap::new(),
            counts: None,
        });
    }

    /// "Choose videos...": the channel's videos themselves, a page at a time, in the place of
    /// its playlists.
    pub(super) fn choose_videos(&mut self) {
        let Some(c) = self.channel.take() else { return };
        let tab = Some(c.of.tab)
            .filter(|t| c.tabs.contains(t))
            .or_else(|| c.tabs.first().copied())
            .unwrap_or_default();
        self.page = mdm_tools::lists::Channel { tab, ..c.of }.videos();
        self.paged = true;
        self.total = None;
        self.entries.clear();
        self.checked.clear();
        self.chosen = 0;
        self.rows = Default::default();
        self.by_hand.clear();
        self.there.clear();
        self.list_from(1);
    }

    /// The listing ended because the channel has no playlists: no failure, its videos are there.
    pub(super) fn no_playlists(&self, error: &str) -> bool {
        self.channel.is_some() && error.contains("does not have a playlists tab")
    }

    /// The lists are in: how many videos each has is asked, one after another.
    pub(super) fn count_lists(&mut self, ctx: &egui::Context) {
        let Some(c) = &mut self.channel else { return };
        let mut pages: Vec<(usize, String)> = c
            .tabs
            .iter()
            .enumerate()
            .filter_map(|(i, t)| Some((i, uploads(c.id.as_deref()?, *t)?)))
            .collect();
        let playlists = self.entries.iter().enumerate().skip(c.tabs.len());
        pages.extend(playlists.map(|(i, e)| (i, e.url.clone())));
        let ctx = ctx.clone();
        c.counts = Some(Counts::start(&self.exe, &self.browser, pages, move || {
            ctx.request_repaint();
        }));
    }

    pub(super) fn take_counts(&mut self) {
        if let Some(c) = &mut self.channel
            && let Some(counts) = &c.counts
        {
            c.sizes.extend(counts.take());
        }
    }

    /// How many videos the list on row `i` has, when known.
    pub(super) fn size(&self, i: usize) -> Option<u64> {
        self.channel.as_ref()?.sizes.get(&i).copied().flatten()
    }

    /// The lists ticked, each into a folder of its own in the channel's `folder`, named after
    /// it; all the channel's videos after them, into the channel's own (what the playlists
    /// brought is there already, and left out).
    pub(super) fn whole_lists<'a>(
        &self,
        ticked: impl Iterator<Item = &'a Entry>,
        folder: &Path,
    ) -> Vec<WholeList> {
        let mut names: HashSet<String> = HashSet::new();
        let mut lists = Vec::new();
        let mut all = Vec::new();
        for e in ticked {
            if e.index == 0 {
                all.push(WholeList {
                    page: e.url.clone(),
                    title: e.title.clone(),
                    folder: folder.to_owned(),
                    numbers: false,
                });
                continue;
            }
            // Two playlists of one name: a folder each.
            let name = mdm_engine::naming::sanitize(&e.title);
            let mut own = name.clone();
            let mut n = 2;
            while !names.insert(own.to_lowercase()) {
                own = format!("{name} ({n})");
                n += 1;
            }
            lists.push(WholeList {
                page: e.url.clone(),
                title: e.title.clone(),
                folder: folder.join(own),
                numbers: self.numbers,
            });
        }
        lists.extend(all);
        lists
    }

    /// A channel with playlists, listed (`/show video-playlist:channel`).
    pub(super) fn sample_channel(&mut self) {
        self.page = "https://www.youtube.com/@example/playlists".into();
        self.open_channel(&ListPage {
            title: self.title.clone(),
            total: None,
            channel: Some("A channel about downloads".into()),
            channel_id: None,
            tabs: vec![Tab::Videos, Tab::Shorts],
        });
        let lists = [
            "Download managers, a course",
            "Torrents, from the start",
            "Questions and answers",
            "Subtitles and languages",
        ];
        for (i, title) in lists.into_iter().enumerate() {
            self.take_entry(Entry {
                index: i as u64 + 1,
                url: format!("https://video.example/list/{i}"),
                title: title.into(),
                duration: None,
                unavailable: false,
                list: true,
            });
        }
        if let Some(c) = &mut self.channel {
            c.sizes = [(0, 214), (1, 36), (2, 12), (3, 8), (4, 41)]
                .into_iter()
                .map(|(i, n)| (i, Some(n)))
                .collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channels_uploads_have_a_playlist_of_their_own() {
        let id = "UC0123456789abcdefghijkl";
        assert_eq!(
            uploads(id, Tab::Shorts).as_deref(),
            Some("https://www.youtube.com/playlist?list=UUSH0123456789abcdefghijkl")
        );
        assert_eq!(uploads(id, Tab::Playlists), None);
        assert_eq!(uploads("UC-short", Tab::Videos), None);
    }
}
