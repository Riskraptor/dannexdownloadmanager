//! The subtitles a stream's own manifest lists (`direct/captions.rs`): offered, fetched beside
//! its pieces, saved with the video.

use super::*;
use mdm_tools::video::{SubReason, Subs};

const ENGLISH: &str = "1\n00:00:01,000 --> 00:00:03,000\nThe first <i>line</i>.\n\n\
                       2\n00:00:05,000 --> 00:00:07,000\nAcross the border.\n\n\
                       3\n00:00:08,000 --> 00:00:10,000\nThe second line.\n\n\
                       4\n00:00:13,000 --> 00:00:14,000\nThe end.\n\n";

fn with_subs(
    rt: &tokio::runtime::Runtime,
    lab: &LabServer,
    id: &str,
    subs: Subs,
    dest: PathBuf,
) -> Progress {
    wait(&begin(rt, lab, id, "", subs, dest, None), 60)
}

/// The download of stream `id`, its subtitles as `subs` says; `more`: more of the lab's query.
fn begin(
    rt: &tokio::runtime::Runtime,
    lab: &LabServer,
    id: &str,
    more: &str,
    subs: Subs,
    dest: PathBuf,
    saved: Option<mdm_tools::direct::Saved>,
) -> VideoJob {
    let q = &format!("pieces=4&ext=ts&subs=1&once=0{more}");
    let manifest = lab.url(&format!("/tube/{id}/index.m3u8?{q}"));
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    let read = read(rt, &manifest, &page);
    let names: Vec<(String, String)> = (read.video().subtitles.into_iter())
        .map(|t| (t.code, t.name))
        .collect();
    let is = |c: &str, n: &str| (c.to_owned(), n.to_owned());
    assert_eq!(
        names,
        [
            is("en", "English"),
            is("de", "Deutsch"),
            is("fr", "Français")
        ],
        "what its player's menu shows"
    );
    VideoJob::begin_direct(
        DirectStart {
            manifest: url::Url::parse(&manifest).unwrap(),
            read: Some(read),
            selector: "b[height=720]".into(),
            asked: asked(&page),
            saved,
            ffmpeg: None,
            page: None,
            engine: engine(rt, 2),
            expected: None,
            subs,
        },
        move || dest,
    )
}

/// The languages ticked in the window are beside the video, made one file each; the one whose
/// files are gone costs nothing but itself, and is said.
#[test]
fn a_stream_s_own_subtitles_are_saved_with_it() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let out = tempfile::tempdir().unwrap();
    let subs = Subs {
        langs: vec!["en".into(), "de".into(), "fr".into()],
        ..Default::default()
    };
    let p = with_subs(&rt, &lab, "subs-a", subs, out.path().join("Talk.mp4"));
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    assert_eq!(
        std::fs::read(file).unwrap(),
        plain_tube(&rt, &lab, "subs-a", 4)
    );
    let beside = |code: &str| out.path().join(format!("Talk.{code}.srt"));
    assert_eq!(
        p.side_files,
        [beside("en"), beside("de")],
        "{:?}",
        log_of(&p)
    );
    assert_eq!(std::fs::read_to_string(beside("en")).unwrap(), ENGLISH);
    assert!(
        std::fs::read_to_string(beside("de"))
            .unwrap()
            .contains("Die erste Zeile.")
    );
    let failed: Vec<&str> = p.sub_problems.iter().map(|s| s.code.as_str()).collect();
    assert_eq!(failed, ["fr"]);
    assert_eq!(leftovers(out.path()), Vec::<String>::new());
    // Asked for as the player asks: the page as their Referer.
    let asked = requests(&lab, "/tube/subs-a/subs_en_0.vtt");
    assert_eq!(asked.len(), 1);
    assert!(
        asked[0]
            .referer
            .as_deref()
            .unwrap()
            .contains("/tube/_stream")
    );
}

/// The languages a person wants on every video are found in the stream's list; one it has
/// nothing in is said, as on a page.
#[test]
fn the_preferred_languages_are_found_in_a_stream_too() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let out = tempfile::tempdir().unwrap();
    let subs = Subs::wanted(&["de".into(), "hr".into()], true, false);
    let p = with_subs(&rt, &lab, "subs-b", subs, out.path().join("Talk.mp4"));
    assert!(matches!(p.state, State::Done(_)), "{:?}", log_of(&p));
    assert_eq!(p.side_files, [out.path().join("Talk.de.srt")]);
    let missing: Vec<(&str, &SubReason)> = (p.sub_problems.iter())
        .map(|s| (s.code.as_str(), &s.reason))
        .collect();
    assert_eq!(missing, [("hr", &SubReason::NotThere)]);
    assert!(requests(&lab, "/tube/subs-b/subs_en.m3u8").is_empty());
}

/// Stopped while its subtitles are waited for: nothing is put in place yet, and Resume makes the
/// one file of the pieces there, with its subtitles.
#[test]
fn a_stop_while_the_subtitles_come_leaves_it_to_go_on_with() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join("Talk.mp4");
    let subs = Subs {
        langs: vec!["en".into()],
        ..Default::default()
    };
    let (id, more) = ("subs-c", "&words=2500");
    let job = begin(&rt, &lab, id, more, subs.clone(), dest.clone(), None);
    let end = Instant::now() + Duration::from_secs(30);
    while !job.progress().finishing {
        assert!(Instant::now() < end, "{:?}", log_of(&job.progress()));
        std::thread::sleep(Duration::from_millis(20));
    }
    job.stop();
    let p = wait(&job, 30);
    assert_eq!(p.state, State::Stopped);
    let saved = p.saved.clone().expect("its streams kept for the download");
    std::thread::sleep(Duration::from_millis(500));
    let there = |dir: &Path| -> Vec<String> {
        let names = std::fs::read_dir(dir).unwrap().filter_map(Result::ok);
        let mut names: Vec<String> = names
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    let before = there(out.path());
    assert!(!before.iter().any(|n| n == "Talk.ts"), "{before:?}");
    let pieces = |n: u32| requests(&lab, &format!("/tube/{id}/s_{n}.ts")).len();
    let asked: Vec<usize> = (0..4).map(pieces).collect();

    let job = begin(&rt, &lab, id, more, subs, dest, Some(saved));
    let p = wait(&job, 60);
    assert!(matches!(p.state, State::Done(_)), "{:?}", log_of(&p));
    assert_eq!(there(out.path()), ["Talk.en.srt", "Talk.ts"]);
    let again: Vec<usize> = (0..4).map(pieces).collect();
    assert_eq!(again, asked, "no piece is asked for again");
}
