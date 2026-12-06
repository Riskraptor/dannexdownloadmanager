use super::*;
use mdm_ipc::{Command, VideoLookup, VideoPick};
use mdm_tools::video::Subs;

/// A stream's manifest as yt-dlp sees it (named after its address) with two variants and
/// German subtitles.
const STREAM: &str = r#"{"title": "master", "duration": 60, "formats": [
    {"format_id": "hls-2500", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "mp4a", "tbr": 2500},
    {"format_id": "hls-800", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "tbr": 800}],
    "subtitles": {"de": [{"name": "German"}]}}"#;
const SRC: &str = "https://cdn.test/v/hls/master.m3u8";
const PAGE: &str = "https://videos.test/watch?v=1";

fn look(address: &str, title: Option<&str>, store: Option<&str>) -> VideoLookup {
    VideoLookup {
        address: address.into(),
        title: title.map(str::to_owned),
        store_id: store.map(str::to_owned),
        prefetch: false,
        stream: false,
    }
}

/// The same, asked ahead of a click.
fn ahead(address: &str) -> VideoLookup {
    VideoLookup {
        prefetch: true,
        ..look(address, None, None)
    }
}

/// Still looking up `token`, merged qualities offered or not.
fn pending(token: &str, merge: bool) -> VideoLookupAnswer {
    VideoLookupAnswer {
        merge: Some(merge),
        early: Some(true),
        ..VideoLookupAnswer::pending(token)
    }
}

/// The host's command: the browser's context with the look-up.
fn sent(private: bool, cookies: &str) -> Command {
    Command {
        referer: Some(PAGE.into()),
        cookies: Some(cookies.into()),
        user_agent: Some("UA".into()),
        private,
        startup: true,
        ..Default::default()
    }
}

fn pick(token: &str, choice: usize, store: Option<&str>) -> VideoPick {
    VideoPick {
        token: token.into(),
        choice,
        want: None,
        store_id: store.map(str::to_owned),
        now: false,
    }
}

/// The look-up's thread, as yt-dlp answers it.
fn answered(job: &Job, json: &str) {
    let v = mdm_tools::resolve::parse_looked(json.as_bytes()).unwrap();
    *lock(&job.found) = Found::of(Ok(v), false);
}

#[test]
fn each_look_up_keeps_its_own_context() {
    let mut l = Lookups::default();
    let now = Instant::now();
    let a = l
        .begin(
            &look(
                SRC,
                Some(" A talk: in Lisbon "),
                Some("firefox-container-1"),
            ),
            &sent(false, "a=1"),
            false,
            now,
        )
        .unwrap();
    let b = l
        .begin(&look(PAGE, None, None), &sent(false, "b=2"), false, now)
        .unwrap();
    assert_ne!(a.token, b.token);
    assert_eq!(a.token.len(), 64);
    // yt-dlp asks with each one's own.
    assert_eq!(
        (a.address.as_str(), a.browser.cookies.as_deref()),
        (SRC, Some("a=1"))
    );
    assert_eq!(
        (b.address.as_str(), b.browser.cookies.as_deref()),
        (PAGE, Some("b=2"))
    );
    assert_eq!(a.browser.referer.as_deref(), Some(PAGE));
    assert_eq!(l.poll(&a.token, now), pending(&a.token, false));
    answered(&a, STREAM);
    let ready = l.poll(&a.token, now);
    assert_eq!(ready.state, lookup::READY);
    assert_eq!(ready.merge, Some(false));
    let keys: Vec<_> = ready.choices.iter().map(|c| c.key.as_deref()).collect();
    assert_eq!(keys, [Some("v720"), Some("v360")], "what each one is");
    assert_eq!(ready.token.as_deref(), Some(a.token.as_str()));
    assert_eq!(
        ready.title.as_deref(),
        Some("A talk: in Lisbon"),
        "the page's, not yt-dlp's `master`"
    );
    assert_eq!(ready.choices.len(), 2);
    assert!(
        ready.choices[0].label.contains("720p"),
        "{:?}",
        ready.choices
    );
    assert_eq!(ready.choices[0].ext, "mp4");
    assert_eq!(ready.choices[0].size, Some(60 * 2500 * 125), "estimated");
    assert!(ready.choices.iter().all(|c| !c.audio), "videos");
    assert_eq!(l.poll(&b.token, now).state, lookup::PENDING, "its own");
    // The choice takes the look-up's context and DDM's selector for that place.
    let p = l
        .pick(&pick(&a.token, 1, Some("firefox-container-1")), false, now)
        .unwrap();
    assert_eq!(p.address, SRC);
    assert_eq!(p.context.cookies.as_deref(), Some("a=1"));
    assert_eq!(p.context.referer.as_deref(), Some(PAGE));
    assert_eq!(p.context.user_agent.as_deref(), Some("UA"));
    assert_eq!(p.context.video_title.as_deref(), Some("A talk: in Lisbon"));
    assert!(!p.context.private && !p.context.startup);
    assert_eq!(p.choice.selector, "b[height=360]");
    // Once.
    assert!(
        l.pick(&pick(&a.token, 1, Some("firefox-container-1")), false, now)
            .is_none()
    );
    assert_eq!(l.poll(&a.token, now).state, lookup::GONE);
    assert_eq!(l.poll("nonsense", now).state, lookup::GONE);
}

/// A private window's look-up is taken from a private window only, and from the same
/// cookie store; a normal one from a normal window only.
#[test]
fn a_private_windows_look_up_is_its_own() {
    let mut l = Lookups::default();
    let now = Instant::now();
    let private = l
        .begin(
            &look(PAGE, None, Some("firefox-private")),
            &sent(true, "p=1"),
            false,
            now,
        )
        .unwrap();
    let normal = l
        .begin(&look(PAGE, None, None), &sent(false, "n=1"), false, now)
        .unwrap();
    answered(&private, STREAM);
    answered(&normal, STREAM);
    let t = private.token.clone();
    assert!(
        l.pick(&pick(&t, 0, Some("firefox-private")), false, now)
            .is_none()
    );
    assert!(l.pick(&pick(&t, 0, None), true, now).is_none());
    assert!(
        l.pick(&pick(&t, 0, Some("firefox-default")), true, now)
            .is_none()
    );
    assert!(l.pick(&pick(&normal.token, 0, None), true, now).is_none());
    assert!(
        l.pick(&pick(&normal.token, 0, Some("firefox-private")), false, now)
            .is_none()
    );
    // The refusals forgot nothing.
    let p = l
        .pick(&pick(&t, 0, Some("firefox-private")), true, now)
        .unwrap();
    assert!(p.context.private);
    assert_eq!(p.context.cookies.as_deref(), Some("p=1"));
    // A blank store is none.
    assert!(
        l.pick(&pick(&normal.token, 0, Some(" ")), false, now)
            .is_some()
    );
}

/// A second click on the same video, with the same browser context, gets a token of its own
/// for the first click's look-up: no second yt-dlp, no place among the two taken, the same
/// answer when it comes, yt-dlp's kept answer for its download; its own page title (each
/// click names its file after its page). Shared after a choice was taken from it, too.
#[test]
fn a_second_click_shares_the_first_look_up() {
    let mut l = Lookups::default();
    let now = Instant::now();
    let first = l
        .begin(
            &look(SRC, Some("Talk A"), None),
            &sent(false, "a=1"),
            false,
            now,
        )
        .unwrap();
    let other = l
        .begin(&look(PAGE, None, None), &sent(false, "b=2"), false, now)
        .unwrap();
    let third = l
        .begin(&look(PAGE, None, None), &sent(false, "c=3"), false, now)
        .unwrap();
    // Every place taken: still shared.
    let later = now + Duration::from_secs(30);
    let second = l
        .share(
            &look(SRC, Some("Talk B"), None),
            &sent(false, "a=1"),
            false,
            later,
        )
        .expect("shared");
    assert_ne!(second, first.token);
    assert_eq!(l.running.load(Ordering::SeqCst), RUNNING, "no place taken");
    assert_eq!(l.poll(&second, later), pending(&second, false));
    answered(&first, STREAM);
    first.info.fill(STREAM.as_bytes().to_vec(), false);
    let (a, b) = (l.poll(&first.token, later), l.poll(&second, later));
    assert_eq!(
        (a.state.as_str(), b.state.as_str()),
        (lookup::READY, lookup::READY)
    );
    assert_eq!(a.choices, b.choices);
    assert_eq!(
        (a.title.as_deref(), b.title.as_deref()),
        (Some("Talk A"), Some("Talk B")),
        "each its own page's"
    );
    let p = l.pick(&pick(&second, 0, None), false, later).unwrap();
    assert!(!p.info.pending(), "the first click's yt-dlp answer");
    assert_eq!(p.context.video_title.as_deref(), Some("Talk B"));
    // A choice taken leaves it to share.
    assert!(
        l.share(&look(SRC, None, None), &sent(false, "a=1"), false, later)
            .is_some()
    );
    drop((other, third));
}

/// The context a second click must share exactly, one part of it changed.
fn shares_with(change: impl Fn(&mut VideoLookup, &mut Command, &mut bool)) -> bool {
    let mut l = Lookups::default();
    let now = Instant::now();
    let base = || {
        let mut cmd = sent(false, "a=1");
        cmd.cookie_jar = vec![mdm_ipc::BrowserCookie {
            name: "sid".into(),
            value: "1".into(),
            domain: ".cdn.test".into(),
            ..Default::default()
        }];
        (
            look(SRC, Some("A talk"), Some("firefox-container-1")),
            cmd,
            false,
        )
    };
    let (ask, cmd, merge) = base();
    let job = l.begin(&ask, &cmd, merge, now).unwrap();
    let (mut ask, mut cmd, mut merge) = base();
    change(&mut ask, &mut cmd, &mut merge);
    let shared = l.share(&ask, &cmd, merge, now).is_some();
    drop(job);
    shared
}

#[test]
fn the_same_context_shares() {
    assert!(shares_with(|_, _, _| {}));
    // The page's title isn't part of it.
    assert!(shares_with(
        |a, _, _| a.title = Some("Another tab's title".into())
    ));
}

#[test]
fn another_address_is_its_own_look_up() {
    assert!(!shares_with(|a, _, _| a.address = PAGE.into()));
}

#[test]
fn another_kind_of_window_is_its_own_look_up() {
    assert!(!shares_with(|_, c, _| c.private = true));
}

#[test]
fn another_cookie_store_is_its_own_look_up() {
    assert!(!shares_with(
        |a, _, _| a.store_id = Some("firefox-container-2".into())
    ));
    assert!(!shares_with(|a, _, _| a.store_id = None));
}

#[test]
fn other_cookies_are_their_own_look_up() {
    assert!(!shares_with(|_, c, _| c.cookies = Some("a=2".into())));
    assert!(!shares_with(|_, c, _| c.cookies = None));
}

#[test]
fn another_cookie_jar_is_its_own_look_up() {
    assert!(!shares_with(|_, c, _| c.cookie_jar[0].value = "2".into()));
    assert!(!shares_with(|_, c, _| c.cookie_jar.clear()));
}

#[test]
fn another_referrer_is_its_own_look_up() {
    assert!(!shares_with(
        |_, c, _| c.referer = Some("https://videos.test/other".into())
    ));
}

#[test]
fn another_user_agent_is_its_own_look_up() {
    assert!(!shares_with(|_, c, _| c.user_agent = Some("UA/2".into())));
}

#[test]
fn other_choices_are_their_own_look_up() {
    assert!(!shares_with(|_, _, m| *m = true));
}

/// Never shared: a failure or a list (the click looks it up again), a look-up running longer
/// than it may, a video found more than ten minutes after its look-up began (however late a
/// click shared it before).
#[test]
fn what_a_click_never_shares() {
    let now = Instant::now();
    let ask = look(SRC, None, None);
    let cmd = sent(false, "a=1");
    let mut l = Lookups::default();
    let job = l.begin(&ask, &cmd, false, now).unwrap();
    *lock(&job.found) = Found::Failed("yt-dlp failed".into());
    assert!(l.share(&ask, &cmd, false, now).is_none());
    *lock(&job.found) = Found::List;
    assert!(l.share(&ask, &cmd, false, now).is_none());
    *lock(&job.found) = Found::Looking;
    assert!(
        l.share(
            &ask,
            &cmd,
            false,
            now + LOOKUP_WAIT - Duration::from_secs(1)
        )
        .is_some()
    );
    assert!(l.share(&ask, &cmd, false, now + LOOKUP_WAIT).is_none());
    answered(&job, STREAM);
    let late = now + TTL - Duration::from_secs(1);
    let token = l.share(&ask, &cmd, false, late).unwrap();
    assert!(
        l.share(&ask, &cmd, false, now + TTL).is_none(),
        "never extended"
    );
    // The token given late lives its own ten minutes.
    assert_eq!(l.poll(&token, now + TTL).state, lookup::READY);
    // A new look-up of the same thing takes the old one's place.
    let mut l = Lookups::default();
    let a = l.begin(&ask, &cmd, false, now).unwrap();
    let b = l.begin(&ask, &cmd, false, now).unwrap();
    answered(&a, STREAM);
    let t = l.share(&ask, &cmd, false, now).unwrap();
    answered(&b, &STREAM.replace("hls-2500", "other"));
    assert!(Arc::ptr_eq(&l.searches[&t].found, &b.found));
    // At most KEPT of them.
    let mut l = Lookups::default();
    for i in 0..KEPT + 5 {
        let job = l
            .begin(&look(&format!("{SRC}?{i}"), None, None), &cmd, false, now)
            .unwrap();
        drop(job);
    }
    assert_eq!(l.recent.len(), KEPT);
}

/// A look-up's thread that ends without an answer (a panic) leaves it failed, never
/// "looking" (a second click would share it) nor its yt-dlp answer pending (its download
/// would wait for it).
#[test]
fn a_look_up_ended_without_an_answer_is_failed() {
    let found = Shared::default();
    let info = InfoSlot::new(Instant::now());
    let (f, i) = (found.clone(), info.clone());
    let ended = std::thread::spawn(move || {
        let _ended = Ended { found: f, info: i };
        panic!("on the look-up's thread");
    })
    .join();
    assert!(ended.is_err());
    assert!(matches!(&*lock(&found), Found::Failed(e) if e.contains("stopped without saying why")));
    assert!(!info.pending());
    // The menu's answer stays when only yt-dlp's for the download is missing.
    let found: Shared = Arc::new(Mutex::new(Found::List));
    let info = InfoSlot::new(Instant::now());
    drop(Ended {
        found: found.clone(),
        info: info.clone(),
    });
    assert!(matches!(&*lock(&found), Found::List));
    assert!(!info.pending());
}

/// DDM's reading of a stream and yt-dlp's run at once: yt-dlp starts at once however slow
/// the stream's server, the first answer takes the menu and stays, DDM's reading wins
/// against a yt-dlp that failed; yt-dlp's answer is kept for the download either way.
#[test]
fn the_two_readings_run_at_once() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let video = |title: &str| {
        mdm_tools::resolve::parse(
            STREAM
                .replace("\"master\"", &format!("{title:?}"))
                .as_bytes(),
        )
        .unwrap()
    };
    let ytdlp = |title: &str| -> Kept {
        (
            Ok(Looked::Video(video(title))),
            Some(mdm_tools::proc::LookedUp {
                json: STREAM.as_bytes().to_vec(),
                without_cookies: false,
            }),
        )
    };
    let failed = || -> Kept { (Err("yt-dlp failed: no".into()), None) };
    let title = |found: &Shared| match &*lock(found) {
        Found::Video(v, _) => v.title.clone(),
        Found::Failed(e) => format!("failed: {e}"),
        _ => "other".into(),
    };
    let reading = |title: &'static str, ms: u64| {
        let v = (!title.is_empty()).then(|| video(title));
        async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            v
        }
    };
    let fresh = || (Shared::default(), InfoSlot::new(Instant::now()));

    // DDM's reading first: the menu's; yt-dlp's kept for the download.
    let (found, info) = fresh();
    settle(
        &found,
        &info,
        false,
        rt.handle(),
        reading("mine", 0),
        || {
            std::thread::sleep(Duration::from_millis(200));
            ytdlp("yt-dlp's")
        },
    );
    assert_eq!(title(&found), "mine");
    assert!(!info.pending());

    // yt-dlp first: its answer, which DDM's later reading doesn't replace.
    let (found, info) = fresh();
    settle(
        &found,
        &info,
        false,
        rt.handle(),
        reading("mine", 300),
        || ytdlp("yt-dlp's"),
    );
    assert_eq!(title(&found), "yt-dlp's");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(title(&found), "yt-dlp's", "stays");
    drop(info);

    // yt-dlp failed first: DDM's reading still brings the video.
    let (found, info) = fresh();
    settle(
        &found,
        &info,
        false,
        rt.handle(),
        reading("mine", 200),
        failed,
    );
    assert_eq!(title(&found), "mine");
    assert!(!info.pending(), "nothing kept: the download looks it up");

    // Both fail: yt-dlp's error.
    let (found, info) = fresh();
    settle(&found, &info, false, rt.handle(), reading("", 100), failed);
    assert_eq!(title(&found), "failed: yt-dlp failed: no");
    drop(info);

    // A slow playlist server never holds yt-dlp up.
    let (found, info) = fresh();
    let begun = Instant::now();
    let mut started = None;
    settle(&found, &info, false, rt.handle(), reading("", 3000), || {
        started = Some(begun.elapsed());
        ytdlp("yt-dlp's")
    });
    assert!(started.unwrap() < Duration::from_millis(100), "{started:?}");
    assert!(begun.elapsed() < Duration::from_secs(1));
    assert_eq!(title(&found), "yt-dlp's");
    drop(info);
}

/// The menu looks up what the Download video window would: Dailymotion's embedded player is
/// the video's own page (#359), downloaded from there too.
#[test]
fn the_menu_looks_up_what_the_window_would() {
    let mut l = Lookups::default();
    let now = Instant::now();
    let player = "https://geo.dailymotion.com/player/x19jsm.html?video=k4lGbCpdJJFSQgMvE8W";
    let own = "https://www.dailymotion.com/video/k4lGbCpdJJFSQgMvE8W";
    let job = l
        .begin(&look(player, None, None), &sent(false, ""), false, now)
        .unwrap();
    assert_eq!(job.address, own);
    answered(&job, STREAM);
    let p = l.pick(&pick(&job.token, 0, None), false, now).unwrap();
    assert_eq!(
        (p.address.as_str(), p.context.video_page.as_deref()),
        (own, Some(own))
    );
}

/// A look-up asked ahead of a click starts only while a place stays free for a click: one
/// click's look-up running (the video before, still being read on a slow network) leaves room
/// for the next video's asked ahead; with two running, none more is asked ahead, and the click
/// still finds its place. One already running for the same video (a click's) is shared.
#[test]
fn a_look_up_ahead_starts_only_while_a_click_keeps_a_place() {
    let mut l = Lookups::default();
    let now = Instant::now();
    let before = l
        .begin(&look(PAGE, None, None), &sent(false, "a=1"), true, now)
        .expect("a click's");
    let first = l
        .begin(&ahead(PAGE), &sent(false, "b=1"), true, now)
        .expect("one runs: the next video's asked ahead");
    assert!(
        l.begin(&ahead(SRC), &sent(false, "a=1"), true, now)
            .is_none(),
        "two run already"
    );
    let click = l
        .begin(&look(SRC, None, None), &sent(false, "a=1"), true, now)
        .expect("a click finds a place");
    assert!(
        l.begin(&look(SRC, None, None), &sent(false, "a=1"), true, now)
            .is_none(),
        "three run: busy, as ever"
    );
    drop(before);
    // The click's look-up, asked ahead again: shared, nothing more started.
    let shared = l
        .share(&ahead(SRC), &sent(false, "a=1"), true, now)
        .expect("shared");
    assert!(Arc::ptr_eq(&l.searches[&shared].found, &click.found));
    assert_eq!(
        l.poll(&first.token, now),
        pending(&first.token, true),
        "merged qualities offered"
    );
    drop((first, click));
    assert!(
        l.begin(&ahead(SRC), &sent(false, "b=2"), true, now)
            .is_some(),
        "none runs again"
    );
}

/// A look-up asked ahead for a page since left: forgotten, and stopped while it has found
/// nothing and nothing else holds it. A click that shared it keeps it going; one found keeps
/// what it found; a click's own is never stopped.
#[test]
fn a_look_up_ahead_is_stopped_when_its_page_is_left() {
    let now = Instant::now();
    let cmd = sent(false, "a=1");
    // Nothing else holds it: stopped, gone, never shared again.
    let mut l = Lookups::default();
    let job = l.begin(&ahead(PAGE), &cmd, false, now).unwrap();
    assert!(l.cancel(&job.token, now));
    assert!(job.stop.load(Ordering::SeqCst));
    assert_eq!(l.poll(&job.token, now).state, lookup::GONE);
    assert!(l.share(&ahead(PAGE), &cmd, false, now).is_none());
    assert!(!l.cancel(&job.token, now), "once");
    assert!(!l.cancel("nonsense", now));
    // A click that shared it: forgotten, not stopped.
    let mut l = Lookups::default();
    let job = l.begin(&ahead(PAGE), &cmd, false, now).unwrap();
    let click = l.share(&look(PAGE, None, None), &cmd, false, now).unwrap();
    assert!(!l.cancel(&job.token, now));
    assert!(!job.stop.load(Ordering::SeqCst));
    assert_eq!(l.poll(&job.token, now).state, lookup::GONE);
    assert_eq!(l.poll(&click, now), pending(&click, false));
    // Found already: kept for whoever comes next.
    let mut l = Lookups::default();
    let job = l.begin(&ahead(PAGE), &cmd, false, now).unwrap();
    answered(&job, STREAM);
    assert!(!l.cancel(&job.token, now));
    assert!(!job.stop.load(Ordering::SeqCst));
    assert!(l.share(&look(PAGE, None, None), &cmd, false, now).is_some());
    // A click's own look-up.
    let mut l = Lookups::default();
    let job = l.begin(&look(PAGE, None, None), &cmd, false, now).unwrap();
    assert!(!l.cancel(&job.token, now));
    assert!(!job.stop.load(Ordering::SeqCst));
}

/// Three yt-dlp look-ups at a time: the fourth is `busy` until one of them ends, its place
/// given back whatever happens to its token.
#[test]
fn three_look_ups_at_a_time() {
    let mut l = Lookups::default();
    let now = Instant::now();
    let a = l
        .begin(&look(PAGE, None, None), &sent(false, ""), false, now)
        .unwrap();
    let b = l
        .begin(&look(PAGE, None, None), &sent(false, ""), false, now)
        .unwrap();
    let third = l
        .begin(&look(PAGE, None, None), &sent(false, ""), false, now)
        .unwrap();
    assert!(
        l.begin(&look(PAGE, None, None), &sent(false, ""), false, now)
            .is_none(),
        "busy"
    );
    // One ends on its own thread.
    let Job { running, .. } = a;
    std::thread::spawn(move || drop(running)).join().unwrap();
    let c = l
        .begin(&look(PAGE, None, None), &sent(false, ""), false, now)
        .unwrap();
    assert!(
        l.begin(&look(PAGE, None, None), &sent(false, ""), false, now)
            .is_none()
    );
    // Forgotten tokens' threads still give their places back.
    let later = now + TTL;
    assert_eq!(l.poll(&b.token, later).state, lookup::GONE);
    drop(b);
    drop(c);
    drop(third);
    assert!(
        l.begin(&look(PAGE, None, None), &sent(false, ""), false, later)
            .is_some()
    );
    assert_eq!(l.running.load(Ordering::SeqCst), 0, "dropped at once here");
}

/// Ten minutes, or twenty newer look-ups, and a token is gone.
#[test]
fn tokens_are_forgotten() {
    let mut l = Lookups::default();
    let now = Instant::now();
    let first = l
        .begin(&look(PAGE, None, None), &sent(false, ""), false, now)
        .unwrap()
        .token;
    assert_eq!(
        l.poll(&first, now + TTL - Duration::from_secs(1)).state,
        lookup::PENDING
    );
    assert_eq!(l.poll(&first, now + TTL).state, lookup::GONE);
    let tokens: Vec<String> = (0..=KEPT as u64)
        .map(|i| {
            l.begin(
                &look(PAGE, None, None),
                &sent(false, ""),
                false,
                now + Duration::from_millis(i),
            )
            .unwrap()
            .token
        })
        .collect();
    let at = now + Duration::from_secs(1);
    assert_eq!(l.poll(&tokens[0], at).state, lookup::GONE, "the oldest");
    assert_eq!(l.poll(&tokens[KEPT], at).state, lookup::PENDING);
    assert_eq!(l.poll(&tokens[1], at).state, lookup::PENDING);
    assert_eq!(l.searches.len(), KEPT);
}

/// The browser never names a selector: only a place among the choices offered, while they
/// are the ones offered.
#[test]
fn a_choice_must_be_one_offered() {
    let mut l = Lookups::default();
    let now = Instant::now();
    let job = l
        .begin(&look(SRC, None, None), &sent(false, ""), false, now)
        .unwrap();
    let t = job.token.clone();
    assert!(
        l.pick(&pick(&t, 0, None), false, now).is_none(),
        "still looking"
    );
    answered(&job, STREAM);
    assert!(
        l.pick(&pick(&t, 2, None), false, now).is_none(),
        "out of range"
    );
    assert!(l.pick(&pick(&t, usize::MAX, None), false, now).is_none());
    assert!(l.pick(&pick("other", 0, None), false, now).is_none());
    assert!(
        l.pick(&pick(&t, 0, None), false, now + TTL).is_none(),
        "forgotten"
    );
    let job = l
        .begin(&look(SRC, None, None), &sent(false, ""), false, now)
        .unwrap();
    *lock(&job.found) = Found::List;
    assert!(l.pick(&pick(&job.token, 0, None), false, now).is_none());
    *lock(&job.found) = Found::Failed("yt-dlp failed".into());
    assert!(l.pick(&pick(&job.token, 0, None), false, now).is_none());
}

/// What isn't a video to choose from is said: a list, nothing to download, yt-dlp's error
/// (in DDM's words when it has some).
#[test]
fn lists_and_failures_are_said() {
    let mut l = Lookups::default();
    let now = Instant::now();
    let job = l
        .begin(&look(PAGE, None, None), &sent(false, ""), false, now)
        .unwrap();
    answered(
        &job,
        r#"{"_type": "playlist", "title": "Talks", "playlist_count": 12}"#,
    );
    assert_eq!(l.poll(&job.token, now), VideoLookupAnswer::of(lookup::LIST));
    answered(
        &job,
        r#"{"title": "Slides", "formats": [{"format_id": "0", "ext": "jpg", "vcodec": "none", "acodec": "none"}]}"#,
    );
    assert_eq!(
        l.poll(&job.token, now),
        VideoLookupAnswer::failed(lookup::NO_CHOICES, None)
    );
    *lock(&job.found) = Found::Failed("yt-dlp failed: Something new".into());
    let failed = l.poll(&job.token, now);
    assert_eq!(
        (failed.state.as_str(), failed.reason.as_deref()),
        (lookup::FAILED, Some(lookup::ERROR))
    );
    // Never yt-dlp's raw words: a general sentence (they go to the log).
    let said = failed.message.unwrap();
    assert!(said.starts_with("DDM couldn't read this video"), "{said}");
    // YouTube's reasons in plain words, in the menu too.
    *lock(&job.found) = Found::Failed(
        "yt-dlp failed: [youtube] x: Private video. Sign in if you've been granted access to this video".into(),
    );
    let private = l.poll(&job.token, now).message.unwrap();
    assert!(private.starts_with("This video is private"), "{private}");
    // #owner: a page that works once, read again: "not found", plainly.
    *lock(&job.found) = Found::Failed(
        "yt-dlp failed: [generic] Unable to download webpage: HTTP Error 404: Not Found (caused by <HTTPError 404: Not Found>)".into(),
    );
    let gone = l.poll(&job.token, now).message.unwrap();
    assert!(gone.starts_with("The video's page is gone"), "{gone}");
    *lock(&job.found) = Found::Failed("x".repeat(10_000));
    let long = l.poll(&job.token, now).message.unwrap();
    assert!(long.chars().count() <= MESSAGE_MAX && !long.contains("xxx"));
    assert!(matches!(Found::of(Err("e".into()), true), Found::Failed(_)));
}

/// The choice opens Download video with that quality chosen, named after the page that
/// played it, with the subtitles the window preselects; Download Now adds it with DDM's
/// selector and the look-up's own yt-dlp answer (nothing looked up again). Another quality
/// chosen there, or another page, goes without it.
#[test]
fn the_choice_opens_download_video_with_its_quality() {
    use crate::videodlg::{VideoDialog, VideoOut};
    let mut l = Lookups::default();
    let now = Instant::now();
    let folder = std::env::temp_dir().join("ddm-pick-test").join("Video");
    let de = Subs {
        langs: vec!["de".into()],
        ..Default::default()
    };
    let open = |p: Picked, pref: &Subs| {
        VideoDialog::for_page(folder.clone(), &p.address, p.context.clone())
            .with_subs(pref.clone())
            .picked(p)
    };
    let job = l
        .begin(
            &look(SRC, Some("A talk: in Lisbon"), None),
            &sent(false, "a=1"),
            false,
            now,
        )
        .unwrap();
    answered(&job, STREAM);
    let p = l.pick(&pick(&job.token, 0, None), false, now).unwrap();
    drop(job);
    let mut dlg = open(p, &de);
    // The one file, as Download File Info: not the page's list of qualities.
    assert!(dlg.is_single());
    assert!(
        !VideoDialog::for_page(folder.clone(), SRC, Default::default()).is_single(),
        "a page clicked shows its qualities"
    );
    let Some(VideoOut::One(add)) = dlg.added() else {
        panic!("one video");
    };
    assert_eq!(add.page.as_str(), SRC);
    assert_eq!(
        add.selector, "b[height=720]",
        "DDM's own, never the browser's"
    );
    assert_eq!(add.dest, folder.join("A talk - in Lisbon.mp4"));
    assert_eq!(add.size, Some(60 * 2500 * 125));
    assert_eq!(add.context.cookies.as_deref(), Some("a=1"));
    // The look-up's yt-dlp answer goes with it, for the very choice made.
    let pre = add.preloaded.as_ref().unwrap();
    assert_eq!(
        (pre.selector.as_str(), pre.label.as_str(), pre.merge),
        ("b[height=720]", "720p MP4", false)
    );
    // Another quality chosen in the window: looked up afresh.
    dlg.choose_row(1);
    let Some(VideoOut::One(add)) = dlg.added() else {
        panic!("one video");
    };
    assert_eq!(add.selector, "b[height=360]");
    assert!(add.preloaded.is_none());
    // The second quality picked, a page yt-dlp names itself.
    let job = l
        .begin(&look(SRC, None, None), &sent(false, ""), false, now)
        .unwrap();
    answered(&job, STREAM);
    let p = l.pick(&pick(&job.token, 1, None), false, now).unwrap();
    drop(job);
    let Some(VideoOut::One(add)) = open(p, &Subs::default()).added() else {
        panic!("one video");
    };
    assert_eq!(add.dest, folder.join("master.mp4"));
    assert_eq!(add.selector, "b[height=360]");
    assert!(add.preloaded.is_some());
    // A video yt-dlp titled itself keeps its title, whatever the page's (#345).
    let job = l
        .begin(
            &look(PAGE, Some("The page's title"), None),
            &sent(false, ""),
            false,
            now,
        )
        .unwrap();
    answered(&job, &STREAM.replace("\"master\"", "\"Its own title\""));
    let p = l.pick(&pick(&job.token, 0, None), false, now).unwrap();
    drop(job);
    let Some(VideoOut::One(add)) = open(p, &Subs::default()).added() else {
        panic!("one video");
    };
    assert_eq!(add.dest, folder.join("Its own title.mp4"));
}

/// A stream the page's player loaded (`VideoLookup::stream`, the lab's HLS stream): DDM reads it
/// itself on the look-up's own thread, with no yt-dlp (the program given doesn't even exist),
/// answers with its qualities ("joined" where the picture and the sound come apart), and the one
/// picked opens Download video with the stream DDM read, for a download of its own.
#[test]
fn a_stream_the_player_loaded_is_read_with_no_yt_dlp() {
    use crate::videodlg::{VideoDialog, VideoOut};
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt
        .block_on(mdm_labserver::LabServer::start(Default::default()))
        .unwrap();
    let master = lab.url("/hls/master.m3u8");
    let mut l = Lookups::default();
    let now = Instant::now();
    let ask = VideoLookup {
        stream: true,
        ..look(&master, Some("Lab talk"), None)
    };
    let no_ytdlp = std::env::temp_dir().join("ddm-no-such-yt-dlp.exe");
    let first = l.start(
        &ask,
        &sent(false, ""),
        no_ytdlp,
        true,
        rt.handle().clone(),
        now,
    );
    let token = first.token.clone().expect("a token");
    let end = Instant::now() + Duration::from_secs(20);
    let ready = loop {
        let a = l.poll(&token, Instant::now());
        if a.state != lookup::PENDING {
            break a;
        }
        assert!(Instant::now() < end, "still looking");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(ready.state, lookup::READY, "{ready:?}");
    let labels: Vec<&str> = ready.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        &labels[..2],
        ["\u{2066}720p MP4\u{2069}", "\u{2066}360p MP4\u{2069}"]
    );
    assert!(
        ready.choices[0].joins,
        "its picture and its sound come apart"
    );
    let p = l
        .pick(&pick(&token, 0, None), false, Instant::now())
        .unwrap();
    assert!(
        p.direct.is_some(),
        "the stream DDM read goes with the choice"
    );
    let folder = std::env::temp_dir().join("ddm-direct-test").join("Video");
    let dlg = VideoDialog::for_page(folder, &p.address, p.context.clone()).picked(p);
    let Some(VideoOut::One(add)) = dlg.added() else {
        panic!("one video");
    };
    assert!(add.direct.is_some(), "downloaded by DDM itself");
    assert!(add.preloaded.is_none(), "no yt-dlp look-up to take");
    assert_eq!(add.selector, "bv*[height=720]+ba/b[height=720]");
}
