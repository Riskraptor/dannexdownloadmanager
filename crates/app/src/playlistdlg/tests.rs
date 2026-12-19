use super::picks::Pick;
use super::*;
use crate::model::Category;

/// The qualities for a whole list: with ffmpeg the merged ones and MP3, without it only
/// single files; heights as "at most".
#[test]
fn qualities_for_a_list() {
    let m = picks(true);
    assert_eq!(m[0].selector, "bv*+ba/b");
    assert_eq!(
        m[DEFAULT_PICK].selector,
        "bv*[height<=1080]+ba/b[height<=1080]"
    );
    assert!(m.iter().any(|p| p.selector == "mp3:320" && p.ext == "mp3"));
    assert!(m.iter().any(|p| p.selector == "ba"));
    assert!(m.iter().any(|p| p.selector == "opus:" && p.ext == "opus"));
    assert!(m.iter().any(|p| p.selector == "flac:" && p.ext == "flac"));
    let plain = picks(false);
    assert_eq!(plain[DEFAULT_PICK].selector, "b[height<=1080]");
    assert!(!plain.iter().any(|p| p.selector.starts_with("mp3:")));
    assert!(!plain.iter().any(|p| p.ext == "opus" || p.ext == "flac"));
    // #611: the "Audio only" ones save only the sound, the heights don't.
    for p in m.iter().chain(&plain) {
        let audio = p.selector == "ba" || p.ext != "mp4";
        assert_eq!(p.sound_only(), audio, "{}", p.selector);
    }
}

fn add(v: &PlaylistView) -> PlaylistAdd {
    v.add(
        Path::new("Videos"),
        true,
        true,
        &mdm_ipc::Command::default(),
        Category::Video,
    )
}

/// The subtitles chosen for a list go with every video of it, each video's own list deciding
/// what it has (`Subs::wanted`); with only the sound saved, none.
#[test]
fn the_subtitles_chosen_go_with_the_list() {
    let v = PlaylistView::sample("subs");
    let subs = add(&v).how.subs;
    assert!(subs.wanted);
    let mut langs = subs.langs.clone();
    langs.sort();
    assert_eq!(langs, ["de", "en"]);
    let sound = picks(true).iter().position(Pick::sound_only).unwrap();
    let mut v = PlaylistView::sample(&sound.to_string());
    v.subs.tick(&["de"]);
    assert!(add(&v).how.subs.none());
    // Nothing chosen: nothing asked for.
    assert!(add(&PlaylistView::sample("")).how.subs.none());
}

/// A list's videos go into a folder named after it, with their place in the list: what can't
/// be had, or is downloaded already, isn't among them.
#[test]
fn a_lists_videos_keep_their_places() {
    let a = add(&PlaylistView::sample("subs"));
    assert_eq!(
        a.folder,
        Path::new("Videos").join("Download managers, a course")
    );
    let places: Vec<u64> = a.videos.iter().map(|v| v.place).collect();
    // 1 is downloaded already, 4 private.
    assert_eq!(places, [2, 3, 5, 6]);
    assert_eq!(a.numbers, Some(6));
    assert_eq!(a.numbers_chosen, Some(true));
    assert_eq!(a.covers, None, "films have none");
    assert!(a.lists.is_empty());
}

/// What is downloaded already is unticked only as long as nobody ticked it by hand, and only
/// for the same kind of file: the film there says nothing about its sound alone.
#[test]
fn what_is_there_already_is_left_out_unless_ticked() {
    let mut v = PlaylistView::sample("subs");
    assert!(!v.checked[0]);
    assert_eq!(v.chosen(), 4);
    v.sound = true;
    v.follow_there();
    assert!(v.checked[0]);
    assert_eq!(v.chosen(), 5);
    v.sound = false;
    v.follow_there();
    v.select_all(true);
    v.follow_there();
    assert!(v.checked[0], "ticked by hand");
    assert_eq!(v.chosen(), 5);
}

/// A channel: its playlists ticked each go into a folder of their own in the channel's, with
/// numbers; all its videos into the channel's, without, and last.
#[test]
fn a_channels_lists_each_have_their_folder() {
    let mut v = PlaylistView::sample("channel");
    // Its page of playlists was asked for: they are ticked, all its videos aren't.
    assert_eq!(v.chosen(), 4);
    v.select_all(true);
    let a = add(&v);
    assert!(a.videos.is_empty());
    let channel = Path::new("Videos").join("A channel about downloads");
    assert_eq!(a.folder, channel);
    assert_eq!(a.lists.len(), 6);
    assert_eq!(
        a.lists[0].folder,
        channel.join("Download managers, a course")
    );
    assert!(a.lists[..4].iter().all(|l| l.numbers));
    for all in &a.lists[4..] {
        assert_eq!(all.folder, channel);
        assert!(!all.numbers);
    }
    assert_eq!(
        a.lists[4].page,
        "https://www.youtube.com/@example/videos".to_owned()
    );
}

/// Two playlists of one name don't share a folder.
#[test]
fn playlists_of_one_name_have_two_folders() {
    let mut v = PlaylistView::sample("channel");
    let title = v.entries[2].title.clone();
    v.entries[3].title = title.to_uppercase();
    let a = add(&v);
    assert_ne!(
        a.lists[0].folder.display().to_string().to_lowercase(),
        a.lists[1].folder.display().to_string().to_lowercase()
    );
}

/// Many at once are asked about first: by how many the lists ticked have, or when nobody knows.
/// Videos ticked in Link grabber: one quality and the same subtitles for all, as a list's, but
/// no folder made, nothing numbered nor followed.
#[test]
fn videos_ticked_in_link_grabber_are_a_list_of_their_own() {
    let videos = ["aaaaaaaaaaa", "bbbbbbbbbbb"].map(|id| {
        let url = format!("https://www.youtube.com/watch?v={id}");
        (url.parse().unwrap(), format!("Title {id}"))
    });
    let start = Start {
        subs: mdm_tools::video::Subs::wanted(&["hr".into()], true, false),
        numbers: true,
        ..Default::default()
    };
    let v = PlaylistView::given(
        "https://www.youtube.com/@NASA/videos",
        "Links from the browser".into(),
        videos.to_vec(),
        start,
        &egui::Context::default(),
    );
    assert!(!v.listing());
    assert_eq!(v.chosen(), 2);
    let add = v.add(
        Path::new("Videos"),
        true,
        true,
        &Default::default(),
        Category::Video,
    );
    assert_eq!(add.folder, Path::new("Videos"));
    assert_eq!(
        (add.numbers, add.numbers_chosen, add.follow),
        (None, None, false)
    );
    assert_eq!(add.videos.len(), 2);
    assert_eq!(add.videos[1].title, "Title bbbbbbbbbbb");
    assert_eq!(add.how.subs.langs, ["hr"]);
}

#[test]
fn many_downloads_are_asked_about_first() {
    assert!(PlaylistView::sample("").question().is_none());
    let mut v = PlaylistView::sample("channel");
    // 12 + 8 + 41 videos, and one whose size the site doesn't say.
    assert!(v.question().unwrap().contains("4 lists?"));
    v.checked[5] = false;
    assert!(v.question().is_none());
    v.checked[0] = true;
    assert!(v.question().is_none(), "214 + 61 is under the most");
    v.entries.truncate(1);
    v.checked.truncate(1);
    assert!(v.question().is_none());
}
