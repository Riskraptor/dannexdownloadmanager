//! Subscriptions (beyond IDM): channels, playlists and podcasts followed, their new videos and
//! episodes downloaded by themselves through DDM's own queue and engine.
//!
//! - **What is followed** ([`Source`], `source.rs`): a YouTube channel (its videos, Shorts or
//!   live streams as chosen) or playlist, a podcast (any RSS or Atom feed with sound or video
//!   files; an Apple Podcasts page is turned into its feed), and the channels and playlists of
//!   the other sites the video tools read (Vimeo, SoundCloud, Dailymotion...).
//! - **Checks** (`check.rs`): only the newest entries. A feed is asked by HTTP with its ETag and
//!   Last-Modified (a feed that didn't change costs one small answer); a YouTube channel through
//!   its own feed, the video tools' short flat listing standing in when the feed fails; other
//!   sites through that listing alone. Bounded in number at once and per site, each with its own
//!   time limit, so a slow or broken site never holds the others (`schedule.rs`); a site that
//!   refuses or is gone waits longer each time (backoff).
//! - **The archive** (`Sub::archive`): every entry's id ever listed, kept whatever happens to
//!   the files, the downloads or the subscription's name, and kept for a while after the
//!   subscription is removed (the same address added again downloads nothing twice).
//! - **Downloads** go through the list and its queues (`app/subs.rs`): quality, sound only,
//!   subtitles, a folder per subscription and a naming pattern (`naming.rs`), "only after a
//!   date", "keep the last N" (only files DDM downloaded for it), pause per subscription. A new
//!   subscription takes only what comes from now on, or the latest few too: never the whole back
//!   catalogue unasked.
//!
//! Everything is kept in `subscriptions.json` in the data folder, written whole and atomically.

mod check;
mod edit;
mod feed;
mod fetch;
mod listing;
mod model;
mod naming;
mod sample;
mod schedule;
mod source;
mod store;
mod window;

#[cfg(test)]
mod tests;

pub use check::*;
pub use edit::*;
pub use model::*;
pub use naming::*;
pub use sample::*;
pub use schedule::*;
pub use source::*;
pub use store::*;
pub use window::*;
