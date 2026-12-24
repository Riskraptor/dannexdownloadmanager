//! Link grabber's made-up pages, nothing asked of the network: `/show grabber` (the docs'
//! screenshots) and `/show grabber-many:<n>` (its speed with thousands of links).

use url::Url;

use super::{Grabber, LinkState};
use crate::transfer::Imported;

impl Grabber {
    /// `/show grabber`: a page's links as looked up: a split archive, the same manual on a
    /// mirror (shown once), a download page's link the server named, one in the list already,
    /// one still being looked up, a web page (hidden).
    pub fn sample(&mut self) {
        let page = Some("https://example.com/files/".to_owned());
        // Each link, its text on the page, and what its look-up found: the server's name (or
        // none: the address's), its size, its state.
        type Found = (
            &'static str,
            &'static str,
            Option<&'static str>,
            Option<u64>,
            LinkState,
        );
        let links: [Found; 15] = [
            (
                "https://dl.example.com/holiday.part1.rar",
                "Holiday photos, part 1",
                None,
                Some(1_610_612_736),
                LinkState::Online,
            ),
            (
                "https://dl.example.com/holiday.part2.rar",
                "Part 2",
                None,
                Some(1_610_612_736),
                LinkState::Online,
            ),
            (
                "https://dl.example.com/holiday.part3.rar",
                "Part 3",
                None,
                Some(838_860_800),
                LinkState::Online,
            ),
            (
                "https://example.com/files/manual.pdf",
                "User manual (PDF)",
                None,
                Some(2_516_582),
                LinkState::Online,
            ),
            (
                "https://mirror.example.net/files/manual.pdf",
                "Manual, mirror",
                None,
                Some(2_516_582),
                LinkState::Online,
            ),
            (
                "https://example.com/download.php?id=7",
                "Font collection",
                Some("Font collection 2026.zip"),
                Some(31_457_280),
                LinkState::Online,
            ),
            (
                "https://example.com/files/setup.exe",
                "Download the installer",
                None,
                Some(48_234_496),
                LinkState::Online,
            ),
            (
                "https://media.example.com/trailer-1080p.mp4",
                "Watch the trailer (1080p)",
                None,
                Some(187_695_104),
                LinkState::Online,
            ),
            (
                "https://media.example.com/theme-song.mp3",
                "Theme song",
                None,
                Some(6_291_456),
                LinkState::Online,
            ),
            (
                "https://media.example.com/poster.jpg",
                "Poster",
                None,
                Some(1_153_434),
                LinkState::Online,
            ),
            (
                "https://media.example.com/wallpaper-4k.png",
                "Wallpaper, 4K",
                None,
                None,
                LinkState::Checking,
            ),
            (
                "https://example.com/files/old-version.zip",
                "Previous version",
                None,
                None,
                LinkState::Offline(404),
            ),
            (
                "https://example.net/files/soundtrack.zip",
                "Soundtrack",
                None,
                None,
                super::state_of(&mdm_engine::Error::BotCheck),
            ),
            (
                "https://example.com/files/release-notes.txt",
                "What's new",
                None,
                Some(12_288),
                LinkState::Online,
            ),
            (
                "https://example.com/files/index.html",
                "Home",
                None,
                None,
                LinkState::Page,
            ),
        ];
        let found = links
            .iter()
            .map(|(u, text, ..)| Imported {
                url: (*u).to_owned(),
                referer: page.clone(),
                text: (*text).to_owned(),
                ..Default::default()
            })
            .collect();
        // i18n: in Link grabber, where the addresses came from: a page in the browser
        let from = crate::i18n::t("Links from the browser").to_owned();
        let known = "https://example.com/files/release-notes.txt";
        self.add(found, from, |u| u.as_str() == known);
        for (l, (_, _, name, size, state)) in self.links.iter_mut().zip(links) {
            if l.known {
                continue;
            }
            if let Some(name) = name {
                l.name = name.to_owned();
                l.renamed();
            }
            l.named = state == LinkState::Online;
            l.size = size;
            l.state = state;
        }
        self.lookups.looked = self.links.iter().filter(|l| !l.known).count() - 1;
        self.changed();
    }

    /// `/show grabber:videos`: a channel's page on a video site, its videos by their titles.
    pub fn sample_videos(&mut self) {
        let titles = [
            "Segmented downloads, explained",
            "Resuming a broken download",
            "Torrents and magnet links",
            "Queues and the scheduler",
            "Video pages and subtitles",
            "Everything new this spring",
        ];
        let videos = titles
            .iter()
            .enumerate()
            .map(|(i, t)| (format!("https://www.youtube.com/watch?v=sample0000{i}"), *t));
        self.sample_page(videos.chain([
            (
                "https://www.youtube.com/@sample/playlists".into(),
                "Playlists",
            ),
            ("https://example.com/slides.pdf".into(), "The slides (PDF)"),
        ]));
    }

    /// `/show grabber:pages`: a channel's page with no video's link in it.
    pub fn sample_pages(&mut self) {
        self.sample_page(
            [
                ("https://www.youtube.com/@sample/playlists", "Playlists"),
                ("https://www.youtube.com/@sample/community", "Posts"),
                ("https://example.com/about", "About"),
            ]
            .map(|(u, t)| (u.to_owned(), t))
            .into_iter(),
        );
    }

    /// `/show grabber:folder`: a folder of a server, read whole.
    pub fn sample_folder(&mut self) {
        let file = |folders: &str, name: &str, size: u64| {
            let folders = folders.split('/').filter(|f| !f.is_empty());
            let at: String = folders.clone().map(|f| format!("{f}/")).collect();
            let at = format!("ftp://files.example.org/fonts/{at}{name}");
            mdm_sitegrab::folder::File {
                url: Url::parse(&at).expect("a sample's address"),
                folders: folders.map(str::to_owned).collect(),
                name: name.to_owned(),
                named: true,
                size: Some(size),
                hash: None,
                ask: false,
            }
        };
        let folder = mdm_sitegrab::folder::Folder {
            name: "fonts".to_owned(),
            files: vec![
                file("", "readme.txt", 4_410),
                file("", "all-fonts.zip", 88_200_310),
                file("open/regular", "Sample-Regular.ttf", 310_220),
                file("open/regular", "license.txt", 4_410),
                file("open/bold", "Sample-Bold.ttf", 322_118),
                file("open/bold", "license.txt", 4_410),
                file("specimens", "Sample.pdf", 2_410_998),
            ],
            cut: false,
        };
        let at = Url::parse("ftp://files.example.org/fonts/").expect("a sample's address");
        let name = folder.name.clone();
        let read = super::pages::files_of(folder, &at, None, &Imported::default());
        self.add(read.links, name, |_| false);
    }

    /// `/show grabber:tabs`: links of the browser's open tabs, some still being read.
    pub fn sample_tabs(&mut self) {
        self.look_up = false;
        let tab = |id: i64, title: &str, site: &str| {
            std::sync::Arc::new(super::Tab {
                batch: "sample".to_owned(),
                id,
                title: title.to_owned(),
                site: site.to_owned(),
                chosen: true,
            })
        };
        let page = tab(1, "Downloads: Sample Office", "office.example.com");
        let video = tab(2, "Segmented downloads, explained", "youtube.com");
        let book = tab(
            3,
            "The complete manual, second edition",
            "books.example.org",
        );
        let found = [
            (
                &page,
                "https://office.example.com/get/office-setup.exe",
                "Windows, 64-bit",
                false,
            ),
            (
                &page,
                "https://office.example.com/get/office-manual.pdf",
                "Manual",
                false,
            ),
            (
                &page,
                "https://office.example.com/get/templates.zip",
                "More templates",
                false,
            ),
            (
                &video,
                "https://www.youtube.com/watch?v=sample00000",
                "Segmented downloads, explained",
                true,
            ),
            (
                &video,
                "https://www.youtube.com/watch?v=sample00001",
                "Resuming a broken download",
                false,
            ),
            (
                &book,
                "https://books.example.org/files/manual-2nd.epub",
                "EPUB",
                false,
            ),
        ];
        let found = found
            .map(|(tab, url, text, own)| Imported {
                url: url.to_owned(),
                referer: Some(format!("https://{}/", tab.site)),
                text: text.to_owned(),
                tab: Some(tab.clone()),
                own,
                ..Default::default()
            })
            .into();
        self.add(found, String::new(), |_| false);
        for (done, of) in [(1, 12), (7, 12)] {
            self.tab_read(&mdm_ipc::TabLinks {
                batch: "sample".to_owned(),
                done,
                of,
                closes: true,
                ..Default::default()
            });
        }
        let sizes = [184_549_376, 6_291_456, 12_582_912, 0, 0, 3_145_728];
        for (l, size) in self.links.iter_mut().zip(sizes) {
            if size > 0 {
                l.size = Some(size);
                l.state = LinkState::Online;
            }
        }
        self.lookups.looked = self.links.len();
        self.changed();
    }

    fn sample_page(&mut self, links: impl Iterator<Item = (String, &'static str)>) {
        self.look_up = false;
        let found = links
            .map(|(url, text)| Imported {
                url,
                referer: Some("https://www.youtube.com/@sample/videos".to_owned()),
                text: text.to_owned(),
                ..Default::default()
            })
            .collect();
        let from = crate::i18n::t("Links from the browser").to_owned();
        self.add(found, from, |_| false);
    }

    /// `/show grabber-many:<n>`: a page's `n` links of every kind, as looked up.
    pub fn many(&mut self, n: usize) {
        const KINDS: [(&str, &str, u64); 8] = [
            ("mp4", "Episode", 734_003_200),
            ("mp3", "Track", 7_340_032),
            ("jpg", "Photo", 2_202_009),
            ("pdf", "Chapter", 1_572_864),
            ("zip", "Bundle", 52_428_800),
            ("exe", "Setup", 98_566_144),
            ("png", "Scan", 4_194_304),
            ("epub", "Book", 3_145_728),
        ];
        let page = Some("https://archive.example.org/collection/".to_owned());
        let found = (0..n)
            .map(|k| {
                let (ext, word, _) = KINDS[k % KINDS.len()];
                let host = [
                    "archive.example.org",
                    "cdn.example.net",
                    "files.example.com",
                ][k % 3];
                Imported {
                    url: format!("https://{host}/items/{word}-{:04}.{ext}", k + 1).to_lowercase(),
                    referer: page.clone(),
                    text: format!("{word} {}", k + 1),
                    ..Default::default()
                }
            })
            .collect();
        // i18n: in Link grabber, where the addresses came from: a page in the browser
        let from = crate::i18n::t("Links from the browser").to_owned();
        self.add(found, from, |_| false);
        for (k, l) in self.links.iter_mut().enumerate() {
            let (_, _, size) = KINDS[k % KINDS.len()];
            l.size = Some(size + (k as u64 * 7919) % 100_000);
            l.named = true;
            l.state = if k % 97 == 13 {
                LinkState::Offline(404)
            } else {
                LinkState::Online
            };
        }
        self.lookups.looked = self.links.len();
        self.changed();
    }
}
