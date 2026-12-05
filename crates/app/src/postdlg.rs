//! Download a post: one link, every photo and video in it (a Facebook post with three photos and
//! a video, an Instagram carousel, a post on X with four pictures, a TikTok photo slideshow, a
//! Reddit gallery). A post's address opens this window, wherever it comes from (Add URL, the
//! browser's button or right-click menu, the command line, a phone's share sent to the
//! computer); the post is looked up beside it with both helpers (mdm_tools::post).
//!
//! What it holds decides what follows: one video goes on to Download video, one photo to
//! Download File Info, as any video's page and any file do; several are listed here, each ticked,
//! with its kind, its name and its size where the site says, and added as one download each
//! (Download Now / Later) into a folder named after the post, its videos in the quality chosen.
//! Nothing found is said plainly, a post that needs signing in too (with the setting that reads
//! the browser's sign-in).

use std::path::PathBuf;

use egui::{Pos2, Ui};
use mdm_tools::post::{Choice, How, Kind, Post};

use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r, text};

mod add;
mod list;
mod look;
#[cfg(test)]
mod tests;

pub use self::add::*;
pub use self::look::*;

/// The window's size.
const SIZE: [f32; 2] = [500.0, 404.0];
/// Save to's row (and the folder made there under it), the quality's, the bottom row of
/// buttons.
const SAVE_Y: f32 = 287.0;
const QUALITY_Y: f32 = 334.0;
const BOTTOM_Y: f32 = 372.0;

/// How the window ends.
pub enum PostEnd {
    /// Download Now or Later: the items ticked.
    Add(PostAdd),
    /// The post is one video: Download video for its page, as any video's (`context`: what the
    /// browser's request carried).
    Video {
        page: String,
        context: mdm_ipc::Command,
    },
    /// The post is one file (a photo): Download File Info for it, as any file, its name the
    /// post's and the request the site wants (`context`).
    File {
        url: url::Url,
        context: mdm_ipc::Command,
    },
}

pub struct PostDialog {
    rt: tokio::runtime::Handle,
    page: String,
    /// What the browser's request for the page carried (its cookies for the look-up), when it
    /// came from the browser.
    context: mdm_ipc::Command,
    looking: Option<Looking>,
    post: Option<Post>,
    no_helpers: bool,
    checked: Vec<bool>,
    chosen: usize,
    rows: winui::RowList,
    folder: String,
    /// Save to as first shown (General's folder): changed to Video's for a post with videos,
    /// unless the person changed it first.
    first_folder: String,
    video_dir: PathBuf,
    pick: usize,
    start_now: Option<bool>,
    asking: crate::dialogs::FolderGate<()>,
    helpers: Option<crate::helpers::Programs>,
    /// A screenshot's window: never hands over to another.
    sample: bool,
}

impl PostDialog {
    /// The window for the post at `page`, looked up at once; Save to is `general` (a post with
    /// photos only) or `video` (one with videos).
    pub fn new(
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        page: &str,
        context: mdm_ipc::Command,
        general: PathBuf,
        video: PathBuf,
    ) -> Self {
        let browser = crate::videodlg::from_browser(&context);
        let named = mdm_tools::post::page_items(&context.page_streams, page);
        let looking = Looking::start(rt, page, browser, named, Some(ctx.clone()));
        let folder = general.display().to_string();
        PostDialog {
            rt: rt.clone(),
            page: page.to_owned(),
            context,
            looking: Some(looking),
            post: None,
            no_helpers: false,
            checked: Vec::new(),
            chosen: 0,
            rows: Default::default(),
            first_folder: folder.clone(),
            folder,
            video_dir: video,
            pick: crate::playlistdlg::DEFAULT_PICK,
            start_now: None,
            asking: Default::default(),
            helpers: None,
            sample: false,
        }
    }

    /// Opened for this address.
    pub fn opened_for(&self, page: &str) -> bool {
        self.page == page
    }

    /// The window as found (`/show post`, its screenshots without the network): a post of
    /// several (`which` empty), one still being looked up (`looking`), one that needs signing in
    /// (`sign-in`), one with nothing (`nothing`).
    pub fn sample(
        rt: &tokio::runtime::Handle,
        which: &str,
        general: PathBuf,
        video: PathBuf,
    ) -> Self {
        let page = "https://social.example/nightsky/posts/1234567890";
        let mut post = sample_post(page);
        match which {
            "sign-in" => {
                post.items.clear();
                post.sign_in = true;
            }
            "nothing" => post.items.clear(),
            _ => {}
        }
        let looking = if which == "looking" {
            Looking::never()
        } else {
            Looking::found(Looked {
                post,
                no_helpers: false,
            })
        };
        let folder = general.display().to_string();
        PostDialog {
            rt: rt.clone(),
            page: page.into(),
            context: Default::default(),
            looking: Some(looking),
            post: None,
            no_helpers: false,
            checked: Vec::new(),
            chosen: 0,
            rows: Default::default(),
            first_folder: folder.clone(),
            folder,
            video_dir: video,
            pick: crate::playlistdlg::DEFAULT_PICK,
            start_now: None,
            asking: Default::default(),
            helpers: None,
            sample: true,
        }
    }

    /// The look-up's answer taken in: every item ticked; Save to the Video category's folder for
    /// a post with videos (when the person left it as it was).
    fn found(&mut self, looked: Looked) {
        self.no_helpers = looked.no_helpers;
        let post = looked.post;
        self.checked = vec![true; post.items.len()];
        self.chosen = post.items.len();
        self.rows = Default::default();
        let videos = post.items.iter().any(|i| i.kind == Kind::Video);
        if videos && self.folder == self.first_folder {
            self.folder = self.video_dir.display().to_string();
            self.first_folder = self.folder.clone();
        }
        self.post = Some(post);
    }

    /// The post is one item: the window it goes to instead.
    fn one(&self) -> Option<PostEnd> {
        if self.sample {
            return None;
        }
        let post = self.post.as_ref()?;
        match post.choice() {
            Choice::OneVideo(item) => Some(PostEnd::Video {
                page: item.url.clone(),
                context: self.context.clone(),
            }),
            Choice::OneFile(item) => {
                let url = url::Url::parse(&item.url).ok()?;
                let mut context = file_context(item, &post.page, &self.context);
                context.name = Some(post.file_name(0));
                context.size = item.size;
                Some(PostEnd::File { url, context })
            }
            Choice::Nothing | Choice::Several => None,
        }
    }

    /// The quality chosen for the post's videos.
    fn quality(&self) -> VideoQuality {
        let picks = crate::playlistdlg::picks(merge());
        let pick = &picks[self.pick.min(picks.len() - 1)];
        VideoQuality {
            selector: pick.selector.clone(),
            ext: pick.ext,
            sound: pick.sound_only(),
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<PostEnd> {
        let looked = self.looking.as_ref().and_then(Looking::take);
        if let Some(looked) = looked {
            self.looking = None;
            self.found(looked);
            if let Some(end) = self.one() {
                return Outcome::Done(end);
            }
        }
        let out = window(
            ctx,
            "post-page",
            // i18n: window title: download every photo and video of a social site's post (Facebook, Instagram, X, TikTok…)
            "Download a post",
            SIZE,
            false,
            winui::BG(),
            |ui, o| self.body(ui, o),
        );
        if let Some(h) = &mut self.helpers
            && !matches!(h.show(ctx, &self.rt), Outcome::Open)
        {
            self.helpers = None;
        }
        let folder = crate::dialogs::resolve_path(&self.folder);
        match crate::dialogs::ensure_folder(ctx, &mut self.asking, out, &folder) {
            Outcome::Open => Outcome::Open,
            Outcome::Closed => Outcome::Closed,
            Outcome::Done(()) => match &self.post {
                Some(post) => Outcome::Done(PostEnd::Add(post_add(
                    post,
                    &self.checked,
                    &folder,
                    &self.quality(),
                    self.start_now.unwrap_or(true),
                    self.context.clone(),
                ))),
                None => Outcome::Closed,
            },
        }
    }

    fn body(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<()> {
        let p = ui.painter().clone();
        text(
            &p,
            o.x + 11.0,
            o.y + 21.0,
            // i18n: in Download a post, above the post's address
            crate::i18n::t("Post address"),
            winui::TEXT(),
        );
        // The address as it came: there to read and copy, not to change (another post is
        // another window: Add URL).
        let mut shown = self.page.clone();
        winui::edit(ui, r(o, 11.0, 28.0, 478.0, 21.0), &mut shown, true, false);
        self.status(ui, o);
        self.checklist(ui, o);
        self.why_nothing(ui, o);
        if self.list_buttons(ui, o) && !self.sample {
            self.post = None;
            let browser = crate::videodlg::from_browser(&self.context);
            let named = mdm_tools::post::page_items(&self.context.page_streams, &self.page);
            self.looking = Some(Looking::start(
                &self.rt,
                &self.page,
                browser,
                named,
                Some(ui.ctx().clone()),
            ));
        }
        self.save_to(ui, o);
        self.quality_row(ui, o);
        self.bottom(ui, o)
    }

    /// Save to, and its folder picker.
    fn save_to(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let labels = [
            crate::i18n::t("Save to"),
            // i18n: in Download a post, before the quality its videos are downloaded in
            crate::i18n::t("Video quality"),
        ];
        let bx = label_x(&p, &labels);
        for (i, l) in labels.iter().enumerate() {
            let y = [SAVE_Y, QUALITY_Y][i] + 13.0;
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                o.y + y,
                l,
                winui::TEXT(),
                o.x + bx - 5.0,
                ("post-label", i),
            );
        }
        winui::edit(
            ui,
            r(o, bx, SAVE_Y, 459.0 - bx, 21.0),
            &mut self.folder,
            true,
            false,
        );
        if winui::button(
            ui,
            r(o, 467.0, SAVE_Y, 22.0, 21.0),
            "...",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked()
        {
            let from = self.folder.clone();
            winui::start_pick(ui.ctx(), "post-folder", move || {
                rfd::FileDialog::new().set_directory(from).pick_folder()
            });
        }
        if let Some(d) = winui::picked(ui.ctx(), "post-folder") {
            self.folder = d.display().to_string();
        }
        // Several chosen go into a folder of their own, named after the post.
        if self.chosen > 1
            && let Some(post) = &self.post
        {
            let note = crate::i18n::fmt(
                // i18n: in Download a post, under Save to: the folder made there for its files; {folder} is the post's name
                crate::i18n::t("Into a folder of its own: {folder}"),
                &[("folder", &crate::i18n::isolate(&post.name()))],
            );
            winui::fit(
                ui,
                &p,
                o.x + bx,
                o.y + SAVE_Y + 35.0,
                &note,
                winui::MUTED(),
                o.x + 489.0,
                "post-into",
            );
        }
    }

    /// The quality of the post's videos (the playlist's choices), when it has any.
    fn quality_row(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let labels = [crate::i18n::t("Save to"), crate::i18n::t("Video quality")];
        let bx = label_x(&p, &labels);
        let videos = self
            .post
            .as_ref()
            .is_some_and(|p| p.items.iter().any(|i| i.how == How::Video));
        let picks = crate::playlistdlg::picks(merge());
        let names: Vec<&str> = picks.iter().map(|p| p.label.as_str()).collect();
        let pick = self.pick.min(names.len().saturating_sub(1));
        if let Some(i) = winui::combo_light(
            ui,
            r(o, bx, QUALITY_Y, 220.0, 21.0),
            &names,
            pick,
            videos,
            "post-quality",
        ) {
            self.pick = i;
        }
    }

    /// Helpers… at the left; Download Now, Later, Cancel at the right.
    fn bottom(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<()> {
        let p = ui.painter().clone();
        let [now_at, later_at, cancel_at] = winui::buttons_to_right(
            &p,
            489.0,
            8.0,
            &[("Download Now", 105.0), ("Later", 73.0), ("Cancel", 73.0)],
            160.0,
        )[..] else {
            unreachable!("three buttons")
        };
        let helpers_at = winui::buttons_from_left(
            &p,
            11.0,
            8.0,
            &[("Helpers...", 90.0)],
            now_at.0 - 8.0 - 11.0,
        )[0];
        if winui::button(
            ui,
            r(o, helpers_at.0, BOTTOM_Y, helpers_at.1, 21.0),
            "Helpers...",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked()
            && self.helpers.is_none()
        {
            self.helpers = Some(crate::helpers::Programs::new());
        }
        let ready = self.looking.is_none() && self.chosen > 0;
        let kind = |default: bool| match (ready, default) {
            (false, _) => ButtonKind::Disabled,
            (true, true) => ButtonKind::Default,
            (true, false) => ButtonKind::Normal,
        };
        let now = winui::button(
            ui,
            r(o, now_at.0, BOTTOM_Y, now_at.1, 21.0),
            "Download Now",
            kind(true),
            false,
            None,
        )
        .clicked()
            || (ready && winui::enter_pressed(ui));
        let later = winui::button(
            ui,
            r(o, later_at.0, BOTTOM_Y, later_at.1, 21.0),
            "Later",
            kind(false),
            false,
            None,
        )
        .clicked();
        let cancel = winui::button(
            ui,
            r(o, cancel_at.0, BOTTOM_Y, cancel_at.1, 21.0),
            "Cancel",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        if cancel || winui::escape_pressed(ui) {
            return Outcome::Closed;
        }
        if ready && (now || later) {
            self.start_now = Some(now);
            return Outcome::Done(());
        }
        Outcome::Open
    }
}

/// Where the boxes start: after the widest label, in this language.
fn label_x(p: &egui::Painter, labels: &[&str]) -> f32 {
    let widest = labels
        .iter()
        .map(|l| winui::text_width(p, l))
        .fold(0.0, f32::max);
    (11.0 + widest + 8.0).clamp(80.0, 170.0)
}

/// ffmpeg is there: a video's picture and sound are joined (the qualities that need it offered).
fn merge() -> bool {
    crate::videodlg::found_tools(None).is_some_and(|(_, _, ffmpeg)| ffmpeg.is_some())
}

/// A post of several for the window's screenshots: neutral, made up, nothing of a real site's.
fn sample_post(page: &str) -> Post {
    use mdm_tools::post::Item;
    let photo = |n: u32, size: u64| {
        let mut it = Item::photo(&format!("https://media.example/nightsky/{n}.jpg"), "jpg");
        it.size = Some(size);
        it
    };
    let mut video = Item::video(&mdm_tools::post::item_page(page, 1));
    video.duration = Some(31.0);
    let mut sound = Item::photo("https://media.example/nightsky/sound.mp3", "mp3");
    sound.kind = Kind::Audio;
    Post {
        page: page.into(),
        author: Some("Night Sky Club".into()),
        title: Some("Full moon over the lake, last night".into()),
        items: vec![
            photo(1, 2_480_000),
            photo(2, 1_930_000),
            video,
            photo(3, 3_120_000),
            photo(4, 860_000),
            sound,
        ],
        ..Default::default()
    }
}
