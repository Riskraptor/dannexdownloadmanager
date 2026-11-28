//! Find subtitles' checks in the app: the saved name found next time, what is remembered and
//! where the key goes, a torrent's saved subtitles in its next play, the video resolved, and the
//! window drawn in each of its states.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use mdm_tools::subtitles_find::{self as sf, Format};
use mdm_torrent::FileEntry;
use mdm_torrent::media;

use super::prefs::{self, Prefs};
use super::*;
use crate::app::player;

/// The tests that use the one Find subtitles state, one at a time.
static ONE: Mutex<()> = Mutex::new(());

fn entry(path: &str) -> FileEntry {
    FileEntry {
        path: PathBuf::from(path),
        size: 1,
        padding: false,
    }
}

/// The name a subtitle is saved under is the one the player and `media::subtitles_for` look
/// for: beside its video, with its language.
#[test]
fn the_saved_name_is_found_next_time() {
    for (video, lang, lang_read) in [
        ("Sintel.2010.1080p.WEB-DL.x264-GRP.mkv", "en", "en"),
        ("Show/Season 1/Show.S01E02.1080p.mkv", "pt-br", "pt"),
        ("Film (2019).mp4", "ar", "ar"),
        ("Film.mp4", "zh-cn", "zh"),
    ] {
        let saved = sf::path_for(Path::new(video), lang, Format::Srt);
        let files = [entry(video), entry(&saved.to_string_lossy())];
        assert_eq!(media::subtitles_for(0, &files), [1], "{}", saved.display());
        assert_eq!(
            media::subtitle_language(&saved),
            Some(lang_read),
            "{}",
            saved.display()
        );
    }
    // A second one beside the person's own ("Movie.en.2.srt") too.
    let files = [entry("M/Movie.mkv"), entry("M/Movie.en.2.srt")];
    assert_eq!(media::subtitles_for(0, &files), [1]);
    assert_eq!(media::subtitle_language(&files[1].path), Some("en"));
    // A season's episodes: each its own.
    let files = [
        entry("S/Show.S01E01.mkv"),
        entry("S/Show.S01E02.mkv"),
        entry(&sf::path_for(Path::new("S/Show.S01E02.mkv"), "de", Format::Srt).to_string_lossy()),
    ];
    assert_eq!(media::subtitles_for(1, &files), [2]);
    assert!(!media::subtitles_for(0, &files).contains(&2));
}

#[test]
fn languages_picked_and_files_written_are_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Prefs::load(dir.path());
    assert_eq!(p, Prefs::default());
    p.picked("fr");
    p.picked("de");
    p.picked("fr");
    assert_eq!(p.languages, ["fr", "de"]);
    for i in 0..10 {
        p.picked(&format!("l{i}"));
    }
    assert_eq!(p.languages.len(), 6);
    let a = dir.path().join("a.en.srt");
    p.wrote(&a);
    assert!(p.ours(&a) && !p.ours(&dir.path().join("b.en.srt")));
    p.save(dir.path()).unwrap();
    assert_eq!(Prefs::load(dir.path()), p);
}

/// The key and password go to the keychain (a test's own, in memory), never into the file as
/// they are; read back the same; forgotten when removed.
#[test]
fn the_key_is_kept_in_the_keychain() {
    let secret = "a-key-of-the-persons-own";
    let stored = prefs::keep("opensubtitles-key", "label", secret);
    assert_ne!(stored, secret, "never kept as it is");
    assert_eq!(prefs::open(&stored), secret);
    if stored.starts_with(crate::secrets::REF) {
        assert!(stored.contains("subtitles/"), "{stored}");
        prefs::forget(&stored);
        assert_eq!(prefs::open(&stored), "");
    }
    assert_eq!(prefs::keep("x", "label", ""), "");
    let dir = tempfile::tempdir().unwrap();
    let p = Prefs {
        os_key: prefs::keep("opensubtitles-key", "label", secret),
        ..Default::default()
    };
    p.save(dir.path()).unwrap();
    let file = std::fs::read_to_string(dir.path().join("subtitles.json")).unwrap();
    assert!(!file.contains(secret));
    assert!(Prefs::load(dir.path()).has_account());
}

/// A torrent played from its stream: the subtitles saved beside its videos join their entries
/// (each folder read once), the torrent's own not twice.
#[test]
fn saved_subtitles_join_a_streamed_torrents_entries() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let files = vec![
        entry("Show/Show.S01E01.mkv"),
        entry("Show/Show.S01E02.mkv"),
        entry("Show/Show.S01E01.de.srt"),
    ];
    std::fs::create_dir_all(folder.join("Show")).unwrap();
    for f in [
        "Show.S01E01.de.srt",
        "Show.S01E01.en.srt",
        "Show.S01E02.pt-BR.srt",
        "Other.en.srt",
    ] {
        std::fs::write(folder.join("Show").join(f), "1\n").unwrap();
    }
    let mut entries = player::torrent_entries("h", &files, &player::From::Torrent);
    add_saved(&mut entries, folder, &files);
    let subs =
        |at: usize| -> Vec<String> { entries[at].subs.iter().map(|s| s.name.clone()).collect() };
    assert_eq!(subs(0), ["Show.S01E01.de.srt", "Show.S01E01.en.srt"]);
    assert_eq!(subs(1), ["Show.S01E02.pt-BR.srt"]);
    assert!(matches!(entries[0].subs[1].from, player::From::Disk(_)));
}

#[test]
fn the_video_is_resolved() {
    let dir = tempfile::tempdir().unwrap();
    let release = dir.path().join("Sintel.2010.1080p.BluRay-GRP");
    std::fs::create_dir_all(&release).unwrap();
    let video = release.join("grp-sintel.mkv");
    std::fs::write(&video, vec![0u8; 4096]).unwrap();
    let ask = Ask {
        item: 7,
        video: Video::File(video.clone()),
        playing: None,
    };
    let t = resolve(&ask).unwrap();
    assert_eq!(t.size, Some(4096));
    assert_eq!(t.folder.as_deref(), Some("Sintel.2010.1080p.BluRay-GRP"));
    assert_eq!(t.name(), "grp-sintel.mkv");
    let q = sf::parse(&t.name(), t.folder.as_deref(), t.episode);
    assert_eq!((q.title.as_str(), q.year), ("Sintel", Some(2010)));
    // Not a video: nothing to find subtitles for.
    let song = Ask {
        video: Video::File(dir.path().join("a.flac")),
        ..ask.clone()
    };
    assert!(resolve(&song).is_none());
    // A torrent DDM knows nothing of.
    let gone = Ask {
        video: Video::Torrent {
            hash: "00".repeat(20),
            folder: dir.path().to_owned(),
            chosen: None,
            index: None,
            session: None,
        },
        ..ask
    };
    assert!(resolve(&gone).is_none());
}

/// Each state of the window draws (its sample, nothing asked of the network): the list, the
/// search, the outcome, nothing found, the account's window; Escape closes it.
#[test]
fn the_window_draws_in_each_state() {
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let ctx = egui::Context::default();
    for state in ["sample", "searching", "done", "none", "account"] {
        show_named(state, rt.handle(), &ctx);
        for _ in 0..3 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| show(ui.ctx(), rt.handle()));
            out.textures_delta.clear();
        }
        let g = job::lock();
        let j = g.as_ref().expect("still open");
        assert!(j.shown);
        if state == "sample" {
            assert_eq!(j.stage, job::Stage::Choosing);
            assert!(j.found[0].hash_match);
        }
        if state == "account" {
            assert!(j.ui.account.is_some());
        }
    }
    *job::lock() = None;
}

#[test]
fn problems_are_said_in_words() {
    use sf::{Problem, Provider};
    assert_eq!(job::words(&Problem::Offline, Provider::Gestdown), "Offline");
    assert_eq!(
        job::words(&Problem::Unavailable, Provider::OpenSubtitles),
        "OpenSubtitles didn't answer"
    );
    assert_eq!(job::done_words("de"), "Subtitles: Deutsch ✓");
}
