//! The command channel's tests (lib.rs).

use std::io::{BufRead, BufReader};

use super::*;

/// #565: the data folder is worked out once; later calls (every tick of the window) don't
/// look at the disk again.
#[test]
fn a_kept_value_is_worked_out_once() {
    let cell = std::sync::OnceLock::new();
    let calls = std::cell::Cell::new(0);
    let make = || {
        calls.set(calls.get() + 1);
        Some(PathBuf::from("data"))
    };
    assert_eq!(once(&cell, make), Some(PathBuf::from("data")));
    assert_eq!(once(&cell, make), Some(PathBuf::from("data")));
    assert_eq!(once(&cell, make), Some(PathBuf::from("data")));
    assert_eq!(calls.get(), 1);
    assert_eq!(data_dir(), data_dir());
}

#[test]
fn bare_magnets_and_torrent_files() {
    let c = parse_args(&["magnet:?xt=urn:btih:abc".into()]).unwrap();
    assert_eq!(c.url.as_deref(), Some("magnet:?xt=urn:btih:abc"));
    let c = parse_args(&[r"C:\dl\x.TORRENT".into()]).unwrap();
    assert_eq!(c.url.as_deref(), Some(r"C:\dl\x.TORRENT"));
    let c = parse_args(&[r"C:\dl\set.meta4".into()]).unwrap();
    assert_eq!(c.url.as_deref(), Some(r"C:\dl\set.meta4"));
    let c = parse_args(&["/home/me/set.Metalink".into()]).unwrap();
    assert_eq!(c.url.as_deref(), Some("/home/me/set.Metalink"));
    // An eD2k link (the system's ed2k: handler), and as IDM's `/d` takes any address.
    let ed2k = "ed2k://|file|debian.iso|734003200|0123456789ABCDEF0123456789ABCDEF|/";
    let c = parse_args(&[ed2k.into()]).unwrap();
    assert_eq!(c.url.as_deref(), Some(ed2k));
    let c = parse_args(&["/d".into(), ed2k.into(), "/n".into()]).unwrap();
    assert_eq!(c.url.as_deref(), Some(ed2k));
    assert!(c.silent);
    assert!(parse_args(&["stray".into()]).is_none());
    let c = parse_args(&["/show".into(), "Options:Connection".into()]).unwrap();
    assert_eq!(c.show.as_deref(), Some("options:connection"));
}

/// Videos and sounds opened from the system play in the Dannex Player: a bare file (Windows'
/// "Open with", a Linux file manager's %F), or `/play` with several; a Linux path's leading
/// slash never reads as a switch.
#[test]
fn files_to_play() {
    let c = parse_args(&[r"C:\Videos\Show S01E02.MKV".into()]).unwrap();
    assert_eq!(c.play, [r"C:\Videos\Show S01E02.MKV"]);
    assert!(c.url.is_none());
    let c = parse_args(&[
        "/play".into(),
        "/home/me/a.mp4".into(),
        "/home/me/b.flac".into(),
        "/s".into(),
    ])
    .unwrap();
    assert_eq!(c.play, ["/home/me/a.mp4", "/home/me/b.flac"]);
    assert!(c.start_queue, "the switch after the files is read");
    assert!(parse_args(&[r"C:\dl\notes.txt".into()]).is_none());
    // A torrent stays a download.
    let c = parse_args(&[r"C:\dl\x.torrent".into()]).unwrap();
    assert!(c.play.is_empty() && c.url.is_some());
}

#[test]
fn idm_command_line() {
    let a = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
    let c = parse_args(&a("/d http://x/a.zip /p C:\\dl /f b.zip /a /n")).unwrap();
    assert_eq!(c.url.as_deref(), Some("http://x/a.zip"));
    assert_eq!(c.dir.as_deref(), Some("C:\\dl"));
    assert_eq!(c.name.as_deref(), Some("b.zip"));
    assert!(c.later && c.silent && !c.start_queue);
    assert!(parse_args(&a("/s")).unwrap().start_queue);
    assert!(parse_args(&a("/exit")).unwrap().exit);
    // The startup entries' argument (#226), as written and as a Linux user might.
    assert!(parse_args(&[STARTUP.into()]).unwrap().startup);
    assert!(parse_args(&a("--startup")).unwrap().startup);
    assert!(!parse_args(&a("/s")).unwrap().startup);
    assert!(parse_args(&[]).is_none());
}

/// Send `data` to a fresh local socket and return what `read_request` makes of it.
fn request_from(data: Vec<u8>) -> Result<String, Option<TooLarge>> {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let addr = l.local_addr().unwrap();
    let client = std::thread::spawn(move || {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        let _ = s.write_all(&data);
        std::thread::sleep(Duration::from_millis(300));
    });
    let (conn, _) = l.accept().unwrap();
    let got = read_request(&conn);
    client.join().unwrap();
    got
}

#[test]
fn request_lines_are_bounded() {
    assert_eq!(
        request_from(b"{\"a\":1}\nrest".to_vec()).ok().as_deref(),
        Some("{\"a\":1}")
    );
    assert!(
        matches!(
            request_from(vec![b'x'; MAX_REQUEST + 10]),
            Err(Some(TooLarge))
        ),
        "oversized"
    );
}

/// A running accept loop on a fresh port: (port, received commands).
fn test_server(token: &str) -> (u16, std::sync::mpsc::Receiver<Incoming>) {
    gated_server(token, None)
}

/// [`test_server`] whose commands are asked of `gate` first.
fn gated_server(token: &str, gate: Option<Gate>) -> (u16, std::sync::mpsc::Receiver<Incoming>) {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    let (tx, rx) = std::sync::mpsc::channel();
    let token = token.to_owned();
    let hub = std::sync::Arc::new(session::Hub::default());
    std::thread::spawn(move || accept_loop(l, token, tx, || {}, gate, hub));
    (port, rx)
}

/// #376: a command the gate refuses is answered its code at once and never reaches the app;
/// the others go on as before, and questions are never asked of it.
#[test]
fn a_gate_answers_for_the_app() {
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = asked.clone();
    let gate: Gate = std::sync::Arc::new(move |cmd: &Command| {
        seen.lock().unwrap().push(cmd.url.clone());
        (cmd.browser_waits && cmd.url.as_deref() == Some("http://x/back.zip"))
            .then_some(HANDED_BACK)
    });
    let (port, rx) = gated_server("secret", Some(gate));
    let back = br#"{"token":"secret","url":"http://x/back.zip","browser_waits":true,"from_browser":"Mozilla Firefox"}"#;
    assert_eq!(
        exchange(port, &[&back[..], b"\n"].concat()),
        "handed-back\n"
    );
    assert!(
        rx.recv_timeout(Duration::from_millis(200)).is_err(),
        "the app never sees it"
    );
    // The same address from the right-click menu (no download of the browser's waits).
    let asked_for = b"{\"token\":\"secret\",\"url\":\"http://x/back.zip\"}\n";
    assert_eq!(exchange(port, asked_for), "ok\n");
    let got = rx.recv().unwrap().cmd;
    assert_eq!(
        (got.url.as_deref(), got.browser_waits),
        (Some("http://x/back.zip"), false)
    );
    // A question goes to the app whatever the gate would say.
    std::thread::spawn(move || {
        let inc = rx.recv().unwrap();
        inc.reply
            .unwrap()
            .send("{\"downloads\":[]}".into())
            .unwrap();
    });
    let question = b"{\"token\":\"secret\",\"query\":\"list\",\"url\":\"http://x/back.zip\",\"browser_waits\":true}\n";
    assert_eq!(exchange(port, question), "{\"downloads\":[]}\n");
    assert_eq!(asked.lock().unwrap().len(), 2, "asked of commands only");
    // A wrong token is denied before the gate is asked.
    let wrong = b"{\"token\":\"guess\",\"url\":\"http://x/back.zip\",\"browser_waits\":true}\n";
    assert_eq!(exchange(port, wrong), "denied\n");
    assert_eq!(asked.lock().unwrap().len(), 2);
}

/// The browser's fields come through a request line under their own names, and a line from
/// an older host (without them) reads as a download no browser waits for.
#[test]
fn the_browsers_name_and_its_waiting_download_are_read() {
    let line = r#"{"token":"t","url":"http://x/a.zip","from_browser":"Brave Browser","browser_waits":true}"#;
    let env: Envelope = serde_json::from_str(line).unwrap();
    assert_eq!(env.cmd.from_browser.as_deref(), Some("Brave Browser"));
    assert!(env.cmd.browser_waits);
    let old: Envelope = serde_json::from_str(r#"{"token":"t","url":"http://x/a.zip"}"#).unwrap();
    assert_eq!((old.cmd.from_browser, old.cmd.browser_waits), (None, false));
}

fn exchange(port: u16, data: &[u8]) -> String {
    let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(data).unwrap();
    let mut reply = String::new();
    let _ = BufReader::new(s).read_line(&mut reply);
    reply
}

#[test]
fn a_slow_client_does_not_hold_up_a_real_command() {
    let (port, rx) = test_server("secret");
    // Connects and says nothing (it would hold a one-at-a-time server for 3 s).
    let _slow = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    let started = std::time::Instant::now();
    let line = r#"{"token":"secret","url":"http://x/a.zip"}"#.to_owned() + "\n";
    assert_eq!(exchange(port, line.as_bytes()), "ok\n");
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(
        rx.recv().unwrap().cmd.url.as_deref(),
        Some("http://x/a.zip")
    );
}

/// Many links at once, from as many senders (a page's links each handed over by a browser
/// starting a helper for it): none is lost, and one sent again because its answer was lost isn't
/// taken twice.
#[test]
fn many_hand_overs_at_once_are_each_taken_once() {
    let (port, rx) = test_server("secret");
    const LINKS: usize = 60;
    let senders: Vec<_> = (0..LINKS)
        .map(|n| {
            std::thread::spawn(move || {
                let line = format!(
                    "{{\"token\":\"secret\",\"url\":\"http://x/{n}\",\"handover\":\"id-{n}\"}}\n"
                );
                // Every third one's first answer is lost on the way.
                let mut lost = n % 3 == 0;
                for _ in 0..400 {
                    let said = exchange(port, line.as_bytes());
                    if said == "ok\n" && !std::mem::take(&mut lost) {
                        return true;
                    }
                    assert!(matches!(said.as_str(), "ok\n" | "busy\n" | ""), "{said}");
                    std::thread::sleep(Duration::from_millis(10));
                }
                false
            })
        })
        .collect();
    assert!(senders.into_iter().all(|s| s.join().unwrap()));
    let mut got: Vec<String> = rx.try_iter().filter_map(|i| i.cmd.url).collect();
    got.sort();
    let mut want: Vec<String> = (0..LINKS).map(|n| format!("http://x/{n}")).collect();
    want.sort();
    assert_eq!(got, want);
}

/// With every place taken, the next one hears that it wasn't read (it was closed without a
/// word, which read as taken).
#[test]
fn a_full_channel_says_so() {
    let (port, rx) = test_server("secret");
    let held: Vec<_> = (0..MAX_IN_FLIGHT)
        .map(|_| TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap())
        .collect();
    let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut said = String::new();
    BufReader::new(&mut s).read_line(&mut said).unwrap();
    assert_eq!(said, "busy\n");
    drop(held);
    assert!(rx.try_recv().is_err());
}

#[test]
fn too_large_and_quitting_are_said() {
    let (port, rx) = test_server("secret");
    let big = format!(
        "{{\"token\":\"secret\",\"cookies\":\"{}\"}}\n",
        "x".repeat(MAX_REQUEST + 10)
    );
    assert_eq!(exchange(port, big.as_bytes()), "too-large\n");
    // A command as large as the browser's host takes still goes through.
    let fits = format!(
        "{{\"token\":\"secret\",\"url\":\"http://x/a.zip\",\"cookies\":\"{}\"}}\n",
        "x".repeat(MAX_MESSAGE)
    );
    assert_eq!(exchange(port, fits.as_bytes()), "ok\n");
    drop(rx);
    let line = b"{\"token\":\"secret\",\"url\":\"http://x/a.zip\"}\n";
    assert_eq!(exchange(port, line), "gone\n", "the app is quitting");
}

#[test]
fn web_pages_and_wrong_tokens_get_nothing() {
    let (port, rx) = test_server("secret");
    let post = b"POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n{\"token\":\"secret\"}";
    assert_eq!(exchange(port, post), "", "no answer to a web page");
    let wrong = b"{\"token\":\"guess\",\"url\":\"http://x/\"}\n";
    assert_eq!(exchange(port, wrong), "denied\n");
    assert!(rx.try_recv().is_err());
}

#[test]
fn queries_get_the_apps_answer() {
    let (port, rx) = test_server("secret");
    // The app's side: answer the query from its frame.
    std::thread::spawn(move || {
        let inc = rx.recv().unwrap();
        assert_eq!(inc.cmd.query.as_deref(), Some("list"));
        inc.reply
            .unwrap()
            .send("{\"downloads\":[]}".into())
            .unwrap();
    });
    let line = b"{\"token\":\"secret\",\"query\":\"list\"}\n";
    assert_eq!(exchange(port, line), "{\"downloads\":[]}\n");
}

/// The browser's quality menu asks questions: each of its three wants the app's answer, and
/// each comes through a request line whole.
#[test]
fn the_quality_menus_requests_want_answers() {
    let lookup = Command {
        video_lookup: Some(VideoLookup {
            address: "https://cdn.test/v/master.m3u8".into(),
            title: Some("A talk".into()),
            store_id: Some("firefox-container-1".into()),
            prefetch: true,
            stream: true,
        }),
        referer: Some("https://videos.test/watch".into()),
        private: true,
        startup: true,
        ..Default::default()
    };
    let cancel = Command {
        video_cancel: Some("abc".into()),
        startup: true,
        ..Default::default()
    };
    let poll = Command {
        video_poll: Some("abc".into()),
        startup: true,
        ..Default::default()
    };
    let pick = Command {
        video_pick: Some(VideoPick {
            token: "abc".into(),
            choice: 2,
            store_id: None,
            want: Some("v1080".into()),
            now: false,
        }),
        startup: true,
        ..Default::default()
    };
    for cmd in [&lookup, &poll, &pick, &cancel] {
        assert!(cmd.wants_reply(), "{cmd:?}");
    }
    assert!(!Command::default().wants_reply());
    assert!(
        !Command {
            video_page: Some("https://videos.test/watch".into()),
            ..Default::default()
        }
        .wants_reply(),
        "the window's click is a command, not a question"
    );
    // To the app and back, as the channel carries them.
    let back = |cmd: &Command| {
        let line = serde_json::to_string(&Envelope {
            token: "t".into(),
            cmd: cmd.clone(),
        })
        .unwrap();
        serde_json::from_str::<Envelope>(&line).unwrap().cmd
    };
    let got = back(&lookup);
    assert_eq!(got.video_lookup, lookup.video_lookup);
    assert_eq!(got.referer, lookup.referer);
    assert!(got.private && got.startup);
    assert_eq!(back(&poll).video_poll.as_deref(), Some("abc"));
    assert_eq!(back(&pick).video_pick, pick.video_pick);
    assert_eq!(back(&cancel).video_cancel.as_deref(), Some("abc"));
    assert!(got.video_lookup.as_ref().unwrap().prefetch);
    // An older host's look-up (no `prefetch`): a click's.
    let raw: Command =
        serde_json::from_str(r#"{"video_lookup":{"address":"https://x.test/v"}}"#).unwrap();
    assert!(!raw.video_lookup.unwrap().prefetch);
    // As the browser's host writes them (snake_case), missing parts defaulted.
    let raw: Command = serde_json::from_str(
        r#"{"video_pick":{"token":"abc","choice":3,"store_id":"firefox-private"},"private":true}"#,
    )
    .unwrap();
    assert_eq!(
        raw.video_pick,
        Some(VideoPick {
            token: "abc".into(),
            choice: 3,
            store_id: Some("firefox-private".into()),
            want: None,
            now: false,
        })
    );
    // The menu's "Download all": added at once; said only when so.
    let raw: Command =
        serde_json::from_str(r#"{"video_pick":{"token":"abc","choice":1,"now":true}}"#).unwrap();
    let all = raw.video_pick.unwrap();
    assert!(all.now);
    assert!(
        !serde_json::to_string(&VideoPick { now: false, ..all })
            .unwrap()
            .contains("now")
    );
    // A choice by its kind, made before the look-up listed its own.
    let raw: Command =
        serde_json::from_str(r#"{"video_pick":{"token":"abc","choice":0,"want":"mp3-320"}}"#)
            .unwrap();
    assert_eq!(raw.video_pick.unwrap().want.as_deref(), Some("mp3-320"));
    let raw: Command =
        serde_json::from_str(r#"{"video_lookup":{"address":"https://x.test/w"}}"#).unwrap();
    let ask = raw.video_lookup.unwrap();
    assert_eq!((ask.title, ask.store_id), (None, None));
}

/// An app that doesn't answer a question in time says so (`timeout`), and the one asking
/// hears it (it waits longer than the app is given).
#[test]
fn a_question_the_app_does_not_answer_is_timeout() {
    let (port, rx) = test_server("secret");
    let line = b"{\"token\":\"secret\",\"video_poll\":\"abc\"}\n";
    let started = std::time::Instant::now();
    assert_eq!(exchange(port, line), "timeout\n");
    assert!(started.elapsed() >= REPLY_WAIT);
    // It reached the app, which was too slow.
    assert_eq!(rx.recv().unwrap().cmd.video_poll.as_deref(), Some("abc"));
    // An app that is quitting never gets it: not `timeout` (which says it has it), `gone`.
    drop(rx);
    let pick = b"{\"token\":\"secret\",\"video_pick\":{\"token\":\"abc\",\"choice\":0}}\n";
    assert_eq!(exchange(port, pick), "gone\n");
}

/// The app's own senders (the exit signal's listener) hand it a command and wake it; once
/// the app quits, nothing is sent.
#[test]
fn a_sink_sends_without_waiting() {
    let (tx, rx) = std::sync::mpsc::channel();
    let woken = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let w = woken.clone();
    let sink = Sink::new(
        tx,
        std::sync::Arc::new(move || {
            w.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }),
    );
    assert!(sink.send(Command {
        exit: true,
        ..Default::default()
    }));
    let got = rx.try_recv().unwrap();
    assert!(got.cmd.exit && got.reply.is_none());
    assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), 1);
    drop(rx);
    assert!(!sink.send(Command::default()), "the app is gone");
    assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// A question the door takes is answered beside the window, which is neither sent it nor
/// woken; the rest go to the window as before.
#[test]
fn a_sinks_door_answers_without_the_window() {
    let (tx, rx) = std::sync::mpsc::channel();
    let woken = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let w = woken.clone();
    let door: Door = std::sync::Arc::new(|cmd, reply| {
        let Some(q) = &cmd.search else { return false };
        let _ = reply.send(format!("found {}", q.q));
        true
    });
    let sink = Sink::new(
        tx,
        std::sync::Arc::new(move || {
            w.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }),
    )
    .with_door(door);
    let search = Command {
        search: Some(api::SearchQuery {
            q: "sintel".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let answer = sink.ask(search, Duration::from_secs(1));
    assert_eq!(answer.as_deref(), Some("found sintel"));
    assert!(rx.try_recv().is_err());
    assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), 0);
    // Not the door's: the window's (not answered here, so the wait runs out).
    assert_eq!(
        sink.ask(Command::default(), Duration::from_millis(10)),
        None
    );
    assert!(rx.try_recv().unwrap().reply.is_some());
    assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn secrets_compare_whole() {
    assert!(same_secret("abc", "abc"));
    assert!(!same_secret("abc", "abd") && !same_secret("abc", "ab"));
}

#[test]
fn tokens_are_random() {
    assert_ne!(random_token(), random_token());
    assert_eq!(random_token().len(), 64);
}

/// A start asks for a running copy unless the instance lock is there and nobody holds it (no
/// half-second wait on a port nobody listens on); without a lock file it asks, as before.
#[test]
fn a_running_copy_is_the_one_holding_the_lock() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        client::lock_held(dir.path()).is_none(),
        "no lock file: can't tell, asked"
    );
    let path = dir.path().join("instance.lock");
    let held = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .unwrap();
    assert_eq!(client::lock_held(dir.path()), Some(false), "nobody");
    held.try_lock().unwrap();
    assert_eq!(client::lock_held(dir.path()), Some(true), "a copy does");
    held.unlock().unwrap();
    assert_eq!(client::lock_held(dir.path()), Some(false));
}

/// The headers the browser's request carried: those DDM's requests may repeat (a site's token,
/// an Authorization, the page's Origin), never the browser's own (Host, Range, Cookie, Sec-*,
/// Proxy-*), nor a value that would split a request, nor a second of one name; never shown.
#[test]
fn browser_headers_keep_only_the_sites_own() {
    let h = |n: &str, v: &str| BrowserHeader {
        name: n.into(),
        value: v.into(),
    };
    let kept = BrowserHeader::kept(vec![
        h("Authorization", "Bearer abc"),
        h("X-Playback-Token", "t1"),
        h("Origin", "https://site.example"),
        h("Host", "cdn.example"),
        h("Range", "bytes=0-"),
        h("Cookie", "sid=1"),
        h("User-Agent", "Browser"),
        h("Referer", "https://site.example/"),
        h("Sec-Fetch-Mode", "cors"),
        h("Proxy-Authorization", "Basic x"),
        h("X-Split", "a\r\nInjected: 1"),
        h("Bad Name", "x"),
        h("x-playback-token", "second"),
    ]);
    let names: Vec<&str> = kept.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["Authorization", "X-Playback-Token", "Origin"]);
    assert_eq!(kept[1].value, "t1", "the first of a name");
    assert_eq!(format!("{:?}", kept[0]), "Authorization: (hidden)");
    let many = (0..40).map(|i| h(&format!("X-{i}"), "v")).collect();
    assert_eq!(BrowserHeader::kept(many).len(), 24);
    // Read from the extension's message as it writes them; an older one sends none.
    let cmd: Command = serde_json::from_str(r#"{"headers":[{"name":"X-A","value":"1"}]}"#).unwrap();
    assert_eq!(cmd.headers, vec![h("X-A", "1")]);
    let none = serde_json::to_string(&Command::default()).unwrap();
    assert!(!none.contains("headers"), "{none}");
}

#[test]
fn a_folder_that_cannot_be_written_in_is_no_running_copy() {
    let dir = tempfile::tempdir().unwrap();
    // Free, and held by a copy: the file opens all the same.
    let held = lock_file(dir.path()).unwrap();
    held.try_lock().unwrap();
    assert!(lock_file(dir.path()).is_ok());
    // A file where the folder should be, and a folder where the file should be.
    let file = dir.path().join("instance.lock");
    assert!(lock_file(&file).is_err());
    let other = tempfile::tempdir().unwrap();
    std::fs::create_dir(other.path().join("instance.lock")).unwrap();
    assert!(lock_file(other.path()).is_err());
}
