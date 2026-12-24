use super::*;

mod size_tests {
    use super::*;

    /// The owner's report (0.6.5): Download complete said "Downloaded 221.39  MB (232147339
    /// Bytes)". Every size text, in every window (the list, the progress and complete windows,
    /// Properties, the tray's tip), has one space before its unit.
    #[test]
    fn sizes_have_one_space_before_the_unit() {
        let sizes = [0, 999, 1024, 65_536, 232_147_339, 3 << 30];
        for b in sizes {
            for text in [
                size(b),
                size3(b),
                rate(b as f64),
                crate::dialogs::dialog_size(b),
            ] {
                assert!(!text.contains("  "), "{text:?}");
            }
        }
        assert_eq!(crate::dialogs::dialog_size(232_147_339), size(232_147_339));
    }

    #[test]
    fn a_finished_download_is_as_long_as_what_came_down() {
        // The browser announced 178 MB; the server sent a 15 KB page and no size.
        assert_eq!(
            size_after(State::Done, None, 14473, Some(186662440)),
            Some(14473)
        );
        assert_eq!(
            size_after(State::Downloading, None, 14473, Some(186662440)),
            Some(186662440)
        );
        assert_eq!(size_after(State::Done, Some(100), 100, None), Some(100));
    }

    /// A torrent's check reads its files fast; that is no download speed (it showed 54 MB/s
    /// with nothing downloaded, then fell away), nor is its figure falling to what is there.
    #[test]
    fn a_check_is_no_speed() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + std::time::Duration::from_millis(ms);
        let mut speed = Speed::new(t0, 0);
        speed.take(State::Verifying, 500 << 20, at(500));
        speed.take(State::Verifying, 2600 << 20, at(1000));
        assert_eq!(speed.rate, 0.0, "checking reads, it doesn't download");
        // Checked: the figure is what is there (nothing); still no speed.
        speed.take(State::Downloading, 0, at(1500));
        speed.take(State::Downloading, 0, at(2000));
        assert_eq!(speed.rate, 0.0);
        // Then a piece comes: 1 MiB in the second and a half since.
        speed.take(State::Downloading, 1 << 20, at(3000));
        assert!((speed.rate - f64::from(1u32 << 20) / 1.5).abs() < 1.0);
    }

    /// The speed is the mean of the last seconds: bytes that come in bursts, a second of each
    /// two, don't make it (nor the time left) jump, and it falls to nothing once none come.
    #[test]
    fn the_speed_holds_still_through_bursts() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + std::time::Duration::from_millis(ms);
        let mut speed = Speed::new(t0, 0);
        let mut got = 0;
        for look in 1..=40u64 {
            if (look / 2) % 2 == 0 {
                got += 1_000_000;
            }
            speed.take(State::Downloading, got, at(look * 500));
            if look > 10 {
                let off = speed.rate / 1_000_000.0;
                assert!((0.7..=1.3).contains(&off), "{off} at look {look}");
            }
        }
        for look in 41..=51 {
            speed.take(State::Downloading, got, at(look * 500));
        }
        assert_eq!(speed.rate, 0.0, "none came for five seconds");
        // Started over: measured again from there.
        speed.take(State::Downloading, 10, at(26_000));
        speed.take(State::Downloading, 500_010, at(26_500));
        assert_eq!(speed.rate, 1_000_000.0);
    }

    /// The bytes counted as come (statistics, speed graphs) are the figures past where the run
    /// started, once.
    #[test]
    fn arrivals_count_what_came_once() {
        // Resumed at 1000: the probe's figure (0, nothing read yet) and the resume's own aren't
        // bytes that came.
        let mut a = Arrivals::new(1000);
        assert_eq!(a.take(State::Probing, 0), 0);
        assert_eq!(a.take(State::Downloading, 1000), 0);
        assert_eq!(a.take(State::Downloading, 1500), 500);
        assert_eq!(a.take(State::Downloading, 1500), 0, "nothing new");
        // Started over (the file changed on the server): counted again once past what it had.
        assert_eq!(a.take(State::Downloading, 200), 0);
        assert_eq!(a.take(State::Downloading, 1700), 200);
        // DDM was ended by force: the file goes on from its own state, behind the list's figure.
        let mut a = Arrivals::of_file(4300);
        assert_eq!(a.take(State::Probing, 0), 0);
        assert_eq!(a.take(State::Downloading, 900), 0);
        assert_eq!(a.take(State::Downloading, 1200), 300);
        // Less for a moment is no start (what a connection holds is being written)...
        assert_eq!(a.take(State::Downloading, 1100), 0);
        assert_eq!(a.take(State::Downloading, 1300), 100);
        // ... nothing at all is: the server sends no parts any more, all of it comes again.
        assert_eq!(a.take(State::Downloading, 0), 0);
        assert_eq!(a.take(State::Downloading, 250), 250);
        // A tiny file done before a figure while downloading: all of it at the end.
        let mut a = Arrivals::of_file(0);
        assert_eq!(a.take(State::Probing, 0), 0);
        assert_eq!(a.take(State::Done, 4096), 4096);
        // A torrent added over files already there: what its check reads didn't come.
        let mut a = Arrivals::new(0);
        assert_eq!(a.take(State::Verifying, 3000), 0);
        assert_eq!(a.take(State::Verifying, 9000), 0);
        assert_eq!(
            a.take(State::Downloading, 9000),
            0,
            "the check's end is its start"
        );
        assert_eq!(a.take(State::Downloading, 9400), 400);
        // A checksum checked at the end reads the file again: nothing more came.
        assert_eq!(a.take(State::Verifying, 100), 0);
        assert_eq!(a.take(State::Done, 9400), 0);
    }
}

fn video_item(size: Option<u64>, downloaded: u64, status: Status) -> Item {
    let url = Url::parse("https://example.org/a.mp4").unwrap();
    let mut it = Item::new(1, url, PathBuf::from("a.mp4"), Category::Video);
    it.size = size;
    it.downloaded = downloaded;
    it.status = status;
    it.video = Some(VideoSpec {
        selector: "18".into(),
        subs: Default::default(),
        ..Default::default()
    });
    it
}

/// A download's Referer is saved with it and comes back after a restart (Properties, Refresh
/// download address, Arrange files → By Referer); its cookies and the rest are never written.
#[test]
fn the_referer_is_saved_and_the_cookies_are_not() {
    let url = Url::parse("https://files.example/a.zip").unwrap();
    let mut it = Item::new(7, url, PathBuf::from("a.zip"), Category::Compressed);
    it.context = mdm_ipc::Command {
        referer: Some("https://page.example/downloads".into()),
        cookies: Some("session=s3cret".into()),
        user_agent: Some("Browser/1".into()),
        ..Default::default()
    };
    let json = serde_json::to_string(&it).unwrap();
    assert!(
        !json.contains("s3cret") && !json.contains("Browser/1"),
        "{json}"
    );
    let back: Item = serde_json::from_str(&json).unwrap();
    assert_eq!(
        back.context.referer.as_deref(),
        Some("https://page.example/downloads")
    );
    assert_eq!(back.context.cookies, None);
    // None: no key at all; a list from before reads as no context.
    it.context = Default::default();
    let json = serde_json::to_string(&it).unwrap();
    assert!(!json.contains("\"context\""), "{json}");
    let back: Item = serde_json::from_str(&json).unwrap();
    assert_eq!(back.context.referer, None);
}

/// Without a size there's no share to show: no 0 % (from #384).
#[test]
fn no_size_no_percentage() {
    let it = video_item(None, 5_000_000, Status::Downloading);
    assert_eq!(it.fraction(), None);
    assert_eq!(video_item(Some(0), 5, Status::Downloading).fraction(), None);
}

/// A video with all its bytes in may still be merging: 99.9 % until the file is finished,
/// with the real sizes beside it.
#[test]
fn a_video_reads_100_only_when_finished() {
    let m = 1 << 20;
    let running = video_item(Some(100 * m), 100 * m, Status::Downloading);
    assert_eq!(running.fraction(), Some(0.999));
    let done = video_item(Some(100 * m), 100 * m, Status::Complete);
    assert_eq!(done.fraction(), Some(1.0));
    let mut file = video_item(Some(100), 100, Status::Downloading);
    file.video = None;
    assert_eq!(file.fraction(), Some(1.0));
}

#[test]
fn a_folder_saved_as_shown_is_under_home() {
    let home = dirs::home_dir().unwrap();
    let dirs = vec![("Video".to_owned(), "Downloads/Video".to_owned())];
    let got = category_folder(Category::Video, Path::new("x"), &dirs);
    assert_eq!(got, home.join("Downloads/Video"));
    assert!(got.is_absolute());
    let whole = home.join("Elsewhere").display().to_string();
    let dirs = vec![("Video".to_owned(), whole.clone())];
    assert_eq!(
        category_folder(Category::Video, Path::new("x"), &dirs),
        PathBuf::from(whole)
    );
}

#[test]
fn categories() {
    assert_eq!(Category::of("a.ZIP"), Category::Compressed);
    assert_eq!(Category::of("movie.part.r01"), Category::Compressed);
    assert_eq!(Category::of("setup.exe"), Category::Programs);
    assert_eq!(Category::of("song.mp3"), Category::Music);
    assert_eq!(Category::of("README"), Category::General);
    assert_eq!(Category::of("x.unknown"), Category::General);
}

#[test]
fn formatting() {
    assert_eq!(size(7_392_461), "7.05 MB");
    assert_eq!(size(500), "500 Bytes");
    assert_eq!(time(14.2), "14 sec");
    assert_eq!(time(82.0), "1 min 22 sec");
    assert_eq!(time(7500.0), "2 hour(s) 5 min");
    assert_eq!(rate(12_187_628.0), "11.623 MB/sec");
}

mod stamp_tests {
    #[test]
    fn stamps_read_back_and_sort_by_time() {
        let apr = super::stamp_time("Apr 02 08:00:00 2027").unwrap();
        let oct = super::stamp_time("Oct 28 21:44:12 2026").unwrap();
        assert!(oct < apr, "October 2026 comes before April 2027");
        assert!(super::stamp_time("not a date").is_none());
    }

    #[test]
    fn english_stamps_follow_the_clock() {
        let at = |s| super::stamp_time(s).unwrap();
        // 24-hour: exactly as stored.
        for s in ["Oct 28 21:44:12 2026", "Jan 01 00:05:09 2027"] {
            assert_eq!(super::stamp_text(at(s), true), s);
        }
        // 12-hour (#392): midnight and noon are 12.
        assert_eq!(
            super::stamp_text(at("Oct 28 21:44:12 2026"), false),
            "Oct 28 9:44:12 PM 2026"
        );
        assert_eq!(
            super::stamp_text(at("Jan 01 00:05:09 2027"), false),
            "Jan 01 12:05:09 AM 2027"
        );
        assert_eq!(
            super::stamp_text(at("Jun 15 12:00:00 2027"), false),
            "Jun 15 12:00:00 PM 2027"
        );
    }
}

mod stamp_key_tests {
    use super::{stamp_key, stamp_time};

    /// The quick sort key of a stamp orders stamps as their times do, and agrees with chrono's
    /// reading; one in no format sorts as nothing.
    #[test]
    fn stamp_keys_sort_as_the_times() {
        let stamps = [
            "Dec 31 23:59:59 2025",
            "Jan 01 00:00:00 2026",
            "Jan 1 09:05:07 2026",
            "Oct 28 21:44:12 2026",
            "Nov 18 15:50:12 2026",
        ];
        let keys: Vec<i64> = stamps.iter().map(|s| stamp_key(s).unwrap()).collect();
        assert!(keys.windows(2).all(|w| w[0] < w[1]), "{keys:?}");
        assert_eq!(keys[3], 20261028214412);
        for s in stamps {
            let t = stamp_time(s).unwrap();
            assert_eq!(
                stamp_key(s).unwrap(),
                t.format("%Y%m%d%H%M%S").to_string().parse::<i64>().unwrap()
            );
        }
        assert_eq!(stamp_key("yesterday"), None);
        assert_eq!(stamp_key("Foo 28 21:44:12 2026"), None);
        assert_eq!(stamp_key(""), None);
    }
}

mod page_tests {
    use super::*;

    fn file(referer: Option<&str>) -> Item {
        let url = Url::parse("https://files.test/setup.exe").unwrap();
        let mut it = Item::new(3, url, PathBuf::from("setup.exe"), Category::Programs);
        it.context.referer = referer.map(str::to_owned);
        it.context.cookies = Some("session=secret".into());
        it.context.user_agent = Some("UA".into());
        it.page = referer.map(str::to_owned);
        it
    }

    /// The owner's report: a finished YouTube video's File Properties said "The web page from
    /// which this file was obtained: Unknown". A video's or a gallery's page is its own address;
    /// a file's, the page it was added from; a link added by hand has none.
    #[test]
    fn the_web_page_a_download_came_from() {
        assert_eq!(
            file(Some("https://files.test/get")).web_page().as_deref(),
            Some("https://files.test/get")
        );
        assert_eq!(file(None).web_page(), None, "added by hand: Unknown");
        let url = Url::parse("https://www.youtube.com/watch?v=abc").unwrap();
        let mut video = Item::new(4, url, PathBuf::from("a.mp4"), Category::Video);
        video.video = Some(VideoSpec {
            selector: "18".into(),
            subs: Default::default(),
            ..Default::default()
        });
        // The browser's Referer was the search that led there, not the video's page.
        video.context.referer = Some("https://www.google.com/".into());
        assert_eq!(
            video.web_page().as_deref(),
            Some("https://www.youtube.com/watch?v=abc")
        );
        // A list saved before the page was kept: the Referer it was sent with stands for it.
        let mut old = file(Some("https://files.test/get"));
        old.page = None;
        assert_eq!(old.web_page().as_deref(), Some("https://files.test/get"));
        // Never something that isn't a web page.
        let mut odd = file(None);
        odd.context.referer = Some("about:blank".into());
        assert_eq!(odd.web_page(), None);
    }

    /// A video's address in DDM's windows is its stream's once a run found it, its page beside
    /// it; a stream DDM reads itself came from the page it plays on. Both were the page's, or
    /// both the stream's.
    #[test]
    fn a_videos_address_is_its_streams_and_its_page_its_own() {
        use mdm_tools::direct::{Finish, Saved, SavedKind, SavedStream};
        const PAGE: &str = "https://video.test/watch/7";
        const STREAM: &str = "https://media.test/7/720p.mp4?sig=1";
        const MANIFEST: &str = "https://media.test/7/master.m3u8";
        let shown = |i: &Item| (i.file_address(), i.web_page().unwrap_or_default());
        let both = |a: &str, page: &str| (a.to_owned(), page.to_owned());
        let video = |url: &str, direct: Option<&str>| {
            let url = Url::parse(url).unwrap();
            let mut i = Item::new(5, url, PathBuf::from("a.mp4"), Category::Video);
            i.video = Some(VideoSpec {
                direct: direct.map(str::to_owned),
                ..Default::default()
            });
            i
        };
        let found = |manifest: Option<&str>| Saved {
            output: "a.mp4".into(),
            streams: vec![SavedStream {
                format_id: "22".into(),
                path: "a.f22.mp4".into(),
                url: Url::parse(STREAM).unwrap(),
                kind: SavedKind::File,
                size: None,
                exact: false,
                extra: None,
                extra_key: None,
                headers: Vec::new(),
                browser: None,
            }],
            finish: Finish::One,
            manifest: manifest.map(|m| Url::parse(m).unwrap()),
            extras: Default::default(),
            captions: Vec::new(),
        };
        let mut i = video(PAGE, None);
        assert_eq!(shown(&i), both(PAGE, PAGE), "not looked up yet");
        i.video.as_mut().unwrap().saved = Some(found(None));
        assert_eq!(shown(&i), both(STREAM, PAGE));

        // A stream DDM reads itself: the page is the one the browser said, or not known.
        let mut i = video(MANIFEST, Some(MANIFEST));
        i.video.as_mut().unwrap().saved = Some(found(Some(MANIFEST)));
        assert_eq!(shown(&i), both(MANIFEST, ""));
        i.page = Some(PAGE.into());
        assert_eq!(shown(&i), both(MANIFEST, PAGE));
        // Refresh download address gave it another stream, then the page it plays on.
        let other = "https://media.test/8/master.m3u8";
        i.url = Url::parse(other).unwrap();
        assert_eq!(shown(&i), both(other, PAGE));
        i.url = Url::parse(PAGE).unwrap();
        assert_eq!(shown(&i), both(MANIFEST, PAGE));
        i.video.as_mut().unwrap().saved = None;
        assert_eq!(shown(&i), both(MANIFEST, PAGE));

        assert_eq!(
            file(Some(PAGE)).file_address(),
            "https://files.test/setup.exe"
        );
    }

    /// The page its tab showed, not the Referer cut to the site: Refresh download address opens it.
    #[test]
    fn a_handed_over_download_keeps_the_page_it_was_on() {
        let from = |web_page: Option<&str>, referer: Option<&str>| {
            page_from(&mdm_ipc::Command {
                web_page: web_page.map(str::to_owned),
                referer: referer.map(str::to_owned),
                ..Default::default()
            })
        };
        let (page, site) = ("https://files.test/tools/a", "https://files.test/");
        assert_eq!(from(Some(page), Some(site)).as_deref(), Some(page));
        assert_eq!(from(None, Some(site)).as_deref(), Some(site));
        assert_eq!(from(Some("about:blank"), Some(site)).as_deref(), Some(site));
        assert_eq!(from(None, Some("about:blank")), None);
    }

    /// The Referer and the page are written with the list (File Properties shows them after a
    /// restart; a resume sends the Referer again); the cookies and the User-Agent never are.
    #[test]
    fn the_referer_and_the_page_are_kept_the_cookies_not() {
        let it = file(Some("https://files.test/get"));
        let json = serde_json::to_string(&it).unwrap();
        assert!(
            json.contains("\"referer\":\"https://files.test/get\""),
            "{json}"
        );
        assert!(
            json.contains("\"page\":\"https://files.test/get\""),
            "{json}"
        );
        assert!(!json.contains("secret") && !json.contains("UA"), "{json}");
        let back: Item = serde_json::from_str(&json).unwrap();
        assert_eq!(
            back.context.referer.as_deref(),
            Some("https://files.test/get")
        );
        assert_eq!(back.page.as_deref(), Some("https://files.test/get"));
        assert_eq!(back.context.cookies, None);
        assert_eq!(back.context.user_agent, None);
        // None of either: neither key is written, and a list from before reads as before.
        let json = serde_json::to_string(&file(None)).unwrap();
        assert!(
            !json.contains("\"referer\"") && !json.contains("\"page\""),
            "{json}"
        );
        let back: Item = serde_json::from_str(&json).unwrap();
        assert_eq!(back.context.referer, None);
    }
}

mod address_tests {
    #[test]
    fn an_address_without_its_scheme_is_https() {
        let u = super::parse_address(" www.example.com/a.zip ").unwrap();
        assert_eq!(u.as_str(), "https://www.example.com/a.zip");
        assert_eq!(super::parse_address("ftp://h/f").unwrap().scheme(), "ftp");
        assert!(super::parse_address("not an address").is_err());
    }
}

mod finished_file_gone_tests {
    use super::*;

    #[test]
    fn only_a_finished_file_gone_from_a_drive_that_is_there() {
        let dir = std::env::temp_dir().join(format!("mdm-342-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let there = dir.join("there.bin");
        std::fs::write(&there, b"x").unwrap();
        assert!(!finished_file_gone(Status::Complete, &there));
        assert!(finished_file_gone(Status::Complete, &dir.join("gone.bin")));
        // Not finished: its file isn't expected yet.
        assert!(!finished_file_gone(Status::Queued, &dir.join("gone.bin")));
        // Deleted with its folder (a season of a series).
        let season = dir.join("Series").join("Season 1").join("gone.mkv");
        assert!(finished_file_gone(Status::Complete, &season));
        // An empty folder is what an unplugged drive leaves where it was mounted.
        let mount = dir.join("drive");
        std::fs::create_dir(&mount).unwrap();
        let far = mount.join("Films").join("away.mkv");
        assert!(!finished_file_gone(Status::Complete, &far));
        std::fs::remove_dir_all(&dir).unwrap();
        // Only the top of its drive is left, or not even that: maybe another drive, or none.
        let top = dir.ancestors().last().unwrap();
        let other = top.join("no such folder of DDM's").join("away.mkv");
        assert!(!finished_file_gone(Status::Complete, &other));
    }
}

mod gallery_tests {
    use super::*;

    /// #769: a gallery's row follows DDM's engine: the bytes of its files and their connections
    /// as they come down, its files done of those listed; a new speed limit applies at once to
    /// all its files together (the gallery is no helper to start again for it); and once done,
    /// its files are kept for its folder's rename and their mark.
    #[test]
    fn a_gallery_row_follows_the_engine() {
        use mdm_labserver::{Config, LabServer};
        use std::time::Duration;
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("gallery.test - birds");
        let page = Url::parse("https://gallery.test/birds").unwrap();
        let listed = (0..3u64)
            .map(|i| mdm_tools::gallery::Listed {
                url: lab.url(&format!("/gen/1M/bird{i}.jpg?seed={}&rate=512K", 30 + i)),
                path: folder.join(format!("bird{i}.jpg")),
                extension: "jpg".into(),
                headers: Vec::new(),
            })
            .collect();
        let engine = mdm_tools::streams::Engine {
            handle: rt.handle().clone(),
            opts: mdm_engine::Options {
                max_connections: 2,
                ..Default::default()
            },
        };
        let job =
            mdm_tools::gallery::GalleryJob::start_listed(page.as_str(), &folder, listed, engine);
        let mut item = Item::new(1, page.clone(), folder.clone(), Category::General);
        item.gallery = Some(GallerySpec::default());
        item.status = Status::Downloading;
        item.live = Some(Live::new(
            Job::Gallery {
                job,
                url: page.clone(),
            },
            0,
        ));
        let end = Instant::now() + Duration::from_secs(60);
        let mut connections = 0;
        while item.downloaded < 512 << 10 {
            assert!(!item.poll(), "{:?}", item.error);
            connections = connections.max(item.snap.as_ref().map_or(0, |s| s.connections.len()));
            assert!(Instant::now() < end, "{:?}", item.log);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(item.status, Status::Downloading);
        assert!(connections >= 2, "two files at once: {connections}");
        let files = item.gallery_files().expect("a gallery's files");
        assert_eq!(files.listed, Some(3));
        assert_eq!(files.by_gallery_dl, 0);
        let live = item.live.as_ref().unwrap();
        assert!(!live.dl.is_helper(), "a new limit doesn't start it again");
        live.dl.set_speed_limit(Some(128 << 10));
        assert_eq!(live.dl.speed_limit(), Some(128 << 10));
        std::thread::sleep(Duration::from_millis(600));
        item.poll();
        let (a, t) = (item.downloaded, Instant::now());
        std::thread::sleep(Duration::from_secs(2));
        item.poll();
        let rate = (item.downloaded - a) as f64 / t.elapsed().as_secs_f64();
        assert!(
            rate < 200.0 * 1024.0,
            "one limit for its files: {rate:.0} B/s"
        );
        item.live.as_ref().unwrap().dl.set_speed_limit(None);
        while !item.poll() {
            assert!(Instant::now() < end, "{:?}", item.log);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(item.status, Status::Complete, "{:?}", item.error);
        assert_eq!(item.downloaded, 3 << 20);
        assert_eq!(item.size, Some(3 << 20));
        assert!(
            item.log
                .iter()
                .any(|(_, t)| t == "Saved 3 files (0 already there)"),
            "{:?}",
            item.log
        );
        let mut written = item.written_files.clone().unwrap_or_default();
        written.sort();
        let all: Vec<PathBuf> = (0..3)
            .map(|i| folder.join(format!("bird{i}.jpg")))
            .collect();
        assert_eq!(written, all);
        let mark = item.pending_mark.as_ref().expect("marked once done");
        assert_eq!(mark.gallery_files.len(), 3);
        assert_eq!(mark.url, page.as_str());
    }

    /// Stopped part-way, it knows the file it saved and those it was at (Delete with its files
    /// takes them), and the saved one is marked as downloaded from the web now: its next run
    /// says only what it saves itself.
    #[test]
    fn a_stopped_gallery_knows_its_files() {
        use mdm_labserver::{Config, LabServer};
        use std::time::Duration;
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("birds");
        let page = Url::parse("https://gallery.test/birds").unwrap();
        let listed = [
            ("a.jpg", "20K", "8M"),
            ("b.jpg", "2M", "64K"),
            ("c.jpg", "2M", "64K"),
        ]
        .map(|(name, size, rate)| mdm_tools::gallery::Listed {
            url: lab.url(&format!("/gen/{size}/{name}?rate={rate}")),
            path: folder.join(name),
            extension: "jpg".into(),
            headers: Vec::new(),
        })
        .to_vec();
        let engine = mdm_tools::streams::Engine {
            handle: rt.handle().clone(),
            opts: mdm_engine::Options {
                max_connections: 2,
                ..Default::default()
            },
        };
        let job =
            mdm_tools::gallery::GalleryJob::start_listed(page.as_str(), &folder, listed, engine);
        let mut item = Item::new(1, page.clone(), folder.clone(), Category::General);
        item.gallery = Some(GallerySpec::default());
        item.status = Status::Downloading;
        item.live = Some(Live::new(Job::Gallery { job, url: page }, 0));
        let end = Instant::now() + Duration::from_secs(60);
        // The small one is saved, the others came a little way.
        while item.downloaded < 100 << 10 {
            assert!(!item.poll(), "{:?}", item.log);
            assert!(Instant::now() < end, "{:?}", item.log);
            std::thread::sleep(Duration::from_millis(20));
        }
        item.live.as_ref().unwrap().dl.cancel();
        while !item.poll() {
            assert!(Instant::now() < end, "{:?}", item.log);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(item.status, Status::Stopped);
        let mut written = item.written_files.clone().unwrap();
        written.sort();
        assert_eq!(written, ["a.jpg", "b.jpg", "c.jpg"].map(|n| folder.join(n)));
        let mark = item.pending_mark.as_ref().expect("what it saved is marked");
        assert_eq!(mark.gallery_files, [folder.join("a.jpg")]);
    }
}

/// A row is found by its number wherever it stands: in the order downloads are added, and in a
/// list whose rows are in another one.
#[test]
fn a_row_is_found_by_its_number() {
    let item = |id| {
        let url = "http://files.test/a.zip".parse().unwrap();
        Item::new(id, url, PathBuf::from("a.zip"), Category::General)
    };
    for ids in [vec![1, 2, 5, 9, 12], vec![9, 1, 12, 2, 5], vec![7], vec![]] {
        let mut items: Vec<Item> = ids.iter().map(|&id| item(id)).collect();
        for (at, &id) in ids.iter().enumerate() {
            assert_eq!(row_at(&items, id), Some(at), "{id} in {ids:?}");
            assert_eq!(row(&items, id).map(|i| i.id), Some(id));
            assert_eq!(row_mut(&mut items, id).map(|i| i.id), Some(id));
        }
        for gone in [0, 3, 13] {
            assert_eq!(row_at(&items, gone), None, "{gone} in {ids:?}");
        }
    }
}
