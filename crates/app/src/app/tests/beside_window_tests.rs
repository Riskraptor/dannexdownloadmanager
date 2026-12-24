//! #743, the paths the first part left: what the window's thread asked the disk, asked beside it.

use super::*;
use crate::app::disk::{gone_of, missing_news, missing_rest, still_missing};
use crate::app::watch::clipboard_catches;
use mdm_engine::{Begin, Destination};
use std::path::Path;
use std::time::Duration;

fn row(id: u64, dest: &Path, status: Status) -> Item {
    let url = format!("http://files.test/{id}/file.zip").parse().unwrap();
    let mut i = Item::new(id, url, dest.to_owned(), Category::General);
    i.status = status;
    i
}

/// A resume state at `dest`, as a download stopped part-way leaves it.
fn resume_state(i: &Item) {
    mdm_engine::state::ResumeState::new(
        i.url.clone(),
        i.url.clone(),
        i.dest.clone(),
        9,
        Default::default(),
    )
    .write(&state_path(&i.dest))
    .unwrap();
}

fn look(me: &Item, clearing: Vec<std::sync::mpsc::Receiver<()>>) -> StartLook {
    StartLook {
        me: me.place_copy(),
        guessed: me.name_from_url,
        fresh: me.number_at_start,
        others: Vec::new(),
        running: Default::default(),
        clearing,
    }
}

/// Delete with its files: what goes is known on the window's thread without the disk
/// (`files_of`: a finished file too, else only its part and state files), and removed beside
/// the window (`delete_files`), the row having left the list at once (`remove_download`
/// takes it off after handing the files over). A download added again under the same name
/// and started while they go waits for them (`Removing`, `StartLook::clearing`): the old
/// resume state isn't resumed from, it starts afresh there; then nothing is left to wait for.
#[test]
fn a_delete_with_files_goes_beside_the_window_and_a_readd_waits_for_it() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("file.zip");
    let old = row(1, &at, Status::Complete);
    resume_state(&old);
    std::fs::write(&at, b"old").unwrap();
    std::fs::write(mdm_engine::naming::part_path(&at), b"old").unwrap();
    let files = files_of(&at, true);
    assert_eq!(
        files,
        [
            at.clone(),
            state_path(&at),
            mdm_engine::naming::part_path(&at)
        ]
        .into_iter()
        .chain(mdm_engine::state::legacy_files(&at))
        .collect::<Vec<_>>()
    );
    assert_eq!(files_of(&at, false), files[1..], "an unfinished file stays");
    let removing = Removing::of(&files, None);
    assert!(removing.under_way());
    let done = removing.done();
    // The same address added again, its name free on the list: it starts while they go.
    let again = row(2, &at, Status::Stopped);
    let waits = waits_for(
        std::slice::from_ref(&removing),
        at.parent(),
        &Writes::of(&again),
    );
    assert_eq!(waits.len(), 1, "its start waits");
    let far = dir.path().join("elsewhere").join("file.zip");
    for (folder, writes) in [
        (at.parent(), Writes::Named("other.zip".into())),
        (far.parent(), Writes::Named("file.zip".into())),
    ] {
        assert!(waits_for(std::slice::from_ref(&removing), folder, &writes).is_empty());
    }
    let gone = files.clone();
    let remover = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        delete_files(&gone, &gone[..1], "file.zip", crate::trash::Fate::Good);
        drop(done);
    });
    match look(&again, waits).decide() {
        Begin::Fresh(Destination::File(p)) => assert_eq!(p, at),
        other => panic!("afresh at its place once they are gone, not {other:?}"),
    }
    remover.join().unwrap();
    assert!(files.iter().all(|f| !f.exists()), "every file gone");
    assert!(!removing.under_way());
    assert!(
        removing.wait(dir.path(), &Writes::Folder).is_none(),
        "gone: nothing to wait for"
    );
    // One that can't go (here a folder in its place) is said, its row gone all the same.
    std::fs::create_dir_all(at.join("inside")).unwrap();
    let _ = crate::dialogs::told();
    let fate = crate::trash::Fate::Good;
    delete_files(
        &files_of(&at, true),
        std::slice::from_ref(&at),
        "file.zip",
        fate,
    );
    let told = crate::dialogs::told();
    assert!(
        told.iter()
            .any(|(t, m)| *t == "Delete" && m.contains("file.zip")),
        "{told:?}"
    );
}

/// A gallery stopped part-way: Delete with its files takes those it saved and the parts of those
/// it was at, never another file of the folder.
#[test]
fn a_stopped_gallery_goes_with_its_files_and_their_parts() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("birds");
    std::fs::create_dir(&folder).unwrap();
    let [saved, begun, other] = ["1.jpg", "2.jpg", "mine.jpg"].map(|n| folder.join(n));
    let part = mdm_engine::naming::part_path(&begun);
    std::fs::create_dir_all(part.parent().unwrap()).unwrap();
    for f in [&saved, &other, &part] {
        std::fs::write(f, b"x").unwrap();
    }
    let mut item = row(1, &folder, Status::Stopped);
    item.gallery = Some(Default::default());
    item.written_files = Some(vec![saved.clone(), begun.clone()]);
    let own = own_files(&item).unwrap();
    let fate = crate::trash::Fate::Good;
    delete_files(&with_parts(&item, &own), &own, "birds", fate);
    assert!(!saved.exists() && !part.exists());
    assert!(other.is_file(), "the person's own file stays");
    let told = crate::dialogs::told();
    assert!(told.is_empty(), "one not there isn't said: {told:?}");
}

/// Delete sends a finished file to the Recycle Bin: one the bin doesn't take stays in its folder;
/// what DDM kept for itself beside it goes for good. Windows' own silent delete
/// took such a file for good without a word.
#[test]
fn a_file_the_bin_does_not_take_is_kept() {
    // A finished file is the person's, also when its own name looks like a part file's.
    for name in ["kept by the bin.zip", "Lesson.part-2.mp4", "notes.tmp"] {
        a_file_stays_unless_for_good(name);
    }
}

fn a_file_stays_unless_for_good(name: &str) {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join(name);
    std::fs::write(&at, b"all of it").unwrap();
    resume_state(&row(1, &at, Status::Complete));
    let bin = crate::trash::Fate::Bin;
    delete_files(&files_of(&at, true), std::slice::from_ref(&at), name, bin);
    assert_eq!(std::fs::read(&at).unwrap(), b"all of it");
    assert!(!state_path(&at).exists());
    // Asked for good, it goes.
    let good = crate::trash::Fate::Good;
    delete_files(&files_of(&at, true), std::slice::from_ref(&at), name, good);
    assert!(!at.exists());
}

/// What a start writes, and so which removals it waits for: a file its name and the names
/// after it and a dot (its part and state files), a video its stem and a dot (yt-dlp takes any
/// `<stem>.*`), a name the server gives anything in its folder; letter case aside, never
/// another folder's. A video replaced with its yt-dlp files (Overwrite) is waited for by a
/// file of its stem too.
#[test]
fn a_start_waits_only_for_removals_among_what_it_writes() {
    let d = Path::new("Downloads");
    let r = Removing::of(&files_of(&d.join("Clip.MP4"), true), None);
    let hits = |w: Writes| r.hits(d, &w);
    assert!(hits(Writes::Named("clip.mp4".into())));
    assert!(hits(Writes::Stem("clip".into())));
    assert!(hits(Writes::Folder));
    assert!(!hits(Writes::Named("clip.mp4.zip".into())));
    assert!(!hits(Writes::Named("clip (1).mp4".into())));
    assert!(!hits(Writes::Stem("clip (1)".into())));
    assert!(!r.hits(&d.join("sub"), &Writes::Folder), "another folder");
    let video = Removing::of(&files_of(&d.join("Clip.webm"), false), Some("Clip"));
    assert!(
        video.hits(d, &Writes::Named("clip.mp4".into())),
        "a yt-dlp file"
    );
    assert!(video.hits(d, &Writes::Stem("clip".into())));
    assert!(video.hits(d, &Writes::Stem("clip.part1".into())));
    assert!(!video.hits(d, &Writes::Named("clipper.mp4".into())));
    let mut v = row(1, &d.join("Clip.mp4"), Status::Stopped);
    assert_eq!(Writes::of(&v), Writes::Named("clip.mp4".into()));
    v.name_from_url = true;
    assert_eq!(Writes::of(&v), Writes::Folder, "the server names it");
    v.video = Some(crate::model::VideoSpec {
        selector: "b".into(),
        subs: Default::default(),
        ..Default::default()
    });
    assert_eq!(Writes::of(&v), Writes::Stem("clip".into()));
}

/// A removal that ends without finishing its work (a panic on its thread) still tells the
/// starts waiting for it: none waits for ever.
#[test]
fn a_removal_that_panics_never_leaves_a_start_waiting() {
    let r = Removing::of(&[PathBuf::from("d").join("a.zip")], None);
    let wait = r.wait(Path::new("d"), &Writes::Folder).unwrap();
    let done = r.done();
    let t = std::thread::spawn(move || {
        let _done = done;
        panic!("the removal's thread");
    });
    assert!(t.join().is_err());
    assert_eq!(wait.recv_timeout(Duration::from_secs(5)), Ok(()));
    assert!(!r.under_way());
}

/// A playlist's folder is read beside the window (`naming::names_in`); its names are then
/// picked on the window's thread from what was read and the rows as they are by then
/// (`playlist_stems`), as `Stems::new` picked them on the window's thread: a file of the stem
/// there, or another row's, numbers it on. The pick never reads the disk: a file written, or
/// the folder gone, after the read changes nothing.
#[test]
fn a_playlists_names_come_from_its_folder_read_beside_the_window() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Playlist");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("talk.webm"), b"x").unwrap();
    let there = mdm_engine::naming::names_in(&folder);
    assert_eq!(there, ["talk.webm"]);
    let mut intro = row(1, &folder.join("Intro.mkv"), Status::Queued);
    intro.video = Some(crate::model::VideoSpec {
        selector: "b".into(),
        subs: Default::default(),
        ..Default::default()
    });
    let items = [intro];
    let names = ["Talk.mp4", "Talk.mp4", "Intro.mp4", "Outro.mp4"];
    let mut window = playlist_stems(&folder, &there, &items);
    let mut before = mdm_engine::naming::Stems::new(&folder, ["Intro".to_owned()]);
    let picked: Vec<PathBuf> = names.iter().map(|n| window.pick(n)).collect();
    let had: Vec<PathBuf> = names.iter().map(|n| before.pick(n)).collect();
    assert_eq!(picked, had);
    assert_eq!(
        picked,
        [
            folder.join("Talk (1).mp4"),
            folder.join("Talk (2).mp4"),
            folder.join("Intro (1).mp4"),
            folder.join("Outro.mp4"),
        ]
    );
    // After the read: the folder's files gone, a row elsewhere; the same names.
    std::fs::remove_dir_all(&folder).unwrap();
    let far = row(2, &dir.path().join("Outro.mkv"), Status::Queued);
    let mut again = playlist_stems(&folder, &there, &[items[0].place_copy(), far]);
    assert_eq!(again.pick("Talk.mp4"), folder.join("Talk (1).mp4"));
    assert_eq!(again.pick("Outro.mp4"), folder.join("Outro.mp4"));
}

/// A command's `.torrent` path is known as one without the disk (`torrent_path`): the same
/// answer whether the file is there or not, its quotes taken off; whether it is a file is
/// asked beside the window (`Beside::TorrentPath`). A magnet link, or any other address, is
/// no path.
#[test]
fn a_commands_torrent_path_is_looked_at_beside_the_window() {
    let dir = tempfile::tempdir().unwrap();
    let there = dir.path().join("Linux ISO.torrent");
    std::fs::write(&there, b"d4:infod4:name3:isoee").unwrap();
    let gone = dir.path().join("gone.TORRENT");
    for p in [&there, &gone] {
        let s = p.display().to_string();
        assert_eq!(torrent_path(&s), Some(p.clone()));
        assert_eq!(torrent_path(&format!("\"{s}")), Some(p.clone()));
    }
    assert!(
        there.is_file() && !gone.is_file(),
        "the look beside the window tells them apart"
    );
    assert_eq!(torrent_path("magnet:?xt=urn:btih:abc"), None);
    assert_eq!(torrent_path("https://files.test/a.zip"), None);
    // A web address of one is a path to look at too, as before (it isn't a file: the command
    // goes on as an address, Add torrent fetching it, #39).
    assert!(torrent_path("https://files.test/a.torrent").is_some_and(|p| !p.is_file()));
}

/// The clipboard monitor takes a copied magnet link as it takes a .torrent's address: while
/// torrents are among its types (they are by default), never otherwise.
#[test]
fn the_clipboard_takes_magnet_links_with_torrents() {
    let mut s = Settings::default();
    let magnet = "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel";
    assert!(clipboard_catches(&s, magnet));
    assert!(clipboard_catches(&s, "https://files.test/sintel.torrent"));
    assert!(clipboard_catches(&s, "https://files.test/a.zip"));
    assert!(!clipboard_catches(&s, "https://files.test/page.html"));
    assert!(
        !clipboard_catches(&s, "magnet:xt=urn:btih:abc"),
        "not a magnet link"
    );
    s.auto_types = "ZIP RAR".into();
    assert!(!clipboard_catches(&s, magnet));
    assert!(clipboard_catches(&s, "https://files.test/a.zip"));
}

/// A copied eD2k file's link is taken by its file's type, as a web address is; a server's link
/// isn't offered (it is a setting, not a download); a dropped eD2k link goes on as a command.
#[test]
fn the_clipboard_and_a_drop_take_ed2k_links() {
    let mut s = Settings::default();
    let iso = "ed2k://|file|debian-12.iso|658505728|0123456789ABCDEF0123456789ABCDEF|/";
    let page = "ed2k://|file|notes.html|1000|0123456789ABCDEF0123456789ABCDEF|/";
    assert!(clipboard_catches(&s, iso));
    assert!(!clipboard_catches(&s, page));
    assert!(!clipboard_catches(&s, "ed2k://|server|203.0.113.5|4661|/"));
    s.auto_types = "ZIP".into();
    assert!(!clipboard_catches(&s, iso));
    let sorted = sort_dropped(vec![iso.into()]);
    assert_eq!(sorted.other, [(iso.to_owned(), true)]);
    assert!(sorted.links.is_empty());
}

/// What is dropped is sorted beside the window (`sort_dropped`), as the window sorted it on
/// its own thread: lists of addresses read (one that can't be read says why), addresses,
/// then the rest in the order dropped, a magnet link or a .torrent file there marked to open
/// in Add torrent, anything else (a .torrent that isn't there, a picture) to be said.
#[test]
fn what_is_dropped_is_sorted_beside_the_window() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let list = d.join("links.TXT");
    std::fs::write(
        &list,
        "https://files.test/a.zip\r\nhttps://files.test/b.zip\r\n",
    )
    .unwrap();
    let torrent = d.join("iso.torrent");
    std::fs::write(&torrent, b"d4:infod4:name3:isoee").unwrap();
    // Metalink files: read (their files, or why not); one that isn't there is the rest's.
    let meta4 = d.join("set.meta4");
    std::fs::write(
        &meta4,
        r#"<metalink><file name="a.bin"><url>https://files.test/a.bin</url></file>
               <file name="b.bin"><url>https://files.test/b.bin</url></file></metalink>"#,
    )
    .unwrap();
    let broken = d.join("broken.metalink");
    std::fs::write(&broken, "<html>").unwrap();
    let s = |p: &Path| p.display().to_string();
    let sorted = sort_dropped(vec![
        s(&d.join("picture.png")),
        "https://files.test/c.zip".into(),
        s(&torrent),
        s(&list),
        "magnet:?xt=urn:btih:abc".into(),
        s(&d.join("not there.torrent")),
        s(&meta4),
        s(&broken),
        s(&d.join("gone.meta4")),
    ]);
    assert_eq!(sorted.metalinks.len(), 2);
    assert_eq!(sorted.metalinks[0].0, s(&meta4));
    assert_eq!(sorted.metalinks[0].1.as_ref().unwrap().files.len(), 2);
    assert!(sorted.metalinks[1].1.is_err());
    assert_eq!(sorted.links, ["https://files.test/c.zip"]);
    assert_eq!(sorted.lists.len(), 1);
    let (name, read) = &sorted.lists[0];
    assert_eq!(name, "links.TXT");
    let urls: Vec<&str> = read
        .as_ref()
        .unwrap()
        .iter()
        .map(|i| i.url.as_str())
        .collect();
    assert_eq!(
        urls,
        ["https://files.test/a.zip", "https://files.test/b.zip"]
    );
    assert_eq!(
        sorted.other,
        [
            (s(&d.join("picture.png")), false),
            (s(&torrent), true),
            ("magnet:?xt=urn:btih:abc".to_owned(), true),
            (s(&d.join("not there.torrent")), false),
            (s(&d.join("gone.meta4")), false),
        ]
    );
    // Tasks → Import's file, read beside the window too: one that isn't there says why.
    let (name, read) = read_list(&d.join("gone.txt"));
    assert_eq!(name, "gone.txt");
    assert!(read.is_err());
}

/// The browser's quality menu takes yt-dlp and ffmpeg as last found beside the window
/// (`videodlg::found_tools`): not looked at yet, or yt-dlp still coming (DDM gets it by
/// itself), the Download video window does it (`use-window`, an answer the extension already
/// follows); no data folder to put it in, `no-ytdlp`; ffmpeg still coming where DDM gets it
/// (Windows), the window too (it says so); else its program, and the merged qualities with
/// ffmpeg.
#[test]
fn the_quality_menu_takes_the_helpers_found_beside_the_window() {
    use ipc::api::lookup;
    let tool = |exe: &str| mdm_tools::Installed {
        version: "2026.10.26".into(),
        exe: PathBuf::from(exe),
    };
    let dir = Some(PathBuf::from("tools"));
    assert_eq!(lookup_with(None), Err(lookup::USE_WINDOW));
    assert_eq!(
        lookup_with(Some((dir.clone(), None, Some(tool("ffmpeg"))))),
        Err(lookup::USE_WINDOW)
    );
    assert_eq!(
        lookup_with(Some((None, None, None))),
        Err(lookup::NO_HELPER)
    );
    assert_eq!(
        lookup_with(Some((dir.clone(), Some(tool("yt-dlp")), None))),
        if mdm_tools::needed::installs_ffmpeg() {
            Err(lookup::USE_WINDOW)
        } else {
            Ok((PathBuf::from("yt-dlp"), false))
        }
    );
    // No data folder to get ffmpeg into: the qualities without it, as before.
    assert_eq!(
        lookup_with(Some((None, Some(tool("yt-dlp")), None))),
        Ok((PathBuf::from("yt-dlp"), false))
    );
    assert_eq!(
        lookup_with(Some((dir, Some(tool("yt-dlp")), Some(tool("ffmpeg"))))),
        Ok((PathBuf::from("yt-dlp"), true))
    );
}

/// File Properties' new address and "Through…" go into the resume state beside the window
/// (`follow_state`, the row's next start waiting for it): the download continues from the new
/// address; none there is left alone.
#[test]
fn properties_rewrite_the_resume_state_beside_the_window() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("file.zip");
    let i = row(1, &at, Status::Stopped);
    resume_state(&i);
    let state = state_path(&at);
    let new: url::Url = "https://mirror.test/file.zip".parse().unwrap();
    follow_state(&state, false, Some(&new));
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    assert_eq!((saved.url.clone(), saved.final_url), (new.clone(), new));
    follow_state(&dir.path().join("none.ddm.json"), true, None);
    assert!(!dir.path().join("none.ddm.json").exists());
}

/// Delete All Missing takes the finished downloads whose file is gone from a folder that is
/// there, not those on a drive that isn't; and at the answer only the ones still without it.
#[test]
fn only_downloads_whose_file_is_gone_are_taken_off() {
    let dir = tempfile::tempdir().unwrap();
    let (there, gone) = (dir.path().join("a.zip"), dir.path().join("b.zip"));
    // Where a drive was: its folder is left, empty. A folder deleted with its files is gone.
    let unplugged = dir.path().join("mount").join("Films").join("c.zip");
    std::fs::create_dir(dir.path().join("mount")).unwrap();
    let with_folder = dir.path().join("Season 1").join("d.zip");
    std::fs::write(&there, b"a").unwrap();
    let look = vec![
        (1, there),
        (2, gone.clone()),
        (3, unplugged),
        (4, with_folder),
    ];
    assert_eq!(gone_of(look), [2, 4]);

    let mut missing = row(2, &gone, Status::Complete);
    missing.missing = true;
    // Found or downloaded again while it was asked.
    let found = row(4, &gone, Status::Complete);
    let mut again = row(5, &gone, Status::Queued);
    again.missing = true;
    let items = [missing, found, again];
    assert_eq!(still_missing(&items, vec![2, 4, 5, 6]), [2]);
}

/// The look at the finished files says only which rows are wrong now, either way; a look that took
/// long (a long list, a slow drive) isn't taken again at once.
#[test]
fn the_look_for_missing_files_says_only_what_changed_and_rests() {
    let dir = tempfile::tempdir().unwrap();
    let (there, gone) = (dir.path().join("a.zip"), dir.path().join("b.zip"));
    std::fs::write(&there, b"a").unwrap();
    let look = vec![
        (1, there.clone(), false),
        (2, gone.clone(), true),
        (3, gone.clone(), false),
        (4, there.clone(), true),
    ];
    assert_eq!(missing_news(look), [(3, gone, true), (4, there, false)]);

    let s = Duration::from_secs;
    assert_eq!(missing_rest(Duration::from_millis(5)), s(12));
    assert_eq!(missing_rest(Duration::from_millis(1500)), s(75));
    assert_eq!(missing_rest(s(60)), s(600));
}

/// Videos clicked while Download video is open wait in their order, a page once: clicked again it
/// changes nothing, its quality chosen meanwhile is what opens.
#[test]
fn videos_clicked_while_the_window_is_open_wait_once_each() {
    use crate::app::video_cmds::{VideoPages, wait_behind};
    let mut waiting = VideoPages::default();
    let mut click = |page: &str, from: &str| {
        let cmd = ipc::Command {
            video_title: Some(from.into()),
            ..Default::default()
        };
        wait_behind(
            &mut waiting,
            format!("https://videos.test/{page}"),
            cmd,
            None,
        );
    };
    for (page, from) in [("b", "first"), ("c", "first"), ("b", "again")] {
        click(page, from);
    }
    let left: Vec<(&str, Option<&str>)> = waiting
        .iter()
        .map(|(page, cmd, _)| (page.as_str(), cmd.video_title.as_deref()))
        .collect();
    let first = Some("first");
    assert_eq!(
        left,
        [
            ("https://videos.test/b", first),
            ("https://videos.test/c", first)
        ]
    );
}
