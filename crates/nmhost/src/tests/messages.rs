//! The extension's messages: what reaches the app, the rules sent back, refusals and their log
//! lines, framing, cookies, the proxy, older extensions.

use super::*;

#[test]
fn the_browsers_whole_context_reaches_the_app() {
    let m: Message = serde_json::from_str(
        r#"{"url":"https://x.test/get?id=1","finalUrl":"https://cdn.test/f/abc","filename":"C:\\dl\\report.pdf",
                "size":12345,"mime":"application/pdf","post":"token=abc","postType":"application/x-www-form-urlencoded",
                "private":true,"userAgent":"UA","brands":["Brave"],"v":"0.2.5"}"#,
    )
    .unwrap();
    assert_eq!(browser(&m), "Brave Browser");
    let c = to_command(m);
    assert_eq!(
        c.url.as_deref(),
        Some("https://x.test/get?id=1"),
        "the address asked for"
    );
    assert_eq!(c.final_url.as_deref(), Some("https://cdn.test/f/abc"));
    assert_eq!(
        c.name.as_deref(),
        Some("report.pdf"),
        "without the browser's folder"
    );
    assert_eq!(
        (c.size, c.mime.as_deref()),
        (Some(12345), Some("application/pdf"))
    );
    assert_eq!(c.post.as_deref(), Some("token=abc"));
    assert_eq!(
        c.post_type.as_deref(),
        Some("application/x-www-form-urlencoded")
    );
    assert!(c.private);
    // No form: no Content-Type for one.
    let m: Message =
        serde_json::from_str(r#"{"url":"https://x.test/a.zip","postType":"text/plain","size":0}"#)
            .unwrap();
    let c = to_command(m);
    assert_eq!((c.post_type, c.size, c.final_url), (None, None, None));
}

#[test]
fn redirects_are_checked_at_both_ends() {
    let rules = mdm_ipc::capture::CaptureRules::default();
    let ua = "Mozilla/5.0 (Windows NT 10.0) Chrome/141.0.0.0 Safari/537.36";
    let mut m = Message {
        url: "https://example.com/get/a.zip".into(),
        final_url: Some("https://download.windowsupdate.com/a.zip".into()),
        filename: Some("a.zip".into()),
        user_agent: Some(ua.into()),
        ..Default::default()
    };
    assert_eq!(verdict(&m, &rules), Err(mdm_ipc::capture::Declined::Site));
    m.final_url = Some("https://cdn.example.com/a.zip".into());
    assert_eq!(verdict(&m, &rules), Ok(()));
}

#[test]
fn rules_say_everything_the_extension_needs() {
    let mut rules = mdm_ipc::capture::CaptureRules::default();
    let hello = || Message {
        hello: true,
        user_agent: Some("Mozilla/5.0 Firefox/145.0".into()),
        ..Default::default()
    };
    let r = answer(hello(), &rules);
    assert!(r.ok && r.capture == Some(true) && r.opened == Some(true));
    assert_eq!(r.version, Some(env!("CARGO_PKG_VERSION")));
    // The store's page once its listing is public, and only then: the copy loaded from
    // DDM's folder offers it (an answer without it shows nothing).
    assert_eq!(r.store, mdm_ipc::extension::store_page());
    assert_eq!(
        r.store.is_some(),
        mdm_ipc::extension::listed_store_id().is_some()
    );
    if let Some(page) = &r.store {
        assert!(page.starts_with("https://chromewebstore.google.com/detail/"));
    }
    assert!(r.excluded_sites.unwrap().contains("windowsupdate"));
    rules.browsers = vec![("Mozilla Firefox".into(), false)];
    assert_eq!(
        answer(hello(), &rules).capture,
        Some(false),
        "this browser off"
    );
    // The wire names.
    let json = serde_json::to_string(&answer(hello(), &rules)).unwrap();
    assert!(json.contains("\"excludedSites\"") && json.contains("\"capture\":false"));
    // Options → General → Keys... and the right-click items: as saved, the defaults first.
    assert!(
        json.contains(r#""keys":{"prevent":"alt","force":"ctrl+alt","take":""}"#),
        "{json}"
    );
    assert!(
        json.contains(r#""menu":["link","selected","all","images","media","tabs"]"#),
        "{json}"
    );
    // Magnet links clicked in a page: DDM's once Torrent settings say it opens them.
    assert!(json.contains(r#""magnets":false"#), "{json}");
    rules.torrent_associations = true;
    assert_eq!(answer(hello(), &rules).magnets, Some(true));
    rules.key_prevent = "Shift".into();
    rules.key_force = String::new();
    rules.browser_menu_hidden = vec!["images".into(), "media".into()];
    let r = answer(hello(), &rules);
    assert_eq!(
        r.keys,
        Some(ClickKeys {
            prevent: "shift",
            force: "",
            take: ""
        })
    );
    assert_eq!(r.menu, Some(vec!["link", "selected", "all", "tabs"]));
    // The same keys for both: the browser's (as Alt always was).
    rules.key_force = "shift".into();
    assert_eq!(answer(hello(), &rules).keys.unwrap().force, "");
    // Links that aren't downloads are refused without anything sent.
    let r = answer(
        Message {
            links: vec!["javascript:void(0)".into(), "mailto:a@b".into()],
            ..Default::default()
        },
        &rules,
    );
    assert!(!r.ok && r.why == Some("refused"));
}

/// A page's links keep their texts in step when some are left out, each text tidied; an
/// older extension's links (no texts) and links without any text send none.
#[test]
fn page_links_keep_their_texts() {
    let m: Message = serde_json::from_str(
        r#"{"links":["mailto:a@b","https://a.org/x.zip","https://a.org/y.zip"],
                "texts":["Mail us","  Get\n\tthe   zip ",""]}"#,
    )
    .unwrap();
    let texts = m
        .texts
        .iter()
        .map(String::as_str)
        .chain(std::iter::repeat(""));
    let kept: Vec<(String, String)> = m
        .links
        .iter()
        .zip(texts)
        .filter(|(l, _)| downloadable(l))
        .map(|(l, t)| (l.clone(), link_text(t)))
        .collect();
    assert_eq!(
        kept,
        [
            ("https://a.org/x.zip".to_owned(), "Get the zip".to_owned()),
            ("https://a.org/y.zip".to_owned(), String::new()),
        ]
    );
    let long = link_text(&"word ".repeat(100));
    assert_eq!(long.chars().count(), LINK_TEXT_MAX + 1);
    assert!(long.ends_with('…'));
    let old: Message = serde_json::from_str(r#"{"links":["https://a.org/x.zip"]}"#).unwrap();
    assert!(old.texts.is_empty());
}

/// An open tab's links go with the tab they are from, and a tab without one all the same: DDM
/// counts the tabs read. A page without links stays refused.
#[test]
fn an_open_tab_goes_with_its_links_or_without() {
    let read = |links: &str| {
        let raw = format!(
            r#"{{"links":{links},"referrer":"https://a.org/p","private":true,
                 "tab":{{"batch":"b1","id":7,"title":"  A\n page ","done":2,"of":5,"closes":true}}}}"#
        );
        serde_json::from_str::<Message>(&raw).unwrap()
    };
    let cmd = links_command(&read(r#"["mailto:a@b","https://a.org/x.zip"]"#)).unwrap();
    assert_eq!(cmd.links, ["https://a.org/x.zip"]);
    assert_eq!(cmd.referer.as_deref(), Some("https://a.org/p"));
    assert!(cmd.private);
    let tab = cmd.tab.unwrap();
    assert_eq!((tab.batch.as_str(), tab.id), ("b1", 7));
    assert_eq!((tab.title.as_str(), tab.done, tab.of), ("A page", 2, 5));
    assert!(tab.closes);
    let none = links_command(&read("[]")).unwrap();
    assert!(none.links.is_empty() && none.tab.is_some());
    let page: Message = serde_json::from_str(r#"{"links":["mailto:a@b"]}"#).unwrap();
    assert!(links_command(&page).is_none());
}

#[test]
fn a_refusal_says_which_rule() {
    let rules = mdm_ipc::capture::CaptureRules {
        browsers: vec![("Microsoft Edge".into(), false)],
        ..Default::default()
    };
    let ua = "Mozilla/5.0 (Windows NT 10.0) Chrome/141.0.0.0 Safari/537.36";
    let msg = |url: &str, name: &str, ua: &str| Message {
        url: url.into(),
        filename: Some(name.into()),
        user_agent: Some(ua.into()),
        ..Default::default()
    };
    let r = answer(msg("https://x.test/p.png", "p.png", ua), &rules);
    assert_eq!(
        (r.ok, r.why, r.declined),
        (false, Some("options"), Some("file-type"))
    );
    // The words older extensions read stay as they were.
    assert_eq!(
        r.error.as_deref(),
        Some("left to the browser by Options (FileType)")
    );
    let edge = "Mozilla/5.0 (Windows NT 10.0) Chrome/141.0.0.0 Safari/537.36 Edg/141.0.0.0";
    let r = answer(msg("https://x.test/a.zip", "a.zip", edge), &rules);
    assert_eq!(r.declined, Some("browser"));
    let json = serde_json::to_string(&r).unwrap();
    assert!(json.contains(r#""declined":"browser""#), "{json}");
    // The rules say why nothing is taken from this browser.
    let hello = Message {
        hello: true,
        user_agent: Some(edge.into()),
        ..Default::default()
    };
    let json = serde_json::to_string(&answer(hello, &rules)).unwrap();
    assert!(json.contains(r#""capture":false"#) && json.contains(r#""captureOff":"browser""#));
}

#[test]
fn the_extensions_own_refusals_are_only_noted() {
    let rules = mdm_ipc::capture::CaptureRules::default();
    let raw = r#"{"declined":{"why":"file-type","site":"x.test","name":"p.png"},"userAgent":"UA","brands":[],"v":"0.3.0"}"#;
    let m: Message = serde_json::from_str(raw).unwrap();
    assert_eq!(
        m.declined,
        Some(Notice {
            why: "file-type".into(),
            site: "x.test".into(),
            name: "p.png".into()
        })
    );
    // No address of its own: an older host, which knows no `declined`, refuses it as an
    // address it can't download, and hands nothing over.
    assert!(!downloadable(&m.url));
    let r = answer(m, &rules);
    assert!(r.ok && r.error.is_none(), "noted, nothing delivered");
    assert_eq!(
        notice_reason("site"),
        mdm_ipc::capture::Declined::Site.reason()
    );
    assert!(notice_reason("site-access").contains("site access"));
    assert_eq!(notice_reason("x\ny"), r#""x y""#);
}

#[test]
fn log_lines_name_what_was_left_and_why() {
    let reason = mdm_ipc::capture::Declined::FileType.reason();
    assert_eq!(
        left_line("Waterfox", "x.test", "p.png", reason, false),
        "browser integration: Waterfox keeps p.png from x.test: its type isn't in Options > File types"
    );
    // A private window's download is never named; nor can a name break the line.
    let private = left_line("Google Chrome", "secret.test", "s.zip", reason, true);
    assert!(!private.contains("secret") && private.contains("private window"));
    assert!(!left_line("", "x.test", "a\nb.zip", reason, false).contains('\n'));
    assert!(
        left_line("", "", "", reason, false)
            .starts_with("browser integration: a browser keeps a download:")
    );
}

#[test]
fn older_extensions_messages_still_work() {
    // As the Chrome Web Store's 0.2.4 extension sends a download (no browser name from
    // getBrowserInfo, no notices), and as 0.2.4's own extension did (no brands, no version).
    let rules = mdm_ipc::capture::CaptureRules::default();
    for raw in [
        r#"{"url":"https://x.test/a.zip","finalUrl":"","referrer":"https://x.test/","cookies":"","filename":"a.zip","size":1048576,"mime":"application/zip","userAgent":"Mozilla/5.0 Chrome/141.0.0.0 Safari/537.36","brands":["Not:A-Brand","Chromium","Google Chrome"],"v":"0.2.4"}"#,
        r#"{"url":"https://x.test/a.zip","referrer":"https://x.test/","cookies":"","userAgent":"Mozilla/5.0 Chrome/141.0.0.0 Safari/537.36","filename":"a.zip"}"#,
    ] {
        let m: Message = serde_json::from_str(raw).unwrap();
        assert_eq!(verdict(&m, &rules), Ok(()), "{raw}");
        assert_eq!(to_command(m).name.as_deref(), Some("a.zip"));
    }
}

#[test]
fn framing_round_trip() {
    let mut buf = Vec::new();
    write_message(&mut buf, br#"{"url":"https://x/a.zip"}"#).unwrap();
    assert_eq!(&buf[..4], &25u32.to_le_bytes());
    let mut r = &buf[..];
    assert_eq!(
        read_message(&mut r).unwrap().unwrap().unwrap(),
        br#"{"url":"https://x/a.zip"}"#
    );
    assert!(
        read_message(&mut r).unwrap().is_none(),
        "clean end of input"
    );
}

#[test]
fn huge_messages_are_read_past_and_said() {
    let big = 2usize << 20;
    let mut input = (big as u32).to_le_bytes().to_vec();
    input.extend(vec![b'x'; big]);
    write_message(&mut input, br#"{"rules":true}"#).unwrap();
    let mut r = &input[..];
    assert_eq!(read_message(&mut r).unwrap(), Some(Err(big)));
    assert!(
        matches!(read_message(&mut r).unwrap(), Some(Ok(_))),
        "the next one reads"
    );
}

/// The extension's cookies with their domains, as `cookies.getAll` names them (its other
/// fields ignored), reach the app; an older extension's message has none.
#[test]
fn cookies_keep_their_domains() {
    let m: Message = serde_json::from_str(
        r#"{"url":"https://music.youtube.com/watch?v=x","cookies":"SID=1; pref=2","userAgent":"UA",
              "cookieJar":[{"name":"SID","value":"1","domain":".youtube.com","hostOnly":false,"path":"/","secure":true,"httpOnly":true,"sameSite":"lax","session":false,"expirationDate":1893456000.5,"storeId":"0"},
                           {"name":"pref","value":"2","domain":"music.youtube.com","hostOnly":true,"path":"/","secure":false,"session":true}]}"#,
    )
    .unwrap();
    let c = to_command(m);
    assert_eq!(c.cookies.as_deref(), Some("SID=1; pref=2"));
    assert_eq!(
        c.cookie_jar,
        [
            mdm_ipc::BrowserCookie {
                name: "SID".into(),
                value: "1".into(),
                domain: ".youtube.com".into(),
                host_only: false,
                path: "/".into(),
                secure: true,
                expires: Some(1893456000.5),
            },
            mdm_ipc::BrowserCookie {
                name: "pref".into(),
                value: "2".into(),
                domain: "music.youtube.com".into(),
                host_only: true,
                path: "/".into(),
                secure: false,
                expires: None,
            },
        ]
    );
    // To the app and back (its command line): the same.
    let line = serde_json::to_string(&c).unwrap();
    let back: mdm_ipc::Command = serde_json::from_str(&line).unwrap();
    assert_eq!(back.cookie_jar, c.cookie_jar);
    let old: Message =
        serde_json::from_str(r#"{"url":"https://x/a.zip","cookies":"a=1"}"#).unwrap();
    let c = to_command(old);
    assert!(c.cookie_jar.is_empty());
    assert!(!serde_json::to_string(&c).unwrap().contains("cookie_jar"));
}

/// The page a download was started from goes to the app, never a private window's.
#[test]
fn the_page_a_download_came_from() {
    let page = "https://shop.test/software/tool";
    let m = |private: bool| Message {
        url: "https://cdn.test/tool.zip".into(),
        referrer: Some("https://shop.test/".into()),
        page_url: Some(page.into()),
        private,
        ..Default::default()
    };
    let c = to_command(m(false));
    assert_eq!(c.web_page.as_deref(), Some(page));
    assert_eq!(c.referer.as_deref(), Some("https://shop.test/"));
    assert_eq!(to_command(m(true)).web_page, None);
}

#[test]
fn message_to_command() {
    let m: Message = serde_json::from_str(
        r#"{"url":"https://x/a.zip","referrer":"https://x/","cookies":"a=1","userAgent":"UA","filename":""}"#,
    )
    .unwrap();
    let c = to_command(m);
    assert_eq!(c.url.as_deref(), Some("https://x/a.zip"));
    assert_eq!(c.referer.as_deref(), Some("https://x/"));
    assert_eq!(c.cookies.as_deref(), Some("a=1"));
    assert_eq!(c.user_agent.as_deref(), Some("UA"));
    assert_eq!(
        c.name, None,
        "empty filename means: let Dannex Download Manager decide"
    );
    assert!(!c.later && !c.silent);
    assert_eq!((c.proxy, c.proxy_pac, c.proxy_login), (None, None, false));
}

/// #376: the app hears which browser a download comes from, and whether it is the browser's
/// own download waiting for the answer (it is unless the user asked from the right-click
/// menu, where no download of the browser's waits).
#[test]
fn the_browser_and_its_waiting_download_go_with_it() {
    let firefox = r#"{"url":"https://x/a.zip","userAgent":"Mozilla/5.0 (X11; Linux x86_64; rv:145.0) Gecko/20100101 Firefox/145.0","brands":["Zen"]}"#;
    let c = to_command(serde_json::from_str(firefox).unwrap());
    assert_eq!(c.from_browser.as_deref(), Some("Zen Browser"));
    assert!(c.browser_waits);
    let asked = r#"{"url":"https://x/a.zip","explicit":true,"userAgent":"Mozilla/5.0 Chrome/141.0.0.0 Safari/537.36","brands":["Brave"]}"#;
    let c = to_command(serde_json::from_str(asked).unwrap());
    assert_eq!(c.from_browser.as_deref(), Some("Brave Browser"));
    assert!(
        !c.browser_waits,
        "the right-click menu's: no download waits"
    );
    // A browser the host can't name sends none.
    let c = to_command(serde_json::from_str(r#"{"url":"https://x/a.zip"}"#).unwrap());
    assert_eq!(c.from_browser, None);
}

/// #376: the app's `handed-back` becomes a refusal the extension leaves to the browser
/// quietly (`declined`, as a rule of Options'), never a connection problem; its other
/// answers stay as they were.
#[test]
fn a_download_handed_back_is_declined() {
    let r = reply_to(Err(Undelivered::Refused(mdm_ipc::HANDED_BACK.into())));
    assert_eq!(
        (r.ok, r.why, r.declined),
        (false, Some("options"), Some("handed-back"))
    );
    let json = serde_json::to_string(&r).unwrap();
    assert!(
        json.contains(r#""declined":"handed-back""#) && json.contains(r#""why":"options""#),
        "{json}"
    );
    let r = reply_to(Err(Undelivered::Refused("too-large".into())));
    assert_eq!((r.why, r.declined), (Some("too-large"), None));
    let r = reply_to(Err(Undelivered::Refused("gone".into())));
    assert_eq!((r.why, r.declined), (Some("refused"), None));
    let r = reply_to(Err(Undelivered::NotRunning("no file".into())));
    assert_eq!((r.why, r.declined), (Some("not-running"), None));
    assert!(reply_to(Ok(())).ok);
    // The log says so, in the words of the other downloads left to the browser.
    assert_eq!(
        left_line(
            "Mozilla Firefox",
            "x.test",
            "a.zip",
            HANDED_BACK_REASON,
            false
        ),
        "browser integration: Mozilla Firefox keeps a.zip from x.test: handed back by DDM \
             after the site's bot check (Download with the browser)"
    );
}

#[test]
fn the_browsers_proxy_goes_with_the_download() {
    let m: Message = serde_json::from_str(
        r#"{"url":"https://x/a.zip","proxy":"socks5h://vpn.example:1080","proxyLogin":true}"#,
    )
    .unwrap();
    let c = to_command(m);
    assert_eq!(c.proxy.as_deref(), Some("socks5h://vpn.example:1080"));
    assert!(c.proxy_login);
    let pac = r#"{"url":"https://x/a.zip","proxyPac":"function FindProxyForURL(u, h) { return \"PROXY p:8080\"; }"}"#;
    assert!(
        to_command(serde_json::from_str(pac).unwrap())
            .proxy_pac
            .is_some()
    );
    // Only proxies the app can use, written as expected.
    for good in [
        "http://10.0.0.1:3128",
        "https://p.example:443",
        "socks4://[::1]:1080",
    ] {
        assert_eq!(browser_proxy(good).as_deref(), Some(good));
    }
    for bad in [
        "ftp://p:21",
        "http://p",
        "http://p:0",
        "http://user:pw@p:8080",
        "http://p:8080/path",
        "socks5://bad host:1080",
    ] {
        assert_eq!(browser_proxy(bad), None, "{bad}");
    }
    let not_pac = r#"{"url":"https://x/a.zip","proxyPac":"alert(1)"}"#;
    assert!(
        to_command(serde_json::from_str(not_pac).unwrap())
            .proxy_pac
            .is_none()
    );
}

/// An extension up to 0.6.5 asking for the app's downloads (its Downloads and links window,
/// gone): refused as a message the host doesn't know, with nothing asked of the app or
/// handed to it, and no `why` that would say the browser can't reach DDM.
#[test]
fn the_old_windows_questions_are_refused() {
    let rules = mdm_ipc::capture::CaptureRules::default();
    for raw in [
        r#"{"downloads":true,"v":"0.6.5"}"#,
        r#"{"downloadsAct":{"action":"pause","all":true},"v":"0.6.5"}"#,
        r#"{"downloadsAct":{"action":"folder","ids":[7]},"v":"0.6.5"}"#,
    ] {
        let m: Message = serde_json::from_str(raw).unwrap();
        assert_eq!(
            m,
            Message {
                v: Some("0.6.5".into()),
                ..Default::default()
            },
            "{raw}"
        );
        let r = answer(m, &rules);
        assert!(!r.ok && r.why == Some("refused"), "{raw}: {:?}", r.why);
        assert!(r.lookup.is_none());
    }
}
