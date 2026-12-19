//! aria2's JSON-RPC as AriaNg and aria2's browser add-ons send it, answered from a fake app's list:
//! the requests and the responses as JSON, the commands the app is handed, the secret, and the
//! HTTP server's guards (Host, Origin) and its WebSocket.

use super::*;
use mdm_ipc::Command;
use mdm_ipc::api::{ActAnswer, AddAnswer, DownloadInfo, ListAnswer, Skipped};
use serde_json::{Value, json};

/// The app as the endpoint sees it: a list, and the commands it was handed.
#[derive(Default)]
struct App {
    list: Mutex<Vec<DownloadInfo>>,
    asked: Mutex<Vec<Command>>,
    tries: tries::Tries,
}

/// The downloads' folder as the system writes it (a backslash is no separator outside Windows).
#[cfg(windows)]
const DIR: &str = "C:\\Downloads";
#[cfg(not(windows))]
const DIR: &str = "/home/me/Downloads";

/// Download `id`'s file in [`DIR`], as the system writes it.
fn path(id: u64) -> String {
    format!("{DIR}{}file{id}.zip", std::path::MAIN_SEPARATOR)
}

fn download(id: u64, status: &str) -> DownloadInfo {
    DownloadInfo {
        id,
        file: format!("file{id}.zip"),
        url: format!("https://files.example/file{id}.zip"),
        path: path(id),
        status: status.into(),
        size: Some(1000),
        downloaded: if status == "Complete" { 1000 } else { 250 },
        speed: if status == "Downloading" { 4096 } else { 0 },
        error: (status == "Error").then(|| "the server said 404".into()),
        ..Default::default()
    }
}

impl Backend for App {
    fn ask(&self, cmd: Command) -> Option<String> {
        assert!(cmd.aria2, "every command is marked as aria2's");
        self.asked.lock().unwrap().push(cmd.clone());
        let mut list = self.list.lock().unwrap();
        if cmd.query.as_deref() == Some("list") {
            let speed = list.iter().map(|d| d.speed).sum();
            return serde_json::to_string(&ListAnswer {
                downloads: list.clone(),
                speed,
                ..Default::default()
            })
            .ok();
        }
        if cmd.url.is_some() || cmd.torrent_file.is_some() {
            if cmd.url.as_deref() == Some("ftp://nope") {
                return Some(
                    r#"{"error":"not an address DDM downloads","code":"unsupported"}"#.into(),
                );
            }
            if cmd.torrent_file.is_some() {
                return serde_json::to_string(&AddAnswer {
                    id: None,
                    pending: true,
                    torrent: None,
                })
                .ok();
            }
            let id = list.iter().map(|d| d.id).max().unwrap_or(0) + 1;
            let status = if cmd.later { "Queued" } else { "Downloading" };
            list.push(download(id, status));
            return serde_json::to_string(&AddAnswer {
                id: Some(id),
                pending: false,
                torrent: None,
            })
            .ok();
        }
        let action = cmd.action.as_deref()?;
        let mut a = ActAnswer::default();
        for &id in &cmd.ids {
            let Some(at) = list.iter().position(|d| d.id == id) else {
                a.skipped.push(Skipped {
                    id,
                    why: "no such download".into(),
                });
                continue;
            };
            let d = &mut list[at];
            match (action, d.status.as_str()) {
                ("pause", "Downloading") => {
                    d.status = "Stopped".into();
                    d.speed = 0;
                }
                ("pause", _) => a.skipped.push(Skipped {
                    id,
                    why: "not running".into(),
                }),
                ("start", "Complete") => a.skipped.push(Skipped {
                    id,
                    why: "complete".into(),
                }),
                ("start", _) => d.status = "Downloading".into(),
                ("remove", "Downloading") => {
                    a.skipped.push(Skipped {
                        id,
                        why: "running: pause it first".into(),
                    });
                    continue;
                }
                ("remove", _) => {
                    list.remove(at);
                }
                _ => {}
            }
            a.done.push(id);
        }
        serde_json::to_string(&a).ok()
    }
}

fn app(list: Vec<DownloadInfo>) -> App {
    App {
        list: Mutex::new(list),
        ..Default::default()
    }
}

fn rpc<'a>(app: &'a App, secret: &'a str) -> rpc::Rpc<'a> {
    rpc::Rpc {
        secret,
        from: Ipv4Addr::LOCALHOST.into(),
        tries: &app.tries,
        backend: app,
        settle: std::time::Duration::from_millis(1),
    }
}

fn call(app: &App, secret: &str, request: Value) -> Value {
    rpc(app, secret).handle(request.to_string().as_bytes())
}

/// A call's result (the response checked to be one).
fn result(app: &App, method: &str, params: Value) -> Value {
    let r = call(
        app,
        "",
        json!({"jsonrpc": "2.0", "id": "q", "method": method, "params": params}),
    );
    assert_eq!(r["id"], "q", "{r}");
    assert!(r.get("error").is_none(), "{method}: {r}");
    r["result"].clone()
}

#[test]
fn add_uri_hands_ddm_the_address_with_aria2s_options() {
    let a = app(Vec::new());
    let gid = result(
        &a,
        "aria2.addUri",
        json!([
            ["https://files.example/big.iso", "https://mirror.example/big.iso"],
            {
                "dir": "D:\\ISOs", "out": "big.iso",
                "header": ["Cookie: s=1", "Referer: https://files.example/", "X-Other: y"],
                "user-agent": "Add-on/1.0",
                "pause": "true"
            }
        ]),
    );
    assert_eq!(gid, "0000000000000001");
    let asked = a.asked.lock().unwrap();
    let c = &asked[0];
    assert_eq!(c.url.as_deref(), Some("https://files.example/big.iso"));
    assert_eq!(c.dir.as_deref(), Some("D:\\ISOs"));
    assert_eq!(c.name.as_deref(), Some("big.iso"));
    assert_eq!(c.cookies.as_deref(), Some("s=1"));
    assert_eq!(c.referer.as_deref(), Some("https://files.example/"));
    assert_eq!(c.user_agent.as_deref(), Some("Add-on/1.0"));
    assert!(c.later);
    drop(asked);
    // What DDM refuses comes back as aria2's error.
    let r = call(
        &a,
        "",
        json!({"jsonrpc": "2.0", "id": 7, "method": "aria2.addUri", "params": [["ftp://nope"]]}),
    );
    assert_eq!(
        r,
        json!({"jsonrpc": "2.0", "id": 7,
               "error": {"code": 1, "message": "not an address DDM downloads"}})
    );
    // No address at all.
    let r = call(
        &a,
        "",
        json!({"jsonrpc": "2.0", "id": 8, "method": "aria2.addUri", "params": [[]]}),
    );
    assert_eq!(r["error"]["code"], 1);
}

#[test]
fn a_torrent_in_base64_is_added_and_its_gid_is_pending() {
    use base64::Engine;
    let a = app(Vec::new());
    let torrent = base64::engine::general_purpose::STANDARD.encode(b"d4:infod4:name1:aee");
    let gid = result(
        &a,
        "aria2.addTorrent",
        json!([torrent, [], {"pause": "true"}]),
    );
    assert_eq!(gid, rpc::PENDING_GID);
    let asked = a.asked.lock().unwrap();
    assert_eq!(
        asked[0].torrent_file.as_deref(),
        Some(b"d4:infod4:name1:aee".as_slice())
    );
    assert!(asked[0].later);
}

#[test]
fn the_secret_is_asked_first_in_every_call() {
    let a = app(vec![download(1, "Downloading")]);
    let ask = |params: Value| {
        call(
            &a,
            "s3cret",
            json!({"jsonrpc": "2.0", "id": 1, "method": "aria2.tellActive", "params": params}),
        )
    };
    assert_eq!(
        ask(json!([])),
        json!({"jsonrpc": "2.0", "id": 1, "error": {"code": 1, "message": "Unauthorized"}})
    );
    assert_eq!(
        ask(json!(["token:wrong"]))["error"]["message"],
        "Unauthorized"
    );
    let ok = ask(json!(["token:s3cret", ["gid", "status"]]));
    assert_eq!(
        ok["result"],
        json!([{"gid": "0000000000000001", "status": "active"}])
    );
    // The lists of methods ask none; a token sent without a secret set is taken off.
    let listed = call(
        &a,
        "s3cret",
        json!({"jsonrpc": "2.0", "id": 2, "method": "system.listMethods"}),
    );
    assert!(
        listed["result"]
            .as_array()
            .unwrap()
            .contains(&json!("aria2.addUri"))
    );
    let open = call(
        &a,
        "",
        json!({"jsonrpc": "2.0", "id": 3, "method": "aria2.getVersion", "params": ["token:x"]}),
    );
    assert_eq!(open["result"]["version"], rpc::ARIA2_VERSION);
}

#[test]
fn statuses_as_aria2_words_them() {
    let a = app(vec![
        download(1, "Downloading"),
        download(2, "Queued"),
        download(3, "Stopped"),
        download(4, "Complete"),
        download(5, "Error"),
    ]);
    let s = result(&a, "aria2.tellStatus", json!(["0000000000000001"]));
    assert_eq!(
        s,
        json!({
            "gid": "0000000000000001", "status": "active",
            "totalLength": "1000", "completedLength": "250", "uploadLength": "0",
            "downloadSpeed": "4096", "uploadSpeed": "0", "connections": "1",
            "dir": DIR,
            "files": [{
                "index": "1", "path": path(1), "length": "1000",
                "completedLength": "250", "selected": "true",
                "uris": [{"uri": "https://files.example/file1.zip", "status": "used"}]
            }]
        })
    );
    let e = result(
        &a,
        "aria2.tellStatus",
        json!(["0000000000000005", ["status", "errorCode", "errorMessage"]]),
    );
    assert_eq!(
        e,
        json!({"status": "error", "errorCode": "1", "errorMessage": "the server said 404"})
    );
    let gids = |v: Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|d| d["gid"].as_str().unwrap()[15..].to_owned())
            .collect()
    };
    assert_eq!(gids(result(&a, "aria2.tellActive", json!([]))), ["1"]);
    assert_eq!(
        gids(result(&a, "aria2.tellWaiting", json!([0, 1000]))),
        ["2", "3"]
    );
    // From the end, in reverse order (aria2's negative offset); numbers as strings too.
    assert_eq!(
        gids(result(&a, "aria2.tellWaiting", json!(["-1", "1"]))),
        ["3"]
    );
    assert_eq!(
        gids(result(&a, "aria2.tellStopped", json!([0, 10, ["gid"]]))),
        ["4", "5"]
    );
    assert_eq!(
        result(&a, "aria2.getGlobalStat", json!([])),
        json!({"downloadSpeed": "4096", "uploadSpeed": "0", "numActive": "1",
               "numWaiting": "2", "numStopped": "2", "numStoppedTotal": "2"})
    );
    let r = call(
        &a,
        "",
        json!({"jsonrpc": "2.0", "id": 1, "method": "aria2.tellStatus", "params": ["00000000000000ff"]}),
    );
    assert_eq!(r["error"]["message"], "GID 00000000000000ff is not found");
    assert_eq!(
        result(&a, "aria2.getOption", json!(["0000000000000004"])),
        json!({"dir": DIR, "out": "file4.zip"})
    );
}

#[test]
fn pause_unpause_and_remove_are_ddms_actions() {
    let a = app(vec![download(1, "Downloading"), download(2, "Complete")]);
    assert_eq!(
        result(&a, "aria2.pause", json!(["0000000000000001"])),
        "0000000000000001"
    );
    assert_eq!(a.list.lock().unwrap()[0].status, "Stopped");
    assert_eq!(
        result(&a, "aria2.unpause", json!(["0000000000000001"])),
        "0000000000000001"
    );
    assert_eq!(a.list.lock().unwrap()[0].status, "Downloading");
    // A running one is paused first, then taken off the list (its file kept).
    assert_eq!(
        result(&a, "aria2.forceRemove", json!(["0000000000000001"])),
        "0000000000000001"
    );
    let asked: Vec<String> = a
        .asked
        .lock()
        .unwrap()
        .iter()
        .filter_map(|c| c.action.clone())
        .collect();
    assert_eq!(asked, ["pause", "start", "pause", "remove"]);
    assert_eq!(a.list.lock().unwrap().len(), 1);
    // A finished one can't be unpaused; its result can be removed.
    let r = call(
        &a,
        "",
        json!({"jsonrpc": "2.0", "id": 1, "method": "aria2.unpause", "params": ["0000000000000002"]}),
    );
    assert_eq!(r["error"]["code"], 1);
    assert_eq!(
        result(
            &a,
            "aria2.removeDownloadResult",
            json!(["0000000000000002"])
        ),
        "OK"
    );
    assert!(a.list.lock().unwrap().is_empty());
}

#[test]
fn multicall_batches_and_bad_requests() {
    let a = app(vec![download(1, "Downloading")]);
    let r = call(
        &a,
        "k",
        json!({"jsonrpc": "2.0", "id": "m", "method": "system.multicall", "params": [[
            {"methodName": "aria2.getGlobalStat", "params": ["token:k"]},
            {"methodName": "aria2.tellActive", "params": ["token:no", ["gid"]]},
            {"methodName": "aria2.nothing", "params": ["token:k"]}
        ]]}),
    );
    assert_eq!(r["result"][0][0]["numActive"], "1");
    assert_eq!(
        r["result"][1],
        json!({"code": 1, "message": "Unauthorized"})
    );
    assert_eq!(r["result"][2]["code"], -32601);
    // A batch: an answer each, in order.
    let batch = rpc(&a, "").handle(
        br#"[{"jsonrpc":"2.0","id":1,"method":"aria2.getVersion"},
             {"jsonrpc":"2.0","id":2,"method":"aria2.getSessionInfo"}]"#,
    );
    assert_eq!(batch[0]["id"], 1);
    assert_eq!(batch[1]["result"]["sessionId"].as_str().unwrap().len(), 40);
    let parse = rpc(&a, "").handle(b"{not json");
    assert_eq!(
        parse,
        json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Parse error."}})
    );
    let no_method = call(&a, "", json!({"jsonrpc": "2.0", "id": 4}));
    assert_eq!(no_method["error"]["code"], -32600);
    let bad_params = call(
        &a,
        "",
        json!({"jsonrpc": "2.0", "id": 5, "method": "aria2.tellActive", "params": {"a": 1}}),
    );
    assert_eq!(bad_params["error"]["code"], -32602);
    assert_eq!(rpc::gid(255), "00000000000000ff");
    assert_eq!(rpc::id_of("00000000000000ff"), Some(255));
    assert_eq!(rpc::id_of("ff"), None);
}

fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
    let mut h = HeaderMap::new();
    for (k, v) in pairs {
        h.insert(*k, HeaderValue::from_str(v).unwrap());
    }
    h
}

/// Many secrets tried in one request (`system.multicall`, a batch) are no more than many
/// requests: the right one among them isn't told.
#[test]
fn secrets_are_not_guessed_by_the_thousand() {
    let a = app(vec![download(1, "Downloading")]);
    let ask = |token: &str| json!({"methodName": "aria2.getVersion", "params": [format!("token:{token}")]});
    let mut calls: Vec<Value> = (0..1000).map(|n| ask(&format!("guess {n}"))).collect();
    calls.push(ask("s3cret"));
    let r = call(
        &a,
        "s3cret",
        json!({"jsonrpc": "2.0", "id": 1, "method": "system.multicall", "params": [calls]}),
    );
    let answers = r["result"].as_array().unwrap();
    assert_eq!(answers.len(), 1001);
    assert!(
        answers.iter().all(|r| r["message"] == "Unauthorized"),
        "{r}"
    );
}

/// On 127.0.0.1 a request names this computer; without a secret only no page or a browser
/// add-on may send one; with a secret, any page that has it.
#[test]
fn web_pages_cant_send_downloads_behind_the_persons_back() {
    let shared = |secret: &str, local: bool| Shared {
        backend: Arc::new(app(Vec::new())),
        secret: secret.into(),
        local,
        tries: Default::default(),
    };
    let open = shared("", true);
    assert!(open.allows(&headers(&[("host", "127.0.0.1:6800")])));
    assert!(open.allows(&headers(&[("host", "localhost:6800")])));
    assert!(open.allows(&headers(&[("host", "[::1]:6800")])));
    assert!(open.allows(&headers(&[
        ("host", "localhost:6800"),
        ("origin", "chrome-extension://abcdef")
    ])));
    assert!(open.allows(&headers(&[
        ("host", "localhost:6800"),
        ("origin", "moz-extension://1234")
    ])));
    // DNS rebinding: a page's own name pointed at 127.0.0.1.
    assert!(!open.allows(&headers(&[("host", "evil.example:6800")])));
    assert!(!open.allows(&headers(&[
        ("host", "127.0.0.1:6800"),
        ("origin", "https://evil.example")
    ])));
    assert!(!open.allows(&headers(&[("host", "127.0.0.1:6800"), ("origin", "null")])));
    let kept = shared("s3cret", true);
    assert!(kept.allows(&headers(&[
        ("host", "127.0.0.1:6800"),
        ("origin", "https://ariang.example")
    ])));
    assert!(!kept.allows(&headers(&[("host", "evil.example")])));
    // The local network allowed (with a secret): any name the computer is reached by.
    assert!(shared("s3cret", false).allows(&headers(&[("host", "192.168.1.20:6800")])));
    // The network needs a secret: without one, this computer only.
    let lan = Config {
        on: true,
        port: 6800,
        secret: String::new(),
        lan: true,
    };
    assert!(lan.address().ip().is_loopback());
    let lan = Config {
        secret: "s".into(),
        ..lan
    };
    assert!(lan.address().ip().is_unspecified());
}

/// The server itself: POST and its preflight, a refused page, the port taken, a WebSocket.
#[test]
fn the_server_answers_over_http_and_a_websocket() {
    use std::io::{Read, Write};
    let rt = tokio::runtime::Runtime::new().unwrap();
    let a: Arc<dyn Backend> = Arc::new(app(vec![download(1, "Downloading")]));
    let server = Aria2::new(rt.handle().clone(), a.clone());
    server.apply(Config {
        on: true,
        port: 0,
        secret: "k".into(),
        lan: false,
    });
    let Status::Listening(addr) = server.status() else {
        panic!("{:?}", server.status())
    };
    assert!(addr.ip().is_loopback());
    let http = |request: String| {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.write_all(request.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    };
    let body = r#"{"jsonrpc":"2.0","id":"x","method":"aria2.getGlobalStat","params":["token:k"]}"#;
    let answer = http(format!(
        "POST /jsonrpc HTTP/1.1\r\nHost: localhost:{}\r\nOrigin: https://ariang.example\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        addr.port(),
        body.len()
    ));
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(
        answer.contains("access-control-allow-origin: https://ariang.example"),
        "{answer}"
    );
    assert!(answer.contains(r#""numActive":"1""#), "{answer}");
    let pre = http(format!(
        "OPTIONS /jsonrpc HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: https://ariang.example\r\nAccess-Control-Request-Method: POST\r\nConnection: close\r\n\r\n",
        addr.port()
    ));
    assert!(pre.starts_with("HTTP/1.1 204"), "{pre}");
    let rebound = http(format!(
        "POST /jsonrpc HTTP/1.1\r\nHost: evil.example:{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        addr.port(),
        body.len()
    ));
    assert!(rebound.starts_with("HTTP/1.1 403"), "{rebound}");
    // aria2 itself (or another program) on the port.
    let second = Aria2::new(rt.handle().clone(), a);
    second.apply(Config {
        on: true,
        port: addr.port(),
        secret: String::new(),
        lan: false,
    });
    assert_eq!(second.status(), Status::PortInUse(addr.port()));
    // A WebSocket: the handshake, then a request in a masked text frame.
    let mut s = std::net::TcpStream::connect(addr).unwrap();
    s.write_all(
        format!(
            "GET /jsonrpc HTTP/1.1\r\nHost: localhost:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
            addr.port()
        )
        .as_bytes(),
    )
    .unwrap();
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        s.read_exact(&mut b).unwrap();
        head.push(b[0]);
    }
    let head = String::from_utf8_lossy(&head).to_lowercase();
    assert!(head.starts_with("http/1.1 101"), "{head}");
    assert!(head.contains("sec-websocket-accept: s3pplmbitxaq9kygzzhzrbk+xoo="));
    let payload =
        br#"{"jsonrpc":"2.0","id":9,"method":"aria2.tellActive","params":["token:k",["gid"]]}"#;
    let mask = [9u8, 8, 7, 6];
    let mut frame = vec![0x81, 0x80 | 126];
    frame.extend((payload.len() as u16).to_be_bytes());
    frame.extend(mask);
    frame.extend(payload.iter().enumerate().map(|(i, c)| c ^ mask[i % 4]));
    s.write_all(&frame).unwrap();
    let mut h2 = [0u8; 2];
    s.read_exact(&mut h2).unwrap();
    assert_eq!(h2[0], 0x81);
    let mut reply = vec![0u8; usize::from(h2[1] & 0x7f)];
    s.read_exact(&mut reply).unwrap();
    let reply: Value = serde_json::from_slice(&reply).unwrap();
    assert_eq!(
        reply,
        json!({"jsonrpc": "2.0", "id": 9, "result": [{"gid": "0000000000000001"}]})
    );
    server.apply(Config::default());
    assert_eq!(server.status(), Status::Off);
}
