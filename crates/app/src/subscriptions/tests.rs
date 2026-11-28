//! Subscriptions end to end, without a window: the lab server's podcast (crates/labserver,
//! `podcast.rs`) checked as the app checks it, its new episodes found once each, a feed that
//! didn't change answered 304, a feed that moved followed, a slow site holding no other check,
//! and the new episode downloaded by DDM's engine under the subscription's name. And, on
//! request (`--ignored`), the same against real feeds: a NASA podcast and Blender Studio's
//! YouTube channel (Creative Commons), one short item downloaded.

use std::time::{Duration, Instant};

use super::*;

fn job(store: &Store, id: u64) -> Job {
    let sub = store.get(id).unwrap();
    Job {
        id,
        source: sub.source.clone(),
        tabs: sub.opts.tabs,
        validators: sub.validators.clone(),
        ytdlp: None,
        limit: LISTED,
        net: mdm_engine::Options::default(),
    }
}

/// One check of `id`, its answer taken into `store` as the app takes it: the keys to download.
fn check_and_take(
    rt: &tokio::runtime::Runtime,
    store: &mut Store,
    id: u64,
    now: i64,
) -> (Vec<String>, Answer) {
    let c = rt.block_on(run(job(store, id)));
    let ans = c.result.unwrap_or_else(|e| panic!("check failed: {e:?}"));
    let sub = store.get_mut(id).unwrap();
    if let Some(s) = ans.source.clone() {
        sub.source = s;
    }
    if !ans.validators.is_empty() {
        sub.validators = ans.validators.clone();
    }
    let listed = if ans.not_modified {
        &[][..]
    } else {
        &ans.entries[..]
    };
    (store.take(id, ans.title.as_deref(), listed, now), ans)
}

#[test]
fn a_podcast_from_the_lab_server_checked_and_downloaded() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt
        .block_on(mdm_labserver::LabServer::start(Default::default()))
        .unwrap();
    let feed = lab.url("/podcast/feed.xml?upto=2&grow=3&size=64K");
    let mut store = Store::default();
    let id = store.add(
        &feed,
        Source::Feed { url: feed.clone() },
        "",
        Opts::default(),
        1,
        0,
    );
    // The first check: the latest one only, as asked.
    let t0 = Instant::now();
    let (keys, ans) = check_and_take(&rt, &mut store, id, 100);
    assert_eq!(keys, ["lab-ep-2"]);
    assert_eq!(ans.title.as_deref(), Some("Lab Podcast"));
    let sub = store.get(id).unwrap();
    assert_eq!(sub.title, "Lab Podcast");
    assert!(sub.validators[0].1.etag.is_some(), "its ETag kept");
    let e = sub.entry("lab-ep-2").unwrap();
    assert_eq!(
        (e.kind, e.ext.as_deref(), e.episode, e.season),
        (Kind::File, Some("mp3"), Some(2), Some(1))
    );
    assert_eq!(sub.entry("lab-ep-1").unwrap().state, State::Skipped);
    // Nothing changed: 304, nothing new, nothing read.
    let (keys, ans) = check_and_take(&rt, &mut store, id, 200);
    assert!(ans.not_modified && keys.is_empty());
    // One more episode: only it.
    std::thread::sleep(Duration::from_millis(3500).saturating_sub(t0.elapsed()));
    let (keys, ans) = check_and_take(&rt, &mut store, id, 300);
    assert!(!ans.not_modified);
    assert_eq!(keys, ["lab-ep-3"]);
    assert_eq!(store.get(id).unwrap().archive.len(), 3);
    // Downloaded by the engine under the subscription's pattern.
    let sub = store.get(id).unwrap().clone();
    let e = sub.entry("lab-ep-3").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let name = format!(
        "{}.{}",
        stem("{ep} - {title}", e, sub.shown_name()),
        e.ext.as_deref().unwrap()
    );
    assert_eq!(name, "S01E03 - Episode 3_ Lab notes.mp3");
    let dest = dir.path().join(&name);
    let _guard = rt.enter();
    let dl = mdm_engine::Download::start(
        mdm_engine::Request {
            url: url::Url::parse(&e.url).unwrap(),
            headers: Default::default(),
            dest: mdm_engine::Destination::File(dest.clone()),
        },
        mdm_engine::Options::default(),
    );
    rt.block_on(dl.wait()).unwrap();
    assert_eq!(std::fs::metadata(&dest).unwrap().len(), 64 << 10);
}

#[test]
fn moved_gone_and_slow_feeds() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt
        .block_on(mdm_labserver::LabServer::start(Default::default()))
        .unwrap();
    let real = lab.url("/podcast/feed.xml?upto=4&atom=1");
    // A feed that moved for good (301): followed, its new address kept.
    let old = lab.url(&format!(
        "/redirect?code=301&to={}",
        percent_encoding::utf8_percent_encode(&real, percent_encoding::NON_ALPHANUMERIC)
    ));
    let mut store = Store::default();
    let id = store.add(
        &old,
        Source::Feed { url: old.clone() },
        "",
        Opts::default(),
        0,
        0,
    );
    let (keys, ans) = check_and_take(&rt, &mut store, id, 1);
    assert!(keys.is_empty(), "new items only");
    assert_eq!(ans.entries.len(), 4, "Atom read");
    assert_eq!(
        store.get(id).unwrap().source,
        Source::Feed { url: real.clone() }
    );
    // Gone: said plainly.
    let gone = lab.url("/podcast/none.xml");
    let id2 = store.add(
        &gone,
        Source::Feed { url: gone.clone() },
        "",
        Opts::default(),
        0,
        0,
    );
    let c = rt.block_on(run(job(&store, id2)));
    assert_eq!(c.result.unwrap_err().0, Problem::Gone);
    // Not a feed (a page of the lab's site): the site changed.
    let page = lab.url("/site/");
    let id3 = store.add(
        &page,
        Source::Feed { url: page.clone() },
        "",
        Opts::default(),
        0,
        0,
    );
    assert_eq!(
        rt.block_on(run(job(&store, id3))).result.unwrap_err().0,
        Problem::Changed
    );
    // A site that goes silent holds no other check.
    let slow = lab.url("/gen/1M/slow.xml?stall_every=1&stall_after=0");
    let id4 = store.add(
        &slow,
        Source::Feed { url: slow.clone() },
        "",
        Opts::default(),
        0,
        0,
    );
    let stuck = rt.spawn(run(job(&store, id4)));
    let t = Instant::now();
    let c = rt.block_on(run(job(&store, id)));
    assert!(c.result.is_ok());
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    assert!(!stuck.is_finished(), "still waiting on its own");
    stuck.abort();
}

/// The real network (run by hand: `cargo test -p mdm-app real_feeds -- --ignored`): NASA's
/// "Houston We Have a Podcast" feed and Blender Studio's YouTube channel (Creative Commons),
/// each checked twice (the second finds nothing new), then the podcast's shortest episode
/// downloaded. The channel needs yt-dlp for its fallback only (its feed comes first);
/// MDM_TEST_YTDLP names one, else the PATH's.
#[test]
#[ignore = "real network"]
fn real_feeds() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut store = Store::default();
    let ytdlp = std::env::var_os("MDM_TEST_YTDLP")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("PATH").and_then(|p| {
                std::env::split_paths(&p)
                    .map(|d| {
                        d.join(if cfg!(windows) {
                            "yt-dlp.exe"
                        } else {
                            "yt-dlp"
                        })
                    })
                    .find(|f| f.is_file())
            })
        });
    let net = mdm_engine::Options::default();
    let check = |store: &mut Store, id: u64, now: i64| {
        let mut j = job(store, id);
        j.ytdlp = ytdlp.clone();
        j.net = net.clone();
        let c = rt.block_on(run(j));
        let ans = c
            .result
            .unwrap_or_else(|e| panic!("subscription {id}: {e:?}"));
        let sub = store.get_mut(id).unwrap();
        if let Some(s) = ans.source.clone() {
            sub.source = s;
        }
        if !ans.validators.is_empty() {
            sub.validators = ans.validators.clone();
        }
        let listed = if ans.not_modified {
            &[][..]
        } else {
            &ans.entries[..]
        };
        let n = ans.entries.len();
        (store.take(id, ans.title.as_deref(), listed, now), n)
    };
    // The podcast, through its Apple page: its feed found, its latest episode taken.
    let (src, _) =
        recognise("https://podcasts.apple.com/us/podcast/houston-we-have-a-podcast/id1262594123")
            .unwrap();
    let pod = store.add("nasa", src, "", Opts::default(), 1, 0);
    let (keys, n) = check(&mut store, pod, 1);
    assert!(n > 5, "episodes listed: {n}");
    assert_eq!(keys.len(), 1, "the latest one");
    assert!(matches!(
        store.get(pod).unwrap().source,
        Source::ApplePodcast { feed: Some(_), .. }
    ));
    let (again, _) = check(&mut store, pod, 2);
    assert!(again.is_empty(), "nothing new: {again:?}");
    // The channel: by its feed (its id read from its page once).
    let (src, tabs) = recognise("https://www.youtube.com/@BlenderStudio").unwrap();
    assert!(tabs.is_none());
    let ch = store.add("blender", src, "", Opts::default(), 2, 0);
    let (keys, n) = check(&mut store, ch, 1);
    assert!(n > 2, "videos listed: {n}");
    assert_eq!(keys.len(), 2);
    assert!(matches!(
        store.get(ch).unwrap().source,
        Source::YoutubeChannel {
            channel_id: Some(_),
            ..
        }
    ));
    assert!(keys.iter().all(|k| k.starts_with("youtube:")), "{keys:?}");
    let (again, _) = check(&mut store, ch, 2);
    assert!(again.is_empty(), "nothing new: {again:?}");
    // One short item of the podcast downloaded: its shortest episode (a trailer, often; the
    // feed's lengths of files aren't always given).
    let sub = store.get(pod).unwrap();
    let e = sub
        .entries
        .iter()
        .filter(|e| e.kind == Kind::File && e.duration.is_some_and(|d| d >= 30.0))
        .min_by_key(|e| e.duration.map(|d| d as u64))
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(format!(
        "{}.{}",
        stem(DEFAULT_PATTERN, e, sub.shown_name()),
        e.ext.as_deref().unwrap_or("mp3")
    ));
    let _guard = rt.enter();
    let dl = mdm_engine::Download::start(
        mdm_engine::Request {
            url: url::Url::parse(&e.url).unwrap(),
            headers: Default::default(),
            dest: mdm_engine::Destination::File(dest.clone()),
        },
        mdm_engine::Options::default(),
    );
    rt.block_on(dl.wait()).unwrap();
    assert!(
        std::fs::metadata(&dest).unwrap().len() > 100_000,
        "{}",
        dest.display()
    );
}
