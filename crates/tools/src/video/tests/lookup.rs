//! The quality chosen and the file found, the browser menu's look-up and the look-ups kept, the
//! output template.

use super::*;

/// #94: a window's choice falls back to the nearest quality below it, then to the best;
/// choices without a height (audio, "b") have no fallback; the selector is swapped in place.
#[test]
fn a_missing_quality_falls_back_to_the_nearest_below() {
    assert_eq!(
        relaxed("bv*[height=1080]+ba/b[height=1080]").as_deref(),
        Some(
            "bv*[height<=1080]+ba/b[height<=1080]/bv*[protocol!*=m3u8]+ba[audio_channels<=?2]/bv*[protocol!*=m3u8]+ba/bv*+ba[audio_channels<=?2]/bv*+ba/bv*"
        )
    );
    assert_eq!(relaxed("ba/b"), None);
    assert_eq!(relaxed("b"), None);
    let ours: Vec<String> = ["-f", "bv*[height=720]+ba/b[height=720]", "-o", "x"]
        .map(String::from)
        .to_vec();
    assert_eq!(selector_of(&ours), Some("bv*[height=720]+ba/b[height=720]"));
    assert_eq!(
        with_selector(&ours, "b"),
        ["-f", "b", "-o", "x"].map(String::from)
    );
}

/// #79: the saved file found by our own output name: the media file, not its subtitles,
/// its unfinished part or another video's file; `%` in a title as it was written.
#[test]
fn the_saved_file_is_found_by_its_name() {
    let dir = tempfile::tempdir().unwrap();
    for f in [
        "Şirin 100% ğüş.mp4",
        "Şirin 100% ğüş.ru.srt",
        "Şirin 100% ğüş.f137.mp4.part",
        "Other.mp4",
    ] {
        std::fs::write(dir.path().join(f), b"x").unwrap();
    }
    let template = dir
        .path()
        .join(format!("{}.%(ext)s", template_text("Şirin 100% ğüş")));
    let ours: Vec<String> = vec!["-o".into(), template.to_string_lossy().into_owned()];
    assert_eq!(
        saved_by_name(&ours)
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy(),
        "Şirin 100% ğüş.mp4"
    );
    let none: Vec<String> = vec![
        "-o".into(),
        dir.path()
            .join("Missing.%(ext)s")
            .to_string_lossy()
            .into_owned(),
    ];
    assert_eq!(saved_by_name(&none), None);
}

/// A2: the quality menu's look-up is taken for the very choice it offered only (its selector
/// under the same label, merged or not as the menu had it), and waited for while it's being
/// made, never past its time or a Stop. Too big to keep: none. Nothing of it in `Debug`.
#[test]
fn the_menus_look_up_serves_its_own_choice_only() {
    const PAGE: &str = r#"{"title": "T", "duration": 10, "formats": [
            {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "tbr": 500}]}"#;
    let page = PAGE.as_bytes();
    assert!(offered(page, "b[height=360]", "360p MP4", false).is_some());
    assert!(offered(page, "b[height=720]", "720p MP4", false).is_none());
    assert!(offered(page, "b[height=360]", "360p WEBM", false).is_none());
    assert!(offered(page, "b[height=360]", "360p MP4", true).is_none());
    assert!(offered(page, "bv*[height=360]+ba/b[height=360]", "360p MP4", true).is_some());
    assert!(offered(b"not json", "b", "b", false).is_none());

    let slot = InfoSlot::new(Instant::now());
    let filler = slot.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        filler.fill(page.to_vec(), Some(proc::Cookieless::NoFormat));
    });
    let (json, without) = slot
        .wait(Instant::now() + Duration::from_secs(10), || false)
        .unwrap();
    assert_eq!(
        (json.as_slice(), without),
        (page, Some(proc::Cookieless::NoFormat))
    );
    slot.fail();
    assert!(slot.wait(Instant::now(), || false).is_some(), "kept");
    assert_eq!(format!("{slot:?}"), "InfoSlot");

    let pending = InfoSlot::new(Instant::now());
    let at = Instant::now();
    assert!(
        pending
            .wait(at + Duration::from_millis(200), || false)
            .is_none()
    );
    assert!(at.elapsed() >= Duration::from_millis(200));
    assert!(
        pending
            .wait(at + Duration::from_secs(60), || true)
            .is_none(),
        "stopped"
    );
    assert!(pending.pending());
    pending.fail();
    assert!(!pending.pending());

    let big = InfoSlot::new(Instant::now());
    big.fill(vec![b' '; INFO_MAX + 1], None);
    assert!(!big.pending());
    assert!(
        big.wait(Instant::now() + Duration::from_secs(1), || false)
            .is_none()
    );
}

/// All the look-ups kept together stay within their budget: the oldest answers are let go
/// (their downloads look the page up afresh); one no longer kept anywhere counts no more.
#[test]
fn look_ups_kept_have_a_budget_together() {
    let pool = Kept::new(100);
    let now = Instant::now();
    let kept = |n: usize| {
        let slot = InfoSlot::counted_in(now, pool.clone());
        slot.fill(vec![b' '; n], None);
        slot
    };
    let has = |s: &InfoSlot| s.wait(Instant::now(), || false).is_some();
    let (a, b) = (kept(40), kept(40));
    assert!(has(&a) && has(&b));
    let c = kept(40);
    assert!(!has(&a), "the oldest let go");
    assert!(has(&b) && has(&c));
    assert!(!a.pending(), "not waited for either");
    // Dropped: its 40 bytes are free.
    drop(b);
    let d = kept(40);
    assert!(has(&c) && has(&d));
    // One bigger than the rest together: the others go, it stays.
    let e = kept(90);
    assert!(!has(&c) && !has(&d) && has(&e));
    // The process's own pool: INFO_TOTAL.
    assert_eq!(Kept::shared().limit, INFO_TOTAL);
}

#[test]
fn percent_signs_in_titles_stay_text() {
    assert_eq!(template_text("100% fun"), "100%% fun");
}
