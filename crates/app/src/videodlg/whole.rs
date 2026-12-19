//! A video whose address says it is played from a playlist: Download video says so under its
//! title, with the playlist's name and size once the site has told them (asked beside the
//! window), and takes the whole playlist in the video's place with one click.

use super::*;
use mdm_tools::resolve::ListPage;

/// The playlist the video looked up is played from.
pub(super) struct Whole {
    /// The playlist's own page.
    page: String,
    /// What the site says of it; None inside: it couldn't be looked up (it is offered all the
    /// same, and the list says why then).
    found: Arc<Mutex<Option<Option<ListPage>>>>,
}

impl Whole {
    /// The playlist at `page`, looked up with `exe` beside the window.
    fn look(
        page: String,
        exe: PathBuf,
        browser: mdm_tools::proc::FromBrowser,
        ctx: &egui::Context,
    ) -> Whole {
        let found: Arc<Mutex<Option<Option<ListPage>>>> = Default::default();
        let (out, asked, ctx) = (found.clone(), page.clone(), ctx.clone());
        crate::launch::spawn("playlist-look", move || {
            let list = match mdm_tools::resolve::look_up(&exe, &asked, &browser) {
                Ok(Looked::List(l)) => Some(l),
                Ok(Looked::Video(_)) | Err(_) => None,
            };
            *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(list);
            ctx.request_repaint();
        });
        Whole { page, found }
    }

    /// What the window says of it.
    fn text(&self) -> String {
        let found = self.found.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match found.flatten() {
            Some(ListPage {
                title,
                total: Some(n),
                ..
            }) => {
                // The form follows {count}.
                // i18n: in Download video, under a video's title: {title} = the playlist's name, {count} = how many videos it has; "Download the whole playlist" (a link) follows
                let text = crate::i18n::tn(
                    n,
                    "This video is in the playlist {title} ({count} video).",
                    "This video is in the playlist {title} ({count} videos).",
                );
                crate::i18n::fmt(
                    &text,
                    &[
                        ("title", &crate::i18n::isolate(&title)),
                        ("count", &crate::i18n::integer(n)),
                    ],
                )
            }
            // i18n: in Download video, under a video's title, while the playlist's name isn't known; "Download the whole playlist" (a link) follows
            _ => crate::i18n::t("This video is in a playlist.").to_owned(),
        }
    }
}

impl VideoDialog {
    /// The line under the video's title while it is played from a playlist: which, and a link
    /// that takes the whole of it.
    pub(super) fn whole_line(&mut self, ui: &mut Ui, o: Pos2) {
        // Only for the video looked up, its address not edited since.
        if self.video.is_none() || self.page.trim() != self.looked_up {
            return;
        }
        if self.whole.is_none()
            && let Some(page) = url::Url::parse(&self.looked_up)
                .ok()
                .and_then(|u| mdm_tools::lists::playlist_of(&u))
            && let Some(exe) = self
                .tools
                .as_ref()
                .and_then(|t| t.1.as_ref())
                .map(|t| &t.exe)
        {
            let browser = from_browser(&self.context());
            self.whole = Some(Whole::look(page, exe.clone(), browser, ui.ctx()));
        }
        let Some(whole) = &self.whole else { return };
        let p = ui.painter().clone();
        // i18n: a link in Download video, after "This video is in the playlist …": every video of it is listed, to download at once
        let label = crate::i18n::mark("Download the whole playlist");
        let wide = winui::text_width(&p, crate::i18n::t(label)).min(300.0);
        let text = whole.text();
        let rc = winui::fit(
            ui,
            &p,
            o.x + 11.0,
            o.y + 86.0,
            &text,
            winui::TEXT(),
            o.x + 489.0 - wide - 10.0,
            "video-whole",
        );
        winui::readable(ui, rc, "video-whole", &text);
        let x = o.x + 489.0 - wide;
        if winui::link(ui, &p, x, o.y + 86.0, label, "video-whole-link") {
            self.take_whole();
            ui.ctx().request_repaint();
        }
    }

    /// The whole playlist in the video's place: looked up and listed at the next frame, with
    /// what the browser sent for the video (its sign-in).
    pub(super) fn take_whole(&mut self) {
        let Some(whole) = self.whole.take() else {
            return;
        };
        let mut context = self.context();
        // Those were the video's own: its title, and the stream its player loaded.
        context.video_title = None;
        context.video_src = false;
        self.context = context;
        self.page.clone_from(&whole.page);
        self.from_browser = whole.page;
        self.auto_look = true;
    }

    /// The sample video as one of a playlist (`/show video-subs:whole`).
    pub fn show_sample_whole(&mut self) {
        self.whole = Some(Whole {
            page: "https://video.example/playlist".into(),
            found: Arc::new(Mutex::new(Some(Some(ListPage {
                title: "Download managers, a course".into(),
                total: Some(6),
                channel: None,
                channel_id: None,
                tabs: Vec::new(),
            })))),
        });
    }
}
