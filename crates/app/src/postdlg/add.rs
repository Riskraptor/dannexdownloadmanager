//! What a post adds: one download per item chosen, each named after the post ("author -
//! words-2"), all of them in a folder named after the post when there are several; photos as
//! files (with the headers the site wants), videos through yt-dlp in the quality chosen. A post
//! added with no window may come in turns ([`post_add_turn`]): what one helper found first, then
//! the rest, in the same folder, numbered on.

use std::path::{Path, PathBuf};

use mdm_tools::post::{How, Item, Kind, Post};

use crate::model::Category;

/// One item to add: what it is, its file name (the video's type the quality gives), its
/// category.
pub struct PostItem {
    pub item: Item,
    pub name: String,
    pub category: Category,
}

/// What Download Now or Later adds (the window's, or a post added with no window).
pub struct PostAdd {
    /// The post's address (each photo's Referer when the site gave none).
    pub page: String,
    pub items: Vec<PostItem>,
    /// Where they go: Save to, then the post's name when there are several.
    pub folder: PathBuf,
    /// yt-dlp's `-f` for each video.
    pub selector: String,
    pub start_now: bool,
    /// What the browser's request for the page carried (each video's look-up), when it came
    /// from the browser.
    pub context: mdm_ipc::Command,
}

/// A quality for a post's videos: yt-dlp's `-f`, the file type it gives, whether it is sound
/// only (the Music category's then).
#[derive(Clone, Debug, PartialEq)]
pub struct VideoQuality {
    pub selector: String,
    pub ext: &'static str,
    pub sound: bool,
}

impl VideoQuality {
    /// The quality a phone or a command line names (`best`, `1080`, `720`, `480`, `audio`,
    /// `mp3`; anything else: 1080), as a shared video's.
    pub fn named(q: &str) -> VideoQuality {
        use mdm_tools::resolve::MP3;
        let (selector, ext, sound) = match q {
            "best" => ("bv*+ba/b".to_owned(), "mp4", false),
            h @ ("720" | "480") => (format!("bv*[height<={h}]+ba/b[height<={h}]"), "mp4", false),
            "audio" => ("ba".to_owned(), "m4a", true),
            "mp3" => (format!("{MP3}0"), "mp3", true),
            _ => (
                "bv*[height<=1080]+ba/b[height<=1080]".to_owned(),
                "mp4",
                false,
            ),
        };
        VideoQuality {
            selector,
            ext,
            sound,
        }
    }
}

/// The items of `post` ticked in `chosen` (all of them when it is shorter), into `save_to`
/// (then a folder named after the post when more than one is chosen), videos in `quality`.
pub fn post_add(
    post: &Post,
    chosen: &[bool],
    save_to: &Path,
    quality: &VideoQuality,
    start_now: bool,
    context: mdm_ipc::Command,
) -> PostAdd {
    let picked: Vec<usize> = (0..post.items.len())
        .filter(|i| chosen.get(*i).copied().unwrap_or(true))
        .collect();
    let folder = if picked.len() > 1 {
        save_to.join(post.name())
    } else {
        save_to.to_owned()
    };
    let items = picked
        .into_iter()
        .map(|i| post_item(post.items[i].clone(), post.file_name(i), quality))
        .collect();
    PostAdd {
        page: post.page.clone(),
        items,
        folder,
        selector: quality.selector.clone(),
        start_now,
        context,
    }
}

/// One turn of a post added with no window: `items`, named after `named` (the post as first
/// found: its name names all of its files) and numbered from `place` on (none: the post's name
/// alone, its one item so far), into `folder` (chosen with the first turn).
pub fn post_add_turn(
    named: &Post,
    items: Vec<Item>,
    place: Option<usize>,
    folder: &Path,
    quality: &VideoQuality,
    start_now: bool,
    context: mdm_ipc::Command,
) -> PostAdd {
    let post = Post {
        items,
        ..named.clone()
    };
    let items = (0..post.items.len())
        .map(|j| {
            let name = post.file_name_at(j, place.map(|p| p + j));
            post_item(post.items[j].clone(), name, quality)
        })
        .collect();
    PostAdd {
        page: post.page.clone(),
        items,
        folder: folder.to_owned(),
        selector: quality.selector.clone(),
        start_now,
        context,
    }
}

/// An item to add named `name`: a video's type the one `quality` gives, its category.
fn post_item(item: Item, mut name: String, quality: &VideoQuality) -> PostItem {
    let category = if item.how == How::Video {
        name = with_ext(&name, quality.ext);
        if quality.sound && !Category::Music.deleted() {
            Category::Music
        } else {
            Category::Video
        }
    } else if item.kind == Kind::Video {
        Category::Video
    } else {
        Category::of(&name)
    };
    PostItem {
        item,
        name,
        category,
    }
}

/// `name` with its type `ext` in place of the one it had.
fn with_ext(name: &str, ext: &str) -> String {
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    format!("{stem}.{ext}")
}

/// The request a photo is downloaded with: the headers gallery-dl says the site wants (its
/// Referer, its User-Agent), else the post's page as the Referer; never the page's cookies (the
/// photo is on another host, its CDN's).
pub fn file_context(item: &Item, page: &str, from: &mdm_ipc::Command) -> mdm_ipc::Command {
    mdm_ipc::Command {
        referer: Some(item.header("Referer").unwrap_or(page).to_owned()),
        user_agent: item
            .header("User-Agent")
            .map(str::to_owned)
            .or_else(|| from.user_agent.clone()),
        private: from.private,
        proxy: from.proxy.clone(),
        proxy_pac: from.proxy_pac.clone(),
        ..Default::default()
    }
}
