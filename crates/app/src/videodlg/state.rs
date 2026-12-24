//! Download video's state: opened for a page, from the menu or for the browser's choice; the video
//! looked up and its choices, the helpers found, the name and folder, what it adds.

use super::*;

/// The rows the list of qualities shows at least (fewer than its eight with Sound under it).
const SHOWN: usize = 6;

impl VideoDialog {
    /// Opened from the menu: a video page's address on the clipboard is taken (read off the
    /// window's thread, put in the box on the frame it comes).
    pub fn new(folder: PathBuf) -> Self {
        VideoDialog {
            clip: crate::clipboard::Prefill::ask(),
            ..Self::blank(folder)
        }
    }

    /// The clipboard's text as the page, when it is a web address and the box is still empty
    /// (nothing typed meanwhile).
    pub(super) fn fill_from_clipboard(&mut self, clip: &str) {
        let clip = clip.trim();
        if self.page.is_empty()
            && url::Url::parse(clip).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
        {
            self.page = clip.to_owned();
        }
    }

    /// No address yet, saving into `folder` (the Video category's).
    pub(super) fn blank(folder: PathBuf) -> Self {
        let folder = folder.display().to_string();
        VideoDialog {
            sited: None,
            page: String::new(),
            context: Default::default(),
            from_browser: String::new(),
            video_dir: folder.clone(),
            music_dir: None,
            sound: false,
            folder,
            name: String::new(),
            lookup: None,
            looking: None,
            list: None,
            confirmed: None,
            tools: None,
            tools_seen: None,
            looked_up: String::new(),
            video: None,
            chosen: 0,
            rows: Default::default(),
            error: None,
            focused: false,
            start_now: None,
            auto_look: false,
            asking: Default::default(),
            helpers: None,
            subs: Vec::new(),
            sub_picks: Vec::new(),
            open_subs: false,
            embed: false,
            covers: true,
            more: Vec::new(),
            more_shown: false,
            sound_pick: Default::default(),
            per_chapter: false,
            liked_sounds: Vec::new(),
            pref: Subs::default(),
            more_subs: None,
            translated: Vec::new(),
            lists: Default::default(),
            whole: None,
            clip: Default::default(),
            preloaded: None,
            single: false,
            waiting: None,
            direct: None,
            direct_found: Default::default(),
            part_from: String::new(),
            part_to: String::new(),
            exact_cut: false,
            mark: None,
            live_start: false,
            behind: 0,
        }
    }

    /// `n` other videos wait for this window to close.
    pub fn set_behind(&mut self, n: usize) {
        self.behind = n;
    }

    /// Those that wait, said at the right of the line at `y`, no nearer than `near`: a video
    /// clicked in the browser while this window is open isn't lost.
    pub(super) fn waiting_note(&self, ui: &Ui, o: Pos2, y: f32, near: f32) {
        if self.behind == 0 {
            return;
        }
        // i18n: in Download video, at its top right: {n} other videos were clicked in the browser meanwhile; each opens in this window once this one is answered
        let note = crate::i18n::tn(
            self.behind as u64,
            "{n} more video is waiting",
            "{n} more videos are waiting",
        );
        let (p, right) = (ui.painter(), o.x + 489.0);
        let (drawn, cut) =
            winui::text_right_within(p, right, o.y + y, &note, winui::MUTED(), o.x + near);
        if cut {
            winui::full_on_hover(ui, drawn, "video-behind", &note);
        }
    }

    /// Songs get the video's picture as their cover, or don't, as last time.
    pub fn with_covers(mut self, on: bool) -> Self {
        self.covers = on;
        self
    }

    /// The languages chosen for the last video heard in several, ticked in the next.
    pub fn with_sounds(mut self, liked: Vec<String>) -> Self {
        self.liked_sounds = liked;
        self
    }

    /// What a playlist's list opens with: the subtitles preferred, its files numbered or not,
    /// and what is downloaded already.
    pub fn with_lists(mut self, start: crate::playlistdlg::Start) -> Self {
        self.lists = start;
        self
    }

    /// Offer `pref` (the preferred subtitles) for the videos looked up.
    pub fn with_subs(mut self, pref: Subs) -> Self {
        self.embed = pref.embed;
        self.pref = pref;
        self
    }

    /// Save to switches to `dir`, the Music category's folder, while a sound-only choice is
    /// chosen (#611); None (the Music category was deleted): sound goes as video does.
    pub fn with_music_folder(mut self, dir: Option<PathBuf>) -> Self {
        self.music_dir = dir.map(|d| d.display().to_string());
        self
    }

    /// Opened for `page` (Add URL was given a video's page, or the browser's button was
    /// clicked with `context`): looks it up at once.
    pub fn for_page(folder: PathBuf, page: &str, mut context: mdm_ipc::Command) -> Self {
        let own = mdm_tools::pages::video_address(page);
        // An embedded player taken to the video's own page (#359): the site that embedded it
        // isn't that page's referer, and Dailymotion refuses its own page asked with one (403).
        if own != page {
            context.referer = None;
        }
        let page = own;
        VideoDialog {
            page: page.clone(),
            from_browser: page,
            context,
            auto_look: true,
            ..Self::blank(folder)
        }
    }

    /// The videos ticked in Link grabber, `title` saying where they came from, in place of a
    /// page to look up: called on a window opened for the page they were on, its lists' start
    /// set ([`Self::with_lists`]).
    pub fn for_videos(
        mut self,
        title: String,
        videos: Vec<(url::Url, String)>,
        ctx: &egui::Context,
    ) -> Self {
        self.auto_look = false;
        self.looked_up = self.page.trim().to_owned();
        self.list = Some(crate::playlistdlg::PlaylistView::given(
            &self.looked_up,
            title,
            videos,
            self.lists.clone(),
            ctx,
        ));
        self
    }

    /// Save to is `dir`, whatever is chosen (Link grabber's "Save all to").
    pub fn saving_to(mut self, dir: Option<PathBuf>) -> Self {
        if let Some(dir) = dir {
            self.folder = dir.display().to_string();
            self.video_dir.clone_from(&self.folder);
            self.music_dir = None;
        }
        self
    }

    /// Opened for the browser's quality menu's choice: found ([`Self::picked`]), or by its key
    /// while its look-up still looks: shown at once, as Download File Info, getting the address
    /// (its name from the page's title meanwhile), the choice taken when the look-up found the
    /// video (`take_waiting`). Called as [`Self::picked`] is.
    pub fn chosen(self, p: crate::videolookup::Pick) -> Self {
        match p {
            crate::videolookup::Pick::Ready(p) => self.picked(*p),
            crate::videolookup::Pick::Waiting(w) => {
                let mut d = self;
                d.single = true;
                d.auto_look = false;
                d.looked_up = d.page.clone();
                let found = found_tools(None);
                d.tools_seen = found.clone();
                d.tools = found;
                let page = Some(d.page.as_str()).filter(|p| !p.is_empty());
                if let Some(stem) =
                    mdm_engine::naming::title_stem(d.context.video_title.as_deref(), page, &[])
                {
                    d.name = format!("{stem}.{}", w.ext_guess());
                }
                d.waiting = Some(*w);
                d
            }
        }
    }

    /// The waiting choice's look-up, as it stands: once it found the video, the choice taken
    /// ([`Self::picked`]'s way); a list, Download video lists it (looked up in the window); a
    /// failure said in the window.
    pub(crate) fn take_waiting(&mut self, ctx: &egui::Context) {
        let Some(w) = &self.waiting else { return };
        let Some(settled) = w.settled() else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        };
        self.waiting = None;
        match settled {
            Ok(p) => {
                let d = std::mem::replace(self, Self::blank(PathBuf::new()));
                *self = d.picked(p);
            }
            Err(crate::videolookup::Unsettled::List) => {
                self.single = false;
                self.looked_up.clear();
                self.auto_look = true;
            }
            Err(crate::videolookup::Unsettled::Failed(e)) => self.error = Some(e),
        }
        ctx.request_repaint();
    }

    /// Opened for the browser's quality menu's choice `p`: the video as the menu's look-up found
    /// it, that quality chosen, nothing looked up again; Download Now adds it with the look-up
    /// (its first run, `VideoAdd::preloaded`), as long as the page and the quality stay.
    /// Called on a window opened for its page ([`Self::for_page`]), subtitles and Music's folder
    /// set, which the choice follows.
    pub fn picked(self, p: crate::videolookup::Picked) -> Self {
        let mut d = self;
        d.single = true;
        d.auto_look = false;
        d.looked_up = d.page.clone();
        let found = found_tools(None);
        d.tools_seen = found.clone();
        d.tools = found;
        d.direct = p.direct.clone();
        d.set_video_with(p.video, p.merge);
        if let Some(i) = d.place_of(&p.choice) {
            d.chosen = i;
            d.rows.show_row(i, SHOWN);
            d.name_from_choice();
        }
        // yt-dlp's look-up, for its download's first run; a stream DDM read has none.
        d.preloaded = p.direct.is_none().then(|| Preloaded {
            slot: p.info,
            selector: p.choice.selector,
            label: p.choice.label,
            merge: p.merge,
        });
        d
    }

    /// Where `choice`, of another list for the same video, is in this one: with the merged
    /// qualities or without them, the same resolution or sound.
    fn place_of(&self, choice: &Choice) -> Option<usize> {
        let (_, choices) = self.video.as_ref()?;
        let place = |same: &dyn Fn(&Choice) -> bool| choices.iter().position(same);
        place(&|c| c.selector == choice.selector)
            .or_else(|| place(&|c| c.key().is_some() && c.key() == choice.key()))
            .or_else(|| place(&|c| c.label == choice.label))
    }

    /// The browser's context, while the address is still the one it came with.
    pub(super) fn context(&self) -> mdm_ipc::Command {
        if self.page.trim() == self.from_browser {
            self.context.clone()
        } else {
            mdm_ipc::Command::default()
        }
    }

    /// The choices for a looked-up video: merged qualities when ffmpeg is there (as last found:
    /// they follow when that changes, `take_tools`).
    pub(super) fn set_video(&mut self, v: Video) {
        let merge = self.tools.as_ref().is_some_and(|t| t.2.is_some());
        self.set_video_with(v, merge);
    }

    /// [`Self::set_video`], merged qualities offered or not (`merge`): as the browser's quality
    /// menu offered them, for its choice to be there.
    pub(super) fn set_video_with(&mut self, mut v: Video, merge: bool) {
        // No page reader for this site: the page's own title rather than a hash (#345).
        if self.page.trim() == self.from_browser
            && let Some(title) = page_title(&self.context, &v, &self.page)
        {
            v.title = title.to_owned();
        }
        // A stream DDM read: its own choices (a TS stream named as one).
        let mut choices = match &self.direct {
            Some(r) => r.window_choices(merge),
            None => mdm_tools::resolve::window_choices(&v, merge),
        };
        self.more = match &self.direct {
            Some(_) => Vec::new(),
            None => mdm_tools::resolve::more(&v, merge),
        };
        // Nothing to look for behind "More choices..." but the subtitles alone: in the list.
        let alone = |c: &Choice| mdm_tools::resolve::subtitles_alone(&c.selector);
        if !choices.is_empty() && self.more.iter().all(alone) {
            choices.append(&mut self.more);
        }
        let sounds = mdm_tools::resolve::sounds(&v);
        self.sound_pick = super::sound::SoundPick::new(sounds, &self.liked_sounds);
        self.more_shown = false;
        self.chosen = 0;
        self.rows = Default::default();
        self.error = choices
            .is_empty()
            .then(|| crate::i18n::t("No video this can download on that page").into());
        let ui = mdm_tools::subtitles_find::langs::from_ui(crate::i18n::code());
        let wanted: Vec<&str> = std::iter::once(ui.as_str())
            .chain(self.pref.langs.iter().map(String::as_str))
            .filter(|l| *l != ALL_UPLOADERS)
            .collect();
        self.subs = mdm_tools::resolve::sub_choices(&v, &wanted);
        self.sub_picks = first_picks(&v, &mut self.subs, &self.pref);
        self.translated = mdm_tools::resolve::translations(&v);
        self.more_subs = None;
        self.video = Some((v, choices));
        // A new video: From / To are its start and end, a live one records from now.
        self.reset_part();
        self.live_start = false;
        self.name_from_choice();
    }

    /// The Subtitles list's choice as yt-dlp is asked for it.
    pub(super) fn chosen_subs(&self) -> Subs {
        subs_at(&self.subs, &self.sub_picks, self.embed)
    }

    /// A looked-up video with subtitles in four languages, without yt-dlp or the network
    /// (`/show video-subs`: the window's check in every language, its screenshots).
    pub fn show_sample(&mut self) {
        const SAMPLE: &str = r#"{"title": "A conference talk about download managers, recorded in Lisbon",
            "duration": 1830, "language": "en", "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 29000000},
            {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "filesize": 61000000},
            {"format_id": "137", "ext": "mp4", "height": 1080, "vcodec": "avc1", "acodec": "none", "filesize": 412000000}],
            "subtitles": {"de": [{"name": "German"}], "pt-PT": [{"name": "Portuguese (Portugal)"}],
                "ar": [{"name": "Arabic"}]},
            "automatic_captions": {"en-orig": [{"name": "English (Original)"}], "en": [{"name": "English"}]}}"#;
        if let Some(v) = mdm_tools::resolve::parse(SAMPLE.as_bytes()) {
            self.page = "https://video.example/talk".into();
            self.looked_up = self.page.clone();
            self.auto_look = false;
            self.set_video(v);
        }
    }

    /// The sample page being looked up, never answered (`/show video-looking`: the choices to
    /// come, as bones, in the screenshots).
    pub fn show_sample_looking(&mut self) {
        self.page = "https://video.example/talk".into();
        self.looked_up = self.page.clone();
        self.auto_look = false;
        self.lookup = Some(Default::default());
    }

    /// A page like YouTube's when yt-dlp has no JavaScript runtime (#351): videos and sound
    /// apart, nothing carrying both (`/show video-adaptive`).
    pub fn show_sample_adaptive(&mut self) {
        const SAMPLE: &str = r#"{"title": "A conference talk about download managers, recorded in Lisbon",
            "duration": 1830, "language": "en", "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 29000000},
            {"format_id": "137", "ext": "mp4", "height": 1080, "vcodec": "avc1", "acodec": "none", "filesize": 412000000},
            {"format_id": "136", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "none", "filesize": 201000000}]}"#;
        if let Some(v) = mdm_tools::resolve::parse(SAMPLE.as_bytes()) {
            self.page = "https://video.example/talk".into();
            self.looked_up = self.page.clone();
            self.auto_look = false;
            self.set_video(v);
        }
    }

    /// A listed playlist, as [`crate::playlistdlg::PlaylistView::sample`] makes it, its quality
    /// the one at position `pick` (`/show video-playlist:7`).
    pub fn show_sample_list(&mut self, pick: &str) {
        self.page = "https://video.example/playlist".into();
        self.looked_up = self.page.clone();
        self.auto_look = false;
        self.list = Some(crate::playlistdlg::PlaylistView::sample(pick));
    }

    /// The sample's choice whose label starts with `prefix` (any case), chosen and scrolled into
    /// view (`/show video-subs:flac`: a screenshot of a choice below the list's first rows).
    pub fn pick(&mut self, prefix: &str) {
        let prefix = prefix.to_lowercase();
        let found = self.video.as_ref().and_then(|(_, choices)| {
            choices.iter().position(|c| {
                let label = c.label.to_lowercase();
                label.starts_with(&prefix)
                    || label
                        .strip_prefix("audio only ")
                        .is_some_and(|l| l.starts_with(&prefix))
            })
        });
        if let Some(i) = found {
            self.chosen = i;
            self.rows.show_row(i, SHOWN);
            self.name_from_choice();
        }
    }

    /// The sample's German and English (Original) subtitles ticked and the Subtitles list open
    /// (`/show video-subs:several`: a screenshot of several languages at once).
    pub fn tick_sample_subs(&mut self) {
        let all = all_offered(&self.subs);
        let first = 1 + usize::from(all);
        self.sub_picks = self
            .subs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.code == "de" || s.code == "en-orig")
            .map(|(i, _)| i + first)
            .collect();
        self.open_subs = true;
    }

    /// Helpers..., as its button does (`/show video-helpers`).
    pub fn open_helpers(&mut self) {
        if self.helpers.is_none() {
            self.helpers = Some(crate::helpers::Programs::new());
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, rt: &tokio::runtime::Handle) -> Outcome<VideoOut> {
        if let Some(clip) = self.clip.take() {
            self.fill_from_clipboard(&clip);
        }
        self.take_waiting(ctx);
        // Results from the background work.
        let looked = self.lookup.as_ref().and_then(|s| s.lock().unwrap().take());
        if let Some(res) = looked {
            self.lookup = None;
            self.direct = self.direct_found.lock().unwrap().take();
            match res {
                Ok(Looked::Video(v)) => self.set_video(v),
                Ok(Looked::List(l)) => {
                    if let Some((exe, browser)) = self.looking.take() {
                        self.list = Some(crate::playlistdlg::PlaylistView::start(
                            &exe,
                            &self.looked_up,
                            browser,
                            l,
                            self.lists.clone(),
                        ));
                    }
                }
                Err(e) => {
                    // Whose cookies the look-up had (#229): the extension's, or (none came) the
                    // browser's Options names, or none.
                    let sent = self.looking.as_ref().is_some_and(|(_, b)| {
                        b.cookies.as_deref().is_some_and(|c| !c.trim().is_empty())
                    });
                    let store = (!sent).then(mdm_tools::proc::browser_cookies).flatten();
                    // Only YouTube's own streaming offered (the page saw it), said so.
                    let youtube = self.looking.as_ref().and_then(|(_, b)| b.youtube.as_ref());
                    self.error = Some(sabr_lookup_error(&e, youtube).unwrap_or_else(|| {
                        plain_lookup_error(&e, sent, store.as_ref(), &self.looked_up)
                    }));
                }
            }
        }
        // The helpers as last found beside the window (#743): a new answer is taken (one that
        // came by itself, autohelpers.rs, with ffmpeg the qualities that need merging).
        self.take_tools(found_tools(Some(ctx)));
        if crate::autohelpers::downloading().is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        // A playlist's question before adding many (#69): Yes goes ahead in the window's frame.
        if let Some(list) = &mut self.list
            && let Some(now) = list.answer(ctx)
        {
            self.confirmed = Some(now);
            ctx.request_repaint();
        }
        self.more_languages(ctx);
        let out = if self.is_single() {
            window(
                ctx,
                "video-page",
                "Download File Info",
                [500.0, SINGLE_HEIGHT],
                false,
                winui::BG(),
                |ui, o| self.single_body(ui, o),
            )
        } else {
            window(
                ctx,
                "video-page",
                "Download video from a page",
                // The part's row under the list (a playlist: its options' under the subtitles).
                [500.0, 391.0 + PART_ROW],
                false,
                winui::BG(),
                |ui, o| self.body(ui, o, rt),
            )
        };
        // A playlist's quality chosen, a list or a video looked up: Save to follows (#611).
        self.follow_sound();
        // Helpers... open: on Close, the helpers are read again (another program, or DDM's own),
        // beside the window (#743): taken once read (`take_tools`).
        if let Some(h) = &mut self.helpers
            && !matches!(h.show(ctx, rt), Outcome::Open)
        {
            self.helpers = None;
            tools_changed(Some(ctx));
        }
        let folder = crate::dialogs::resolve_path(&self.folder);
        let out = crate::dialogs::ensure_folder(ctx, &mut self.asking, out, &folder);
        match out {
            Outcome::Open => Outcome::Open,
            Outcome::Closed => Outcome::Closed,
            Outcome::Done(()) => self.added().map_or(Outcome::Closed, Outcome::Done),
        }
    }

    /// [`found_tools`]'s answer, when it is a new one (the folder read again beside the window,
    /// #743): the helpers as this window knows them ([`Self::set_tools`]).
    pub(super) fn take_tools(&mut self, found: Option<Tools>) {
        if found.is_some() && found != self.tools_seen {
            self.tools_seen = found.clone();
            if let Some(t) = found {
                self.set_tools(t);
            }
        }
    }

    /// The helpers as found now: a looked-up video's qualities follow ffmpeg (the merged ones
    /// with it), as when the window read them on its own thread.
    pub(super) fn set_tools(&mut self, t: Tools) {
        let merge = |t: &Option<Tools>| t.as_ref().is_some_and(|t| t.2.is_some());
        let before = merge(&self.tools);
        self.tools = Some(t);
        if merge(&self.tools) != before
            && let Some((v, choices)) = self.video.take()
        {
            // The same video: the quality, the sound and the subtitles stay as the person chose
            // them meanwhile, and so do the name, the part and the live broadcast's start.
            // (The list's first quality is nobody's choice: the best of the new ones is.)
            let was = choices.get(self.chosen).cloned();
            let chosen = was.clone().filter(|_| self.chosen > 0);
            let more_shown = self.more_shown;
            let sound = std::mem::take(&mut self.sound_pick);
            let name = (std::mem::take(&mut self.name), self.mark.take());
            let subs = (
                std::mem::take(&mut self.subs),
                std::mem::take(&mut self.sub_picks),
            );
            let part = (
                std::mem::take(&mut self.part_from),
                std::mem::take(&mut self.part_to),
                self.exact_cut,
                self.live_start,
            );
            self.set_video(v);
            self.sound_pick = sound;
            if more_shown {
                self.show_more();
            }
            self.chosen = chosen.and_then(|c| self.place_of(&c)).unwrap_or(0);
            self.rows.show_row(self.chosen, SHOWN);
            self.name_from_choice();
            let now = self
                .video
                .as_ref()
                .and_then(|(_, choices)| choices.get(self.chosen));
            // (A choice names the file after the video, and its kind: typed over or not.)
            if was.map(|c| c.ext) == now.map(|c| c.ext.clone()) {
                (self.name, self.mark) = name;
            }
            (self.subs, self.sub_picks) = subs;
            (
                self.part_from,
                self.part_to,
                self.exact_cut,
                self.live_start,
            ) = part;
            self.follow_mark();
        }
    }

    /// What Download Now or Later adds: a playlist's videos, each its own download, or the
    /// video looked up (none when there is nothing to add).
    pub(crate) fn added(&self) -> Option<VideoOut> {
        let folder = self.save_folder();
        let start_now = self.start_now.unwrap_or(true);
        if let Some(list) = &self.list {
            let merge = self.tools.as_ref().is_some_and(|t| t.2.is_some());
            return Some(VideoOut::Many(Box::new(list.add(
                &folder,
                merge,
                start_now,
                &self.context(),
                self.category(),
            ))));
        }
        let (Some((_, choices)), Ok(page)) = (&self.video, url::Url::parse(self.page.trim()))
        else {
            return None;
        };
        let c = choices.get(self.chosen.min(choices.len().checked_sub(1)?))?;
        let name = mdm_engine::naming::sanitize(self.name.trim());
        let chosen = self.chosen_subs();
        // Download Now is greyed while the part's times can't be taken.
        let take = self.take().ok()?;
        // A part's size: its share of the whole (as long as the video's length is known).
        let duration = self.video.as_ref().and_then(|(v, _)| v.duration);
        let size = match (take.section, duration) {
            (Some(s), Some(d)) if d > 0.0 => c.size.map(|n| {
                let end = s.end.map_or(d, |e| e as f64);
                (n as f64 * ((end - s.start as f64) / d).clamp(0.0, 1.0)) as u64
            }),
            // A live broadcast has no size yet.
            _ if take.live.is_some() => None,
            _ => c.size,
        };
        Some(VideoOut::One(Box::new(VideoAdd {
            page,
            selector: c.selector.clone(),
            dest: folder.join(name),
            category: self.category(),
            size,
            // A part's size is its share of the whole: an estimate.
            size_approx: (c.approx || take.section.is_some()) && size.is_some(),
            start_now,
            context: self.context(),
            subs: subs_for_choice(c, &chosen),
            // (Not what the subtitles alone took, one language at least.)
            remember: (!self.subs.is_empty() && !self.words_alone()).then_some(chosen),
            covers: mdm_tools::resolve::holds_cover(c).then_some(self.covers),
            heard: self.sound_pick.liked(),
            // The menu's look-up, for the page and quality it was made for.
            preloaded: self
                .preloaded
                .as_ref()
                .filter(|p| p.selector == c.selector && self.page.trim() == self.looked_up)
                .map(|p| Preloaded {
                    slot: p.slot.clone(),
                    selector: p.selector.clone(),
                    label: p.label.clone(),
                    merge: p.merge,
                }),
            // The stream DDM read, while the address is still the one it read.
            direct: self
                .direct
                .clone()
                .filter(|_| self.page.trim() == self.looked_up),
            take,
        })))
    }

    /// "More choices...": every kind of picture the page has, under the list's own.
    pub(crate) fn show_more(&mut self) {
        let more = std::mem::take(&mut self.more);
        if let Some((_, choices)) = self.video.as_mut().filter(|_| !more.is_empty()) {
            self.more_shown = true;
            self.chosen = choices.len();
            choices.extend(more);
            // That more came is seen.
            self.rows
                .show_row((self.chosen + 3).min(choices.len() - 1), SHOWN);
            self.name_from_choice();
        }
    }

    /// Chooses the quality on row `row`, as a click on it does.
    #[cfg(test)]
    pub(crate) fn choose_row(&mut self, row: usize) {
        self.chosen = row;
        self.name_from_choice();
    }

    /// The choice (or the playlist's quality) saves only the sound; None while there is none.
    pub(super) fn sound_only(&self) -> Option<bool> {
        if let Some(list) = &self.list {
            return Some(list.sound_only());
        }
        let (_, choices) = self.video.as_ref()?;
        choices.get(self.chosen).map(mdm_tools::resolve::is_audio)
    }

    /// The category the download is listed under (#611), and whose folder "Change folder for
    /// this category on last selected" keeps: Music for a sound-only choice, else Video.
    pub fn category(&self) -> Category {
        if let Some(sited) = self.sited {
            return sited;
        }
        if self.music_dir.is_some() && self.sound_only() == Some(true) {
            Category::Music
        } else {
            Category::Video
        }
    }

    /// The category kept to the site of the page it opened for, if there is one.
    pub fn in_category(mut self, sited: Option<Category>) -> Self {
        self.sited = sited;
        self
    }

    /// Save to goes to the Music category's folder when the choice turns sound-only, back to
    /// Video's when it turns video again, but only while it holds the folder DDM put there: a
    /// folder the user typed or picked is theirs (#611).
    pub(super) fn follow_sound(&mut self) {
        let Some(sound) = self.sound_only() else {
            return;
        };
        if sound == self.sound {
            return;
        }
        self.sound = sound;
        let Some(music) = &self.music_dir else {
            return;
        };
        let (from, to) = if sound {
            (&self.video_dir, music)
        } else {
            (music, &self.video_dir)
        };
        if crate::dialogs::resolve_path(&self.folder) == crate::dialogs::resolve_path(from) {
            self.folder = to.clone();
        }
    }

    /// The Save to folder: the one a playlist's own folder goes under, too.
    pub fn save_folder(&self) -> PathBuf {
        crate::dialogs::resolve_path(&self.folder)
    }

    /// Whether it was opened for the video page `page` (the browser's button, as `for_page`
    /// takes it to the video's own page): a second click on it brings this window up instead of
    /// waiting behind it.
    pub fn opened_for(&self, page: &str) -> bool {
        !self.from_browser.is_empty() && self.from_browser == mdm_tools::pages::video_address(page)
    }

    /// The file name, and Save to (#611), follow the choice.
    pub(super) fn name_from_choice(&mut self) {
        if let Some((v, choices)) = &self.video
            && let Some(c) = choices.get(self.chosen)
        {
            self.name = file_name(&v.title, &self.page, c);
            // The part's mark goes on the new name (`follow_mark`).
            self.mark = None;
        }
        self.tick_for_words();
        self.follow_sound();
    }
}
