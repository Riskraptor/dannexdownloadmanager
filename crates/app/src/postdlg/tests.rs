use std::path::Path;

use mdm_tools::post::{How, Item, Kind, Post};

use super::*;
use crate::model::Category;

fn mixed() -> Post {
    let page = "https://x.com/nightsky/status/1";
    let mut photo = Item::photo("https://pbs.example/a.jpg", "jpg");
    photo.headers = vec![("Referer".into(), "https://x.com/".into())];
    let mut sound = Item::photo("https://cdn.example/s.mp3", "mp3");
    sound.kind = Kind::Audio;
    Post {
        page: page.into(),
        author: Some("Night Sky".into()),
        title: Some("Moon".into()),
        items: vec![
            photo,
            Item::video(&mdm_tools::post::item_page(page, 1)),
            sound,
        ],
        ..Default::default()
    }
}

/// Several chosen: a folder named after the post, each named after it with its place ("-2"), a video
/// in the quality's type and category, a photo and a sound by their types.
#[test]
fn a_posts_items_are_added_into_its_folder_each_named_after_it() {
    let post = mixed();
    let q = VideoQuality::named("720");
    let add = post_add(
        &post,
        &[true, true, true],
        Path::new("D:/Downloads"),
        &q,
        true,
        Default::default(),
    );
    assert_eq!(
        add.folder,
        Path::new("D:/Downloads").join("Night Sky - Moon")
    );
    let names: Vec<&str> = add.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Night Sky - Moon-1.jpg",
            "Night Sky - Moon-2.mp4",
            "Night Sky - Moon-3.mp3"
        ]
    );
    assert_eq!(add.items[0].category, Category::of("a.jpg"));
    assert_eq!(add.items[1].category, Category::Video);
    assert_eq!(add.items[1].item.how, How::Video);
    assert_eq!(add.items[2].category, Category::of("a.mp3"));
    assert_eq!(add.selector, "bv*[height<=720]+ba/b[height<=720]");
    assert!(add.start_now);
}

/// One chosen of several: into Save to itself; its name keeps its place in the post. A
/// sound-only quality makes a video's file that type.
#[test]
fn one_chosen_goes_into_save_to_itself() {
    let post = mixed();
    let add = post_add(
        &post,
        &[false, true, false],
        Path::new("D:/Downloads"),
        &VideoQuality::named("mp3"),
        false,
        Default::default(),
    );
    assert_eq!(add.folder, Path::new("D:/Downloads"));
    assert_eq!(add.items.len(), 1);
    assert_eq!(add.items[0].name, "Night Sky - Moon-2.mp3");
    assert!(!add.start_now);
}

/// A post added with no window (a phone's share, a silent command line): every item.
#[test]
fn no_choice_given_takes_every_item() {
    let post = mixed();
    let add = post_add(
        &post,
        &[],
        Path::new("D:/Downloads"),
        &VideoQuality::named(""),
        true,
        Default::default(),
    );
    assert_eq!(add.items.len(), 3);
    assert_eq!(add.selector, "bv*[height<=1080]+ba/b[height<=1080]");
}

/// A post added in turns (what one helper found first, then the rest): every turn in the folder
/// the first chose, named after the post as first found, numbered on from where the last ended;
/// a first turn of one item alone has the post's name alone.
#[test]
fn a_post_added_in_turns_is_numbered_on() {
    let post = mixed();
    let named = Post {
        items: Vec::new(),
        ..post.clone()
    };
    let dir = Path::new("D:/Downloads/Night Sky - Moon");
    let q = VideoQuality::named("720");
    let first = post_add_turn(
        &named,
        post.items[..2].to_vec(),
        Some(1),
        dir,
        &q,
        true,
        Default::default(),
    );
    let rest = post_add_turn(
        &named,
        post.items[2..].to_vec(),
        Some(3),
        dir,
        &q,
        true,
        Default::default(),
    );
    let names: Vec<&str> = first
        .items
        .iter()
        .chain(&rest.items)
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "Night Sky - Moon-1.jpg",
            "Night Sky - Moon-2.mp4",
            "Night Sky - Moon-3.mp3"
        ]
    );
    assert_eq!(first.folder, dir);
    assert_eq!(rest.folder, dir);
    let alone = post_add_turn(
        &named,
        post.items[1..2].to_vec(),
        None,
        Path::new("D:/Downloads"),
        &q,
        true,
        Default::default(),
    );
    assert_eq!(alone.items[0].name, "Night Sky - Moon.mp4");
}

/// The qualities a phone names, as a shared video's.
#[test]
fn qualities_a_phone_names() {
    assert_eq!(VideoQuality::named("best").selector, "bv*+ba/b");
    assert_eq!(VideoQuality::named("480").ext, "mp4");
    let audio = VideoQuality::named("audio");
    assert_eq!(
        (audio.selector.as_str(), audio.ext, audio.sound),
        ("ba", "m4a", true)
    );
    let mp3 = VideoQuality::named("mp3");
    assert_eq!((mp3.ext, mp3.sound), ("mp3", true));
    assert_eq!(VideoQuality::named("1080"), VideoQuality::named("anything"));
}

/// A photo is asked for as the site wants (gallery-dl's Referer), else with the post as the
/// Referer; never with the page's cookies.
#[test]
fn a_photo_goes_with_the_sites_referer_never_the_pages_cookies() {
    let post = mixed();
    let from = mdm_ipc::Command {
        cookies: Some("session=1".into()),
        user_agent: Some("Browser/1".into()),
        ..Default::default()
    };
    let c = file_context(&post.items[0], &post.page, &from);
    assert_eq!(c.referer.as_deref(), Some("https://x.com/"));
    assert_eq!(c.user_agent.as_deref(), Some("Browser/1"));
    assert!(c.cookies.is_none());
    let c = file_context(&post.items[2], &post.page, &from);
    assert_eq!(c.referer.as_deref(), Some(post.page.as_str()));
}

/// What the status line says a post holds.
#[test]
fn what_a_post_holds() {
    assert_eq!(list::summary(&mixed()), "1 photo, 1 video, 1 sound");
    let mut many = mixed();
    many.items
        .push(Item::photo("https://pbs.example/b.jpg", "jpg"));
    many.items.remove(2);
    assert_eq!(list::summary(&many), "2 photos, 1 video");
}
