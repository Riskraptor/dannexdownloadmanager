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
}

impl Accounts for Fake {
    fn unlocker<'a>(&'a self, url: &'a url::Url, _: &'a Options) -> Unlocking<'a> {
        Box::pin(async move {
            if self.broken {
                return Err("Fake-Debrid didn't say".into());
            }
            Ok((url.host_str() == Some("hoster.test"))
                .then(|| std::sync::Arc::new(Service) as std::sync::Arc<dyn mdm_engine::Unlocker>))
        })
    }
}

#[tokio::test]
async fn downloads_go_through_the_apps_accounts_unless_direct() {
    let host: url::Url = "http://hoster.test/file/1".parse().unwrap();
    let other: url::Url = "http://example.test/a.zip".parse().unwrap();
    let fake = Fake { broken: false };
    let via = |u, direct, a: Option<&'static Fake>| {
        let u: &url::Url = u;
        let u = u.clone();
        async move {
            through_account(a.map(|a| a as &dyn Accounts), &u, direct, opts(1), true)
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
    let broken: &'static Fake = Box::leak(Box::new(Fake { broken: true }));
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
    // The app's own command line, and look-alikes, start the app.
    assert!(launched(args(&["mdm"])).is_none());
    assert!(launched(args(&["mdm", "/d", "--cli"])).is_none());
    assert!(launched(args(&["mdm", "--cli=x"])).is_none());
    assert!(launched(args(&["mdm", "--client"])).is_none());
    // A link named as the launcher (Linux and macOS).
    let named = launched(args(&["/usr/bin/dannexdownloadmanager-cli", "status"]));
    assert_eq!(named.is_some(), cfg!(unix));
}
