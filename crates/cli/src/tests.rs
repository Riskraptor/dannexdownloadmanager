use super::*;

/// #668: only the commands that download a link wait for the default browser's User-Agent.
#[test]
fn only_downloads_wait_for_the_default_browser() {
    let args = |a: &[&str]| a.iter().map(OsString::from).collect::<Vec<_>>();
    assert!(downloads(&args(&[
        "get",
        "https://example.test/a.zip",
        "-o",
        "."
    ])));
    assert!(downloads(&args(&[
        "--json",
        "get",
        "https://example.test/a.zip"
    ])));
    assert!(downloads(&args(&["resume", "a.zip.ddm.json"])));
    assert!(!downloads(&args(&["api", "on"])));
    assert!(!downloads(&args(&["status"])));
    assert!(!downloads(&args(&["--help"])));
    assert!(!downloads(&args(&[])));
    // A gallery's files go as gallery-dl asks (DDM's User-Agent, #769): no wait.
    assert!(!downloads(&args(&[
        "gallery-get",
        "https://commons.example/c"
    ])));
}

/// #769: `gallery-get` takes how many files DDM's engine downloads at once (`-c`, as `get`'s
/// connections: 8 unless said, 1 to 128).
#[test]
fn a_gallery_takes_its_connections() {
    let parse = |a: &[&str]| {
        Cli::try_parse_from(std::iter::once(NAME).chain(a.iter().copied())).map(|c| c.cmd)
    };
    let Ok(Cmd::GalleryGet(GalleryGet {
        connections, limit, ..
    })) = parse(&[
        "gallery-get",
        "https://commons.example/c",
        "-c",
        "4",
        "--limit",
        "30",
    ])
    else {
        panic!("gallery-get -c 4 --limit 30");
    };
    assert_eq!((connections, limit), (4, Some(30)));
    let Ok(Cmd::GalleryGet(GalleryGet { connections, .. })) =
        parse(&["gallery-get", "https://commons.example/c"])
    else {
        panic!("gallery-get");
    };
    assert_eq!(connections, Options::default().max_connections);
    assert!(parse(&["gallery-get", "https://commons.example/c", "-c", "0"]).is_err());
}

/// A service that takes `hoster.test` only, or (`broken`) can't say which hosts it takes.
#[derive(Debug)]
struct Service;

impl mdm_engine::Unlocker for Service {
    fn name(&self) -> &str {
        "Fake-Debrid"
    }

    fn unlock<'a>(
        &'a self,
        _: &'a url::Url,
        _: &'a (dyn Fn(String, Option<f32>) + Send + Sync),
        _: &'a tokio_util::sync::CancellationToken,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<Option<mdm_engine::Unlocked>, mdm_engine::ServiceFault>,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async { Ok(None) })
    }
}

struct Fake {
    broken: bool,
    /// Options' network adapter, proxy and DNS.
    way: Way,
}

fn fake(broken: bool) -> Fake {
    Fake {
        broken,
        way: Way::default(),
    }
}

impl FromApp for Fake {
    fn unlocker<'a>(&'a self, url: &'a url::Url, _: &'a Options) -> Unlocking<'a> {
        Box::pin(async move {
            if self.broken {
                return Err("Fake-Debrid didn't say".into());
            }
            Ok((url.host_str() == Some("hoster.test"))
                .then(|| std::sync::Arc::new(Service) as std::sync::Arc<dyn mdm_engine::Unlocker>))
        })
    }

    /// The app's Options: a proxy, a DNS and a User-Agent of the user's (none when broken: no
    /// settings to read).
    fn options<'a>(&'a self, url: &'a url::Url) -> Pending<'a, Option<Options>> {
        Box::pin(async move {
            (!self.broken).then(|| Options {
                max_connections: 3,
                proxy: Proxy::Manual {
                    url: format!("http://proxy.test:3128/{}", url.host_str().unwrap_or("")),
                    login: None,
                    http: true,
                    https: true,
                },
                dns: mdm_engine::dns::Preset::by_id("quad9").unwrap().choice(
                    mdm_engine::dns::Mode::Https,
                    "",
                    false,
                    "Quad9".into(),
                ),
                user_agent: "MyAgent/1.0".into(),
                automatic_agent: false,
                agent_fallback: None,
                ..Options::default()
            })
        })
    }

    fn way(&self) -> Pending<'_, Way> {
        Box::pin(async { self.way.clone() })
    }

    /// Torrent settings with the DHT off and a port set (broken: they can't be met).
    fn torrents(&self, state: PathBuf) -> Option<Result<mdm_torrent::Config, String>> {
        Some(if self.broken {
            Err("no SOCKS5 proxy".into())
        } else {
            Ok(mdm_torrent::Config {
                dht: false,
                port: Some(51413),
                ..mdm_torrent::Config::new(state)
            })
        })
    }

    fn networks(&self, names: &[String]) -> Result<Option<mdm_engine::networks::Choice>, String> {
        if self.broken {
            return Err("this computer has one internet connection now".into());
        }
        let board = mdm_engine::networks::Board::new();
        Ok(Some(mdm_engine::networks::Choice::new(
            board,
            Some(names.to_vec()),
        )))
    }
}

/// The torrent commands keep to the app's Torrent settings, but for the port, which the app may
/// be listening on; settings that can't be met start nothing.
#[test]
fn torrents_keep_to_the_apps_settings() {
    let config = |app| torrent::config(&mdm_engine::Route::Any, app, "state".into());
    let (off, on) = (fake(false), fake(true));
    let cfg = config(Some(&off as &dyn FromApp)).unwrap();
    assert!(!cfg.dht, "the DHT off stays off");
    assert_eq!(cfg.port, None);
    assert!(config(Some(&on as &dyn FromApp)).is_err());
    assert!(
        config(None).unwrap().dht,
        "without the app: the engine's own"
    );
}

/// `get` and `resume` start from the app's Options (its proxy, DNS and User-Agent), the command
/// line's connections over them; without the app (the plain library) or its settings, the
/// engine's defaults through the system's proxy, as Options start with, and DDM's former
/// User-Agent to fall back on.
#[tokio::test]
async fn downloads_take_the_apps_proxy_dns_and_user_agent() {
    let url: url::Url = "http://files.test/a.zip".parse().unwrap();
    let app = fake(false);
    let o = app_options(Some(&app), &url, 5).await;
    assert_eq!(o.max_connections, 5, "-c over Options' connections");
    assert!(
        matches!(&o.proxy, Proxy::Manual { url, .. } if url == "http://proxy.test:3128/files.test"),
        "{:?}",
        o.proxy
    );
    assert_eq!(o.dns.label, "Quad9");
    assert_eq!(o.user_agent, "MyAgent/1.0");
    assert!(!o.automatic_agent);
    for o in [
        app_options(None, &url, 5).await,
        app_options(Some(&fake(true)), &url, 5).await,
    ] {
        assert_eq!(o.max_connections, 5);
        assert!(matches!(o.proxy, Proxy::System));
        assert_eq!(o.dns, mdm_engine::DnsChoice::default());
        assert!(o.automatic_agent);
        assert_eq!(
            o.agent_fallback.as_deref(),
            Some(mdm_engine::agent::IE11_USER_AGENT)
        );
    }
}

/// `--dns` and `--adapter` are the command line's own; without them, the app's.
#[test]
fn dns_and_adapter_are_the_apps_unless_given() {
    let parse = |a: &[&str]| {
        Cli::try_parse_from(std::iter::once(NAME).chain(a.iter().copied())).map(|c| c.cmd)
    };
    let Ok(Cmd::Get(Get { dns, adapter, .. })) = parse(&["get", "http://files.test/a.zip"]) else {
        panic!("get");
    };
    assert!(dns.is_none() && adapter.is_none());
    let Ok(Cmd::Get(Get { dns, .. })) = parse(&["get", "http://files.test/a", "--dns", "system"])
    else {
        panic!("get --dns system");
    };
    assert_eq!(dns, Some(mdm_engine::DnsChoice::default()));
}

/// `--proxy` is this command's way over Options' own, for every command that asks servers
/// itself; its login's password comes from a variable, which other programs can't read.
#[tokio::test]
async fn a_proxy_for_one_command() {
    let parse = |a: &[&str]| Cli::try_parse_from(std::iter::once(NAME).chain(a.iter().copied()));
    let get = ["get", "http://files.test/a.zip"];
    assert!(parse(&get).ok().unwrap().proxy.is_none());
    for (typed, proxy) in [("none", Proxy::None), ("System", Proxy::System)] {
        let cli = parse(&["--proxy", typed, get[0], get[1]]).ok().unwrap();
        assert_eq!(cli.proxy, Some(proxy));
    }
    assert!(parse(&[get[0], get[1], "--proxy", "gopher://proxy.test"]).is_err());
    assert!(parse(&[get[0], get[1], "--proxy", ""]).is_err());

    let manual = |typed: &str, password: Option<&str>| match way::proxy_from(
        typed,
        password.map(str::to_owned),
    )
    .unwrap()
    {
        Proxy::Manual { url, login, .. } => (url, login),
        other => panic!("{other:?}"),
    };
    let login = |name: &str, password: &str| Some((name.to_owned(), password.to_owned()));
    assert_eq!(
        manual("proxy.test:3128", Some("secret")),
        ("http://proxy.test:3128".to_owned(), None),
        "no login, no password"
    );
    assert_eq!(
        manual("socks5://ann@proxy.test:1080", Some("secret")).1,
        login("ann", "secret")
    );
    assert_eq!(
        manual("socks5://ann:own@proxy.test:1080", Some("secret")).1,
        login("ann", "own")
    );

    // Over the app's Options, and without them.
    let url: url::Url = "http://files.test/a.zip".parse().unwrap();
    let app = fake(false);
    for app in [Some(&app as &dyn FromApp), None] {
        let through = Through {
            app,
            proxy: Proxy::None,
        };
        let o = app_options(Some(&through), &url, 5).await;
        assert_eq!((o.proxy, o.max_connections), (Proxy::None, 5));
        let kept = if app.is_some() { "Quad9" } else { "" };
        assert_eq!(o.dns.label, kept, "the rest stays as Options say");
        assert_eq!(through.way().await.proxy, Proxy::None);
    }
    let own = Way {
        proxy: Proxy::None,
        ..Way::default()
    };
    assert_eq!(own.options(opts(3)).proxy, Proxy::None);
    assert_eq!(Way::default().options(opts(3)).proxy, Proxy::System);

    // Torrents and eD2k files keep to Options.
    let takes = |a: &[&str]| parse(a).ok().unwrap().cmd.takes_a_proxy();
    let ed2k = "ed2k://|file|a.iso|10|0123456789ABCDEF0123456789ABCDEF|/";
    assert!(takes(&get) && takes(&["video-info", "http://v.test/1"]));
    assert!(takes(&["install-video-helper"]));
    assert!(!takes(&["get", ed2k]) && !takes(&["torrent-info", "a.torrent"]));
    assert!(!takes(&["status"]));
}

/// A list's videos are counted from 1: 0 is told, not guessed at.
#[test]
fn a_lists_videos_are_counted_from_one() {
    let list = "https://video.example/list";
    let parse = |a: &[&str]| {
        let all = [NAME, "playlist-info", list];
        Cli::try_parse_from(all.iter().chain(a).copied())
    };
    for zero in ["--from", "--count"] {
        let e = parse(&[zero, "0"]).err().unwrap().to_string();
        assert!(e.contains("counted from 1"), "{e}");
    }
    assert!(parse(&["--from", "1", "--count", "2"]).is_ok());
}

/// `--networks` takes names separated by commas, or none (those ticked in Options); one adapter
/// and several networks can't both be asked for.
#[test]
fn several_networks_by_name() {
    let parse = |a: &[&str]| {
        let all = [NAME, "get", "http://files.test/a.zip"];
        match Cli::try_parse_from(all.iter().chain(a).copied()).map(|c| c.cmd) {
            Ok(Cmd::Get(get)) => Some(get.networks),
            _ => None,
        }
    };
    assert_eq!(parse(&[]), Some(None), "as Options say");
    let names = |n: &[&str]| Some(Some(n.iter().map(|s| s.to_string()).collect::<Vec<_>>()));
    assert_eq!(
        parse(&["--networks", "Wi-Fi,Ethernet 2"]),
        names(&["Wi-Fi", "Ethernet 2"])
    );
    assert!(parse(&["--networks"]).flatten().is_some());
    assert_eq!(parse(&["--networks", "Wi-Fi", "--adapter", "wg0"]), None);
}

#[tokio::test]
async fn downloads_go_through_the_apps_accounts_unless_direct() {
    let host: url::Url = "http://hoster.test/file/1".parse().unwrap();
    let other: url::Url = "http://example.test/a.zip".parse().unwrap();
    let fake = fake(false);
    let via = |u, direct, a: Option<&'static Fake>| {
        let u: &url::Url = u;
        let u = u.clone();
        async move {
            through_account(a.map(|a| a as &dyn FromApp), &u, direct, opts(1), true)
                .await
                .unwrap()
                .unlocker
                .map(|u| u.name().to_owned())
        }
    };
    let fake: &'static Fake = Box::leak(Box::new(fake));
    assert_eq!(
        via(&host, false, Some(fake)).await.as_deref(),
        Some("Fake-Debrid")
    );
    // --direct, another host, no accounts (the plain library), a service that can't say.
    assert_eq!(via(&host, true, Some(fake)).await, None);
    assert_eq!(via(&other, false, Some(fake)).await, None);
    assert_eq!(via(&host, false, None).await, None);
    let broken: &'static Fake = Box::leak(Box::new(self::fake(true)));
    assert_eq!(via(&host, false, Some(broken)).await, None);
}

fn args(a: &[&str]) -> Vec<OsString> {
    a.iter().map(OsString::from).collect()
}

#[test]
fn the_launcher_flag_starts_the_command_line() {
    let l = launched(args(&["mdm", "--cli", "get", "x"])).unwrap();
    assert_eq!((l.launcher, l.args), (None, args(&["get", "x"])));
    let l = launched(args(&["mdm", "--cli=42", "status"])).unwrap();
    assert_eq!((l.launcher, l.args), (Some(42), args(&["status"])));
    // What every program answers in a terminal.
    for asked in ["--version", "--help"] {
        let l = launched(args(&["mdm", asked])).unwrap();
        assert_eq!((l.launcher, l.args), (None, args(&[asked])));
    }
    // The app's own command line, and look-alikes, start the app.
    assert!(launched(args(&["mdm"])).is_none());
    assert!(launched(args(&["mdm", "/d", "--cli"])).is_none());
    assert!(launched(args(&["mdm", "--cli=x"])).is_none());
    assert!(launched(args(&["mdm", "--client"])).is_none());
    // A link named as the launcher (Linux and macOS).
    let named = launched(args(&["/usr/bin/dannexdownloadmanager-cli", "status"]));
    assert_eq!(named.is_some(), cfg!(unix));
}

/// Every command that reaches the network keeps to the adapter chosen in the app's Options:
/// while it isn't connected, each stops before anything is sent, and says why.
#[tokio::test]
async fn no_command_goes_around_the_apps_network_adapter() {
    let app = Fake {
        way: Way {
            route: mdm_engine::Route::Down {
                label: "Lab adapter".into(),
            },
            ..Way::default()
        },
        ..fake(false)
    };
    let ed2k = "ed2k://|file|a.iso|10|0123456789ABCDEF0123456789ABCDEF|/";
    let magnet = "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10";
    let page = "http://127.0.0.1:9/page";
    for a in [
        &["get", ed2k][..],
        &["torrent-info", magnet],
        &["torrent-get", magnet],
        &["video-info", page],
        &["video-get", page],
        &["playlist-info", page],
        &["playlist-get", page],
        &["post-info", page],
        &["post-get", page],
        &["gallery-get", page],
        &["install-video-helper"],
        &["install-join-helper"],
        &["install-gallery-helper"],
    ] {
        let cli = Cli::try_parse_from(std::iter::once(NAME).chain(a.iter().copied())).unwrap();
        let e = run(cli.cmd, true, Some(&app)).await.unwrap_err();
        assert!(
            e.to_string()
                .contains("the network adapter Lab adapter is not connected"),
            "{a:?}: {e:#}"
        );
    }
    // A torrent is made from files here: nothing to send.
    let made = Cli::try_parse_from([NAME, "torrent-create", "no-such-file", "-o", "x.torrent"]);
    let e = run(made.unwrap().cmd, true, Some(&app)).await.unwrap_err();
    assert!(!e.to_string().contains("not connected"), "{e:#}");
}
