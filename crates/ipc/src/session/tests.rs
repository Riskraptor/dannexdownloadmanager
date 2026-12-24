//! The open line's tests (session.rs): both ends over a real loopback connection.

use super::*;
use std::net::{Ipv4Addr, TcpListener};

/// The app's channel on a port of its own, with its own hub; each question is answered with
/// its `video_poll` token after `delay_ms` of the token's digits (so answers come back out of
/// order), each command counted.
fn app(token: &str) -> (u16, Arc<Hub>, Arc<Mutex<Vec<Command>>>) {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    let (tx, rx) = std::sync::mpsc::channel::<Incoming>();
    let hub = Arc::new(Hub::default());
    let (token, mine) = (token.to_owned(), hub.clone());
    std::thread::spawn(move || crate::accept_loop(l, token, tx, || {}, None, mine));
    let commands = Arc::new(Mutex::new(Vec::new()));
    let seen = commands.clone();
    std::thread::spawn(move || {
        for incoming in rx {
            match incoming.reply {
                Some(reply) => {
                    let t = incoming.cmd.video_poll.clone().unwrap_or_default();
                    std::thread::spawn(move || {
                        let ms = t.trim_start_matches('t').parse::<u64>().unwrap_or(0);
                        std::thread::sleep(Duration::from_millis(ms));
                        let _ = reply.send(format!("{{\"state\":\"ready\",\"token\":\"{t}\"}}"));
                    });
                }
                None => lock(&seen).push(incoming.cmd),
            }
        }
    });
    (port, hub, commands)
}

/// A line opened to the app at `port` (as `open` does, with the token given here).
fn line_to(
    port: u16,
    token: &str,
    browser: &str,
) -> (Result<Opened, SendError>, std::sync::mpsc::Receiver<Event>) {
    let mut conn = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let request = json!({
        "token": token,
        "startup": true,
        "session": { "v": VERSION, "browser": browser, "copy": "store" },
    });
    conn.write_all(format!("{request}\n").as_bytes()).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let got = opened(conn, Vec::new(), move |e| {
        let _ = tx.send(e);
    });
    (got, rx)
}

fn client(got: Result<Opened, SendError>) -> Arc<Client> {
    match got {
        Ok(Opened::Line(c)) => c,
        Ok(Opened::OneShot(_)) => panic!("an older app's answer"),
        Err(e) => panic!("{e}"),
    }
}

/// Waits for the hub to count `n` lines (a line is counted once its opening is answered).
fn lines_become(hub: &Hub, n: usize) {
    let start = Instant::now();
    while hub.lines() != n {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{} lines",
            hub.lines()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// One line carries many requests at once, each answered by its own id whatever order the
/// app answers in; a command is answered `ok` as a connection of its own would be.
#[test]
fn many_requests_at_once_each_get_their_own_answer() {
    let (port, hub, commands) = app("secret");
    let (got, _events) = line_to(port, "secret", "Google Chrome");
    let line = client(got);
    assert_eq!(line.version, env!("CARGO_PKG_VERSION"));
    lines_become(&hub, 1);
    let asks: Vec<_> = (0..12u64)
        .map(|i| {
            let line = line.clone();
            // Later ones answer sooner: the answers come back out of order.
            let token = format!("t{}", (12 - i) * 15);
            std::thread::spawn(move || {
                let cmd = Command {
                    video_poll: Some(token.clone()),
                    ..Default::default()
                };
                (token, line.request_checked(&cmd).unwrap())
            })
        })
        .collect();
    let sent = Command {
        url: Some("https://x.test/a.zip".into()),
        ..Default::default()
    };
    line.send(&sent).unwrap();
    for ask in asks {
        let (token, answer) = ask.join().unwrap();
        assert_eq!(
            answer,
            format!("{{\"state\":\"ready\",\"token\":\"{token}\"}}")
        );
    }
    let start = Instant::now();
    while lock(&commands).is_empty() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        lock(&commands)[0].url.as_deref(),
        Some("https://x.test/a.zip")
    );
}

/// The app's pushes reach every line; a line opened later hears the last rules first; the
/// browser a download came from is asked for its cookies first, and its answer comes back.
#[test]
fn pushes_and_the_apps_asks() {
    let (port, hub, _) = app("secret");
    let (chrome, chrome_events) = line_to(port, "secret", "Google Chrome");
    let chrome = client(chrome);
    lines_become(&hub, 1);
    hub.push_rules(json!({ "auto_types": "ZIP" }));
    hub.push_lookup();
    let next =
        |rx: &std::sync::mpsc::Receiver<Event>| rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        next(&chrome_events),
        Event::Push(json!({ "push": "rules", "rules": { "auto_types": "ZIP" } }))
    );
    assert_eq!(
        next(&chrome_events),
        Event::Push(json!({ "push": "lookup" }))
    );
    assert_eq!(hub.push_tabs(&Tabs::Gather), 1);
    assert_eq!(
        next(&chrome_events),
        Event::Push(json!({ "push": "tabs", "tabs": { "do": "gather" } }))
    );
    hub.push_tabs(&Tabs::Close {
        batch: "b1".into(),
        tabs: vec![7, 9],
    });
    assert_eq!(
        next(&chrome_events),
        Event::Push(
            json!({ "push": "tabs", "tabs": { "do": "close", "batch": "b1", "tabs": [7, 9] } })
        )
    );
    let (firefox, firefox_events) = line_to(port, "secret", "Mozilla Firefox");
    let firefox = client(firefox);
    lines_become(&hub, 2);
    assert_eq!(
        next(&firefox_events),
        Event::Push(json!({ "push": "rules", "rules": { "auto_types": "ZIP" } }))
    );
    // Firefox's download: Firefox is asked, and answers.
    let answering = std::thread::spawn(move || {
        let Event::Ask(n, ask) = next(&firefox_events) else {
            panic!("no ask")
        };
        assert_eq!(ask["cookies"]["url"], "https://x.test/a.zip");
        assert_eq!(ask["cookies"]["private"], false);
        let mut fields = Map::new();
        fields.insert("cookies".into(), json!("sid=fresh"));
        fields.insert(
            "cookie_jar".into(),
            json!([{ "name": "sid", "value": "fresh", "domain": "x.test", "path": "/" }]),
        );
        assert!(firefox.answer(n, fields));
        firefox
    });
    let got = hub
        .browser_cookies(
            "https://x.test/a.zip",
            false,
            Some("Mozilla Firefox"),
            Duration::from_secs(5),
        )
        .unwrap();
    assert_eq!(got.header, "sid=fresh");
    assert_eq!(got.jar[0].name, "sid");
    let firefox = answering.join().unwrap();
    // A browser that can't read the site says so: the next one is asked, within the time left.
    let refusing = std::thread::spawn(move || {
        let Event::Ask(n, _) = next(&chrome_events) else {
            panic!("no ask")
        };
        let mut fields = Map::new();
        fields.insert("error".into(), json!("site-access"));
        chrome.answer(n, fields);
        chrome
    });
    let got = hub.browser_cookies(
        "https://y.test/b.zip",
        true,
        Some("Google Chrome"),
        Duration::from_millis(300),
    );
    assert_eq!(got, None, "Chrome refused, Firefox never answered");
    let _chrome = refusing.join().unwrap();
    drop(firefox);
}

/// The app quits: every line hears `bye` and closes, and a request on it is refused as one the
/// app never had.
#[test]
fn bye_closes_every_line() {
    let (port, hub, _) = app("secret");
    let (got, events) = line_to(port, "secret", "Google Chrome");
    let line = client(got);
    lines_become(&hub, 1);
    hub.push_bye();
    let next = || events.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(next(), Event::Push(json!({ "push": "bye" })));
    assert_eq!(next(), Event::Closed);
    assert!(!line.alive());
    assert!(matches!(
        line.request(&Command::default(), Duration::from_secs(1)),
        Err(SendError::NotRunning(_))
    ));
    assert_eq!(hub.lines(), 0);
}

/// A wrong token opens no line; an app from before open lines answers `ok` to what it takes for
/// its startup entry's command: the host asks one connection per command then.
#[test]
fn a_wrong_token_or_an_older_app() {
    let (port, hub, _) = app("secret");
    let (got, _) = line_to(port, "guess", "Google Chrome");
    assert!(matches!(got, Err(SendError::Refused(e)) if e == "denied"));
    assert_eq!(hub.lines(), 0);
    // An older app: one answer line, `ok`, then the connection closes.
    let old = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let old_port = old.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut s, _) = old.accept().unwrap();
        let mut request = String::new();
        BufReader::new(s.try_clone().unwrap())
            .read_line(&mut request)
            .unwrap();
        let cmd: Command = serde_json::from_str(&request).unwrap();
        assert!(cmd.startup, "an older app takes it for its startup entry's");
        s.write_all(b"ok\n").unwrap();
    });
    let (got, _) = line_to(old_port, "secret", "Google Chrome");
    assert!(matches!(got, Ok(Opened::OneShot(_))));
}

/// A line's request is never a line of its own; one past the line's limit is answered `busy`
/// at once, the others as they come.
#[test]
fn a_line_opens_no_other_and_is_kept_to_its_limit() {
    let (port, hub, _) = app("secret");
    let (got, _events) = line_to(port, "secret", "Google Chrome");
    let line = client(got);
    lines_become(&hub, 1);
    let nested = Command {
        session: Some(Open::default()),
        ..Default::default()
    };
    assert_eq!(
        line.request(&nested, Duration::from_secs(5)).unwrap(),
        "denied"
    );
    let slow: Vec<_> = (0..MAX_REQUESTS + 4)
        .map(|_| {
            let line = line.clone();
            std::thread::spawn(move || {
                let cmd = Command {
                    video_poll: Some("t1500".into()),
                    ..Default::default()
                };
                line.request_checked(&cmd).unwrap()
            })
        })
        .collect();
    let answers: Vec<String> = slow.into_iter().map(|t| t.join().unwrap()).collect();
    let busy = answers.iter().filter(|a| *a == "busy").count();
    assert!((1..=4).contains(&busy), "{answers:?}");
    assert_eq!(
        answers.len() - busy,
        answers.iter().filter(|a| a.contains("ready")).count()
    );
}

/// Who is connected now, as each line opened (a host before 2.5 says no version or program): a
/// browser that closes is no longer among them.
#[test]
fn the_browsers_connected_now() {
    let (port, hub, _) = app("t0k3n");
    assert!(hub.browsers().is_empty());
    let (a, _events) = line_to(port, "t0k3n", "Google Chrome");
    let a = client(a);
    let (b, _events) = line_to(port, "t0k3n", "Mozilla Firefox");
    let _b = client(b);
    lines_become(&hub, 2);
    let mut now = hub.browsers();
    now.sort_by(|x, y| x.browser.cmp(&y.browser));
    assert_eq!(
        (now[0].browser.as_str(), now[0].copy.as_str()),
        ("Google Chrome", "store")
    );
    assert_eq!((now[0].version.as_str(), now[0].program.as_str()), ("", ""));
    // Neither says a version that reads the open tabs: no window waits for their links.
    assert_eq!(hub.tab_readers(), 0);
    a.close();
    lines_become(&hub, 1);
    assert_eq!(hub.browsers()[0].browser, "Mozilla Firefox");
}

#[test]
fn only_extensions_that_read_tabs_are_asked_for_them() {
    // 2.4.5's extension and older take no notice of the push `tabs`.
    for old in ["", "  ", "0.6.5", "2.4.4", "1.9.9"] {
        assert!(!reads_tabs(old), "{old:?}");
    }
    for new in ["2.5.0", "2.5", "2.5.1", "2.10.0", "3.0.0"] {
        assert!(reads_tabs(new), "{new}");
    }
    // A build before its version is set: its own extension says the same number.
    assert!(reads_tabs(env!("CARGO_PKG_VERSION")));
}
