//! DDM's choice of formats against yt-dlp's own on recorded pages (`tests/fixtures/video`):
//! YouTube's (a picture and its sound apart, HLS, a 5.1 sound), a site of files that carry their
//! sound, an HLS-only one, a live broadcast, a sound-only site and a page that is one file;
//! and a real YouTube page (`youtube_real`, recorded 2026-12-06, its links replaced: H.264,
//! VP9, AV1 and their HDR, up to 2160p).
//! `choices.tsv` holds what yt-dlp chose for each (see its first line); `helper_agrees` asks a
//! helper again (`MDM_YTDLP`).

use super::*;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/video");

fn page(name: &str) -> Value {
    let text = std::fs::read_to_string(format!("{FIXTURES}/{name}.json")).expect("a fixture");
    serde_json::from_str(&text).expect("json")
}

/// A row of `choices.tsv`: page, whether ffmpeg merges, the selector, yt-dlp's formats (`-` for
/// none: "Requested format is not available"), and the file's extension.
struct Row {
    page: String,
    merge: bool,
    selector: String,
    ids: Option<String>,
    ext: Option<String>,
}

fn rows() -> Vec<Row> {
    let text = std::fs::read_to_string(format!("{FIXTURES}/choices.tsv")).expect("choices.tsv");
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            let opt = |s: &str| (s != "-").then(|| s.to_owned());
            Row {
                page: c[0].into(),
                merge: c[1] == "1",
                selector: c[2].into(),
                ids: opt(c[3]),
                ext: c.get(4).and_then(|e| opt(e)),
            }
        })
        .collect()
}

/// Every recorded choice, DDM's the same: the same formats, the same file type, and nothing left
/// to the helper (DDM sends only selectors it reads).
#[test]
fn ddm_chooses_as_the_helper_did() {
    let rows = rows();
    assert!(rows.len() > 500, "{} rows", rows.len());
    let mut pages = std::collections::HashMap::new();
    let mut wrong = Vec::new();
    for r in &rows {
        let p = pages.entry(r.page.clone()).or_insert_with(|| page(&r.page));
        let got = match select(p, &r.selector) {
            Ok(s) => s,
            Err(Undecided(why)) => {
                wrong.push(format!("{} {}: undecided ({why})", r.page, r.selector));
                continue;
            }
        };
        let ext = match &got {
            Selected::Unavailable => None,
            Selected::One(f) => text(f, "ext").map(str::to_owned),
            Selected::Merged(_) if r.merge => Some("mp4".to_owned()),
            // Without ffmpeg yt-dlp names a merge's type itself: DDM leaves that to it.
            Selected::Merged(_) => r.ext.clone(),
        };
        if got.ids() != r.ids || ext != r.ext {
            wrong.push(format!(
                "{} merge={} {}: DDM {:?} .{:?}, the helper {:?} .{:?}",
                r.page,
                r.merge,
                r.selector,
                got.ids(),
                ext,
                r.ids,
                r.ext
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        rows.len(),
        wrong.join("\n")
    );
}

/// The choices the browser's quality menu offers, each chosen by DDM as the download asks for it
/// (`files_first`, `stereo_first`): on YouTube a picture file and the stereo sound, never its HLS
/// or its 5.1; a page whose best is one file, that file.
#[test]
fn the_menus_choices_on_youtube() {
    let yt = page("youtube");
    let ask = |s: &str| {
        select(
            &yt,
            &crate::resolve::stereo_first(&crate::resolve::files_first(s)),
        )
        .unwrap()
        .ids()
    };
    assert_eq!(
        ask("bv*[height=1080]+ba/b[height=1080]").as_deref(),
        Some("399+251")
    );
    assert_eq!(
        ask("bv*[height=360]+ba/b[height=360]").as_deref(),
        Some("396+251")
    );
    assert_eq!(ask("b[height=360]").as_deref(), Some("18"));
    assert_eq!(ask("ba").as_deref(), Some("251"));
    // Not offered: nothing (the run then tries the nearest quality below).
    assert_eq!(ask("bv*[height=2160]+ba/b[height=2160]"), None);
    // The menu's sizes are those of the very formats the download takes.
    let v = crate::resolve::parse(yt.to_string().as_bytes()).unwrap();
    let c = crate::resolve::choices(&v, true);
    let hd = c
        .iter()
        .find(|c| c.selector.contains("height=1080"))
        .unwrap();
    let size = |id: &str| {
        yt["formats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["format_id"] == id)
            .and_then(|f| f["filesize"].as_u64())
            .unwrap()
    };
    assert_eq!(hd.size, Some(size("399") + size("251")));
}

#[test]
fn hls_alone_and_live() {
    let hls = page("hls_only");
    let one = |p: &Value, s: &str| select(p, s).unwrap().ids();
    // No file before HLS there: the HLS stream itself.
    let sel = crate::resolve::files_first("bv*[height=720]+ba/b[height=720]");
    assert_eq!(one(&hls, &sel).as_deref(), Some("hls-3000"));
    let live = page("live");
    assert_eq!(one(&live, "b").as_deref(), Some("95"));
}

#[test]
fn the_selectors_ddm_reads() {
    assert!(parse("bv*[height<=?1080][protocol!*=m3u8]+ba[audio_channels<=?2]/b").is_ok());
    assert!(parse("best[ext='mp4']").is_ok());
    for odd in [
        "(bv+ba)/b",
        "bv,ba",
        "b[format_id~=a]",
        "b[filesize<50M]",
        "mp4",
        "all",
        "b[height<=]",
    ] {
        assert!(select(&page("youtube"), odd).is_err(), "{odd}");
    }
    // Not best/worst: a format's id.
    assert_eq!(kind("bad").unwrap(), Kind::Id("bad".into()));
    assert_eq!(
        kind("bv*.2").unwrap(),
        Kind::Best {
            best: true,
            of: Some('v'),
            any: true,
            nth: 2
        }
    );
}

/// A format yt-dlp would test over the network first ("maybe" protected): the helper's.
#[test]
fn a_maybe_protected_format_is_the_helpers() {
    let mut p = page("progressive");
    p["formats"][0]["has_drm"] = "maybe".into();
    assert!(select(&p, "b").is_err());
    // A protected one is left out, as yt-dlp leaves it out.
    let mut p = page("progressive");
    p["formats"][2]["has_drm"] = true.into();
    assert_eq!(select(&p, "b").unwrap().ids().as_deref(), Some("480p"));
}

/// `MDM_YTDLP=<yt-dlp> cargo test -p mdm-tools helper_agrees -- --ignored --nocapture`: every row
/// of `choices.tsv` asked of that helper again, offline (`--load-info-json`), and compared with
/// DDM's (a new helper version that chooses otherwise shows here).
#[test]
#[ignore]
fn helper_agrees() {
    let exe = std::env::var("MDM_YTDLP").expect("MDM_YTDLP: a yt-dlp to ask");
    let dir = std::env::temp_dir().join("ddm-select-check");
    let mut differ = 0;
    for r in rows() {
        let mut cmd = std::process::Command::new(&exe);
        cmd.args(["--ignore-config", "--no-warnings", "--load-info-json"])
            .arg(format!("{FIXTURES}/{}.json", r.page))
            .args(["-f", &r.selector, "-o"])
            .arg(dir.join("Talk.%(ext)s"))
            .args(["-O", "%(format_id)s %(ext)s", "--hls-prefer-native"]);
        if r.merge {
            cmd.args(["--merge-output-format", "mp4"]);
        }
        let out = cmd.output().expect("the helper ran");
        let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        let helper = said
            .split_once(' ')
            .map(|(i, e)| (i.to_owned(), e.to_owned()));
        let p = page(&r.page);
        let ddm = select(&p, &r.selector).map(|s| s.ids());
        let same = match (&helper, &ddm) {
            (Some((ids, _)), Ok(Some(d))) => ids == d,
            (None, Ok(None)) => true,
            _ => false,
        };
        if !same {
            differ += 1;
            println!("{} {}: helper {helper:?}, DDM {ddm:?}", r.page, r.selector);
        }
    }
    assert_eq!(differ, 0);
}
