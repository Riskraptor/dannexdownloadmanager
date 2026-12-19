//! The safety checks' parts, without the window: the marks' text, what bytes say a file is, the
//! hash and its resumption, VirusTotal's answers (recorded shapes, a fake server; never a real
//! key), its budget, and the warnings.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use sha2::Digest as _;

use super::hash::{self, End, Sha256};
use super::risk::{self, Reason, Warning};
use super::sniff::{self, Content};
use super::vt::{self, Answer, Budget};
use super::{Facts, motw};

fn url(s: &str) -> url::Url {
    url::Url::parse(s).unwrap()
}

// ---- Marks ----------------------------------------------------------------------------------

#[test]
fn the_zone_identifier_is_what_browsers_write() {
    assert_eq!(
        motw::zone_identifier(
            "https://files.test/setup.exe",
            Some("https://files.test/download")
        ),
        "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://files.test/download\r\nHostUrl=https://files.test/setup.exe\r\n"
    );
    // No page: no ReferrerUrl; a page that isn't a web page is left out.
    let alone = "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=about:internet\r\n";
    assert_eq!(motw::zone_identifier("about:internet", None), alone);
    assert_eq!(
        motw::zone_identifier("about:internet", Some("file:///C:/x.html")),
        alone
    );
    // A line break can't add a key of its own.
    let z = motw::zone_identifier(
        "https://a.test/f\r\nZoneId=0",
        Some("https://a.test/\nZoneId=0"),
    );
    assert_eq!(z.matches("ZoneId=").count(), 1, "{z}");
}

#[test]
fn a_marks_address_has_no_login() {
    assert_eq!(
        motw::origin(&url("ftp://user:secret@ftp.test/pub/a.zip")).as_deref(),
        Some("ftp://ftp.test/pub/a.zip")
    );
    assert_eq!(
        motw::origin(&url("https://me@files.test/a.exe#part")).as_deref(),
        Some("https://files.test/a.exe")
    );
    assert_eq!(motw::origin(&url("magnet:?xt=urn:btih:00")), None);
    assert_eq!(motw::origin(&url("file:///C:/a.exe")), None);
    // A paired phone's file, listed by its place here, is marked as from elsewhere; a torrent's
    // files are marked as they are made.
    assert_eq!(
        motw::marked_from(&url("file:///C:/a.exe")).as_deref(),
        Some("about:internet")
    );
    assert_eq!(motw::marked_from(&url("magnet:?xt=urn:btih:00")), None);
    assert_eq!(
        motw::marked_from(&url("https://me@files.test/a.exe")).as_deref(),
        Some("https://files.test/a.exe")
    );
}

#[test]
fn where_from_is_a_binary_property_list() {
    // As Python's plistlib writes the same lists (FMT_BINARY).
    let two = motw::where_froms(&["https://files.test/setup.exe", "https://files.test/"]);
    assert_eq!(
        hex::encode(&two),
        "62706c6973743030a201025f101c68747470733a2f2f66696c65732e746573742f73657475702e6578655f101368747470733a2f2f66696c65732e746573742f080b2a0000000000000101000000000000000300000000000000000000000000000040"
    );
    let unicode = motw::where_froms(&["https://xn--caf-dma.test/café.zip"]);
    assert_eq!(
        hex::encode(&unicode),
        "62706c6973743030a1016f102100680074007400700073003a002f002f0078006e002d002d006300610066002d0064006d0061002e0074006500730074002f00630061006600e9002e007a00690070080a000000000000010100000000000000020000000000000000000000000000004f"
    );
    let long = motw::where_froms(&[&format!("https://files.test/{}", "a".repeat(300))]);
    assert_eq!(
        hex::encode(&long[..20]),
        "62706c6973743030a1015f11013f68747470733a"
    );
    assert_eq!(long.len(), 369);
}

/// A finished file the engine's hook didn't mark (its part file on a drive without streams) is
/// marked once in place, and keeps its date.
#[cfg(windows)]
#[test]
fn a_finished_file_is_marked_once_in_place_keeping_its_date() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("tool.exe");
    std::fs::write(&f, b"MZ").unwrap();
    let old = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    std::fs::File::options()
        .write(true)
        .open(&f)
        .unwrap()
        .set_modified(old)
        .unwrap();
    assert!(!motw::has_zone(&f));
    motw::ensure(
        &f,
        &url("https://u:p@files.test/tool.exe"),
        Some("https://files.test/"),
    );
    let mut s = f.as_os_str().to_owned();
    s.push(":Zone.Identifier");
    let zone = std::fs::read_to_string(&s).unwrap();
    assert!(zone.contains("ZoneId=3"), "{zone}");
    assert!(
        zone.contains("HostUrl=https://files.test/tool.exe\r\n"),
        "{zone}"
    );
    assert!(!zone.contains("u:p"), "{zone}");
    assert_eq!(std::fs::metadata(&f).unwrap().modified().unwrap(), old);
    // Already marked: left as it is.
    std::fs::write(
        &s,
        "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=about:internet\r\n",
    )
    .unwrap();
    motw::ensure(&f, &url("https://other.test/x"), None);
    assert!(
        std::fs::read_to_string(&s)
            .unwrap()
            .contains("about:internet")
    );
}

/// Read back through Windows' own tool, as a person would check it:
/// `cargo test -p mdm-app safety::tests::powershell -- --ignored`.
#[cfg(windows)]
#[test]
#[ignore = "runs PowerShell; run on request"]
fn powershell_reads_the_zone_identifier() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("report.pdf");
    std::fs::write(&f, b"%PDF-1.7").unwrap();
    crate::win32::mark_downloaded(
        &f,
        "https://files.test/report.pdf",
        Some("https://files.test/"),
    );
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "Get-Content -Stream Zone.Identifier -LiteralPath",
        ])
        .arg(&f)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("ZoneId=3"), "{text}");
    assert!(text.contains("ReferrerUrl=https://files.test/"), "{text}");
    assert!(
        text.contains("HostUrl=https://files.test/report.pdf"),
        "{text}"
    );
}

// ---- What a file really is ------------------------------------------------------------------

/// A minimal PE: a DOS header pointing at "PE\0\0".
fn pe() -> Vec<u8> {
    let mut b = vec![0u8; 512];
    b[..2].copy_from_slice(b"MZ");
    b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    b[0x80..0x84].copy_from_slice(b"PE\0\0");
    b
}

#[test]
fn magic_bytes_say_what_a_file_is() {
    use Content::*;
    assert_eq!(sniff::sniff(&pe()), Some(WindowsProgram));
    // "MZ" without a PE header where it points: not a program.
    let mut text = b"MZ is a text that starts so".to_vec();
    text.resize(512, b' ');
    assert_eq!(sniff::sniff(&text), None);
    assert_eq!(sniff::sniff(b"\x7FELF\x02\x01\x01"), Some(LinuxProgram));
    assert_eq!(
        sniff::sniff(&[0xCF, 0xFA, 0xED, 0xFE, 7, 0, 0, 1]),
        Some(MacProgram)
    );
    // A universal Mach-O (2 architectures), not a Java class (version 52).
    assert_eq!(
        sniff::sniff(&[0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 2]),
        Some(MacProgram)
    );
    assert_eq!(sniff::sniff(&[0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 52]), None);
    assert_eq!(sniff::sniff(b"PK\x03\x04\x14\x00"), Some(Archive));
    assert_eq!(sniff::sniff(b"Rar!\x1A\x07\x01\x00"), Some(Archive));
    assert_eq!(
        sniff::sniff(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]),
        Some(Archive)
    );
    assert_eq!(sniff::sniff(b"%PDF-1.7\n"), Some(Document));
    assert_eq!(sniff::sniff(b"\x89PNG\r\n\x1A\n...."), Some(Image));
    assert_eq!(sniff::sniff(b"\0\0\0\x18ftypisom\0\0\0\0"), Some(Video));
    assert_eq!(sniff::sniff(b"\0\0\0\x18ftypheic\0\0\0\0"), Some(Image));
    assert_eq!(sniff::sniff(b"\0\0\0\x18ftypM4A \0\0\0\0"), Some(Audio));
    assert_eq!(sniff::sniff(&[0x1A, 0x45, 0xDF, 0xA3, 0x9F]), Some(Video));
    assert_eq!(sniff::sniff(b"ID3\x04\0\0"), Some(Audio));
    assert_eq!(
        sniff::sniff(b"\xEF\xBB\xBF\r\n  <!DOCTYPE HTML><html>"),
        Some(WebPage)
    );
    assert_eq!(sniff::sniff(b"<html lang=\"en\">"), Some(WebPage));
    assert_eq!(sniff::sniff(b"just some text"), None);
    assert_eq!(sniff::sniff(b""), None);
}

#[test]
fn a_program_in_disguise_is_told_and_ordinary_files_are_not() {
    // An .exe named .mp4 or .pdf: a danger.
    let m = sniff::check("Movie.2026.1080p.mp4", &pe()).unwrap();
    assert_eq!(m.real, Content::WindowsProgram);
    assert_eq!(m.ext, "mp4");
    assert!(m.is_danger());
    assert!(sniff::check("invoice.PDF", &pe()).unwrap().is_danger());
    assert!(
        sniff::check("song.mp3", b"\x7FELF\x02\x01")
            .unwrap()
            .is_danger()
    );
    // A site's error page saved as the archive: told, not a danger.
    let page = sniff::check("tool.zip", b"<!doctype html><title>404</title>").unwrap();
    assert_eq!(page.real, Content::WebPage);
    assert!(!page.is_danger());
    // What they say they are, or nothing to say.
    assert_eq!(sniff::check("setup.exe", &pe()), None);
    assert_eq!(sniff::check("lib.dll", &pe()), None);
    assert_eq!(
        sniff::check("firmware.bin", &pe()),
        None,
        "a name that says nothing"
    );
    assert_eq!(sniff::check("README", &pe()), None);
    assert_eq!(sniff::check("page.html", b"<html>"), None);
    assert_eq!(
        sniff::check("source.txt", b"<html>"),
        None,
        "a page's source"
    );
    assert_eq!(
        sniff::check("report.docx", b"PK\x03\x04"),
        None,
        "a zip inside"
    );
    assert_eq!(
        sniff::check("clip.mp4", &[0x1A, 0x45, 0xDF, 0xA3]),
        None,
        "Matroska"
    );
    assert_eq!(
        sniff::check("photo.jpg", b"\x89PNG\r\n\x1A\n"),
        None,
        "a PNG"
    );
}

// ---- The hash -------------------------------------------------------------------------------

fn sha(data: &[u8]) -> String {
    let mut h = Sha256::default();
    h.update(data);
    hash::hex(&h.finish())
}

#[test]
fn sha256_matches_the_standard_vectors_and_sha2() {
    assert_eq!(
        sha(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha(&[b'a'; 1_000_000]),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
    // Every length around the padding's edges, fed in pieces of every size.
    let data: Vec<u8> = (0..300u32).map(|i| (i * 7 + 3) as u8).collect();
    for len in [55, 56, 57, 63, 64, 65, 119, 120, 127, 128, 129, 300] {
        let want = hex::encode(sha2::Sha256::digest(&data[..len]));
        for step in [1, 3, 64, 65, 300] {
            let mut h = Sha256::default();
            for c in data[..len].chunks(step) {
                h.update(c);
            }
            assert_eq!(hash::hex(&h.finish()), want, "len {len} step {step}");
        }
    }
}

#[test]
fn a_hash_goes_on_from_its_saved_state() {
    let data: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
    let mut first = Sha256::default();
    first.update(&data[..64 * 50]);
    let state = first.midstate().expect("at a block boundary");
    // Through JSON, as the list keeps it.
    let state: hash::Midstate =
        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
    let mut rest = Sha256::resume(&state);
    rest.update(&data[64 * 50..]);
    assert_eq!(
        hash::hex(&rest.finish()),
        hex::encode(sha2::Sha256::digest(&data))
    );
}

#[test]
fn hashing_a_file_is_cancellable_and_resumable() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("big.bin");
    let data: Vec<u8> = (0..(3u32 << 20) + 17)
        .map(|i| (i * 31 % 253) as u8)
        .collect();
    std::fs::write(&f, &data).unwrap();
    let want = hex::encode(sha2::Sha256::digest(&data));
    let none = AtomicBool::new(false);
    let mut quiet = |_: u64, _: u64, _: Option<hash::Midstate>| {};
    assert_eq!(
        hash::file(&f, None, &none, &mut quiet).unwrap(),
        End::Done(hex::decode(&want).unwrap().try_into().unwrap())
    );
    // Cancelled at once: where it was (the start).
    let cancel = AtomicBool::new(true);
    let End::Cut(Some(at)) = hash::file(&f, None, &cancel, &mut quiet).unwrap() else {
        panic!("not cut");
    };
    assert_eq!(at.done, 0);
    // Gone on from a state taken part way.
    let mut part = Sha256::default();
    part.update(&data[..1 << 20]);
    let state = part.midstate().unwrap();
    let End::Done(d) = hash::file(&f, Some(&state), &none, &mut quiet).unwrap() else {
        panic!("not done");
    };
    assert_eq!(hash::hex(&d), want);
    // A state that doesn't fit the file (past its end) starts again.
    let wrong = hash::Midstate {
        h: state.h,
        done: 1 << 30,
    };
    let End::Done(d) = hash::file(&f, Some(&wrong), &none, &mut quiet).unwrap() else {
        panic!("not done");
    };
    assert_eq!(hash::hex(&d), want);
}

// ---- VirusTotal -----------------------------------------------------------------------------

const FLAGGED: &str = include_str!("fixtures/vt-flagged.json");
const CLEAN: &str = include_str!("fixtures/vt-clean.json");
const NOT_FOUND: &str = include_str!("fixtures/vt-not-found.json");
const WRONG_KEY: &str = include_str!("fixtures/vt-wrong-key.json");
const QUOTA: &str = include_str!("fixtures/vt-quota.json");
const QUEUED: &str = include_str!("fixtures/vt-queued.json");

#[test]
fn virustotals_answers_are_read() {
    assert_eq!(
        vt::parse(200, FLAGGED),
        Answer::Known {
            malicious: 62,
            of: 68
        }
    );
    assert_eq!(
        vt::parse(200, CLEAN),
        Answer::Known {
            malicious: 0,
            of: 72
        }
    );
    // Known but not analysed yet: nothing to say.
    assert_eq!(vt::parse(200, QUEUED), Answer::Unknown);
    assert_eq!(vt::parse(404, NOT_FOUND), Answer::Unknown);
    assert_eq!(vt::parse(401, WRONG_KEY), Answer::BadKey);
    assert_eq!(vt::parse(429, QUOTA), Answer::TooMany);
    assert_eq!(vt::parse(204, QUOTA), Answer::TooMany);
    assert!(matches!(
        vt::parse(200, "<html>proxy</html>"),
        Answer::Other(_)
    ));
    assert_eq!(vt::parse(503, ""), Answer::Other("HTTP 503".into()));
    assert!(vt::key_ok(&"ab12".repeat(16)));
    assert!(!vt::key_ok("not-a-key"));
    assert_eq!(
        vt::page(&"0".repeat(64)),
        format!("https://www.virustotal.com/gui/file/{}", "0".repeat(64))
    );
}

#[test]
fn the_free_budget_is_kept() {
    let mut b = Budget::new(4, 6);
    let t0 = Instant::now();
    for _ in 0..4 {
        assert!(b.take(t0, 1).is_ok());
    }
    // The fifth waits for the oldest to be a minute old.
    let wait = b.take(t0 + Duration::from_secs(20), 1).unwrap_err();
    assert_eq!(wait, Duration::from_secs(40));
    assert!(b.take(t0 + Duration::from_secs(60), 1).is_ok());
    assert!(b.take(t0 + Duration::from_secs(61), 1).is_ok());
    // The day's six are spent; the next day has its own.
    assert!(b.take(t0 + Duration::from_secs(200), 1).is_err());
    assert!(b.take(t0 + Duration::from_secs(200), 2).is_ok());
    // "Too many requests": nothing until the pause ends.
    let t1 = t0 + Duration::from_secs(300);
    b.pause(t1, Duration::from_secs(60));
    assert_eq!(b.take(t1, 2).unwrap_err(), Duration::from_secs(60));
    assert!(b.take(t1 + Duration::from_secs(60), 2).is_ok());
}

/// A made-up key: no real key is ever used in tests.
const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// A server of the test's own that answers as VirusTotal does (the recorded shapes above): the
/// key goes in its header, a wrong one is refused. Its API's address.
async fn fake_virustotal() -> String {
    use axum::extract::Path;
    use axum::http::{HeaderMap, StatusCode};
    let app = axum::Router::new().route(
        "/api/v3/files/{hash}",
        axum::routing::get(|Path(hash): Path<String>, h: HeaderMap| async move {
            if h.get("x-apikey").and_then(|v| v.to_str().ok()) != Some(KEY) {
                return (StatusCode::UNAUTHORIZED, WRONG_KEY.to_owned());
            }
            match hash.as_str() {
                h if h.starts_with("bad") => (StatusCode::OK, FLAGGED.to_owned()),
                h if h.starts_with("ok") => (StatusCode::OK, CLEAN.to_owned()),
                _ => (StatusCode::NOT_FOUND, NOT_FOUND.to_owned()),
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = format!("http://{}/api/v3", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    api
}

#[tokio::test]
async fn a_lookup_sends_the_hash_with_the_key() {
    let api = fake_virustotal().await;
    let client = reqwest::Client::new();
    assert_eq!(
        vt::lookup(&client, &api, KEY, "bad1").await,
        Answer::Known {
            malicious: 62,
            of: 68
        }
    );
    assert_eq!(
        vt::lookup(&client, &api, KEY, "ok1").await,
        Answer::Known {
            malicious: 0,
            of: 72
        }
    );
    assert_eq!(vt::lookup(&client, &api, KEY, "new").await, Answer::Unknown);
    assert_eq!(
        vt::lookup(&client, &api, &"f".repeat(64), "ok1").await,
        Answer::BadKey
    );
}

/// The automatic lookups' thread: nothing is asked while the switch is off; on, each hash asked
/// is answered once, beside the caller.
#[test]
fn the_checker_asks_only_when_it_is_on() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let api = rt.block_on(fake_virustotal());
    let (tx, rx) = std::sync::mpsc::channel();
    let c = vt::Checker::start(&api, tx, || {});
    c.ask(7, "bad1");
    c.ask(7, "bad1");
    assert!(
        rx.recv_timeout(Duration::from_millis(400)).is_err(),
        "off: nothing sent"
    );
    assert!(vt::asking(7));
    c.configure(true, KEY);
    let f = rx.recv_timeout(Duration::from_secs(15)).unwrap();
    assert_eq!((f.id, f.sha256.as_str()), (7, "bad1"));
    assert!(f.vt.flagged() && f.vt.malicious == 62 && f.vt.of == 68);
    c.ask(8, "new8");
    let f = rx.recv_timeout(Duration::from_secs(15)).unwrap();
    assert_eq!(f.id, 8);
    assert!(!f.vt.known);
    // Each once: nothing more comes.
    assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());
    assert!(!vt::asking(7) && !vt::asking(8));
}

// ---- Warnings -------------------------------------------------------------------------------

#[test]
fn unusual_sources_of_programs() {
    let r = |u: &str, name: &str| risk::reasons(&url(u), name);
    assert_eq!(r("https://files.test/setup.exe", "setup.exe"), vec![]);
    assert_eq!(
        r("http://files.test/setup.exe", "setup.exe"),
        vec![Reason::Unencrypted]
    );
    assert_eq!(
        r("http://203.0.113.9/setup.exe", "setup.exe"),
        vec![Reason::BareAddress, Reason::Unencrypted]
    );
    assert_eq!(
        r("https://[2001:db8::1]/setup.exe", "setup.exe"),
        vec![Reason::BareAddress]
    );
    // This computer and its network: usual (a NAS, a router, a test server).
    assert_eq!(r("http://192.168.1.10/fw.exe", "fw.exe"), vec![]);
    assert_eq!(r("http://127.0.0.1:8099/a.exe", "a.exe"), vec![]);
    assert_eq!(r("http://localhost/a.exe", "a.exe"), vec![]);
    assert_eq!(
        r("https://xn--pypal-4ve.test/app.exe", "app.exe"),
        vec![Reason::LookAlike]
    );
    assert_eq!(
        r("https://files.test/x", "invoice.pdf.exe"),
        vec![Reason::HiddenType]
    );
    assert_eq!(
        r("https://files.test/x", "Movie.mp4      .scr"),
        vec![Reason::HiddenType]
    );
    assert_eq!(
        r("https://files.test/x", "photo\u{202E}gpj.exe"),
        vec![Reason::HiddenType]
    );
    assert_eq!(r("https://files.test/x", "setup-1.2.exe"), vec![]);
    assert_eq!(r("https://files.test/x", "archive.tar.gz"), vec![]);
}

#[test]
fn the_warning_before_open() {
    let w = |name: &str, u: &str, f: &Facts| risk::warning(name, &url(u), f);
    let none = Facts::default();
    // A program over plain HTTP.
    assert_eq!(
        w("setup.exe", "http://files.test/setup.exe", &none),
        Some(Warning::Unusual(Reason::Unencrypted))
    );
    // Not a program: no word about its source.
    assert_eq!(w("photo.jpg", "http://files.test/photo.jpg", &none), None);
    // Clean on VirusTotal: the file is the one it knows, however it came.
    let clean = Facts {
        vt: Some(vt::Vt {
            known: true,
            malicious: 0,
            of: 70,
            at: 0,
        }),
        ..Default::default()
    };
    assert_eq!(w("setup.exe", "http://files.test/setup.exe", &clean), None);
    // Flagged: said, from any source.
    let flagged = Facts {
        vt: Some(vt::Vt {
            known: true,
            malicious: 5,
            of: 70,
            at: 0,
        }),
        ..Default::default()
    };
    assert_eq!(
        w("setup.exe", "https://files.test/setup.exe", &flagged),
        Some(Warning::Flagged {
            malicious: 5,
            of: 70
        })
    );
    // A program in disguise comes first.
    let disguised = Facts {
        mismatch: sniff::check("movie.mp4", &pe()),
        content: Some(Content::WindowsProgram),
        ..flagged.clone()
    };
    assert_eq!(
        w("movie.mp4", "https://files.test/movie.mp4", &disguised),
        Some(Warning::Disguised {
            real: Content::WindowsProgram,
            ext: "mp4".into()
        })
    );
    // A program without an extension, known by its bytes.
    let by_bytes = Facts {
        content: Some(Content::WindowsProgram),
        ..Default::default()
    };
    assert_eq!(
        w("installer", "http://files.test/installer", &by_bytes),
        Some(Warning::Unusual(Reason::Unencrypted))
    );
}

#[test]
fn the_open_gate_holds_only_files_that_warn() {
    let dir = tempfile::tempdir().unwrap();
    let flagged = dir.path().join("Setup.exe");
    let fine = dir.path().join("readme.txt");
    super::gate::set(
        9_001,
        vec![(flagged.clone(), Warning::Unusual(Reason::Unencrypted))],
    );
    assert!(!super::hold(&fine));
    let asked = if cfg!(windows) {
        PathBuf::from(flagged.to_string_lossy().to_uppercase())
    } else {
        flagged.clone()
    };
    assert!(super::hold(&asked));
    let held: Vec<_> = super::take_held()
        .into_iter()
        .filter(|h| h.id == 9_001)
        .collect();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].path, flagged);
    super::gate::set(9_001, Vec::new());
    assert!(!super::hold(&flagged));
}

#[test]
fn facts_are_kept_with_the_list() {
    let f = Facts {
        sha256: Some("ab".repeat(32)),
        stamp: Some(hash::Stamp {
            len: 3,
            modified: 1_700_000_000_000,
        }),
        content: Some(Content::WindowsProgram),
        vt: Some(vt::Vt {
            known: true,
            malicious: 1,
            of: 70,
            at: 5,
        }),
        trusted: true,
        ..Default::default()
    };
    let back: Facts = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
    assert_eq!(back, f);
    // A list from before has none, and writes none for a download without them.
    let item = crate::model::Item::new(
        1,
        url("https://files.test/a.zip"),
        PathBuf::from("a.zip"),
        crate::model::Category::General,
    );
    let json = serde_json::to_value(&item).unwrap();
    assert!(json.get("safety").is_none(), "{json}");
}
