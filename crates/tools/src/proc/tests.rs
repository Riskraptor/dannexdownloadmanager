use super::*;

#[test]
fn the_browsers_context_for_ytdlp() {
    let b = FromBrowser {
        referer: Some("https://course.test/lesson".into()),
        user_agent: Some("UA/1".into()),
        cookies: Some("sid=abc; theme=dark".into()),
        ..Default::default()
    };
    let (args, file) = b.args("https://player.test/video/1").unwrap();
    assert_eq!(
        &args[..4],
        [
            "--referer",
            "https://course.test/lesson",
            "--user-agent",
            "UA/1"
        ]
    );
    assert_eq!(args[4], "--cookies");
    let file = file.unwrap();
    let text = std::fs::read_to_string(&file.0).unwrap();
    assert!(text.starts_with("# Netscape HTTP Cookie File"));
    assert!(text.contains(".player.test\tTRUE\t/\tFALSE\t0\tsid\tabc\n"));
    assert!(
        !args.iter().any(|a| a.contains("abc")),
        "no cookie on the command line"
    );
    let path = file.0.clone();
    drop(file);
    assert!(!path.exists(), "removed once done");
    let none = FromBrowser::default().args("https://x.test/").unwrap();
    assert!(none.0.is_empty() && none.1.is_none());
}

/// Options → Sites Logins by cookies: a run the browser passed no cookies to (a pasted address)
/// gets the person's own for its site, in a private cookie file DDM writes (never on the command
/// line) and removes once the run is done; another site's never; the browser's own win when it
/// passed some. Their store (Cookies for video sites) isn't read then either.
#[test]
fn the_persons_own_cookies_go_in_a_file_for_their_site_only() {
    use mdm_engine::cookies::{Jar, from_header, parse_netscape};
    let mut all = parse_netscape(
        ".own-cookies.test\tTRUE\t/\tTRUE\t0\tsid\tmine-123\n\
         .own-cookies.test\tTRUE\t/\tFALSE\t1000\told\texpired\n",
    );
    all.extend(from_header("elsewhere-own.test", "theirs=1"));
    let jar = std::sync::Arc::new(Jar::new(all));
    // A site no other test asks: the shared setting changes nothing elsewhere.
    set_site_cookies(Some(jar.clone()));
    let (args, file) = FromBrowser::default()
        .args("https://www.own-cookies.test/watch?v=1")
        .unwrap();
    assert_eq!(args[0], "--cookies");
    assert!(
        !args.iter().any(|a| a.contains("mine-123")),
        "no cookie on the command line"
    );
    let file = file.expect("a cookie file");
    let text = std::fs::read_to_string(&file.0).unwrap();
    assert_eq!(
        text,
        "# Netscape HTTP Cookie File\n.own-cookies.test\tTRUE\t/\tTRUE\t0\tsid\tmine-123\n"
    );
    assert!(with_cookies(&args, None));
    assert!(browser_cookie_args(&args, BrowserCookies::new("firefox", "").as_ref()).is_empty());
    let path = file.0.clone();
    drop(file);
    assert!(!path.exists(), "removed once done");
    // Another site: nothing.
    let other = FromBrowser::default()
        .args("https://example.org/v")
        .unwrap();
    assert!(other.1.is_none());
    // The browser's own cookies win.
    let b = FromBrowser {
        cookies: Some("sid=browser".into()),
        ..Default::default()
    };
    let (_, file) = b.args("https://www.own-cookies.test/watch?v=1").unwrap();
    let text = std::fs::read_to_string(&file.unwrap().0).unwrap();
    assert!(text.contains("sid\tbrowser") && !text.contains("mine-123"));
    assert_eq!(own_cookies("https://www.own-cookies.test/", None), None);
    set_site_cookies(None);
}

/// #229: the button over a YouTube video sends the watch page (its player plays a blob:, and
/// a video's own requests aren't a manifest) with the cookies the browser has for that page:
/// youtube.com's sign-in, `__Secure-` ones included. An older extension sends them as a
/// header, without their domains: they are filed for youtube.com and its subdomains, so they
/// reach www.youtube.com, the host yt-dlp's YouTube extractor asks (and checks the sign-in
/// on), from a YouTube Music or mobile page too; as session cookies (expiry 0, which
/// yt-dlp's loader keeps) sent over HTTP and HTTPS.
#[test]
fn a_youtube_pages_cookies_reach_the_host_ytdlp_asks() {
    let b = FromBrowser {
        cookies: Some(
            "VISITOR_INFO1_LIVE=v; SAPISID=s/1; __Secure-3PAPISID=s3; __Secure-3PSID=p3; \
                 LOGIN_INFO=AFmmF2s:QUQ3; __Host-GAPS=1:g"
                .into(),
        ),
        ..Default::default()
    };
    let (args, file) = b
        .args("https://www.youtube.com/watch?v=A1WG3x-Ebpk")
        .unwrap();
    assert_eq!(args[0], "--cookies");
    let file = file.unwrap();
    let text = std::fs::read_to_string(&file.0).unwrap();
    for (name, value) in [
        ("VISITOR_INFO1_LIVE", "v"),
        ("SAPISID", "s/1"),
        ("__Secure-3PAPISID", "s3"),
        ("__Secure-3PSID", "p3"),
        ("LOGIN_INFO", "AFmmF2s:QUQ3"),
        ("__Host-GAPS", "1:g"),
    ] {
        let line = format!(".youtube.com\tTRUE\t/\tFALSE\t0\t{name}\t{value}\n");
        assert!(text.contains(&line), "{line:?} in {text}");
    }
    assert_eq!(text.lines().count(), 7, "the header and six cookies");
    for page in [
        "https://music.youtube.com/watch?v=A1WG3x-Ebpk",
        "https://m.youtube.com/watch?v=A1WG3x-Ebpk",
        "https://youtube.com/shorts/A1WG3x-Ebpk",
    ] {
        let (_, file) = b.args(page).unwrap();
        let text = std::fs::read_to_string(&file.unwrap().0).unwrap();
        assert!(
            text.contains(".youtube.com\tTRUE\t/\tFALSE\t0\tSAPISID\ts/1\n"),
            "{page}: {text}"
        );
    }
}

/// The domain an older extension's header is filed under: the page's host, or its site's
/// where yt-dlp asks another of the site's hosts.
#[test]
fn a_header_goes_to_the_sites_own_domain() {
    for (host, domain) in [
        ("www.youtube.com", "youtube.com"),
        ("music.youtube.com", "youtube.com"),
        ("m.youtube.com", "youtube.com"),
        ("youtube.com", "youtube.com"),
        ("Music.YouTube.com.", "YouTube.com"),
        ("m.facebook.com", "facebook.com"),
        ("mobile.twitter.com", "twitter.com"),
        ("m.vk.com", "vk.com"),
        ("player.test", "player.test"),
        ("www.example.org", "www.example.org"),
        ("notyoutube.com", "notyoutube.com"),
        ("youtube.com.evil.test", "youtube.com.evil.test"),
        ("m.org", "m.org"),
        ("127.0.0.1", "127.0.0.1"),
    ] {
        assert_eq!(header_domain(host), domain, "{host}");
    }
}

fn cookie(name: &str, domain: &str, host_only: bool) -> mdm_ipc::BrowserCookie {
    mdm_ipc::BrowserCookie {
        name: name.into(),
        value: format!("{name}-v"),
        domain: domain.into(),
        host_only,
        path: "/".into(),
        ..Default::default()
    }
}

/// A newer extension sends each cookie with the domain, path and flags the browser keeps: the
/// file has each as it is (a host's own cookie for that host alone, a site's for its
/// subdomains too), and the header, sent for older apps, is left out.
#[test]
fn each_cookie_keeps_its_domain_and_flags() {
    let b = FromBrowser {
        cookies: Some("SID=SID-v; pref=pref-v".into()),
        jar: vec![
            mdm_ipc::BrowserCookie {
                secure: true,
                expires: Some(1893456000.75),
                path: "/".into(),
                ..cookie("SID", ".youtube.com", false)
            },
            cookie("pref", "music.youtube.com", true),
            // Without a leading dot, as Firefox may name a domain cookie.
            mdm_ipc::BrowserCookie {
                path: "/account".into(),
                ..cookie("acct", "youtube.com", false)
            },
            // A path that isn't one: the whole site.
            mdm_ipc::BrowserCookie {
                path: "account".into(),
                ..cookie("odd", "youtube.com", true)
            },
            // Never a field that would shift the others, an empty name or domain.
            cookie("tab\tname", ".youtube.com", false),
            mdm_ipc::BrowserCookie {
                value: "a\nb".into(),
                ..cookie("line", ".youtube.com", false)
            },
            cookie("", ".youtube.com", false),
            cookie("nodomain", "", false),
            cookie("dots", "...", false),
            cookie("slash", "youtube.com/x", false),
        ],
        ..Default::default()
    };
    let (args, file) = b.args("https://music.youtube.com/watch?v=x").unwrap();
    assert_eq!(args[0], "--cookies");
    let text = std::fs::read_to_string(&file.unwrap().0).unwrap();
    assert_eq!(
        text,
        "# Netscape HTTP Cookie File\n\
             .youtube.com\tTRUE\t/\tTRUE\t1893456000\tSID\tSID-v\n\
             music.youtube.com\tFALSE\t/\tFALSE\t0\tpref\tpref-v\n\
             .youtube.com\tTRUE\t/account\tFALSE\t0\tacct\tacct-v\n\
             youtube.com\tFALSE\t/\tFALSE\t0\todd\todd-v\n"
    );
    // A page with no address of its own (none parsed) still gets the jar's.
    assert!(b.args("not a url").unwrap().1.is_some());
}

fn args_of(cmd: &Command) -> Vec<String> {
    cmd.get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

fn proxied(cmd: &Command) -> Option<String> {
    cmd.get_envs()
        .find(|(k, _)| k.to_string_lossy() == "HTTPS_PROXY")
        .and_then(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()))
}

/// #363: Options -> Proxy / Socks reaches yt-dlp: the address on the command line, a login
/// only in the environment, never as an argument; a manual proxy only for its ticked
/// schemes; "no proxy" and a script's DIRECT: straight to the servers.
#[test]
fn a_helper_is_given_the_proxy_of_the_settings() {
    use mdm_engine::Proxy;
    let manual = |login: Option<(&str, &str)>, http, https| Proxy::Manual {
        url: "http://127.0.0.1:10808".into(),
        login: login.map(|(u, p)| (u.to_owned(), p.to_owned())),
        http,
        https,
    };
    let youtube = url::Url::parse("https://www.youtube.com/watch?v=x").unwrap();
    assert_eq!(
        proxy_given(&Proxy::None, Some(&youtube)),
        ProxyGiven::Direct
    );
    assert_eq!(
        proxy_given(&manual(None, true, true), Some(&youtube)),
        ProxyGiven::Argument("http://127.0.0.1:10808".into())
    );
    assert_eq!(
        proxy_given(&manual(None, true, false), Some(&youtube)),
        ProxyGiven::Direct,
        "https unticked: this https page isn't covered"
    );
    // A login: in the environment, encoded, never an argument.
    assert_eq!(
        proxy_given(&manual(Some(("u@me", "p:ss")), true, true), Some(&youtube)),
        ProxyGiven::Environment("http://u%40me:p%3Ass@127.0.0.1:10808/".into())
    );
    let pac = |script: &str| Proxy::Pac {
        script: std::sync::Arc::from(script),
    };
    assert_eq!(
        proxy_given(
            &pac("function FindProxyForURL(u,h){return 'PROXY 10.0.0.1:3128';}"),
            Some(&youtube)
        ),
        ProxyGiven::Argument("http://10.0.0.1:3128".into())
    );
    assert_eq!(
        proxy_given(
            &pac("function FindProxyForURL(u,h){return 'DIRECT';}"),
            Some(&youtube)
        ),
        ProxyGiven::Direct
    );
}

/// A proxy left in the session's variables (by a developer's tool, usually) is not what the
/// person chose: never with "No proxy", and on Windows not with the system's settings either.
#[test]
fn a_helper_takes_no_proxy_from_stray_variables() {
    let run = |helper, given| {
        let mut cmd = Command::new("helper");
        cmd.env("HTTPS_PROXY", "http://stray.test:1");
        let args = give_proxy(&mut cmd, helper, given);
        let env = |name: &str| {
            let set = cmd.get_envs().find(|(k, _)| k.to_string_lossy() == name);
            set.and_then(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()))
        };
        (args, env("HTTPS_PROXY"), env("NO_PROXY"))
    };
    let all = || Some("*".to_owned());
    assert_eq!(
        run(Helper::YtDlp, ProxyGiven::Direct),
        (vec!["--proxy".into(), String::new()], None, all())
    );
    assert_eq!(
        run(Helper::GalleryDl, ProxyGiven::Direct),
        (Vec::new(), None, all())
    );
    let (args, variable, _) = run(Helper::YtDlp, ProxyGiven::System);
    assert!(args.is_empty());
    assert_eq!(variable.is_none(), cfg!(windows));
}

/// #363, the wiring: the setting reaches a real command line.
#[test]
fn yt_dlp_runs_through_the_settings_proxy() {
    use mdm_engine::Proxy;
    let url = "https://www.youtube.com/watch?v=x";
    let exe = std::path::Path::new("yt-dlp");
    set_proxy(Proxy::Manual {
        url: "http://127.0.0.1:10808".into(),
        login: None,
        http: true,
        https: true,
    });
    let plain = args_of(&ytdlp(exe, &[], &["-J".into()], url).unwrap());
    let at = plain.iter().position(|a| a == "--proxy").expect("--proxy");
    assert_eq!(plain[at + 1], "http://127.0.0.1:10808");
    assert!(at < plain.iter().position(|a| a == "--").unwrap());
    set_proxy(Proxy::Manual {
        url: "http://127.0.0.1:10808".into(),
        login: Some(("me".into(), "secret".into())),
        http: true,
        https: true,
    });
    let cmd = ytdlp(exe, &[], &["-J".into()], url).unwrap();
    assert!(!args_of(&cmd).iter().any(|a| a.contains("secret")));
    assert_eq!(
        proxied(&cmd).as_deref(),
        Some("http://me:secret@127.0.0.1:10808/")
    );
    set_proxy(Proxy::None);
    // No proxy: said so, as the helper would take the system's by itself.
    let direct = ytdlp(exe, &[], &["-J".into()], url).unwrap();
    let args = args_of(&direct);
    let at = args.iter().position(|a| a == "--proxy").expect("--proxy");
    assert_eq!(args[at + 1], "");
    let var = |name: &str| {
        direct
            .get_envs()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()))
    };
    assert_eq!(var("NO_PROXY"), Some(Some("*".to_owned())));
    if !cfg!(windows) {
        assert_eq!(var("HTTPS_PROXY"), Some(None), "taken away");
    }
    // Working from a looked-up page, a configuration script is asked about that page: it used
    // to be asked about none, and the video went straight to its site.
    let dir = tempfile::tempdir().unwrap();
    let info = dir.path().join("page.json");
    std::fs::write(
        &info,
        r#"{"id": "x", "webpage_url": "https://www.youtube.com/watch?v=x"}"#,
    )
    .unwrap();
    set_proxy(Proxy::Pac {
        script: std::sync::Arc::from(
            "function FindProxyForURL(u, h) {
                return h == 'www.youtube.com' ? 'PROXY 10.0.0.1:3128' : 'DIRECT';
            }",
        ),
    });
    let args = args_of(&ytdlp_info(exe, &[], &[], &info).unwrap());
    let at = args.iter().position(|a| a == "--proxy").expect("--proxy");
    assert_eq!(args[at + 1], "http://10.0.0.1:3128");
    set_proxy(Proxy::System);
}

/// A look-up gives a silent site 10 seconds, unless it was told how long.
#[test]
fn a_silent_site_is_not_waited_for_long() {
    let own = ["--socket-timeout", "60"].map(String::from);
    assert_eq!(answering(&own), own);
    assert_eq!(
        answering(&["-J".to_owned()]),
        ["-J", "--socket-timeout", "10"]
    );
}

/// What a helper started keeps its output open: what the helper said is had all the same, two
/// seconds after it ended, and its child ends.
#[test]
fn an_output_held_open_is_not_waited_for() {
    let mut cmd = if cfg!(windows) {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "echo said& start /B ping -n 30 127.0.0.1"]);
        cmd
    } else {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "echo said; sleep 30 &"]);
        cmd
    };
    cmd.stdin(Stdio::null());
    let begun = Instant::now();
    let out = output(cmd, "holder", Duration::from_secs(25)).unwrap();
    assert!(String::from_utf8_lossy(&out).starts_with("said"));
    assert!(begun.elapsed() < Duration::from_secs(20), "waited for it");
}

/// Only folders that name one place are looked through for programs: an empty or relative entry
/// means whatever folder a program happens to run in.
#[test]
fn a_relative_path_entry_is_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let path = std::env::join_paths([
        PathBuf::from("."),
        PathBuf::new(),
        PathBuf::from("src"),
        dir.path().to_owned(),
    ])
    .unwrap();
    let dirs = usable_dirs(&path);
    assert_eq!(dirs[0], without_links(dir.path()));
    assert!(dirs.iter().all(|d| d.is_absolute()), "{dirs:?}");
}

/// `dir` as a helper is given it (Windows: the folder a junction leads to).
fn without_links(dir: &Path) -> PathBuf {
    usable_dirs(dir.as_os_str()).remove(0)
}

#[test]
fn a_403_look_up_tries_browser_and_generic_impersonation() {
    let ours = vec![
        "-J".to_owned(),
        "--referer".to_owned(),
        "https://example.test/".to_owned(),
    ];
    let browser = browser_impersonation(&ours, "chrome");
    assert!(browser.contains(&"--impersonate".to_owned()));
    assert!(browser.contains(&"chrome".to_owned()));
    let generic = generic_impersonation(&browser);
    assert!(generic.contains(&"--extractor-args".to_owned()));
    assert!(generic.contains(&"generic:impersonate".to_owned()));
    assert_eq!(&browser[..ours.len()], ours.as_slice());
}

/// A page that refuses a program was asked as one browser only.
#[test]
fn a_refused_page_is_asked_as_other_browsers_too() {
    let failed = |message: &str| ProcError::Failed {
        tool: "yt-dlp".into(),
        message: message.into(),
    };
    // The browsers asked as, in turn, until `answer` gives the page, and what came of it.
    let asked = |ours: &[&str], answer: &dyn Fn(&str) -> Result<Vec<u8>, ProcError>| {
        let ours: Vec<String> = ours.iter().map(|s| s.to_string()).collect();
        let seen = std::cell::RefCell::new(Vec::new());
        let run = |args: &[String]| {
            let at = args.iter().position(|a| a == "--impersonate").unwrap();
            let any = args.iter().any(|a| a == "generic:impersonate");
            seen.borrow_mut()
                .push(format!("{}{}", args[at + 1], if any { "+" } else { "" }));
            answer(&args[at + 1])
        };
        let res = refusal_fallback(run, &ours, failed("HTTP Error 403: Forbidden"));
        (seen.into_inner(), res.map(|l| l.json))
    };
    let refused = || Err(failed("HTTP Error 403: Forbidden"));

    let (seen, res) = asked(&["-J"], &|b| match b {
        "firefox" => Ok(b"{}".to_vec()),
        _ => refused(),
    });
    assert_eq!(seen, ["chrome", "chrome+", "safari+", "firefox+"]);
    assert_eq!(res.unwrap(), b"{}");
    // Refused as each of them: the first refusal is the one told.
    let (seen, res) = asked(&["-J"], &|_| refused());
    assert_eq!(seen.len(), 4);
    assert!(res.unwrap_err().to_string().contains("403"));
    // Let in, with nothing there: no other browser finds more.
    let (seen, _) = asked(&["-J"], &|_| Err(failed("no video on the page")));
    assert_eq!(seen, ["chrome", "chrome+"]);
    // One yt-dlp doesn't know is passed over.
    let (seen, _) = asked(&["-J"], &|b| match b {
        "safari" => Err(failed("Impersonate target \"safari\" is not available")),
        _ => refused(),
    });
    assert_eq!(seen.last().map(String::as_str), Some("firefox+"));
    // The person's own choice of browser, and a stop, end it there.
    let (seen, _) = asked(&["--impersonate", "edge"], &|_| refused());
    assert_eq!(seen, ["edge", "edge+"]);
    let (seen, res) = asked(&["-J"], &|_| Err(ProcError::Stopped("yt-dlp".into())));
    assert_eq!(seen, ["chrome"]);
    assert!(matches!(res, Err(ProcError::Stopped(_))));
}

fn yt(chosen: Option<&BrowserCookies>, ours: &[&str]) -> Vec<String> {
    let mut cmd = Command::new("yt-dlp");
    let ours: Vec<String> = ours.iter().map(|s| s.to_string()).collect();
    layers_with(&mut cmd, &[], &ours, chosen).unwrap();
    cmd.get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

/// #229: Options → Cookies for video sites. Off: nothing added. On: every run without
/// cookies of its own reads the browser's (a pasted address, a look-up), with yt-dlp's
/// warnings kept on; a run with the extension's cookies keeps those alone.
#[test]
fn the_browsers_cookies_only_when_the_extension_sent_none() {
    assert_eq!(yt(None, &["-J", "--no-warnings"]), ["-J", "--no-warnings"]);
    let firefox = BrowserCookies::new("Firefox", "").unwrap();
    assert_eq!(firefox.spec(), "firefox");
    assert_eq!(
        yt(Some(&firefox), &["-J", "--no-warnings"]),
        ["-J", "--cookies-from-browser", "firefox"]
    );
    assert_eq!(
        yt(Some(&firefox), &["-J", "--cookies", "/tmp/c.txt"]),
        ["-J", "--cookies", "/tmp/c.txt"],
        "the extension's cookies win"
    );
    // A profile by name, or a Chromium fork's profile folder (Helium, Thorium...).
    let named = BrowserCookies::new("chrome", " Profile 1 ").unwrap();
    assert_eq!(named.spec(), "chrome:Profile 1");
    let fork = BrowserCookies::new(
        "chromium",
        r"C:\Users\a\AppData\Local\Helium\User Data\Default",
    )
    .unwrap();
    assert_eq!(
        yt(Some(&fork), &["-f", "b"]),
        [
            "-f",
            "b",
            "--cookies-from-browser",
            r"chromium:C:\Users\a\AppData\Local\Helium\User Data\Default"
        ]
    );
    // Only the browsers yt-dlp reads; Off is no browser.
    assert!(BrowserCookies::new("helium", "").is_none());
    assert!(BrowserCookies::new("", "x").is_none());
    // A profile with a line break never reaches yt-dlp.
    let bad = BrowserCookies::new("firefox", "a\nb").unwrap();
    let mut cmd = Command::new("yt-dlp");
    assert!(layers_with(&mut cmd, &[], &[], Some(&bad)).is_err());
    assert_eq!(
        cookie_browsers().contains(&"safari"),
        cfg!(target_os = "macos")
    );
}

/// #360: yt-dlp is told of Node.js or Bun, from the PATH or nvm, and left alone with Deno.
#[test]
fn the_javascript_runtime_yt_dlp_is_told_of() {
    let touch = |dir: &Path, name: &str| {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
            b"",
        )
        .unwrap();
    };
    let root = tempfile::tempdir().unwrap();
    let (path, home) = (root.path().join("bin"), root.path().join("home"));
    let dirs = vec![path.clone()];
    std::fs::create_dir_all(&path).unwrap();
    assert_eq!(js_runtime(&dirs, Some(&home)), None);
    for v in ["v20.1.0", "v22.3.0"] {
        touch(&home.join(".nvm/versions/node").join(v).join("bin"), "node");
    }
    let (name, found) = js_runtime(&dirs, Some(&home)).unwrap();
    assert_eq!(name, "node");
    assert!(found.to_string_lossy().contains("v22.3.0"));
    touch(&path, "bun");
    assert_eq!(js_runtime(&dirs, None).unwrap().0, "bun");
    touch(&path, "node");
    assert_eq!(
        js_runtime(&dirs, None).unwrap().1,
        path.join(format!("node{}", std::env::consts::EXE_SUFFIX))
    );
    touch(&path, "deno");
    assert_eq!(js_runtime(&dirs, Some(&home)), None);
}

/// #508: a helper's PATH keeps its folders in their order and leaves out those that can't be
/// opened (missing, a file); a plain PATH comes through unchanged.
#[test]
fn a_helpers_path_leaves_out_the_folders_it_cant_open() {
    let root = tempfile::tempdir().unwrap();
    let (a, b, gone, file) = (
        root.path().join("a"),
        root.path().join("b"),
        root.path().join("gone"),
        root.path().join("file"),
    );
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    std::fs::write(&file, b"").unwrap();
    let join = |dirs: &[&PathBuf]| std::env::join_paths(dirs).unwrap();
    // What the helper gets: those, then (on Linux and macOS) the package folders (#659).
    let given = |dirs: &[&PathBuf]| {
        #[allow(unused_mut)]
        let mut all: Vec<PathBuf> = dirs.iter().map(|d| d.to_path_buf()).collect();
        #[cfg(unix)]
        all.extend(
            crate::system::PACKAGE_DIRS
                .map(PathBuf::from)
                .into_iter()
                .filter(|d| d.is_dir()),
        );
        std::env::join_paths(all).unwrap()
    };

    let plain = join(&[&b, &a]);
    assert_eq!(child_path(&plain).unwrap(), given(&[&b, &a]));
    assert_eq!(
        child_path(&join(&[&gone, &b, &file, &a])).unwrap(),
        given(&[&b, &a])
    );

    let mut cmd = Command::new("x");
    cmd.env("PATH", join(&[&a, &gone]));
    with_usable_path(&mut cmd);
    let got: Vec<_> = cmd.get_envs().filter(|(k, _)| *k == "PATH").collect();
    let want = given(&[&a]);
    assert_eq!(
        got,
        [(std::ffi::OsStr::new("PATH"), Some(want.as_os_str()))]
    );
}

/// #659: DDM opened from Finder has no Homebrew on its PATH, yet finds yt-dlp there; the
/// helper gets the package folders after its own, once each, so yt-dlp finds Deno and
/// ffmpeg where Homebrew put them.
#[cfg(unix)]
#[test]
fn a_helper_gets_the_package_folders_after_its_path() {
    let root = tempfile::tempdir().unwrap();
    let own = root.path().join("own");
    std::fs::create_dir_all(&own).unwrap();
    let usr_bin = PathBuf::from("/usr/bin");

    let dirs = usable_dirs(&std::env::join_paths([&own]).unwrap());
    assert_eq!(dirs[0], own, "the PATH's own folders first");
    assert!(dirs.contains(&usr_bin), "{dirs:?}");
    for d in crate::system::PACKAGE_DIRS.map(PathBuf::from) {
        assert_eq!(dirs.contains(&d), d.is_dir(), "{d:?} in {dirs:?}");
    }

    // Already on the PATH: kept where it was, not added again.
    let dirs = usable_dirs(&std::env::join_paths([&usr_bin, &own]).unwrap());
    assert_eq!(dirs[..2], [usr_bin.clone(), own]);
    assert_eq!(dirs.iter().filter(|d| **d == usr_bin).count(), 1);
}

/// #508 as it happened: Windows refuses a junction to a process held to Redirection Guard
/// ("[WinError 448] ... untrusted mount point"). A stand-in for yt-dlp (PowerShell turning
/// the guard on for itself, then opening each PATH folder) fails on a PATH through a
/// junction made here, and passes once started as DDM starts helpers: given the junction's
/// real folder, in the same place.
#[cfg(windows)]
#[test]
fn a_helper_held_to_redirection_guard_walks_its_path() {
    let root = tempfile::tempdir().unwrap();
    let (real, junction) = (root.path().join("real"), root.path().join("bin"));
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(real.join("tool.txt"), b"").unwrap();
    let made = Command::new("cmd")
        .arg("/C")
        .arg("mklink")
        .arg("/J")
        .arg(&junction)
        .arg(&real)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");

    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
    let path = std::env::join_paths([&system, &junction]).unwrap();
    let usable = child_path(&path).unwrap();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&usable).collect();
    assert_eq!(dirs.len(), 2);
    let found = dirs.pop().unwrap();
    assert!(
        std::fs::canonicalize(&found).unwrap() == std::fs::canonicalize(&real).unwrap()
            && !found.to_string_lossy().starts_with(r"\\?\")
            && !found.ancestors().any(reparse_point),
        "{found:?}"
    );
    assert_eq!(dirs, std::slice::from_ref(&system));

    let script = root.path().join("standin.ps1");
    std::fs::write(
        &script,
        r#"
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices;
public static class Guard { [DllImport("kernel32.dll", SetLastError=true)]
public static extern bool SetProcessMitigationPolicy(int policy, ref uint flags, UIntPtr size); }'
[uint32]$enforce = 1
if (-not [Guard]::SetProcessMitigationPolicy(16, [ref]$enforce, [UIntPtr]::new([uint32]4))) {
  'no guard here'; exit 0
}
foreach ($d in $env:PATH.Split(';')) {
  if ($d) {
    try { [void][IO.Directory]::GetFiles($d, 'tool.txt') }
    catch { [Console]::Error.WriteLine('ERROR: WinError ' + ($_.Exception.InnerException.HResult -band 0xFFFF) + ' ' + $d); exit 1 }
  }
}
'walked'
"#,
    )
    .unwrap();
    let standin = || {
        let mut cmd = Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"));
        cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .env("PATH", &path);
        cmd
    };
    let raw = standin().output().unwrap();
    let said = String::from_utf8_lossy(&raw.stdout).trim().to_owned();
    if said == "no guard here" {
        eprintln!("this Windows has no Redirection Guard: the stand-in can't be held to it");
        return;
    }
    if raw.status.success() && said == "walked" {
        // A junction an administrator made is trusted (CI runs as one): nothing to refuse.
        eprintln!("this junction is trusted here (made as an administrator): nothing to refuse");
        return;
    }
    let refused = String::from_utf8_lossy(&raw.stderr);
    assert!(
        !raw.status.success() && refused.contains("WinError 448"),
        "the junction is refused as it was on #508: {said} {refused}"
    );
    let out = output(standin(), "stand-in", Duration::from_secs(60)).unwrap();
    assert_eq!(String::from_utf8_lossy(&out).trim(), "walked");
}

/// #352: the second look-up has no cookies of any kind, and everything else the first had.
#[test]
fn a_look_up_without_cookies_keeps_the_rest() {
    let ours: Vec<String> = [
        "-J",
        "--cookies",
        "/tmp/c.txt",
        "--referer",
        "https://p.test/",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(
        without_cookies(&ours),
        ["-J", "--referer", "https://p.test/", NO_COOKIES]
    );
    let firefox = BrowserCookies::new("firefox", "").unwrap();
    assert!(with_cookies(&ours, None));
    assert!(with_cookies(&["-J".to_owned()], Some(&firefox)));
    assert!(!with_cookies(&["-J".to_owned()], None));
    // Said once, however often it is asked; the chosen browser's aren't there then.
    let bare = without_cookies(&ours);
    assert_eq!(without_cookies(&bare), bare);
    assert!(!with_cookies(&bare, Some(&firefox)));
    // Told so, the chosen browser's cookies aren't read either.
    assert_eq!(yt(Some(&firefox), &["-J", NO_COOKIES]), ["-J", NO_COOKIES]);
}

/// What is worth a second try without the cookies.
#[test]
fn a_refusal_is_tried_without_the_cookies() {
    use Cookieless::*;
    for (error, why) in [
        (
            "[youtube] x: Requested format is not available.",
            Some(NoFormat),
        ),
        (
            "[youtube] x: Sign in to confirm you're not a bot.",
            Some(Refused),
        ),
        (
            "unable to download video data: HTTP Error 403: Forbidden",
            Some(Refused),
        ),
        ("the server answered 403 Forbidden", Some(Refused)),
        (
            "could not find chrome cookies database in \"C:\\x\"",
            Some(Unreadable),
        ),
        // Nothing had been sent: the same question again would get the same answer.
        (
            "[youtube] x: Sign in to confirm you're not a bot. (failed to decrypt cookie)",
            None,
        ),
        (
            "[youtube] x: Private video. Sign in if you've been granted access",
            None,
        ),
        ("HTTP Error 404: Not Found", None),
    ] {
        assert_eq!(Cookieless::of(error), why, "{error}");
    }
}

/// #229: why the browser's cookies didn't help stays on the failure's message.
#[test]
fn the_cookie_trouble_is_kept_on_the_failure() {
    let tail: VecDeque<String> = [
        "[youtube] Extracting URL: https://www.youtube.com/watch?v=x",
        "Extracted 3 cookies from chrome (41 could not be decrypted)",
        "ERROR: [youtube] x: Sign in to confirm you're not a bot.",
    ]
    .map(String::from)
    .into();
    let warnings = vec!["unknown cookie version: \"b'v20'\"".to_owned()];
    assert_eq!(
        with_cookie_trouble(
            "[youtube] x: Sign in to confirm you're not a bot.".into(),
            &warnings,
            &tail
        ),
        "[youtube] x: Sign in to confirm you're not a bot. (unknown cookie version: \"b'v20'\")"
    );
    let copy: VecDeque<String> = [
        "ERROR: Could not copy Chrome cookie database. See  https://github.com/yt-dlp/yt-dlp/issues/7271  for more info",
        "ERROR: failed to load cookies",
    ]
    .map(String::from)
    .into();
    assert!(
        with_cookie_trouble("failed to load cookies".into(), &[], &copy)
            .contains("Could not copy Chrome cookie database")
    );
    // Nothing about cookies: the message as it was.
    assert_eq!(
        with_cookie_trouble(
            "Video unavailable".into(),
            &["a warning".into()],
            &VecDeque::new()
        ),
        "Video unavailable"
    );
}

#[test]
fn hostile_text_never_reaches_the_argument_list() {
    let exe = Path::new("yt-dlp");
    assert!(ytdlp(exe, &[], &[], "https://x/\n--exec calc").is_err());
    assert!(ytdlp(exe, &["--format\0best".into()], &[], "https://x/").is_err());
}

#[test]
fn fixed_arguments_come_last_and_the_url_after_the_separator() {
    let cmd = ytdlp(
        Path::new("yt-dlp"),
        &["--user".into()],
        &["-J".into()],
        "-https://x/",
    )
    .unwrap();
    let mut args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    // This computer's Node.js or Bun, if it has one (#360); tested on its own below.
    // And its system's proxy, when it has one.
    for own in ["--js-runtimes", "--proxy"] {
        if let Some(i) = args.iter().position(|a| a == own) {
            args.drain(i..=i + 1);
        }
    }
    // The system's certificates, where they can be given (roots.rs).
    if let Some(i) = args.iter().position(|a| a == "--compat-options") {
        assert_eq!(args[i + 1], "no-certifi");
        args.drain(i..=i + 1);
    }
    assert_eq!(
        args,
        [
            "--user",
            "-J",
            "--ignore-config",
            "--no-exec",
            "--no-update",
            "--encoding",
            "utf-8",
            "--",
            "-https://x/"
        ]
    );
}

#[cfg(windows)]
#[test]
fn output_and_failures_of_a_real_process() {
    let mut ok = Command::new("cmd");
    ok.args(["/C", "echo hello"]);
    let out = output(ok, "cmd", Duration::from_secs(10)).unwrap();
    assert_eq!(String::from_utf8_lossy(&out).trim(), "hello");
    let mut bad = Command::new("cmd");
    bad.args(["/C", "echo ERROR: no such video 1>&2 & exit 1"]);
    let err = output(bad, "cmd", Duration::from_secs(10)).unwrap_err();
    assert!(err.to_string().contains("no such video"), "{err}");
    let mut slow = Command::new("cmd");
    slow.args(["/C", "ping -n 30 127.0.0.1 >nul"]);
    let err = output(slow, "cmd", Duration::from_millis(500)).unwrap_err();
    assert!(matches!(err, ProcError::Timeout(_)), "{err}");
    // Stopped when no longer wanted: at once, well before its time is up.
    let stop = Arc::new(AtomicBool::new(false));
    let later = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            stop.store(true, std::sync::atomic::Ordering::SeqCst);
        })
    };
    let mut slow = Command::new("cmd");
    slow.args(["/C", "ping -n 30 127.0.0.1 >nul"]);
    let begun = Instant::now();
    let err = output_until(slow, "cmd", Duration::from_secs(30), Some(&stop)).unwrap_err();
    assert!(matches!(err, ProcError::Stopped(_)), "{err}");
    assert!(
        begun.elapsed() < Duration::from_secs(5),
        "{:?}",
        begun.elapsed()
    );
    later.join().unwrap();
    // Already stopped: never started.
    let mut never = Command::new("cmd");
    never.args(["/C", "echo hello"]);
    let err = output_until(never, "cmd", Duration::from_secs(10), Some(&stop)).unwrap_err();
    assert!(matches!(err, ProcError::Stopped(_)), "{err}");
}

/// What a helper is told on its standard input (a YouTube page's tokens: never on its command
/// line) reaches it whole, and its input ends there.
#[cfg(windows)]
#[test]
fn a_helper_reads_what_it_is_given() {
    // findstr "^" prints every line it reads (started itself: cmd would take ^ as its escape).
    let mut cmd = Command::new("findstr");
    cmd.arg("^");
    let given = "--extractor-args\n\"youtube:po_token=web.gvs+abc\"\n".to_owned();
    let out = output_with(cmd, "findstr", Duration::from_secs(10), None, Some(given)).unwrap();
    let out = String::from_utf8_lossy(&out).replace("\r\n", "\n");
    assert_eq!(out, "--extractor-args\n\"youtube:po_token=web.gvs+abc\"\n");
}

/// #61: killing a helper ends what it started too (yt-dlp.exe is a launcher whose child
/// downloads). Here a script starts a child that writes a line every second: once killed,
/// the file stops growing.
#[cfg(windows)]
#[test]
fn killing_a_helper_ends_its_children() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("marker.txt");
    let child = dir.path().join("child.cmd");
    let parent = dir.path().join("parent.cmd");
    std::fs::write(
        &child,
        format!(
            "@for /l %%i in (1,1,60) do @(echo x>>\"{}\" & ping -n 2 127.0.0.1 >nul)\r\n",
            marker.display()
        ),
    )
    .unwrap();
    std::fs::write(
        &parent,
        format!(
            "@start \"\" /b cmd /c \"{}\"\r\n@ping -n 60 127.0.0.1 >nul\r\n",
            child.display()
        ),
    )
    .unwrap();
    let mut cmd = Command::new("cmd");
    cmd.arg("/C").arg(&parent);
    let mut s = spawn(cmd, "cmd").unwrap();
    let size = || std::fs::metadata(&marker).map_or(0, |m| m.len());
    // Two programs start for its first line: longer on a machine busy with other tests.
    let begun = Instant::now();
    while size() == 0 && begun.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(size() > 0, "the child runs");
    s.kill();
    std::thread::sleep(Duration::from_millis(1500));
    let after_kill = size();
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(size(), after_kill, "the child ended with the helper");
}
