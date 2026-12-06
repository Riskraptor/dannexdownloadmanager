//! A choice made by its key (a row of the page's own list), before or after the look-up found
//! the video: the extension's `want`, as nmhost passes it on.

use super::*;
use mdm_ipc::{Command, VideoLookup, VideoPick};

/// A stream's manifest as yt-dlp sees it (named after its address), two qualities.
const STREAM: &str = r#"{"title": "master", "duration": 60, "formats": [
    {"format_id": "hls-2500", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "mp4a", "tbr": 2500},
    {"format_id": "hls-800", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "tbr": 800}]}"#;
const SRC: &str = "https://cdn.test/v/hls/master.m3u8";

fn look() -> VideoLookup {
    VideoLookup {
        address: SRC.into(),
        title: Some("A talk: in Lisbon".into()),
        store_id: None,
        prefetch: false,
        stream: false,
    }
}

fn sent(private: bool) -> Command {
    Command {
        referer: Some("https://videos.test/watch?v=1".into()),
        cookies: Some("a=1".into()),
        private,
        startup: true,
        ..Default::default()
    }
}

fn want(token: &str, key: &str) -> VideoPick {
    VideoPick {
        token: token.into(),
        choice: 0,
        want: Some(key.into()),
        store_id: None,
        now: false,
    }
}

fn answered(job: &Job, json: &str) {
    let v = mdm_tools::resolve::parse_looked(json.as_bytes()).unwrap();
    *lock(&job.found) = Found::of(Ok(v), false);
}

/// The key's own choice; else the nearest picture below it (the lowest above when none is);
/// a sound's conversion DDM doesn't offer: the original sound, when it is offered.
#[test]
fn a_key_finds_its_choice_or_the_nearest() {
    let v = mdm_tools::resolve::parse(STREAM.as_bytes()).unwrap();
    let choices = mdm_tools::resolve::choices(&v, false);
    let key = |want: &str| choice_for(&choices, want).and_then(|i| choices[i].key());
    assert_eq!(key("v720").as_deref(), Some("v720"));
    assert_eq!(key("v360").as_deref(), Some("v360"));
    assert_eq!(key("v1080").as_deref(), Some("v720"), "the highest below");
    assert_eq!(key("v480").as_deref(), Some("v360"));
    assert_eq!(
        key("v144").as_deref(),
        Some("v360"),
        "none below: the lowest above"
    );
    assert_eq!(key("mp3-320"), None, "no sound alone here");
    assert_eq!(key("junk"), None);
}

/// Picked by its key while the look-up looks: waiting, the look-up forgotten as a token (the
/// menu's question about it is over), its thread's answer taken once it comes; a list or a
/// failure said so.
#[test]
fn a_choice_by_its_key_waits_for_its_look_up() {
    let mut l = Lookups::default();
    let now = Instant::now();
    let job = l.begin(&look(), &sent(false), false, now).unwrap();
    // The extension sends a key only to an app that says it takes one.
    assert_eq!(l.poll(&job.token, now).early, Some(true));
    // Another window's, or another store's: refused.
    assert!(l.take(&want(&job.token, "v720"), true, now).is_none());
    let Some(Pick::Waiting(w)) = l.take(&want(&job.token, "v1080"), false, now) else {
        panic!("waiting");
    };
    assert_eq!(l.poll(&job.token, now).state, lookup::GONE, "taken once");
    assert_eq!((w.address.as_str(), w.want.as_str()), (SRC, "v1080"));
    assert_eq!(w.context.cookies.as_deref(), Some("a=1"));
    assert_eq!(w.ext_guess(), "mp4");
    assert!(w.settled().is_none(), "still looking");
    answered(&job, STREAM);
    let Some(Ok(p)) = w.settled() else {
        panic!("found");
    };
    assert_eq!(p.choice.selector, "b[height=720]", "the nearest to 1080p");
    assert_eq!(p.address, SRC);
    // Ended otherwise.
    let job = l.begin(&look(), &sent(false), false, now).unwrap();
    let Some(Pick::Waiting(w)) = l.take(&want(&job.token, "audio"), false, now) else {
        panic!("waiting");
    };
    assert_eq!(w.ext_guess(), "m4a");
    *lock(&job.found) = Found::List;
    assert_eq!(w.settled().unwrap().unwrap_err(), Unsettled::List);
    *lock(&job.found) = Found::Failed("ERROR: Unsupported URL: x".into());
    let Some(Err(Unsettled::Failed(why))) = w.settled() else {
        panic!("failed");
    };
    assert!(!why.is_empty());
}

/// Picked by its key once found: that choice at once (by its key, not by its place); by its
/// place as before when no key came.
#[test]
fn a_choice_by_its_key_once_found_is_taken_at_once() {
    let mut l = Lookups::default();
    let now = Instant::now();
    let job = l.begin(&look(), &sent(false), false, now).unwrap();
    answered(&job, STREAM);
    let Some(Pick::Ready(p)) = l.take(&want(&job.token, "v360"), false, now) else {
        panic!("ready");
    };
    assert_eq!(p.choice.selector, "b[height=360]");
    let job = l.begin(&look(), &sent(false), false, now).unwrap();
    answered(&job, STREAM);
    let by_place = VideoPick {
        token: job.token.clone(),
        choice: 1,
        want: None,
        store_id: None,
        now: false,
    };
    let Some(Pick::Ready(p)) = l.take(&by_place, false, now) else {
        panic!("ready");
    };
    assert_eq!(p.choice.selector, "b[height=360]");
    // A key nothing fits: refused (the menu offers the window then).
    let job = l.begin(&look(), &sent(false), false, now).unwrap();
    answered(&job, STREAM);
    assert!(l.take(&want(&job.token, "mp3-320"), false, now).is_none());
}

/// Download File Info opens at once for a choice still waiting: as the one file, the page's
/// title naming it already, no download possible yet; the look-up's answer then makes it the
/// choice's window, named and sized as one picked once found.
#[test]
fn download_file_info_opens_at_once_and_fills_in() {
    use crate::videodlg::{VideoDialog, VideoOut};
    let mut l = Lookups::default();
    let now = Instant::now();
    let folder = std::env::temp_dir().join("ddm-early-test").join("Video");
    let job = l.begin(&look(), &sent(false), false, now).unwrap();
    let Some(p) = l.take(&want(&job.token, "v720"), false, now) else {
        panic!("taken");
    };
    let mut dlg = VideoDialog::for_page(folder.clone(), p.address(), p.context().clone()).chosen(p);
    assert!(dlg.is_single(), "the one file at once");
    assert!(dlg.added().is_none(), "nothing to add yet");
    let ctx = egui::Context::default();
    dlg.take_waiting(&ctx);
    assert!(
        dlg.is_single() && dlg.added().is_none(),
        "still getting the address"
    );
    answered(&job, STREAM);
    dlg.take_waiting(&ctx);
    let Some(VideoOut::One(add)) = dlg.added() else {
        panic!("one video");
    };
    assert_eq!(add.selector, "b[height=720]");
    assert_eq!(add.dest, folder.join("A talk - in Lisbon.mp4"));
    assert_eq!(add.context.cookies.as_deref(), Some("a=1"));
    assert!(add.preloaded.is_some(), "the look-up's answer goes with it");
    // A failure: said in the window, still the one file.
    let job = l.begin(&look(), &sent(false), false, now).unwrap();
    let p = l.take(&want(&job.token, "v720"), false, now).unwrap();
    let mut dlg = VideoDialog::for_page(folder.clone(), p.address(), p.context().clone()).chosen(p);
    *lock(&job.found) = Found::Failed("ERROR: Unsupported URL: x".into());
    dlg.take_waiting(&ctx);
    assert!(dlg.is_single() && dlg.added().is_none());
}
