//! A post's photos and videos (one link, every media item in it): a Facebook post with three
//! photos and a video, an Instagram carousel, a post on X with four pictures, a TikTok photo
//! slideshow, a Reddit gallery. The address is looked up with both helpers at once, as fits the
//! post: yt-dlp for its videos (a post of several is a list to it, each video looked up on its
//! own when it downloads, [`item_page`]), gallery-dl for its photos (and the videos it reads as
//! files); what they found is put together in the post's own order ([`merge`]), each item named
//! after the post ("author - words-2", [`clean_title`]), and told as soon as one of them ended
//! ([`look_streaming`]).
//!
//! What the app does with it ([`Post::choice`]): nothing found is said plainly (a post that needs
//! signing in says so: the browser's cookies, Options → Sites Logins); one video goes to Download
//! video as any video's page; one photo to Download File Info as any file; several to one list,
//! each its own download into a folder named after the post.
//!
//! Public posts only: what a helper reads is what the site shows to whoever opens the link (or to
//! the person signed in, through their own browser's cookies). Nothing here goes around a
//! site's sign-in.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::proc::{self, FromBrowser, ProcError};

mod gallery_items;
mod item;
mod look;
mod merge;
mod page_items;
mod share;
#[cfg(test)]
mod tests;
mod title;
mod video_items;

pub use self::gallery_items::*;
pub use self::item::*;
pub use self::look::*;
pub use self::merge::*;
pub use self::page_items::*;
pub use self::share::*;
pub use self::title::*;
pub use self::video_items::*;

/// Whether `url` is looked up as a post before any window opens: a post's address
/// ([`crate::pages::is_post_page`]) that may hold more than one video
/// ([`crate::pages::is_one_video_post`] goes to Download video at once).
pub fn looked_up_first(url: &url::Url) -> bool {
    crate::pages::is_post_page(url) && !crate::pages::is_one_video_post(url)
}
