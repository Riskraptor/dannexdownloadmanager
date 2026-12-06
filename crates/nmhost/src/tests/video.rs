//! The video button's questions: the rules it asks with, the qualities' menu and its look-ups.

use super::*;

#[test]
fn the_video_button_asks_the_rules() {
    let ua = "Mozilla/5.0 (Windows NT 10.0) Chrome/141.0.0.0 Safari/537.36";
    let mut rules = mdm_ipc::capture::CaptureRules {
        video_panel_sites: "*.quiet.test".into(),
        ..Default::default()
    };
    let ask = |page: &str| Message {
        panel: true,
        url: page.into(),
        user_agent: Some(ua.into()),
        ..Default::default()
    };
    let r = answer(ask("https://videos.test/watch"), &rules);
    assert!(r.ok);
    // With what Download panels says beyond on or off.
    assert_eq!(
        r.panel,
        Some(PanelLook {
            video: true,
            audio: true,
            min_seconds: 0,
            corner: "top-right",
            size: "normal",
            look: "auto"
        })
    );
    rules.video_panel_audio = false;
    rules.video_panel_min_s = 90;
    rules.video_panel_corner = "bottom-left".into();
    rules.video_panel_size = "small".into();
    rules.video_panel_look = "dark".into();
    let json = serde_json::to_string(&answer(ask("https://videos.test/watch"), &rules)).unwrap();
    assert!(
        json.contains(
            r#""panel":{"video":true,"audio":false,"minSeconds":90,"corner":"bottom-left","size":"small","look":"dark"}"#
        ),
        "{json}"
    );
    rules.video_panel_video = false;
    assert!(
        !answer(ask("https://videos.test/watch"), &rules).ok,
        "over nothing: off"
    );
    rules.video_panel_video = true;
    assert!(!answer(ask("https://www.quiet.test/watch"), &rules).ok);
    // #532: a player embedded from another site, in a tab on a listed site.
    let embedded = Message {
        referrer: Some("https://www.quiet.test/post".into()),
        ..ask("https://videos.test/embed/1")
    };
    assert!(!answer(embedded, &rules).ok);
    rules.video_panel = false;
    assert!(!answer(ask("https://videos.test/watch"), &rules).ok);
    // Clicked where it's off (the page was open before the change): refused, nothing sent.
    let click = Message {
        video: true,
        url: "https://videos.test/watch".into(),
        user_agent: Some(ua.into()),
        ..Default::default()
    };
    let r = answer(click, &rules);
    assert!(!r.ok && r.error.unwrap().contains("off"));
    // The toolbar button's media list asks for a stream explicitly (#38): taken wherever the
    // button is off, the manifest fetched as from its page with the cookies its server gets.
    let listed = Message {
        video: true,
        explicit: true,
        url: "https://www.quiet.test/watch".into(),
        src: Some("https://cdn.test/v/master.m3u8?t=1".into()),
        title: Some("A talk about download managers".into()),
        cookies: Some("cdn=1".into()),
        cookie_jar: vec![mdm_ipc::BrowserCookie {
            name: "cdn".into(),
            value: "1".into(),
            domain: ".cdn.test".into(),
            path: "/".into(),
            ..Default::default()
        }],
        user_agent: Some(ua.into()),
        ..Default::default()
    };
    let cmd = video_command(&listed, &rules, browser(&listed)).unwrap();
    assert_eq!(
        cmd.video_page.as_deref(),
        Some("https://cdn.test/v/master.m3u8?t=1")
    );
    // The player's own: the app reads a stream there itself, whatever its address.
    assert!(cmd.video_src);
    assert_eq!(cmd.referer.as_deref(), Some("https://www.quiet.test/watch"));
    assert_eq!(cmd.cookies.as_deref(), Some("cdn=1"));
    assert_eq!(
        cmd.cookie_jar, listed.cookie_jar,
        "each cookie with its domain"
    );
    assert_eq!(cmd.user_agent.as_deref(), Some(ua));
    // The page's title goes with it (#345): the app names a video yt-dlp knows only by its
    // address (here `master`) after it.
    assert_eq!(
        cmd.video_title.as_deref(),
        Some("A talk about download managers")
    );
    // With a page too: the app keeps yt-dlp's title unless it is only the address's.
    let page_only = Message {
        video: true,
        explicit: true,
        url: "https://www.quiet.test/watch".into(),
        title: Some("A talk about download managers".into()),
        ..Default::default()
    };
    let cmd = video_command(&page_only, &rules, browser(&page_only)).unwrap();
    assert_eq!(
        cmd.video_page.as_deref(),
        Some("https://www.quiet.test/watch")
    );
    assert!(!cmd.video_src, "a page is yt-dlp's to read");
    assert_eq!(
        cmd.video_title.as_deref(),
        Some("A talk about download managers")
    );
    // A blank title is none.
    let blank = Message {
        video: true,
        explicit: true,
        url: "https://www.quiet.test/watch".into(),
        src: Some("https://cdn.test/v/master.m3u8".into()),
        title: Some("   ".into()),
        ..Default::default()
    };
    let cmd = video_command(&blank, &rules, browser(&blank)).unwrap();
    assert_eq!(cmd.video_title, None);
    // From the wire: the extension's `title`.
    let m: Message = serde_json::from_str(
        r#"{"video":true,"explicit":true,"url":"https://a.test/w","src":"https://cdn.test/hls/index.m3u8","title":"Clip"}"#,
    )
    .unwrap();
    assert_eq!(
        video_command(&m, &rules, browser(&m))
            .unwrap()
            .video_title
            .as_deref(),
        Some("Clip")
    );
    // Never a page that isn't on the web.
    let local = Message {
        url: "file:///C:/x.html".into(),
        ..listed
    };
    assert!(video_command(&local, &rules, browser(&local)).is_err());
    // From the wire: the extension's camelCase names.
    let m: Message =
        serde_json::from_str(r#"{"hideSite":"tube.test","openOptions":false}"#).unwrap();
    assert_eq!(m.hide_site.as_deref(), Some("tube.test"));
    // The extension's options page: the keys set there, for the app's Options.
    let m: Message =
        serde_json::from_str(r#"{"setKeys":{"prevent":"alt","force":"","take":"Shift"}}"#).unwrap();
    assert_eq!(
        m.set_keys,
        Some(SetKeys {
            prevent: "alt".into(),
            force: String::new(),
            take: "Shift".into(),
        })
    );
}

/// `hello` and `rules` say the host and its app have the quality menu; nothing else does.
#[test]
fn the_quality_menu_is_announced() {
    let rules = mdm_ipc::capture::CaptureRules::default();
    let ua = Some("Mozilla/5.0 (Windows NT 10.0) Chrome/141.0.0.0 Safari/537.36".into());
    for m in [
        Message {
            hello: true,
            user_agent: ua.clone(),
            ..Default::default()
        },
        Message {
            rules: true,
            user_agent: ua.clone(),
            ..Default::default()
        },
    ] {
        let json = serde_json::to_string(&answer(m, &rules)).unwrap();
        assert!(json.contains(r#""videoLookup":true"#), "{json}");
    }
    let asked = answer(
        Message {
            panel: true,
            url: "https://videos.test/watch".into(),
            user_agent: ua,
            ..Default::default()
        },
        &rules,
    );
    let json = serde_json::to_string(&asked).unwrap();
    assert!(
        !json.contains("videoLookup") && !json.contains("lookup"),
        "{json}"
    );
}

/// The rules name the sites whose own API answers the extension reads: DDM's list, less the
/// sites where the button stays off (Options' list), none while the button is off.
#[test]
fn the_rules_name_the_sites_read() {
    let ua = Some("Mozilla/5.0 (Windows NT 10.0) Chrome/141.0.0.0 Safari/537.36".into());
    let names = |rules: &mdm_ipc::capture::CaptureRules| -> Vec<String> {
        let m = Message {
            rules: true,
            user_agent: ua.clone(),
            ..Default::default()
        };
        let json = serde_json::to_value(answer(m, rules)).unwrap();
        json["pageData"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let mut rules = mdm_ipc::capture::CaptureRules::default();
    assert_eq!(
        names(&rules),
        [
            "facebook",
            "instagram",
            "tiktok",
            "x",
            "soundcloud",
            "vimeo"
        ]
    );
    rules.video_panel_sites = "tiktok.com www.facebook.com".into();
    assert_eq!(names(&rules), ["instagram", "x", "soundcloud", "vimeo"]);
    rules.video_panel = false;
    assert!(names(&rules).is_empty());
}

/// The quality menu's three messages, as the extension sends them (camelCase, no `url` of
/// their own), become the app's questions, each with `startup` (an older app opens nothing).
#[test]
fn the_quality_menus_messages_become_the_apps_questions() {
    let rules = mdm_ipc::capture::CaptureRules::default();
    let m: Message = serde_json::from_str(
        r#"{"videoLookup":{"page":"https://videos.test/watch?v=1","src":"https://cdn.test/v/master.m3u8?sig=1",
                "title":"  A talk about download managers  ","referrer":"https://search.test/","storeId":"firefox-container-2"},
              "cookies":"a=1","cookieJar":[{"name":"a","value":"1","domain":".cdn.test","path":"/","hostOnly":false}],
              "private":true,"userAgent":"Mozilla/5.0 Firefox/145.0","brands":[],"v":"0.4.0"}"#,
    )
    .unwrap();
    assert_eq!(m.url, "", "no address of its own: an older host refuses it");
    assert_eq!(menu_ask(&m), Some(MenuAsk::Lookup));
    let cmd = menu_command(MenuAsk::Lookup, &m, &rules, browser(&m)).unwrap();
    assert!(cmd.startup && cmd.wants_reply());
    assert_eq!(
        cmd.video_lookup,
        Some(mdm_ipc::VideoLookup {
            address: "https://cdn.test/v/master.m3u8?sig=1".into(),
            title: Some("A talk about download managers".into()),
            store_id: Some("firefox-container-2".into()),
            prefetch: false,
            stream: true,
        }),
        "the video's own stream, with its page's title"
    );
    assert_eq!(
        cmd.referer.as_deref(),
        Some("https://videos.test/watch?v=1"),
        "fetched as from its page"
    );
    assert_eq!(cmd.cookies.as_deref(), Some("a=1"));
    assert_eq!(cmd.cookie_jar.len(), 1);
    assert_eq!(cmd.cookie_jar[0].domain, ".cdn.test");
    assert_eq!(cmd.user_agent.as_deref(), Some("Mozilla/5.0 Firefox/145.0"));
    assert!(cmd.private);
    assert!(
        cmd.video_page.is_none() && cmd.url.is_none() && cmd.video_title.is_none(),
        "never the window's click nor a download"
    );
    // A page alone: yt-dlp's to look up, from the page's own referrer; its title goes too
    // (the app keeps yt-dlp's unless it is only the address's).
    let page: Message = serde_json::from_str(
        r#"{"videoLookup":{"page":"https://videos.test/watch?v=1","src":"blob:https://videos.test/x",
                "title":"A talk","referrer":"https://search.test/"}}"#,
    )
    .unwrap();
    let cmd = menu_command(MenuAsk::Lookup, &page, &rules, browser(&page)).unwrap();
    let ask = cmd.video_lookup.unwrap();
    assert_eq!(ask.address, "https://videos.test/watch?v=1");
    assert_eq!(ask.title.as_deref(), Some("A talk"));
    assert_eq!(ask.store_id, None);
    assert_eq!(cmd.referer.as_deref(), Some("https://search.test/"));
    // A long title is cut.
    let long = Message {
        video_lookup: Some(LookupAsk {
            page: "https://videos.test/w".into(),
            src: Some("https://cdn.test/v.mp4".into()),
            title: Some("x".repeat(1000)),
            ..Default::default()
        }),
        ..Default::default()
    };
    let cmd = menu_command(MenuAsk::Lookup, &long, &rules, "").unwrap();
    assert_eq!(cmd.video_lookup.unwrap().title.unwrap().len(), TITLE_MAX);
    // Asked ahead of a click: said so to the app.
    let ahead: Message = serde_json::from_str(
        r#"{"videoLookup":{"page":"https://videos.test/watch?v=1","prefetch":true}}"#,
    )
    .unwrap();
    let cmd = menu_command(MenuAsk::Lookup, &ahead, &rules, "").unwrap();
    assert!(cmd.video_lookup.unwrap().prefetch);
    // No longer wanted: the token alone.
    let cancel: Message = serde_json::from_str(r#"{"videoCancel":{"token":"abc"}}"#).unwrap();
    assert_eq!(menu_ask(&cancel), Some(MenuAsk::Cancel));
    assert_eq!(
        cancel.url, "",
        "no address of its own: an older host refuses it"
    );
    let cmd = menu_command(MenuAsk::Cancel, &cancel, &rules, "").unwrap();
    assert_eq!(cmd.video_cancel.as_deref(), Some("abc"));
    assert!(cmd.startup && cmd.wants_reply() && cmd.video_lookup.is_none());
    let blank: Message = serde_json::from_str(r#"{"videoCancel":{"token":""}}"#).unwrap();
    assert_eq!(
        menu_command(MenuAsk::Cancel, &blank, &rules, "").err(),
        Some(mdm_ipc::api::lookup::GONE)
    );
    // An app that doesn't answer it (an older one, none running): nothing to do.
    assert_eq!(
        menu_answer(MenuAsk::Cancel, Ok("ok".into()), "").state,
        mdm_ipc::api::lookup::GONE
    );
    // How it goes.
    let poll: Message = serde_json::from_str(r#"{"videoPoll":{"token":"abc"}}"#).unwrap();
    assert_eq!(menu_ask(&poll), Some(MenuAsk::Poll));
    let cmd = menu_command(MenuAsk::Poll, &poll, &rules, "").unwrap();
    assert_eq!(cmd.video_poll.as_deref(), Some("abc"));
    assert!(cmd.startup && cmd.wants_reply());
    // The choice, with the tab's private window and cookie store.
    let pick: Message = serde_json::from_str(
        r#"{"videoPick":{"token":"abc","choice":2,"storeId":"firefox-private"},"private":true}"#,
    )
    .unwrap();
    assert_eq!(menu_ask(&pick), Some(MenuAsk::Pick));
    let cmd = menu_command(MenuAsk::Pick, &pick, &rules, "").unwrap();
    assert_eq!(
        cmd.video_pick,
        Some(mdm_ipc::VideoPick {
            token: "abc".into(),
            choice: 2,
            want: None,
            store_id: Some("firefox-private".into()),
            now: false,
        })
    );
    assert!(cmd.private && cmd.startup && cmd.wants_reply());
    // The menu's "Download all": added at once, no window.
    let all: Message =
        serde_json::from_str(r#"{"videoPick":{"token":"abc","choice":0,"now":true}}"#).unwrap();
    let cmd = menu_command(MenuAsk::Pick, &all, &rules, "").unwrap();
    assert!(cmd.video_pick.unwrap().now);
    // A row of the page's own list, picked before the app listed its own: its key goes through
    // as the extension sent it; anything not shaped like the app's keys is dropped.
    for (want, kept) in [
        ("v1080", Some("v1080")),
        ("mp3-320", Some("mp3-320")),
        ("audio", Some("audio")),
        ("", None),
        ("v1080; rm", None),
        ("aaaaaaaaaaaaaaaaaaaaaaaaa", None),
    ] {
        let early: Message = serde_json::from_str(&format!(
            r#"{{"videoPick":{{"token":"abc","choice":0,"want":{want:?}}}}}"#
        ))
        .unwrap();
        let cmd = menu_command(MenuAsk::Pick, &early, &rules, "").unwrap();
        let pick = cmd.video_pick.unwrap();
        assert_eq!((pick.choice, pick.want.as_deref()), (0, kept), "{want:?}");
    }
    // No token: answered without asking the app.
    let blank: Message = serde_json::from_str(r#"{"videoPoll":{"token":" "}}"#).unwrap();
    assert_eq!(
        menu_command(MenuAsk::Poll, &blank, &rules, "").err(),
        Some(mdm_ipc::api::lookup::GONE)
    );
    let blank: Message = serde_json::from_str(r#"{"videoPick":{"choice":1}}"#).unwrap();
    assert_eq!(
        menu_command(MenuAsk::Pick, &blank, &rules, "").err(),
        Some(mdm_ipc::api::lookup::USE_WINDOW)
    );
    assert_eq!(menu_ask(&Message::default()), None);
}

/// Where the button is off, or for a page not on the web, the menu is answered at once
/// (`off`, `use-window`), in `lookup` and never as a `why`.
#[test]
fn the_quality_menu_follows_options() {
    let ua = "Mozilla/5.0 (Windows NT 10.0) Chrome/141.0.0.0 Safari/537.36";
    let mut rules = mdm_ipc::capture::CaptureRules {
        video_panel_sites: "*.quiet.test".into(),
        ..Default::default()
    };
    let look = |page: &str| Message {
        video_lookup: Some(LookupAsk {
            page: page.into(),
            ..Default::default()
        }),
        user_agent: Some(ua.into()),
        ..Default::default()
    };
    let state = |r: Reply| {
        assert!(r.ok && r.why.is_none() && r.error.is_none());
        r.lookup.unwrap().state
    };
    assert_eq!(
        state(answer(look("https://www.quiet.test/w"), &rules)),
        "off"
    );
    assert_eq!(
        state(answer(look("file:///C:/x.html"), &rules)),
        "use-window"
    );
    assert_eq!(state(answer(look(""), &rules)), "use-window");
    rules.video_panel = false;
    assert_eq!(state(answer(look("https://videos.test/w"), &rules)), "off");
    let json = serde_json::to_string(&answer(look("https://videos.test/w"), &rules)).unwrap();
    assert_eq!(json, r#"{"ok":true,"lookup":{"state":"off"}}"#);
}

/// The app's answer passes through; its absence, or a line that isn't one, says what the
/// contract says: the window for a look-up or a choice, `pending` or `gone` for a question.
#[test]
fn answers_that_are_not_the_apps() {
    use mdm_ipc::SendError;
    use mdm_ipc::api::lookup;
    let line = |s: &str| Ok::<String, SendError>(s.to_owned());
    let a = menu_answer(
        MenuAsk::Lookup,
        line(r#"{"state":"pending","token":"t1"}"#),
        "",
    );
    assert_eq!(
        (a.state.as_str(), a.token.as_deref()),
        ("pending", Some("t1"))
    );
    let a = menu_answer(
        MenuAsk::Poll,
        line(
            r#"{"state":"ready","token":"t1","title":"A talk","choices":[{"label":"720p mp4","ext":"mp4","size":null}]}"#,
        ),
        "t1",
    );
    assert_eq!(a.state, lookup::READY);
    assert_eq!(a.choices[0].ext, "mp4");
    assert_eq!(
        menu_answer(MenuAsk::Pick, line(r#"{"state":"queued"}"#), "").state,
        lookup::QUEUED
    );
    let not_answers = [
        "ok",
        "denied",
        "gone",
        "too-large",
        "",
        r#"{"error":"the automation API is off","code":"api-off"}"#,
    ];
    for got in not_answers {
        for ask in [MenuAsk::Lookup, MenuAsk::Pick] {
            assert_eq!(
                menu_answer(ask, line(got), "").state,
                lookup::USE_WINDOW,
                "{ask:?} {got}"
            );
        }
    }
    // `timeout`: the app has the command and will act on it. The choice downloads soon (the
    // Download video window would download it again), the look-up runs (another window
    // would run a second yt-dlp).
    assert_eq!(
        menu_answer(MenuAsk::Pick, line("timeout"), "").state,
        lookup::SENT
    );
    assert_eq!(
        menu_answer(MenuAsk::Pick, line("timeout\n"), "").state,
        lookup::SENT
    );
    assert_eq!(
        menu_answer(MenuAsk::Lookup, line("timeout"), "").state,
        lookup::BUSY
    );
    for err in [
        SendError::NotRunning("no data dir".into()),
        SendError::Refused("connection reset".into()),
    ] {
        assert_eq!(
            menu_answer(MenuAsk::Lookup, Err(err), "").state,
            lookup::USE_WINDOW
        );
    }
    assert_eq!(
        menu_answer(MenuAsk::Pick, Err(SendError::NotRunning("x".into())), "").state,
        lookup::USE_WINDOW
    );
    // A question: the app only too busy is asked again; anything else, the look-up is gone.
    let busy = menu_answer(MenuAsk::Poll, line("timeout"), "t1");
    assert_eq!(
        (busy.state.as_str(), busy.token.as_deref()),
        ("pending", Some("t1"))
    );
    for got in ["ok", "denied", "gone", "too-large", ""] {
        assert_eq!(
            menu_answer(MenuAsk::Poll, line(got), "t1").state,
            lookup::GONE
        );
    }
    assert_eq!(
        menu_answer(MenuAsk::Poll, Err(SendError::NotRunning("x".into())), "t1").state,
        lookup::GONE
    );
    // As the extension reads it.
    let json = serde_json::to_string(&Reply::lookup(menu_answer(MenuAsk::Lookup, line("ok"), "")))
        .unwrap();
    assert_eq!(json, r#"{"ok":true,"lookup":{"state":"use-window"}}"#);
}

/// A question waits while the look-up runs, asking the app every 100 ms, and answers as soon
/// as it is ready, or `pending` after 1.5 s; whether a choice is sound alone reaches the
/// browser as the app says it.
#[test]
fn a_question_waits_for_the_look_up() {
    use mdm_ipc::SendError;
    use mdm_ipc::api::lookup;
    let ready = r#"{"state":"ready","token":"t1","title":"A talk","choices":[{"label":"720p MP4","ext":"mp4","size":null,"audio":false},{"label":"Audio only MP3 320 kbps","ext":"mp3","size":null,"audio":true}]}"#;
    // A clock of the test's own: asking every 20 ms, the answer is ready at the third
    // question, 40 ms in.
    let now = std::cell::Cell::new(Duration::ZERO);
    let elapsed = || now.get();
    let sleep = |d: Duration| now.set(now.get() + d);
    let mut asked = 0;
    let answer = until_settled_on(
        || {
            asked += 1;
            let got = if asked < 3 {
                r#"{"state":"pending","token":"t1"}"#
            } else {
                ready
            };
            menu_answer(MenuAsk::Poll, Ok::<String, SendError>(got.into()), "t1")
        },
        POLL_WAIT,
        Duration::from_millis(20),
        elapsed,
        sleep,
    );
    assert_eq!((answer.state.as_str(), asked), (lookup::READY, 3));
    assert_eq!(now.get(), Duration::from_millis(40));
    let json = serde_json::to_string(&Reply::lookup(answer)).unwrap();
    assert!(
        json.contains(r#""ext":"mp4","size":null,"audio":false"#)
            && json.contains(r#""ext":"mp3","size":null,"audio":true"#),
        "{json}"
    );
    // Still running after the wait: `pending`, having asked every tenth of a second (at 0,
    // 100, 200 and 300 ms) and never waited past the 300 ms.
    now.set(Duration::ZERO);
    let mut asked = 0;
    let answer = until_settled_on(
        || {
            asked += 1;
            mdm_ipc::api::VideoLookupAnswer::pending("t1")
        },
        Duration::from_millis(300),
        Duration::from_millis(100),
        elapsed,
        sleep,
    );
    assert_eq!(answer.state, lookup::PENDING);
    assert_eq!(asked, 4);
    assert_eq!(now.get(), Duration::from_millis(300));
    // Anything else at once, without waiting.
    now.set(Duration::ZERO);
    let mut asked = 0;
    let gone = until_settled_on(
        || {
            asked += 1;
            mdm_ipc::api::VideoLookupAnswer::of(lookup::GONE)
        },
        POLL_WAIT,
        POLL_EVERY,
        elapsed,
        sleep,
    );
    assert_eq!(now.get(), Duration::ZERO);
    assert_eq!((gone.state.as_str(), asked), (lookup::GONE, 1));
}

#[test]
fn look_up_log_lines_keep_private_windows_out() {
    let open = lookup_line(
        "Mozilla Firefox",
        "https://cdn.test/v/master.m3u8?sig=secret",
        false,
        false,
        "pending",
    );
    assert_eq!(
        open,
        "browser integration: Mozilla Firefox looked up the qualities of a video on cdn.test: pending"
    );
    let private = lookup_line("", "https://secret.test/v.mp4", true, false, "use-window");
    assert!(!private.contains("secret") && private.contains("private window"));
    assert!(private.starts_with("browser integration: a browser "));
    assert!(!lookup_line("", "https://x.test/\n", false, false, "a\nb").contains('\n'));
    assert_eq!(
        lookup_line(
            "Chrome",
            "https://www.youtube.com/watch?v=1",
            false,
            true,
            "pending"
        ),
        "browser integration: Chrome looked up the qualities of a video on www.youtube.com ahead of a click: pending"
    );
}

/// What the browser's own request carried (a token header, an Authorization, the page's
/// Origin) goes on with a download and with a player's stream, the browser's own headers left
/// out; never with a page, which yt-dlp asks its own way.
#[test]
fn the_browsers_request_headers_go_with_what_they_were_sent_for() {
    let rules = mdm_ipc::capture::CaptureRules::default();
    let headers = r#""headers":[{"name":"Authorization","value":"Bearer t"},{"name":"Origin","value":"https://videos.test"},
        {"name":"Host","value":"cdn.test"},{"name":"X-Token","value":"a\nb"}]"#;
    let download: Message = serde_json::from_str(&format!(
        r#"{{"url":"https://files.test/a.zip","filename":"a.zip",{headers}}}"#
    ))
    .unwrap();
    let names = |c: &mdm_ipc::Command| -> Vec<String> {
        c.headers.iter().map(|h| h.name.clone()).collect()
    };
    let c = to_command(download);
    assert_eq!(names(&c), ["Authorization", "Origin"]);
    assert_eq!(c.headers[0].value, "Bearer t");
    // The button's click on a player's stream, and its quality menu's look-up.
    let click: Message = serde_json::from_str(&format!(
        r#"{{"video":true,"url":"https://videos.test/watch","src":"https://cdn.test/m.m3u8",{headers}}}"#
    ))
    .unwrap();
    let c = video_command(&click, &rules, browser(&click)).unwrap();
    assert_eq!(names(&c), ["Authorization", "Origin"]);
    let lookup: Message = serde_json::from_str(&format!(
        r#"{{"videoLookup":{{"page":"https://videos.test/watch","src":"https://cdn.test/m.m3u8"}},{headers}}}"#
    ))
    .unwrap();
    let c = menu_command(MenuAsk::Lookup, &lookup, &rules, browser(&lookup)).unwrap();
    assert_eq!(names(&c), ["Authorization", "Origin"]);
    // A page alone (no stream of the player's): none.
    let page: Message = serde_json::from_str(&format!(
        r#"{{"video":true,"url":"https://videos.test/watch",{headers}}}"#
    ))
    .unwrap();
    assert!(
        video_command(&page, &rules, browser(&page))
            .unwrap()
            .headers
            .is_empty()
    );
    let page: Message = serde_json::from_str(&format!(
        r#"{{"videoLookup":{{"page":"https://videos.test/watch","src":"blob:https://videos.test/x"}},{headers}}}"#
    ))
    .unwrap();
    let c = menu_command(MenuAsk::Lookup, &page, &rules, browser(&page)).unwrap();
    assert!(c.headers.is_empty());
    // An older extension sends none.
    let old: Message = serde_json::from_str(r#"{"url":"https://files.test/a.zip"}"#).unwrap();
    assert!(to_command(old).headers.is_empty());
}
