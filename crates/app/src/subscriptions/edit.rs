//! A subscription's settings (Subscribe, and Edit… in the Subscriptions window): its address
//! and name, where its files go and how they are named, quality, sound only, subtitles, a
//! channel's lists, its dates, how many files it keeps, whether its downloads start at once,
//! and, new, what its first check takes.

use std::path::PathBuf;

use egui::{Pos2, Ui, pos2};

use super::model::{DEFAULT_BACKLOG, Format, Opts, Quality, Sub, Tabs, after_ok};
use super::source::{Source, recognise};
use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r, text};

/// What OK gives: a new subscription (`id` None) or one's new settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Edited {
    pub id: Option<u64>,
    pub address: String,
    pub source: Source,
    pub name: String,
    pub opts: Opts,
    pub backlog: u32,
}

const W: f32 = 560.0;
/// Its height: a new subscription's has the first check's choice too.
fn height(adding: bool) -> f32 {
    if adding { 330.0 } else { 296.0 }
}

pub struct EditWindow {
    id: Option<u64>,
    address: String,
    /// The source it followed (its learned id kept while the address stays the same).
    was: Option<Source>,
    name: String,
    folder: String,
    pattern: String,
    quality: usize,
    format: usize,
    subtitles: bool,
    /// The ones it was downloaded with, kept.
    subs: Option<mdm_tools::video::Subs>,
    tabs: Tabs,
    after_on: bool,
    after: String,
    keep_on: bool,
    keep: String,
    start_now: bool,
    /// New: the latest few too, and how many.
    backlog_on: bool,
    backlog: String,
    error: Option<String>,
    video_dir: PathBuf,
    music_dir: Option<PathBuf>,
}

impl EditWindow {
    /// A new subscription to `address`; its files go under `video_dir` (sound under
    /// `music_dir`) unless a folder is chosen.
    pub fn adding(address: &str, video_dir: PathBuf, music_dir: Option<PathBuf>) -> Self {
        let mut opts = Opts::default();
        if let Some((_, Some(tabs))) = recognise(address) {
            opts.tabs = tabs;
        }
        let mut w = Self::with(None, address, None, "", &opts, video_dir, music_dir);
        w.backlog = DEFAULT_BACKLOG.to_string();
        w
    }

    pub fn editing(sub: &Sub, video_dir: PathBuf, music_dir: Option<PathBuf>) -> Self {
        Self::with(
            Some(sub.id),
            &sub.address,
            Some(sub.source.clone()),
            &sub.name,
            &sub.opts,
            video_dir,
            music_dir,
        )
    }

    fn with(
        id: Option<u64>,
        address: &str,
        was: Option<Source>,
        name: &str,
        o: &Opts,
        video_dir: PathBuf,
        music_dir: Option<PathBuf>,
    ) -> Self {
        EditWindow {
            id,
            address: address.trim().to_owned(),
            was,
            name: name.to_owned(),
            folder: o.folder.clone(),
            pattern: o.pattern.clone(),
            quality: Quality::ALL
                .iter()
                .position(|q| *q == o.quality)
                .unwrap_or(0),
            format: Format::ALL.iter().position(|f| *f == o.format).unwrap_or(0),
            subtitles: o.subtitles,
            subs: o.subs.clone(),
            tabs: o.tabs,
            after_on: o.after.is_some(),
            after: o.after.clone().unwrap_or_default(),
            keep_on: o.keep > 0,
            keep: if o.keep > 0 {
                o.keep.to_string()
            } else {
                "10".into()
            },
            start_now: o.start_now,
            backlog_on: false,
            backlog: String::new(),
            error: None,
            video_dir,
            music_dir,
        }
    }

    /// What the address follows now: as before while it names the same thing, else as read.
    fn source(&self) -> Option<Source> {
        let read = match recognise(&self.address) {
            Some((s, _)) => s,
            None => {
                let u = url::Url::parse(self.address.trim()).ok()?;
                matches!(u.scheme(), "http" | "https")
                    .then(|| Source::Auto { url: u.to_string() })?
            }
        };
        match &self.was {
            Some(was) if same(was, &read) => Some(was.clone()),
            _ => Some(read),
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Edited> {
        let title = if self.id.is_some() {
            // i18n: window title: a subscription's settings (Edit... in the Subscriptions window)
            crate::i18n::mark("Subscription")
        } else {
            // i18n: window title: a new subscription's settings (Subscribe)
            crate::i18n::mark("Subscribe")
        };
        window(
            ctx,
            "subs-edit",
            title,
            [W, height(self.id.is_none())],
            false,
            winui::BG(),
            |ui, o| self.body(ui, o),
        )
    }

    fn body(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Edited> {
        let p = ui.painter().clone();
        let source = self.source();
        let videos = source.as_ref().is_none_or(Source::videos);
        let channel = source.as_ref().is_some_and(Source::is_channel);
        let labels = [
            crate::i18n::t("Address:"),
            // i18n: a subscription's settings: its name
            crate::i18n::t("Name:"),
            crate::i18n::t("Save to:"),
            // i18n: a subscription's settings: how its files are named ({date} {title}...)
            crate::i18n::t("File names:"),
            // i18n: a subscription's settings: the videos' quality (Best, 1080p...)
            crate::i18n::t("Quality:"),
        ];
        let x0 = labels
            .iter()
            .map(|l| winui::text_width(&p, l).ceil())
            .fold(0.0, f32::max)
            .max(70.0)
            + 20.0;
        let right = W - 12.0;
        let row = |i: usize| 12.0 + i as f32 * 30.0;
        let label = |i: usize, s: &str, on: bool| {
            let ink = if on {
                winui::TEXT()
            } else {
                winui::TEXT_DISABLED()
            };
            text(&p, o.x + 12.0, o.y + row(i) + 15.0, s, ink);
        };
        label(0, labels[0], true);
        winui::edit(
            ui,
            r(o, x0, row(0), right - x0, 22.0),
            &mut self.address,
            true,
            false,
        );
        label(1, labels[1], true);
        winui::edit(
            ui,
            r(o, x0, row(1), right - x0, 22.0),
            &mut self.name,
            true,
            false,
        );
        if self.name.trim().is_empty() {
            // i18n: a subscription's settings: shown in the empty Name box (the site's own name is used)
            text(
                &p,
                o.x + x0 + 6.0,
                o.y + row(1) + 15.0,
                crate::i18n::t("(the site's name)"),
                winui::MUTED(),
            );
        }
        label(2, labels[2], true);
        winui::edit(
            ui,
            r(o, x0, row(2), right - x0 - 30.0, 22.0),
            &mut self.folder,
            true,
            false,
        );
        if winui::button(
            ui,
            r(o, right - 24.0, row(2), 24.0, 22.0),
            "...",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked()
        {
            let from = if self.folder.trim().is_empty() {
                self.video_dir.clone()
            } else {
                PathBuf::from(self.folder.trim())
            };
            winui::start_pick(ui.ctx(), "subs-folder", move || {
                rfd::FileDialog::new().set_directory(from).pick_folder()
            });
        }
        if let Some(d) = winui::picked(ui.ctx(), "subs-folder") {
            self.folder = d.display().to_string();
        }
        if self.folder.trim().is_empty() {
            let sound = !videos || Format::ALL[self.format].sound_only();
            let dir = match (&self.music_dir, sound) {
                (Some(m), true) => m,
                _ => &self.video_dir,
            };
            let name = if self.name.trim().is_empty() {
                "…".to_owned()
            } else {
                mdm_engine::naming::sanitize(self.name.trim())
            };
            let hint = crate::i18n::ltr(&dir.join(name).display().to_string());
            winui::text_fit(
                &p,
                o.x + x0 + 6.0,
                o.y + row(2) + 15.0,
                &hint,
                winui::MUTED(),
                o.x + right - 36.0,
            );
        }
        label(3, labels[3], true);
        let pat_w = 200.0;
        winui::edit(
            ui,
            r(o, x0, row(3), pat_w, 22.0),
            &mut self.pattern,
            true,
            false,
        );
        winui::text_fit(
            &p,
            o.x + x0 + pat_w + 10.0,
            o.y + row(3) + 15.0,
            "{title} {date} {ep} {channel}",
            winui::MUTED(),
            o.x + right,
        );
        // Quality and Format: the video tools' (a podcast's files come as they are).
        label(4, labels[4], videos);
        let qualities = [
            // i18n: a subscription's settings, Quality: the best there is
            crate::i18n::mark("Best"),
            "2160p",
            "1440p",
            "1080p",
            "720p",
            "480p",
            "360p",
        ];
        if let Some(i) = winui::combo_light(
            ui,
            r(o, x0, row(4), 100.0, 22.0),
            &qualities,
            self.quality,
            videos && !Format::ALL[self.format].sound_only(),
            "subs-quality",
        ) {
            self.quality = i;
        }
        let formats = [
            // i18n: a subscription's settings, Format: the videos themselves
            crate::i18n::mark("Video"),
            // i18n: a subscription's settings, Format: the sound only, as MP3
            crate::i18n::mark("Sound (MP3)"),
            // i18n: a subscription's settings, Format: the sound only, as M4A
            crate::i18n::mark("Sound (M4A)"),
        ];
        let fx = x0 + 112.0;
        let fw = winui::combo_fit_width(&p, &formats, 120.0, 180.0);
        if let Some(i) = winui::combo_light(
            ui,
            r(o, fx, row(4), fw, 22.0),
            &formats,
            self.format,
            videos,
            "subs-format",
        ) {
            self.format = i;
        }
        let sound = Format::ALL[self.format].sound_only();
        // i18n: a subscription's settings: the subtitles chosen in Download video saved with each video
        winui::checkbox_until(
            ui,
            pos2(o.x + fx + fw + 14.0, o.y + row(4) + 4.0),
            &mut self.subtitles,
            "Subtitles",
            videos && !sound,
            Some(o.x + right),
        );
        // A YouTube channel's lists.
        let lists_y = row(5);
        // i18n: a subscription's settings: which of a YouTube channel's lists are followed (Videos, Shorts, Live)
        label(5, crate::i18n::t("Follow:"), channel);
        let mut x = x0;
        for (on, cap) in [
            (&mut self.tabs.videos, crate::i18n::mark("Videos")),
            // i18n: a subscription's settings: a YouTube channel's Shorts (keep YouTube's word)
            (&mut self.tabs.shorts, crate::i18n::mark("Shorts")),
            // i18n: a subscription's settings: a YouTube channel's live streams
            (&mut self.tabs.live, crate::i18n::mark("Live")),
        ] {
            winui::checkbox(ui, pos2(o.x + x, o.y + lists_y + 4.0), on, cap, channel);
            x = winui::checkbox_caption_end(&p, x, cap) + 18.0;
        }
        // Dates and what is kept.
        let y = row(6);
        // i18n: a subscription's settings: only items published on or after the day typed (2026-11-01)
        winui::checkbox(
            ui,
            pos2(o.x + 12.0, o.y + y + 4.0),
            &mut self.after_on,
            "Only after",
            true,
        );
        let ax = winui::checkbox_caption_end(&p, 12.0, "Only after") + 10.0;
        if self.after_on && self.after.trim().is_empty() {
            self.after = crate::clock::now()
                .date_naive()
                .format("%Y-%m-%d")
                .to_string();
        }
        winui::edit(
            ui,
            r(o, ax, y, 100.0, 22.0),
            &mut self.after,
            self.after_on,
            false,
        );
        let kx = (ax + 140.0).max(W / 2.0);
        // i18n: a subscription's settings: "Keep the last [10]" files, older ones deleted
        winui::checkbox(
            ui,
            pos2(o.x + kx, o.y + y + 4.0),
            &mut self.keep_on,
            "Keep the last",
            true,
        );
        let nx = winui::checkbox_caption_end(&p, kx, "Keep the last") + 10.0;
        winui::edit_right(ui, r(o, nx, y, 44.0, 22.0), &mut self.keep, self.keep_on);
        self.keep.retain(|c| c.is_ascii_digit());
        self.keep.truncate(4);
        // i18n: a subscription's settings: after "Keep the last [10]": the older files are moved to the Recycle Bin
        text(
            &p,
            o.x + nx + 52.0,
            o.y + y + 15.0,
            crate::i18n::t("files"),
            if self.keep_on {
                winui::TEXT()
            } else {
                winui::TEXT_DISABLED()
            },
        );
        // i18n: a subscription's settings: new items start downloading at once (otherwise they wait in the main queue)
        winui::checkbox(
            ui,
            pos2(o.x + 12.0, o.y + row(7) + 4.0),
            &mut self.start_now,
            "Start downloads at once",
            true,
        );
        // New: what its first check takes.
        if self.id.is_none() {
            let y = row(8) + 6.0;
            winui::etched_h(&p, o.x + 12.0, o.y + y - 4.0, W - 24.0);
            let g = pos2(o.x + 12.0, o.y + y + 6.0);
            // i18n: a new subscription's settings: download only what comes from now on
            if winui::radio_light(ui, g, !self.backlog_on, "New items only", true).clicked() {
                self.backlog_on = false;
            }
            let bx = winui::checkbox_caption_end(&p, 12.0, "New items only") + 24.0;
            // i18n: a new subscription's settings: "Also the latest [3]": download that many of its latest items now too
            if winui::radio_light(
                ui,
                pos2(o.x + bx, o.y + y + 6.0),
                self.backlog_on,
                "Also the latest",
                true,
            )
            .clicked()
            {
                self.backlog_on = true;
            }
            let ex = winui::checkbox_caption_end(&p, bx, "Also the latest") + 10.0;
            winui::edit_right(
                ui,
                r(o, ex, y, 44.0, 22.0),
                &mut self.backlog,
                self.backlog_on,
            );
            self.backlog.retain(|c| c.is_ascii_digit());
            self.backlog.truncate(3);
        }
        // OK and Cancel; what is wrong, before them.
        let h = height(self.id.is_none());
        let (ok_x, ok_w) =
            winui::buttons_to_right(&p, right - 87.0 - 8.0, 8.0, &[("OK", 87.0)], 160.0)[0];
        let ok = winui::button(
            ui,
            r(o, ok_x, h - 33.0, ok_w, 21.0),
            "OK",
            ButtonKind::Default,
            false,
            None,
        )
        .clicked();
        let cancel = winui::button(
            ui,
            r(o, right - 87.0, h - 33.0, 87.0, 21.0),
            "Cancel",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        if let Some(e) = &self.error {
            winui::fit(
                ui,
                &p,
                o.x + 12.0,
                o.y + h - 18.0,
                e,
                winui::ERROR(),
                o.x + ok_x - 10.0,
                "subs-edit-error",
            );
        }
        if cancel || winui::escape_pressed(ui) {
            return Outcome::Closed;
        }
        if ok || winui::enter_pressed(ui) {
            match self.done(source) {
                Ok(done) => return Outcome::Done(done),
                Err(e) => self.error = Some(e),
            }
        }
        Outcome::Open
    }

    /// The settings as typed, or what is wrong with them.
    fn done(&self, source: Option<Source>) -> Result<Edited, String> {
        let Some(source) = source else {
            // i18n: a subscription's settings: what was typed as its address isn't a web address
            return Err(crate::i18n::t("Not a web address").into());
        };
        if !super::naming::pattern_ok(&self.pattern) {
            // i18n: a subscription's settings: the file names' pattern must hold {title} and only the words in braces offered
            return Err(crate::i18n::t(
                "File names need {title}, and only {date} {ep} {episode} {season} {channel} {id}",
            )
            .into());
        }
        if self.after_on && !after_ok(&self.after) {
            // i18n: a subscription's settings: the day after "Only after" can't be read
            return Err(crate::i18n::t("A day like 2026-11-01").into());
        }
        if source.is_channel() && !self.tabs.any() {
            // i18n: a subscription's settings: none of a channel's lists is ticked
            return Err(crate::i18n::t("Tick Videos, Shorts or Live").into());
        }
        let keep = if self.keep_on {
            self.keep.parse().unwrap_or(0)
        } else {
            0
        };
        Ok(Edited {
            id: self.id,
            address: self.address.trim().to_owned(),
            source,
            name: self.name.trim().to_owned(),
            opts: Opts {
                folder: self.folder.trim().to_owned(),
                pattern: self.pattern.trim().to_owned(),
                quality: Quality::ALL[self.quality.min(Quality::ALL.len() - 1)],
                format: Format::ALL[self.format.min(Format::ALL.len() - 1)],
                subtitles: self.subtitles,
                subs: self.subs.clone(),
                after: self.after_on.then(|| self.after.trim().to_owned()),
                keep,
                tabs: self.tabs,
                start_now: self.start_now,
            },
            backlog: if self.backlog_on {
                self.backlog.parse().unwrap_or(0)
            } else {
                0
            },
        })
    }
}

/// Whether two sources follow the same thing (a channel's id learned since, an Apple page's
/// feed found).
fn same(a: &Source, b: &Source) -> bool {
    match (a, b) {
        (
            Source::YoutubeChannel { page: p1, .. },
            Source::YoutubeChannel {
                page: p2,
                channel_id,
            },
        ) => p1.eq_ignore_ascii_case(p2) || channel_id.is_some() && a.key() == b.key(),
        (Source::ApplePodcast { id: a, .. }, Source::ApplePodcast { id: b, .. }) => a == b,
        // An address that turned out a feed or a site, typed again as it was.
        (Source::Feed { url: u1 } | Source::Site { url: u1 }, Source::Auto { url: u2 }) => u1 == u2,
        _ => a.key() == b.key(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_subscription_from_its_address() {
        let w = EditWindow::adding(
            "https://www.youtube.com/@BlenderStudio/shorts",
            PathBuf::from("V"),
            None,
        );
        assert!(
            w.tabs.shorts && !w.tabs.videos,
            "the list its address names"
        );
        let mut done = w.done(w.source()).unwrap();
        assert!(matches!(done.source, Source::YoutubeChannel { .. }));
        assert_eq!(done.backlog, 0, "new items only, unless asked");
        assert_eq!(done.opts.keep, 0);
        let mut w = EditWindow::adding("https://example.org/show", PathBuf::from("V"), None);
        w.backlog_on = true;
        done = w.done(w.source()).unwrap();
        assert!(matches!(done.source, Source::Auto { .. }));
        assert_eq!(done.backlog, DEFAULT_BACKLOG);
        let mut w = EditWindow::adding("nonsense", PathBuf::from("V"), None);
        assert!(w.done(w.source()).is_err());
        w.address = "https://www.youtube.com/@x".into();
        w.tabs = Tabs {
            videos: false,
            shorts: false,
            live: false,
        };
        assert!(w.done(w.source()).is_err(), "a list at least");
        w.tabs.live = true;
        w.pattern = "{date}".into();
        assert!(w.done(w.source()).is_err(), "names need a title");
        w.pattern = "{title}".into();
        w.after_on = true;
        w.after = "yesterday".into();
        assert!(w.done(w.source()).is_err());
        w.after = "2026-11-01".into();
        assert_eq!(
            w.done(w.source()).unwrap().opts.after.as_deref(),
            Some("2026-11-01")
        );
    }

    #[test]
    fn editing_keeps_what_the_checks_learned() {
        let mut store = super::super::store::Store::default();
        let id = store.add(
            "https://www.youtube.com/@BlenderStudio",
            Source::YoutubeChannel {
                page: "https://www.youtube.com/@BlenderStudio".into(),
                channel_id: Some("UCz75RVbH8q2jdeV5ng9uKRw".into()),
            },
            "",
            Opts::default(),
            0,
            0,
        );
        let mut w = EditWindow::editing(store.get(id).unwrap(), PathBuf::from("V"), None);
        w.keep_on = true;
        w.keep = "5".into();
        let done = w.done(w.source()).unwrap();
        assert_eq!(done.source, store.get(id).unwrap().source, "its id kept");
        assert_eq!((done.id, done.opts.keep), (Some(id), 5));
        w.address = "https://www.youtube.com/@Other".into();
        assert_ne!(
            w.done(w.source()).unwrap().source,
            store.get(id).unwrap().source
        );
    }
}
