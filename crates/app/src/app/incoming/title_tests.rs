//! How a download from outside is named and where an aria2 program may put it.

use super::folders::folder_within;
use super::*;

/// An aria2 program's folder counts only inside a download folder: the folder itself or one
/// under it, never one merely named alike, nor out of it by `..`.
#[test]
fn an_aria2_folder_inside_the_download_folders_only() {
    let root = if cfg!(windows) {
        std::path::Path::new(r"C:\Users\a\Downloads")
    } else {
        std::path::Path::new("/home/a/Downloads")
    };
    assert!(folder_within(root, root));
    assert!(folder_within(&root.join("Music").join("Albums"), root));
    assert!(!folder_within(
        &root.with_file_name("Downloads2").join("x"),
        root
    ));
    assert!(!folder_within(root.parent().unwrap(), root));
    if cfg!(windows) {
        assert!(folder_within(
            std::path::Path::new(r"c:\users\A\downloads\Video"),
            root
        ));
    }
}

/// An AI assistant's folder is used inside a download folder only, and nothing else it asked
/// for is lost with it.
#[test]
fn an_assistants_folder_stays_in_the_download_folders() {
    let root = if cfg!(windows) {
        PathBuf::from(r"C:\Users\a\Downloads")
    } else {
        PathBuf::from("/home/a/Downloads")
    };
    let roots = [root.clone(), PathBuf::from("relative")];
    let kept = |dir: &std::path::Path| {
        let mut cmd = ipc::Command {
            url: Some("https://example.com/a.zip".into()),
            name: Some("a.zip".into()),
            dir: Some(dir.to_string_lossy().into_owned()),
            assistant: true,
            ..Default::default()
        };
        keep_to_folders(&mut cmd, &roots);
        assert_eq!(cmd.name.as_deref(), Some("a.zip"));
        cmd.dir.is_some()
    };
    assert!(kept(&root) && kept(&root.join("Papers")));
    for outside in [
        root.join("..").join("Startup"),
        root.with_file_name("Startup"),
        root.parent().unwrap().to_owned(),
        PathBuf::from("Papers"),
        PathBuf::from("relative"),
    ] {
        assert!(!kept(&outside), "{}", outside.display());
    }
}

/// A player's file the browser named after the page's title is named as a video is: the
/// site's name and the page's words off, in the type its name says; a plain download's name,
/// or a video window's look-up, is left alone.
#[test]
fn a_players_file_is_named_after_its_title_made_nice() {
    let mut cmd = ipc::Command {
        url: Some("https://cdn.example/a/9f8e.mp3".into()),
        referer: Some("https://www.boomplay.com/artists/1".into()),
        name: Some("Search_ SAMBA LAZARO _ Boomplay Music.mp3".into()),
        video_title: Some("Search: SAMBA LAZARO | Boomplay Music".into()),
        ..Default::default()
    };
    name_by_title(&mut cmd);
    assert_eq!(cmd.name.as_deref(), Some("SAMBA LAZARO.mp3"));
    let mut plain = ipc::Command {
        url: Some("https://x.example/setup.exe".into()),
        name: Some("setup.exe".into()),
        ..Default::default()
    };
    name_by_title(&mut plain);
    assert_eq!(plain.name.as_deref(), Some("setup.exe"));
    let mut window = ipc::Command {
        name: Some("a.mp4".into()),
        video_title: Some("Talk | YouTube".into()),
        video_page: Some("https://www.youtube.com/watch?v=x".into()),
        ..Default::default()
    };
    name_by_title(&mut window);
    assert_eq!(window.name.as_deref(), Some("a.mp4"));
}

/// A Facebook video's file, named by the browser after its number: the page's title names
/// it (a count of unread items and the site's name off); a title that is only the site's
/// name leaves the browser's name as it was.
#[test]
fn a_numbered_file_takes_its_pages_title() {
    let fb = |title: &str| ipc::Command {
        url: Some("https://video.fbcdn.example/v/t42/1459196862990387_n.mp4?oh=1".into()),
        referer: Some("https://www.facebook.com/watch/?v=1459196862990387".into()),
        name: Some("1459196862990387.mp4".into()),
        video_title: Some(title.into()),
        ..Default::default()
    };
    let mut cmd = fb("(3) Sunset over the lake | Facebook");
    name_by_title(&mut cmd);
    assert_eq!(cmd.name.as_deref(), Some("Sunset over the lake.mp4"));
    for nothing in [
        "(3) Facebook",
        "Facebook",
        "1459196862990387",
        "videoplayback",
    ] {
        let mut cmd = fb(nothing);
        name_by_title(&mut cmd);
        assert_eq!(
            cmd.name.as_deref(),
            Some("1459196862990387.mp4"),
            "{nothing}"
        );
    }
}
