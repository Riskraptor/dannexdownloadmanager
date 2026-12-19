use super::*;

fn how() -> How {
    How {
        selector: "bv*+ba/b".into(),
        ext: "mp4".into(),
        category: Category::Video,
        subs: Subs::wanted(&["hr".into()], true, false),
        start_now: true,
    }
}

fn tag(batch: u64, missing: &[&str]) -> Tag {
    Tag {
        batch,
        missing: missing.iter().map(|m| (*m).to_owned()).collect(),
    }
}

fn job(s: &mut Store, batch: u64, title: &str) -> u64 {
    s.push(
        batch,
        format!("https://list.example/{title}"),
        title.into(),
        PathBuf::from("Channel").join(title),
        true,
        how(),
    );
    s.jobs.last().unwrap().id
}

#[test]
fn files_are_numbered_by_their_place() {
    assert_eq!(numbered(3, 6, "Title"), "03 - Title");
    assert_eq!(numbered(3, 250, "Title"), "003 - Title");
    // Past the size the site said (videos added since).
    assert_eq!(numbered(120, 12, "Title"), "120 - Title");
}

/// What is left to read survives DDM's closing, with where it was; the ids go on after it.
#[test]
fn lists_left_to_read_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data").join("playlists.json");
    let mut s = Store::load(&path);
    let b = s.begin(" A channel ");
    let one = job(&mut s, b, "one");
    let two = job(&mut s, b, "two");
    s.read(one);
    s.added(b, 5, 1);
    assert!(s.broke_off(two, 121, "refused", 1000));
    s.downloaded(&tag(b, &[]), "youtube:a".into(), false, "a.mp4".into());
    write(&path, &s.encode().unwrap()).unwrap();

    let mut back = Store::load(&path);
    assert_eq!(back.jobs.len(), 1);
    assert_eq!(
        (back.jobs[0].next, back.jobs[0].title.as_str()),
        (121, "two")
    );
    assert_eq!(back.jobs[0].how, how());
    let was = back.batch(b).unwrap();
    assert_eq!(
        (was.title.as_str(), was.added, was.there),
        ("A channel", 5, 1)
    );
    assert_eq!(back.files("youtube:a", false).count(), 1);
    assert!(back.begin("next") > two);

    // A broken file is kept aside, never written over unread.
    std::fs::write(&path, "{ not json").unwrap();
    assert!(Store::load(&path).idle());
    assert!(path.with_extension("json.bad").exists());
}

/// A site that refuses is asked again later, from where it stopped; given up after a few
/// tries that brought nothing, and said so.
#[test]
fn a_list_broken_off_goes_on_later() {
    let mut s = Store::default();
    let b = s.begin("A channel");
    let one = job(&mut s, b, "one");
    let two = job(&mut s, b, "two");
    assert_eq!(s.due(0).map(|j| j.id), Some(one));
    assert!(s.broke_off(one, 1, "refused", 1000));
    assert_eq!(s.due(1000).map(|j| j.id), Some(two), "the others go on");
    s.read(two);
    assert_eq!(s.due(1000).map(|j| j.id), None);
    let at = s.next_at().unwrap();
    assert!(at > 1000 && s.due(at).map(|j| j.id) == Some(one));
    // Something came: the tries start again.
    assert!(s.broke_off(one, 40, "refused", 2000));
    assert_eq!(s.jobs[0].next, 40);
    for _ in 1..TRY_AGAIN.len() {
        assert!(s.broke_off(one, 40, "refused", 3000));
    }
    assert!(!s.broke_off(one, 40, "refused", 4000), "given up");
    assert!(s.jobs.is_empty());
    let over = s.ended(&HashSet::new());
    assert_eq!(over.len(), 1);
    let said = end_text(&over[0], 0).unwrap();
    assert!(said.contains("one") && said.contains("refused"), "{said}");
}

/// A list longer than DDM lists ends as far as that, and says so.
#[test]
fn a_list_cut_short_says_so() {
    let mut s = Store::default();
    let b = s.begin("A channel");
    let id = job(&mut s, b, "all");
    s.added(b, 20_000, 0);
    s.cut_short(id, "only the first".into());
    assert!(s.jobs.is_empty());
    let said = end_text(&s.ended(&HashSet::new())[0], 0).unwrap();
    assert!(said.contains("all") && said.contains("only the first"));
}

/// The count of videos without their subtitles is told once every one of them has ended.
#[test]
fn missing_subtitles_are_counted_to_the_end() {
    let mut s = Store::default();
    let b = s.begin("A playlist");
    s.added(b, 6, 0);
    let open = HashSet::from([b]);
    assert!(s.ended(&open).is_empty(), "videos of it are still to come");
    for (i, missing) in [
        &[][..],
        &["Croatian"],
        &[],
        &["Croatian", "French"],
        &[],
        &[],
    ]
    .iter()
    .enumerate()
    {
        let file = PathBuf::from(format!("{i}.mp4"));
        s.downloaded(&tag(b, missing), format!("youtube:{i}"), false, file);
    }
    let over = s.ended(&HashSet::new());
    assert_eq!(over.len(), 1);
    assert_eq!((over[0].missing, over[0].added), (2, 6));
    let said = end_text(&over[0], 1).unwrap();
    assert!(said.starts_with("A playlist\n"), "{said}");
    assert!(said.contains("2 of 6"), "{said}");
    assert!(said.contains("Croatian, French"), "{said}");
    assert!(said.contains("1 of 6"), "{said}");
    assert!(s.idle() && s.ended(&HashSet::new()).is_empty(), "told once");
    // All well: nothing to say.
    let b = s.begin("Another");
    s.added(b, 1, 0);
    assert_eq!(end_text(&s.ended(&HashSet::new())[0], 0), None);
}

/// What was downloaded is found by the video, the sound apart from the picture, and the
/// oldest is forgotten first.
#[test]
fn downloaded_videos_are_remembered() {
    let mut s = Store::default();
    let t = tag(0, &[]);
    for _ in 0..2 {
        s.downloaded(&t, "youtube:a".into(), false, "x/a.mp4".into());
    }
    s.downloaded(&t, "youtube:a".into(), true, "x/a.mp3".into());
    assert_eq!(s.files("youtube:a", false).count(), 1, "once");
    assert_eq!(
        s.files("youtube:a", true).next(),
        Some(Path::new("x/a.mp3"))
    );
    assert_eq!(s.files("youtube:b", false).count(), 0);
    for i in 0..KEEP_DONE {
        s.downloaded(&t, format!("youtube:{i}"), false, format!("{i}.mp4").into());
    }
    assert!(s.done.len() <= KEEP_DONE);
    assert_eq!(s.files("youtube:a", false).count(), 0);
    let last = format!("youtube:{}", KEEP_DONE - 1);
    assert_eq!(s.files(&last, false).count(), 1);
}
