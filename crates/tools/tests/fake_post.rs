//! A post's photos and videos (`mdm_tools::post::look`) against a fake yt-dlp and a fake
//! gallery-dl at once: a post of several (photos and a video, in the post's order, the video
//! yt-dlp's), one photo, nothing (and a post that needs signing in), a post yt-dlp alone reads as
//! a list of videos (each marked by its place), a look-up stopped. No network.
//!
//! One program, two roles (no test harness, `harness = false`):
//! - run as `fake-ytdlp[.exe]` or `fake-gallery-dl[.exe]` (copies of itself): that helper, as far
//!   as a post's look-up drives it (`post.json` beside it says what each answers);
//! - run plainly (`cargo test`): it runs the checks.

use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use mdm_tools::post::{Choice, Helpers, How, Kind, Post, look, look_streaming};
use serde_json::{Value, json};

const PAGE: &str = "https://x.com/nightsky/status/1800000000000000000";

fn main() -> ExitCode {
    let me = std::env::current_exe().expect("own path");
    let name = me.file_stem().map(|s| s.to_string_lossy().into_owned());
    match name.as_deref() {
        Some("fake-ytdlp") => return fake("ytdlp"),
        Some("fake-gallery-dl") => return fake("gallery"),
        _ => {}
    }
    if listed("fake_post") {
        return ExitCode::SUCCESS;
    }
    checks(&me);
    println!("fake_post: ok");
    ExitCode::SUCCESS
}

/// Asked to list its tests (`--list --format terse`, as cargo-nextest asks; with `--ignored`, the
/// ignored ones): this whole program is one test, `name`. Anything else runs the checks.
fn listed(name: &str) -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.iter().any(|a| a == "--list") {
        return false;
    }
    if !args.iter().any(|a| a == "--ignored") {
        println!("{name}: test");
    }
    true
}

/// A helper as a post's look-up drives it: `post.json` beside it says, for `role`, what it
/// prints (`{role}`: JSON, printed as it is), what it says on its error output
/// (`{role}_error`) and how it ends (`{role}_exit`). Its arguments are written to
/// `{role}-args.json`.
fn fake(role: &str) -> ExitCode {
    let home = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_owned))
        .expect("the fake's folder");
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::fs::write(
        home.join(format!("{role}-args.json")),
        json!(args).to_string(),
    )
    .unwrap();
    // gallery-dl's version, asked when it is chosen in Helpers (not by a look-up).
    if args.iter().any(|a| a == "--version") {
        println!("1.30.0");
        return ExitCode::SUCCESS;
    }
    let text = std::fs::read_to_string(home.join("post.json")).expect("post.json");
    let post: Value = serde_json::from_str(&text).expect("post.json is JSON");
    if let Some(ms) = post.get(format!("{role}_sleep_ms")).and_then(Value::as_u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    if let Some(out) = post.get(role).filter(|v| !v.is_null()) {
        println!("{out}");
    }
    if let Some(e) = post.get(format!("{role}_error")).and_then(Value::as_str) {
        eprintln!("{e}");
    }
    ExitCode::from(
        post.get(format!("{role}_exit"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as u8,
    )
}

/// Both fakes in a folder of their own, answering as `post` says.
fn helpers(me: &Path, dir: &Path, post: &Value, ytdlp: bool, gallery: bool) -> Helpers {
    std::fs::write(dir.join("post.json"), post.to_string()).unwrap();
    let copy = |name: &str| {
        let exe = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(me, &exe).expect("copy the fake");
        exe
    };
    Helpers {
        ytdlp: ytdlp.then(|| copy("fake-ytdlp")),
        gallery_dl: gallery.then(|| mdm_tools::Installed {
            version: "1.30.0".into(),
            exe: copy("fake-gallery-dl"),
        }),
    }
}

fn looked(me: &Path, post: Value, ytdlp: bool, gallery: bool) -> Post {
    let dir = tempfile::tempdir().unwrap();
    let h = helpers(me, dir.path(), &post, ytdlp, gallery);
    look(&h, PAGE, &Default::default(), &AtomicBool::new(false))
}

/// yt-dlp's answer for one video on the post's page.
fn one_video() -> Value {
    json!({
        "_type": "video", "id": "1800000000000000000", "title": "Night Sky - Moon over the lake",
        "webpage_url": PAGE, "uploader": "Night Sky", "duration": 31.0,
        "thumbnail": "https://pbs.example/thumb.jpg",
        "formats": [{"format_id": "hls-720", "url": "https://video.example/720.m3u8",
                     "ext": "mp4", "height": 720, "filesize_approx": 2400000}],
    })
}

fn checks(me: &Path) {
    // A post of several: gallery-dl's photos and its video in the post's order, the video
    // yt-dlp's (its qualities), named after the post; both helpers run, each with what a
    // post's look-up asks.
    let mixed = json!({
        "gallery": [
            [2, {"author": {"name": "Night Sky", "nick": "nightsky"},
                 "content": "Moon over the lake\nmore words #moon https://t.co/x"}],
            [3, "https://pbs.example/1.jpg", {"extension": "jpg",
                "_http_headers": {"Referer": "https://x.com/"}}],
            [3, "https://video.example/v.mp4", {"extension": "mp4"}],
            [3, "https://pbs.example/2.png", {"extension": "png"}],
        ],
        "ytdlp": one_video(),
    });
    let dir = tempfile::tempdir().unwrap();
    let h = helpers(me, dir.path(), &mixed, true, true);
    let post = look(&h, PAGE, &Default::default(), &AtomicBool::new(false));
    assert_eq!(post.choice(), Choice::Several);
    let kinds: Vec<(Kind, How)> = post.items.iter().map(|i| (i.kind, i.how)).collect();
    assert_eq!(
        kinds,
        [
            (Kind::Photo, How::File),
            (Kind::Video, How::Video),
            (Kind::Photo, How::File)
        ]
    );
    assert_eq!(post.items[0].header("referer"), Some("https://x.com/"));
    assert_eq!(post.items[1].url, PAGE);
    assert_eq!(post.name(), "Night Sky - Moon over the lake");
    assert_eq!(post.file_name(2), "Night Sky - Moon over the lake-3.png");
    assert!(!post.sign_in);
    let args = |role: &str| -> Vec<String> {
        let text = std::fs::read_to_string(dir.path().join(format!("{role}-args.json"))).unwrap();
        serde_json::from_str(&text).unwrap()
    };
    let y = args("ytdlp");
    assert!(y.contains(&"-J".to_owned()) && y.contains(&"--flat-playlist".to_owned()));
    assert_eq!(y.last().map(String::as_str), Some(PAGE));
    let g = args("gallery");
    assert!(g.contains(&"-j".to_owned()), "{g:?}");
    assert!(
        g.windows(2).any(|w| w[0] == "--range" && w[1] == "1-500"),
        "{g:?}"
    );
    assert_eq!(g.last().map(String::as_str), Some(PAGE));

    // One photo, no video (yt-dlp says so as an error): the usual Download File Info.
    let one = looked(
        me,
        json!({
            "gallery": [[3, "https://pbs.example/only.jpg", {"extension": "jpg"}]],
            "ytdlp_error": "ERROR: [twitter] 1800000000000000000: No video could be found in this tweet",
            "ytdlp_exit": 1,
        }),
        true,
        true,
    );
    assert!(
        matches!(one.choice(), Choice::OneFile(i) if i.url == "https://pbs.example/only.jpg"),
        "{one:?}"
    );

    // One video, gallery-dl's as a `ytdl:` address and yt-dlp's: the usual Download video.
    let video = looked(
        me,
        json!({
            "gallery": [[3, format!("ytdl:{PAGE}"), {"extension": "mp4"}]],
            "ytdlp": one_video(),
        }),
        true,
        true,
    );
    assert!(
        matches!(video.choice(), Choice::OneVideo(i) if i.url == PAGE),
        "{video:?}"
    );

    // Nothing, and the sites' words for a sign-in: said so (the browser's cookies).
    let private = looked(
        me,
        json!({
            "gallery": [[-1, {"error": "AuthorizationError", "message": "Login required"}]],
            "ytdlp_error": "ERROR: [instagram] DAbc: Requested content is not available, rate-limit reached or login required. Use --cookies-from-browser",
            "ytdlp_exit": 1,
        }),
        true,
        true,
    );
    assert_eq!(private.choice(), Choice::Nothing);
    assert!(private.sign_in, "{:?}", private.notes);

    // Nothing at all (neither found anything, nothing said of a sign-in).
    let empty = looked(
        me,
        json!({
            "gallery": [],
            "ytdlp_error": "ERROR: Unsupported URL: https://x.com/nightsky/status/1800000000000000000",
            "ytdlp_exit": 1,
        }),
        true,
        true,
    );
    assert_eq!(empty.choice(), Choice::Nothing);
    assert!(!empty.sign_in);

    // yt-dlp alone (gallery-dl missing): a carousel of videos on one page, each marked by its
    // place, so each downloads on its own.
    let carousel = looked(
        me,
        json!({
            "ytdlp": {"_type": "playlist", "id": "DAbc", "title": "Post by nightsky",
                      "uploader": "nightsky", "webpage_url": PAGE, "entries": [
                {"_type": "video", "id": "a", "webpage_url": PAGE, "formats": [{"url": "https://v/1"}]},
                {"_type": "video", "id": "b", "webpage_url": PAGE, "formats": [{"url": "https://v/2"}]},
            ]},
        }),
        true,
        false,
    );
    let pages: Vec<&str> = carousel.items.iter().map(|i| i.url.as_str()).collect();
    assert_eq!(
        pages,
        [
            format!("{PAGE}#ddm-item=1").as_str(),
            format!("{PAGE}#ddm-item=2").as_str()
        ]
    );
    assert!(
        carousel
            .notes
            .iter()
            .any(|n| n.contains("the gallery helper isn't installed"))
    );

    // Facebook's words for a post only people signed in see ("No video found. Check if this
    // post is accessible in your browser without being logged-in"), the gallery helper unable to
    // read it either: said as a sign-in, not as a failure.
    let no_video = "ERROR: [facebook] 122159867835210457: No video found. Check if this post is accessible in your browser without being logged-in. If it is not, then use --cookies-from-browser or --cookies for the authentication.";
    let walled = looked(
        me,
        json!({
            "gallery": [[-1, {"error": "KeyError", "message": "'fbid'"}]],
            "ytdlp_error": no_video,
            "ytdlp_exit": 1,
        }),
        true,
        true,
    );
    assert_eq!(walled.choice(), Choice::Nothing);
    assert!(walled.sign_in, "{:?}", walled.notes);
    // The same words for a post of photos the gallery helper read: its photos, no sign-in.
    let photos = looked(
        me,
        json!({
            "gallery": [[3, "https://scontent.example/1.jpg", {"extension": "jpg"}],
                        [3, "https://scontent.example/2.jpg", {"extension": "jpg"}]],
            "ytdlp_error": no_video,
            "ytdlp_exit": 1,
        }),
        true,
        true,
    );
    assert_eq!(photos.items.len(), 2);
    assert!(!photos.sign_in);
    // Read, and nothing in it (words only): no sign-in either.
    let words = looked(
        me,
        json!({"gallery": [], "ytdlp_error": no_video, "ytdlp_exit": 1}),
        true,
        true,
    );
    assert_eq!(words.choice(), Choice::Nothing);
    assert!(!words.sign_in);

    // In turns: the photos are told as soon as the gallery helper has them, while yt-dlp still
    // looks; then the whole post.
    let slow_video = json!({
        "gallery": mixed["gallery"].clone(),
        "ytdlp": one_video(),
        "ytdlp_sleep_ms": 1500,
    });
    let dir = tempfile::tempdir().unwrap();
    let h = helpers(me, dir.path(), &slow_video, true, true);
    let began = std::time::Instant::now();
    let told = std::sync::Mutex::new(Vec::new());
    let post = look_streaming(
        &h,
        PAGE,
        &Default::default(),
        &AtomicBool::new(false),
        Vec::new(),
        &|part: &Post| told.lock().unwrap().push((began.elapsed(), part.clone())),
    );
    let told = told.into_inner().unwrap();
    assert_eq!(told.len(), 1, "{told:?}");
    let (at, part) = &told[0];
    let urls: Vec<&str> = part.items.iter().map(|i| i.url.as_str()).collect();
    assert_eq!(
        urls,
        ["https://pbs.example/1.jpg", "https://pbs.example/2.png"]
    );
    assert!(part.items.iter().all(|i| i.kind == Kind::Photo));
    assert_eq!(part.name(), "Night Sky - Moon over the lake");
    let whole = began.elapsed();
    assert!(
        *at + std::time::Duration::from_millis(1000) < whole,
        "the photos came at {at:?}, the post at {whole:?}"
    );
    eprintln!("fake_post: photos told after {at:?}, the whole post after {whole:?}");
    assert_eq!(post.items.len(), 3);
    // The videos first when yt-dlp is the quicker.
    let slow_photos = json!({
        "gallery": mixed["gallery"].clone(),
        "gallery_sleep_ms": 1500,
        "ytdlp": one_video(),
    });
    let dir = tempfile::tempdir().unwrap();
    let h = helpers(me, dir.path(), &slow_photos, true, true);
    let told = std::sync::Mutex::new(Vec::new());
    look_streaming(
        &h,
        PAGE,
        &Default::default(),
        &AtomicBool::new(false),
        Vec::new(),
        &|part: &Post| told.lock().unwrap().push(part.clone()),
    );
    let told = told.into_inner().unwrap();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].items.len(), 1);
    assert_eq!(told[0].items[0].kind, Kind::Video);

    // Stopped (the window closed): nothing kept.
    let dir = tempfile::tempdir().unwrap();
    let h = helpers(me, dir.path(), &mixed, true, true);
    let stopped = look(&h, PAGE, &Default::default(), &AtomicBool::new(true));
    assert!(stopped.items.is_empty());
}
