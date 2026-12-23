//! Posts (every photo and video of a social site's post, crate::postdlg): Download a post opened
//! for one and its answer, a post added with no window (a phone's share, a silent command line, a
//! server's), and a post's items added as one download each into the post's folder. A phone that
//! shared a post is told what was found in it, or why nothing (`PostLook`, crates/remote looks.rs).

use super::*;
use crate::postdlg::{Looked, Looking, PostAdd, PostDialog, PostEnd, VideoQuality};
use mdm_ipc::phone::{PostLook, PostReason, PostState};
use mdm_tools::post::{How, Item, Kind, Post, WhyNothing};

/// A post looked up with no window, added whole once found (`App::poll_post_looks`).
pub(super) struct QuietPost {
    pub(super) looking: Looking,
    pub(super) quality: VideoQuality,
    pub(super) start_now: bool,
    pub(super) context: ipc::Command,
    /// The id the phone that shared it follows the look-up by (`Command::post_look`).
    pub(super) look: Option<String>,
    /// What of it was added before its look-up ended (`Looking::take_sure`).
    pub(super) early: Option<Early>,
}

/// What of a post looked up with no window was added before its look-up ended: one helper's
/// photos or videos, the rest added once the other ended, in the same folder, numbered on.
pub(super) struct Early {
    /// The post as first found: its name names every file of it.
    named: Post,
    folder: PathBuf,
    /// The addresses added.
    added: std::collections::HashSet<String>,
    /// The place the next item takes in the names ("…-4"); a first item added alone has none.
    next: usize,
    photos: usize,
    videos: usize,
}

/// Where a post's address handed over goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PostGoes {
    /// Download a post.
    Window,
    /// Added whole, nothing asked (`/n`).
    Quiet,
}

/// Where `url`, handed over by the browser, the command line or a second launch (`cmd`), goes
/// when it is a post's address that may hold several items (`mdm_tools::post::looked_up_first`):
/// Download a post, or added whole when nothing may be asked (`/n`). None: as any address (the
/// browser's own download, a form's, an address that is no post's).
pub(super) fn post_goes(url: &url::Url, cmd: &ipc::Command) -> Option<PostGoes> {
    if cmd.browser_waits || cmd.post.is_some() || !mdm_tools::post::looked_up_first(url) {
        return None;
    }
    Some(if cmd.silent {
        PostGoes::Quiet
    } else {
        PostGoes::Window
    })
}

/// What a post looked up with no window holds so far (`early`, added before the look-up ended),
/// for the phone that shared it: found, with more to come.
fn early_look(id: &str, early: &Early, started: bool) -> PostLook {
    let n = |c: usize| u32::try_from(c).unwrap_or(u32::MAX);
    PostLook {
        look: id.to_owned(),
        state: PostState::Found,
        items: n(early.added.len()),
        photos: n(early.photos),
        videos: n(early.videos),
        started,
        title: Some(early.named.name()),
        reason: None,
        more: true,
    }
}

/// What post `looked` (looked up with no window under the id `id`) comes to, for the phone that
/// shared it: its items added (`started`: now, else queued), or why nothing was.
pub(super) fn post_look(id: &str, looked: &Looked, started: bool) -> PostLook {
    let post = &looked.post;
    // Its name only when the site said whose it is or what it says (not its address's id).
    let named = post.author.is_some() || post.title.is_some();
    let title = (named || !post.items.is_empty()).then(|| post.name());
    if post.items.is_empty() {
        let why = if looked.no_helpers {
            PostReason::NoHelper
        } else {
            match post.why_nothing() {
                WhyNothing::SignIn => PostReason::SignIn,
                WhyNothing::Removed => PostReason::Removed,
                WhyNothing::Empty => PostReason::Empty,
                WhyNothing::Refused => PostReason::Refused,
                WhyNothing::Timeout => PostReason::Timeout,
                WhyNothing::Failed => PostReason::Error,
            }
        };
        return PostLook {
            look: id.to_owned(),
            state: why.state(),
            title,
            reason: Some(why),
            ..Default::default()
        };
    }
    let (photos, videos) = post.counts();
    let n = |c: usize| u32::try_from(c).unwrap_or(u32::MAX);
    PostLook {
        look: id.to_owned(),
        state: PostState::Found,
        items: n(post.items.len()),
        photos: n(photos),
        videos: n(videos),
        started,
        title,
        reason: None,
        more: false,
    }
}

/// Save to for a post added with no window: the Video category's folder for one with videos (the
/// Music category's when they are taken as sound only), else General's.
pub(super) fn quiet_category(post: &Post, quality: &VideoQuality) -> Category {
    let videos = post.items.iter().any(|i| i.kind == Kind::Video);
    let all_videos = post.items.iter().all(|i| i.how == How::Video);
    if all_videos && quality.sound && !Category::Music.deleted() {
        Category::Music
    } else if videos {
        Category::Video
    } else {
        Category::General
    }
}

impl App {
    /// Download a post for `page` (`cmd`: what the browser's request carried), looked up at once:
    /// one window at a time, as Download video; a post handed over while it is open waits its
    /// turn, the same one again brings the window up.
    pub(super) fn open_post(&mut self, page: String, cmd: ipc::Command) {
        if let Some(open) = &self.post_dlg {
            if open.opened_for(&page) {
                dialogs::raise(&self.ui_ctx, dialogs::dialog_viewport("post-page"));
            } else if !self.post_waiting.iter().any(|(p, _)| *p == page) {
                tracing::info!(
                    "Download a post is open: a post waits ({} waiting)",
                    self.post_waiting.len() + 1
                );
                self.post_waiting.push_back((page, cmd));
            }
            return;
        }
        self.post_dlg = Some(self.post_dialog(&page, cmd));
    }

    fn post_dialog(&self, page: &str, cmd: ipc::Command) -> PostDialog {
        crate::videodlg::refresh_ytdlp(&self.rt);
        let general = self
            .settings
            .category_dir(Category::General, &self.downloads);
        let video = self.settings.category_dir(Category::Video, &self.downloads);
        PostDialog::new(&self.rt, &self.ui_ctx, page, cmd, general, video)
    }

    /// `/show post`: the window as found, for its screenshots (`post:looking`, `post:sign-in`,
    /// `post:nothing`).
    pub(super) fn show_post_sample(&mut self, which: &str) {
        let general = self
            .settings
            .category_dir(Category::General, &self.downloads);
        let video = self.settings.category_dir(Category::Video, &self.downloads);
        self.post_dlg = Some(PostDialog::sample(&self.rt, which, general, video));
    }

    /// Download a post's answer: its items added, or the one window its single item goes to;
    /// then the next post that waited.
    pub(super) fn post_answer(&mut self, ctx: &egui::Context) {
        if self.post_dlg.is_none()
            && let Some((page, cmd)) = self.post_waiting.pop_front()
        {
            self.post_dlg = Some(self.post_dialog(&page, cmd));
        }
        let Some(d) = &mut self.post_dlg else { return };
        match d.show(ctx) {
            Outcome::Open => {}
            Outcome::Closed => self.post_dlg = None,
            Outcome::Done(end) => {
                self.post_dlg = None;
                match end {
                    PostEnd::Add(add) => self.add_post(add),
                    // One video: Download video, as for any video's page.
                    PostEnd::Video { page, context } => self.open_video_page(page, context),
                    // One photo: Download File Info, as for any file.
                    PostEnd::File { url, context } => {
                        self.open_file_info(dialogs::NewUrl { url, login: None }, context, ctx)
                    }
                }
            }
        }
    }

    /// A post's address a paired phone shared (or a server's command line sent): added whole, in
    /// the quality the phone chose for its videos; "ask" opens Download a post on this computer;
    /// none chosen is answered so the phone asks (as for a video). None: not a post's address.
    pub(super) fn remote_post(&mut self, cmd: &ipc::Command) -> Option<String> {
        let page = url::Url::parse(cmd.url.as_deref()?.trim()).ok()?;
        if cmd.aria2 || !mdm_tools::post::looked_up_first(&page) {
            return None;
        }
        // A server's command line (`--headless`, no phone to ask): the default quality.
        let quality = match cmd.video_quality.as_deref() {
            None | Some("") if !cmd.remote => "1080",
            q => q.unwrap_or(""),
        };
        if quality.is_empty() {
            return Some(serde_json::json!({ "video": true, "post": true }).to_string());
        }
        let mut answer = serde_json::json!({ "pending": true, "quality": quality, "post": true });
        if quality == "ask" && !self.headless {
            // Download a post says on this computer what it found.
            self.open_post(page.to_string(), Default::default());
        } else {
            self.look_post_quietly(
                page.as_str(),
                VideoQuality::named(quality),
                !cmd.later,
                Default::default(),
                cmd.post_look.clone(),
            );
            // The phone follows the look-up by this id (`GET /api/share/{look}`).
            if let Some(look) = &cmd.post_look {
                answer["look"] = look.clone().into();
            }
        }
        Some(answer.to_string())
    }

    /// Look the post at `page` up with no window, then add every item (`poll_post_looks`); the
    /// phone following it by `look` is told what was found.
    pub(super) fn look_post_quietly(
        &mut self,
        page: &str,
        quality: VideoQuality,
        start_now: bool,
        context: ipc::Command,
        look: Option<String>,
    ) {
        let browser = crate::videodlg::from_browser(&context);
        let named = mdm_tools::post::page_items(&context.page_streams, page);
        let looking = Looking::start(&self.rt, page, browser, named, Some(self.ui_ctx.clone()));
        self.post_looks.push(QuietPost {
            looking,
            quality,
            start_now,
            context,
            look,
            early: None,
        });
    }

    /// The posts looked up with no window: what became sure of each added at once (one helper's
    /// photos or videos, while the other still looks), and each found added whole.
    pub(super) fn poll_post_looks(&mut self) {
        if self.post_looks.is_empty() {
            return;
        }
        for mut q in std::mem::take(&mut self.post_looks) {
            for part in q.looking.take_sure() {
                self.post_part_quietly(&mut q, part);
            }
            match q.looking.take() {
                None => self.post_looks.push(q),
                Some(looked) => self.post_found_quietly(q, looked),
            }
        }
    }

    /// What became sure of post `q` before its look-up ended (`part`): its items not added yet,
    /// at once, into the folder its first part chose (named after the post when it has several),
    /// numbered on; the phone that shared it hears of them (found, more to come).
    fn post_part_quietly(&mut self, q: &mut QuietPost, part: Post) {
        let early = q.early.get_or_insert_with(|| {
            let dir = self
                .settings
                .category_dir(quiet_category(&part, &q.quality), &self.downloads);
            let several = part.items.len() > 1;
            Early {
                folder: if several { dir.join(part.name()) } else { dir },
                named: Post {
                    items: Vec::new(),
                    ..part.clone()
                },
                added: Default::default(),
                next: if several { 1 } else { 0 },
                photos: 0,
                videos: 0,
            }
        });
        let fresh: Vec<Item> = part
            .items
            .into_iter()
            .filter(|i| !early.added.contains(&i.url))
            .collect();
        if fresh.is_empty() {
            return;
        }
        let place = (early.next > 0).then_some(early.next);
        early.next = if early.next > 0 {
            early.next + fresh.len()
        } else {
            // The first item alone has no place in its name: the next ones count on from 2.
            1 + fresh.len()
        };
        for i in &fresh {
            early.added.insert(i.url.clone());
            match i.kind {
                Kind::Photo => early.photos += 1,
                Kind::Video => early.videos += 1,
                Kind::Audio => {}
            }
        }
        tracing::info!(
            "post {}: {} items added before its look-up ended",
            early.named.page,
            fresh.len()
        );
        let add = crate::postdlg::post_add_turn(
            &early.named,
            fresh,
            place,
            &early.folder,
            &q.quality,
            q.start_now,
            q.context.clone(),
        );
        if let (Some(id), Some(remote)) = (&q.look, &self.remote) {
            remote.post_looked(early_look(id, early, q.start_now));
        }
        self.add_post(add);
    }

    fn post_found_quietly(&mut self, q: QuietPost, looked: Looked) {
        if let Some(early) = q.early {
            return self.post_rest_quietly(
                early,
                q.look,
                q.quality,
                q.start_now,
                q.context,
                looked,
            );
        }
        // The phone that shared it hears what came of it (at once, and when it asks).
        if let (Some(id), Some(remote)) = (&q.look, &self.remote) {
            remote.post_looked(post_look(id, &looked, q.start_now));
        }
        let post = looked.post;
        if post.items.is_empty() {
            // Not translated: a log line (no window opens for a post sent from a phone).
            let why = match (looked.no_helpers, post.why_nothing()) {
                (true, _) => "the helpers that read posts aren't there yet",
                (_, WhyNothing::SignIn) => "it is shown only to people signed in",
                (_, WhyNothing::Removed) => "the site says there is no such post",
                (_, WhyNothing::Refused) => "the site turned the helpers away for now",
                (_, WhyNothing::Timeout) => "the site took too long to answer",
                (_, WhyNothing::Failed) => "the helpers failed",
                (_, WhyNothing::Empty) => "no photo or video was found",
            };
            tracing::warn!("post {}: nothing added: {why}", post.page);
            return;
        }
        let dir = self
            .settings
            .category_dir(quiet_category(&post, &q.quality), &self.downloads);
        let add = crate::postdlg::post_add(&post, &[], &dir, &q.quality, q.start_now, q.context);
        self.add_post(add);
    }

    /// The rest of a post some of which was added before its look-up ended (`early`): the items
    /// not added yet, in the same folder, numbered on; the phone hears of the whole post.
    fn post_rest_quietly(
        &mut self,
        mut early: Early,
        look: Option<String>,
        quality: VideoQuality,
        start_now: bool,
        context: ipc::Command,
        looked: Looked,
    ) {
        let rest: Vec<Item> = looked
            .post
            .items
            .iter()
            .filter(|i| !early.added.contains(&i.url))
            .cloned()
            .collect();
        for i in &rest {
            early.added.insert(i.url.clone());
            match i.kind {
                Kind::Photo => early.photos += 1,
                Kind::Video => early.videos += 1,
                Kind::Audio => {}
            }
        }
        if let (Some(id), Some(remote)) = (&look, &self.remote) {
            let mut whole = early_look(id, &early, start_now);
            whole.more = false;
            remote.post_looked(whole);
        }
        tracing::info!(
            "post {}: the rest of it, {} items, added",
            early.named.page,
            rest.len()
        );
        if rest.is_empty() {
            return;
        }
        let place = Some(early.next.max(2));
        let add = crate::postdlg::post_add_turn(
            &early.named,
            rest,
            place,
            &early.folder,
            &quality,
            start_now,
            context,
        );
        self.add_post(add);
    }

    /// A post's items, one download each, into its folder: the folder is read once, beside the
    /// window (#743), and they are added once the names there are known (`poll_post_adds`).
    pub(super) fn add_post(&mut self, add: PostAdd) {
        let (tx, names) = std::sync::mpsc::channel();
        let (dir, ctx) = (add.folder.clone(), self.ui_ctx.clone());
        // Files being removed there (Delete with its files…) are gone first (`Removing`).
        let waits = self.removals_in(Some(&add.folder), &Writes::Folder);
        crate::launch::blocking(&self.rt, move || {
            for w in waits {
                let _ = w.recv();
            }
            let _ = tx.send(mdm_engine::naming::names_in(&dir));
            ctx.request_repaint();
        });
        self.post_adds.push((add, names));
    }

    /// The posts whose folders have been read (`add_post`), added in the order they came.
    pub(super) fn poll_post_adds(&mut self) {
        if self.post_adds.is_empty() {
            return;
        }
        let mut ready = Vec::new();
        for (add, names) in std::mem::take(&mut self.post_adds) {
            match names.try_recv() {
                Ok(there) => ready.push((add, there)),
                Err(std::sync::mpsc::TryRecvError::Empty) => self.post_adds.push((add, names)),
                // The read ended without an answer: nothing known there.
                Err(std::sync::mpsc::TryRecvError::Disconnected) => ready.push((add, Vec::new())),
            }
        }
        for (add, there) in ready {
            self.post_added(add, &there);
        }
    }

    /// Post `add`'s items added, its folder holding `there` (lowercase, read beside the window):
    /// each a name no file there and no other download has (naming::Stems), photos as files with
    /// the request the site wants, videos through yt-dlp in the quality chosen; saved once, then
    /// started as a queue (Download Now) or queued (Later).
    pub(super) fn post_added(&mut self, add: PostAdd, there: &[String]) {
        let mut stems = playlist_stems(&add.folder, there, &self.items);
        let mut ids = Vec::with_capacity(add.items.len());
        for it in add.items {
            let Ok(url) = url::Url::parse(&it.item.url) else {
                continue;
            };
            let dest = stems.pick(&it.name);
            let video = it.item.how == How::Video;
            let context = if video {
                add.context.clone()
            } else {
                crate::postdlg::file_context(&it.item, &add.page, &add.context)
            };
            let size = if video { None } else { it.item.size };
            let id = self.push_item(
                url,
                dest,
                it.category,
                String::new(),
                size,
                None,
                context,
                // i18n: how a download was added (its log): one photo or video of a social site's post
                crate::i18n::mark("from a post"),
            );
            // push_item adds at the end: no search through the list for each one.
            if video && let Some(item) = self.items.last_mut() {
                item.video = Some(model::VideoSpec {
                    selector: add.selector.clone(),
                    ..Default::default()
                });
                // Its page is its own address (`Item::web_page`).
                item.page = None;
            }
            ids.push(id);
        }
        let Some(&first) = ids.first() else { return };
        self.selection.set(first);
        if add.start_now {
            self.queues[0].items.extend(ids.iter().copied());
            self.start_queue_for(0, &ids);
        } else {
            self.queue_later(ids.clone(), self.settings.queue_panel_later);
        }
        self.dirty = true;
        tracing::info!("post {}: {} downloads added", add.page, ids.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goes(url: &str, cmd: &ipc::Command) -> Option<PostGoes> {
        post_goes(&url.parse().unwrap(), cmd)
    }

    /// A post's address handed over opens Download a post (added whole when nothing may be
    /// asked); one that is always one video, a video's page, a file, the browser's own download
    /// go on as before.
    #[test]
    fn which_window_a_posts_address_opens() {
        let plain = ipc::Command::default();
        let silent = ipc::Command {
            silent: true,
            ..Default::default()
        };
        for post in [
            "https://www.facebook.com/share/p/1AbCdEfGhI/",
            "https://www.instagram.com/p/DAbc123xyz/",
            "https://x.com/NASA/status/1800000000000000000",
            "https://www.tiktok.com/@nasa/photo/7300000000000000000",
            "https://www.reddit.com/r/space/comments/abc123/a_title/",
        ] {
            assert_eq!(goes(post, &plain), Some(PostGoes::Window), "{post}");
            assert_eq!(goes(post, &silent), Some(PostGoes::Quiet), "{post}");
        }
        for other in [
            "https://www.facebook.com/reel/1234567890",
            "https://www.tiktok.com/@nasa/video/7300000000000000000",
            "https://www.youtube.com/watch?v=abc",
            "https://example.com/file.zip",
        ] {
            assert_eq!(goes(other, &plain), None, "{other}");
        }
        let browser_download = ipc::Command {
            browser_waits: true,
            ..Default::default()
        };
        assert_eq!(
            goes(
                "https://x.com/NASA/status/1800000000000000000",
                &browser_download
            ),
            None
        );
    }

    /// What a phone that shared a post hears: the items added with their kinds and the post's
    /// name; nothing, with why (helpers missing first); the post's address never as its name.
    #[test]
    fn what_a_phone_hears_of_its_post() {
        use mdm_tools::post::Item;
        let looked = |post: Post, no_helpers: bool| Looked { post, no_helpers };
        let mut sound = Item::photo("https://a/s.mp3", "mp3");
        sound.kind = Kind::Audio;
        let found = Post {
            page: "https://x.com/a/status/1".into(),
            author: Some("Night Sky Club".into()),
            title: Some("Full moon".into()),
            items: vec![
                Item::photo("https://a/1.jpg", "jpg"),
                Item::photo("https://a/2.jpg", "jpg"),
                Item::video("https://x.com/a/status/1"),
                sound,
            ],
            ..Default::default()
        };
        let l = post_look("ab12", &looked(found, false), true);
        assert_eq!(l.look, "ab12");
        assert_eq!(l.state, PostState::Found);
        assert_eq!((l.items, l.photos, l.videos), (4, 2, 1));
        assert!(l.started && l.reason.is_none());
        assert_eq!(l.title.as_deref(), Some("Night Sky Club - Full moon"));
        let queued = post_look(
            "ab12",
            &looked(
                Post {
                    items: vec![Item::photo("https://a/1.jpg", "jpg")],
                    ..Default::default()
                },
                false,
            ),
            false,
        );
        assert!(!queued.started);
        assert_eq!(queued.items, 1);

        let nothing =
            |post: Post, no_helpers: bool| post_look("x", &looked(post, no_helpers), true);
        let private = Post {
            page: "https://www.instagram.com/p/DAbc/".into(),
            sign_in: true,
            errors: vec!["Login required".into()],
            ..Default::default()
        };
        let l = nothing(private.clone(), false);
        assert_eq!(
            (l.state, l.reason),
            (PostState::Nothing, Some(PostReason::SignIn))
        );
        assert_eq!(l.items, 0);
        assert_eq!(l.title, None, "no name made of its address");
        // No helpers yet: whatever else.
        let l = nothing(private, true);
        assert_eq!(
            (l.state, l.reason),
            (PostState::Failed, Some(PostReason::NoHelper))
        );
        let removed = Post {
            errors: vec!["HTTP Error 404: Not Found".into()],
            ..Default::default()
        };
        assert_eq!(nothing(removed, false).reason, Some(PostReason::Removed));
        let refused = Post {
            errors: vec!["HTTP Error 429: Too Many Requests".into()],
            ..Default::default()
        };
        let l = nothing(refused, false);
        assert_eq!(
            (l.state, l.reason),
            (PostState::Failed, Some(PostReason::Refused))
        );
        let words_only = Post {
            author: Some("Night Sky Club".into()),
            ..Default::default()
        };
        let l = nothing(words_only, false);
        assert_eq!(
            (l.state, l.reason),
            (PostState::Nothing, Some(PostReason::Empty))
        );
        assert!(l.title.is_some_and(|t| t.starts_with("Night Sky Club")));
    }

    /// A post added with no window: Video's folder with videos, Music's for sound only, else
    /// General's.
    #[test]
    fn where_a_post_added_with_no_window_goes() {
        use mdm_tools::post::Item;
        let photos = Post {
            items: vec![Item::photo("https://a/1.jpg", "jpg")],
            ..Default::default()
        };
        let mixed = Post {
            items: vec![
                Item::photo("https://a/1.jpg", "jpg"),
                Item::video("https://x.com/a/status/1"),
            ],
            ..Default::default()
        };
        let videos = Post {
            items: vec![Item::video("https://x.com/a/status/1")],
            ..Default::default()
        };
        let hd = VideoQuality::named("1080");
        let mp3 = VideoQuality::named("mp3");
        assert_eq!(quiet_category(&photos, &hd), Category::General);
        assert_eq!(quiet_category(&mixed, &hd), Category::Video);
        assert_eq!(quiet_category(&mixed, &mp3), Category::Video);
        assert_eq!(quiet_category(&videos, &mp3), Category::Music);
    }
}
