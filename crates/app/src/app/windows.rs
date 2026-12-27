//! Opening the windows: `/show <window>` by name, Download File Info, File Properties, the progress
//! windows and when a finished download's closes (Download complete then opens).

use super::*;

/// The most Download File Info windows open at once: more handed over meanwhile (a phone's or
/// a script's hundred) wait their turn, rather than covering the screen.
pub(super) const MAX_FILE_INFOS: usize = 8;

impl App {
    /// `/show <window>` (mdm_ipc::Command::show): open one of the windows by name, as its menu
    /// command does. Unknown names do nothing.
    pub(super) fn show_named(&mut self, name: &str, ctx: &egui::Context) {
        if self.show_desk(name, ctx) {
            return;
        }
        self.show_window(ctx);
        let first = self.items.first().map(|i| i.id);
        let last = self.items.last().map(|i| i.id);
        let (window, tab) = name.split_once(':').unwrap_or((name, ""));
        match window {
            "addurl" => {
                self.run(Cmd::AddUrl, None, ctx);
                // Off-screen test copies: `addurl:<address>` in its box instead of the
                // clipboard's (tools/lab/instant.ps1 times OK to Download File Info).
                if crate::offscreen()
                    && !tab.is_empty()
                    && let Some(a) = &mut self.add_url
                {
                    a.address = tab.to_owned();
                }
            }
            // MDM_CRASH_TEST=1 only (crash.rs): the crash reports' own check.
            "crash-test" => crate::crash::test(tab),
            "batch" => self.run(Cmd::Batch(false), None, ctx),
            "find" => self.run(Cmd::Find, None, ctx),
            // Tasks → Import → Earlier copy of the list... (screenshots).
            "list-copies" => self.run(Cmd::ListCopies, None, ctx),
            // View → Choose columns.
            "columns" => self.run(Cmd::CustomizeColumns, None, ctx),
            "show-key" => self.run(Cmd::ShowKey, None, ctx),
            // View → Toolbar → Customize... (screenshots).
            "toolbar" => self.run(Cmd::CustomizeToolbar, None, ctx),
            // scheduler:files, scheduler:limits, scheduler:new open it on that page, or with New
            // queue's name asked (screenshots).
            "scheduler" => match tab {
                "files" => self.run(Cmd::EditQueue(0), None, ctx),
                "new" => self.run(Cmd::NewQueue, None, ctx),
                _ => {
                    self.run(Cmd::Scheduler, None, ctx);
                    if let (Some(s), "limits") = (&mut self.scheduler, tab) {
                        s.show_limits();
                    }
                    if let (Some(s), "plan") = (&mut self.scheduler, tab) {
                        s.show_plan();
                    }
                }
            },
            // Off-screen test copies: Tasks → Export / Import (`export:ef2`, `import:txt`), their
            // file dialog answered by MDM_TEST_EXPORT_TO / MDM_TEST_IMPORT_FROM.
            "export" if crate::offscreen() => {
                self.run(Cmd::Export { ef2: tab == "ef2" }, None, ctx)
            }
            "import" if crate::offscreen() => {
                self.run(Cmd::Import { ef2: tab == "ef2" }, None, ctx)
            }
            // Tasks → Export / Import → DDM settings (screenshots): `settings-export:passwords`
            // and `:saved`; `settings-import:locked` and `:done`, with made-up settings.
            "settings-export" => {
                self.desk.settings_out = Some(crate::settingsdlg::Export::sample(tab));
            }
            "settings-import" => self.show_settings_import(tab),
            // Add Metalink with a made-up Metalink of three files (screenshots, checks); and,
            // off-screen, its Later pressed: the files become downloads in the main queue.
            "metalink" => {
                self.metalink_dlg = Some(crate::metalinkdlg::MetalinkDialog::sample(
                    self.downloads.clone(),
                    self.settings.category_dirs.clone(),
                ));
            }
            "metalink-add" if crate::offscreen() => {
                if let Some(mut m) = self.metalink_dlg.take() {
                    let add = m.press_later();
                    self.add_metalink(add);
                }
            }
            // Off-screen test copies: Link grabber's Add to queue and Download now, as its
            // buttons do.
            "grabber-add" | "grabber-start" if crate::offscreen() => {
                if let Some(mut g) = self.grabber.take() {
                    let picked = g.picked();
                    self.add_grabbed(window == "grabber-start", picked);
                }
            }
            // Link grabber with thousands of a page's links (`grabber-many:5000`), for its speed
            // and its screenshots: nothing asked of the network.
            "grabber-many" => {
                let n = tab.parse().unwrap_or(2000);
                self.show_import(Vec::new(), String::new(), false);
                if let Some(g) = &mut self.grabber {
                    g.look_up = false;
                    g.many(n);
                }
            }
            // Off-screen test copies: Download File Info's Preview pressed (its pictures).
            "file-info-preview" if crate::offscreen() => {
                if let Some(fi) = self.file_infos.last_mut() {
                    fi.press_preview(ctx);
                }
            }
            // The question about a taken name, over Download File Info (its pictures).
            "name-taken" if crate::offscreen() => {
                if let Some(fi) = self.file_infos.last_mut() {
                    fi.ask_taken();
                }
            }
            "about" => self.run(Cmd::About, None, ctx),
            // Update now's end-to-end tests (feature `test-update`, never in a release): Update
            // now pressed in the window `/show updates` opened (against MDM_UPDATE_FEED).
            #[cfg(feature = "test-update")]
            "update-now" => {
                if let Some(u) = &mut self.updates {
                    u.press_update_now();
                }
            }
            // The update window in one of its states, for its pictures (feature `test-update`):
            // `update-demo:found`, `:latest`, `:offline`, `:failed`, `:not-installed`.
            #[cfg(feature = "test-update")]
            "update-demo" => self.updates = Some(crate::help::Updates::demo(tab)),
            // The main window into the tray, as closing it does (tests and #72's measurements).
            "tray" => self.hide_to_tray(ctx),
            // Off-screen test copies: the drop target's menu, as a right-click on it opens it
            // (#208's checks; a posted click has no pointer position by the time it is seen).
            "drop-target-menu" if crate::offscreen() => {
                if let Some(at) = self.drop_target.as_ref().map(|d| d.center()) {
                    self.drop_target_menu(at, ctx);
                }
            }
            // The main window minimized, not to the tray (tests of #162).
            "minimized" => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            // Off-screen test copies: the interface zoomed (`zoom:1.5`) while running, as a
            // display's scale changing does to every window (#89's checks).
            "zoom" if crate::offscreen() => {
                if let Ok(z) = tab.parse::<f32>()
                    && (0.5..=4.0).contains(&z)
                {
                    ctx.set_zoom_factor(z);
                }
            }
            // The graphics card lost on purpose, or OpenGL drawing no more; DDM starts again
            // (renderer/lost.rs).
            #[cfg(gpu)]
            "renderer-lost" if crate::offscreen() => crate::renderer::test_device_lost(),
            "torrent-settings" => self.run(Cmd::TorrentSettings, None, ctx),
            "torrent-more" => {
                self.torrent_more = Some(crate::torrentdlg::MoreSettings::new(&self.settings));
            }
            // Add torrent looking a sample magnet up, never answered (the file list to come).
            "torrent-looking" => {
                self.open_torrent_dialog(None, ctx);
                if let Some(d) = &mut self.torrent_dlg {
                    d.show_sample_looking();
                }
            }
            // pane: the details pane beside the list, the first download chosen (pane:all: all of
            // them; pane:film: chosen only, for a film to open it). new-columns: the list's
            // newest columns shown.
            "pane" if crate::offscreen() => {
                self.settings.desk.list_pane = tab != "film";
                if tab == "all" {
                    self.run(Cmd::SelectAll, None, ctx);
                } else if let Some(id) = first {
                    self.selection.set(id);
                }
            }
            "new-columns" if crate::offscreen() => {
                for col in [list::STATE, list::LENGTH, list::AVERAGE, list::SAVED_TO] {
                    self.list.set_visible(col, true);
                }
            }
            // The first download's: Add trackers (a torrent), its right-click menu.
            "add-trackers" if first.is_some() => self.run(Cmd::TorrentTrackers, first, ctx),
            // rss:rules opens it on its Download rules tab.
            "rss" => self.run(Cmd::RssFeeds(tab == "rules"), None, ctx),
            // subscriptions:sample (made-up ones, off-screen), :edit (a new one's settings), :check.
            "subscriptions" => self.subs_show(tab),
            // library:sample (made-up entries); :movies, :series, :music, :videos, :podcasts (the
            // All view filtered), :resume, :show; :play off-screen.
            "library" => self.library_show(tab),
            // movies:later, :free, :film:ID, :series:ID (TMDB's numbers), :find:WORDS.
            "movies" => self.movies_show(tab, ctx),
            // search:sample (made-up results, nothing asked of the network), :setup.
            "search" => self.search_show(tab),
            // The Phones view (app/phones_view.rs); phones:send (off the screens) sends
            // MDM_TEST_SEND_FILES to the first phone that is away, whose question shows;
            // phones:sending (off the screens) draws made-up sends, one of them going;
            // phones:sample made-up phones and files in every part, no phone needed.
            "phones" => {
                self.view = View::Phones;
                if tab == "send" && crate::offscreen() {
                    self.phones_test_send();
                }
                self.phones.view.sample_sends = tab == "sending" && crate::offscreen();
                self.phones.view.sample_all = tab == "sample" && crate::offscreen();
            }
            // Find subtitles with a made-up film (subtitles:sample, :searching, :done, :none,
            // :account), nothing asked of the network.
            "subtitles" => crate::subfind::show_named(tab, &self.rt, ctx),
            // Convert to → Automatically... (after_cmds.rs).
            "convert-send" => self.after_cmd(crate::after::Act::Rules, None, ctx),
            // menu:torrent opens it with its Torrent submenu open. A number (menu:3) is the
            // menu bar's, below, with downloads in the list or not.
            "menu" if first.is_some() && !tab.starts_with(|c: char| c.is_ascii_digit()) => {
                if let Some(id) = first {
                    self.selection.set(id);
                }
                self.open_popup(Popup::Item(first), Pos2::new(240.0, 150.0));
                // menu:convert and menu:send: Convert to's and Send to's (after_cmds.rs).
                let wanted = match tab {
                    "convert" => "Convert to",
                    "send" => "Send to",
                    _ => "Torrent",
                };
                let sub = self
                    .item_entries(first)
                    .iter()
                    .position(|e| matches!(e, MenuEntry::Sub(l, ..) if *l == wanted));
                if let (Some(i), "torrent" | "convert" | "send") = (sub, tab) {
                    let id = format!("popup-{}", self.popup_serial);
                    chrome::open_sub_at(ctx, &id, i);
                }
            }
            // category:Music / category-delete:Music — the Categories right-click menu's
            // Properties and Delete for a category by name (#93; the docs' shots and checks);
            // category-remove:Music opens Delete with "Remove its downloads" chosen.
            "category" | "category-delete" | "category-remove" => {
                if let Some(c) = Category::all()
                    .into_iter()
                    // `/show` arrives in lower case (mdm_ipc::parse_args).
                    .find(|c| c.key().eq_ignore_ascii_case(tab) || c.shown().to_lowercase() == tab)
                {
                    let cmd = if window == "category" {
                        Cmd::CategoryProps(c)
                    } else {
                        Cmd::DeleteCategory(c)
                    };
                    self.run(cmd, None, ctx);
                    if window == "category-remove" {
                        self.confirm_category_delete =
                            self.confirm_category_delete.take().map(|d| d.removing());
                    }
                }
            }
            "video-page" => self.run(Cmd::VideoPage, None, ctx),
            // Download video from a page → Helpers... (#51).
            "video-helpers" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.open_helpers();
                }
            }
            // Download video from a page with a sample video's subtitles (#68).
            // `video-subs:flac`: with that choice picked (screenshots of the lower choices);
            // `video-subs:several`: two languages ticked, the Subtitles list open;
            // `video-subs:whole`: the video is one of a playlist.
            "video-subs" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.show_sample();
                    if tab == "several" {
                        v.tick_sample_subs();
                    } else if tab == "whole" {
                        v.show_sample_whole();
                    } else if !tab.is_empty() {
                        v.pick(tab);
                    }
                }
            }
            // The sample video, two more clicked in the browser meanwhile.
            "video-waiting" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.show_sample();
                }
                for n in 2..4 {
                    let page = format!("https://example.com/watch/{n}");
                    let (waiting, cmd) = (&mut self.video_waiting, Default::default());
                    super::video_cmds::wait_behind(waiting, page, cmd, None);
                }
            }
            // The sample page being looked up, never answered (the choices to come, as bones).
            "video-looking" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.show_sample_looking();
                }
            }
            // A page whose videos need ffmpeg (#351): without it the list has only the sound.
            "video-adaptive" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.show_sample_adaptive();
                }
            }
            // A part of the sample video chosen, 1:00 to 2:30 cut exactly; `video-part:error`: To
            // before From, as the window says it.
            "video-part" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.show_sample_part(tab);
                }
            }
            // A live broadcast looked up, recorded from its start.
            "video-live" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.show_sample_live();
                }
            }
            // A video of every kind of picture, heard in three languages; `video-kinds:more`: the
            // kinds shown.
            "video-kinds" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.show_sample_dubbed();
                    if tab == "more" {
                        v.show_more();
                    }
                }
            }
            // A sample playlist (#69), its quality by its place in the list: `video-playlist:7`.
            "video-playlist" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.show_sample_list(tab);
                }
            }
            "existing-files" => {
                // In General's folder (a test's own, set in its data folder), not the system's
                // Downloads, whose path names the user.
                let dir = self
                    .settings
                    .category_dir(Category::General, &self.downloads)
                    .join("Big Buck Bunny");
                self.shown_existing = Some(crate::dialogs::ExistingFiles::new(&[
                    dir.join("big_buck_bunny_1080p.mkv"),
                    dir.join("subtitles.srt"),
                    dir.join("poster.jpg"),
                ]));
            }
            "extension" => self.extension = Some(crate::extension::Extension::new()),
            // The Safari row's "How to Add" steps, open (screenshots).
            "safari-steps" => {
                let mut offer = crate::extension::Extension::new();
                offer.open_safari_steps();
                self.extension = Some(offer);
            }
            "language" => {
                self.run(Cmd::ChooseLanguage, None, ctx);
                // `language:reading`: its other scripts' fonts still on their way (off the
                // screens: its picture).
                if tab == "reading"
                    && crate::offscreen()
                    && let Some(picker) = &mut self.lang_picker
                {
                    picker.sample_reading();
                }
            }
            "move-rename" => self.run(Cmd::MoveRename, None, ctx),
            "shortcuts" => self.run(Cmd::Shortcuts, None, ctx),
            // The Help menu's windows and Download a gallery, for screenshots (#192). updates
            // asks GitHub, as Help → Check for updates does.
            "tell-friend" => self.run(Cmd::TellFriend, None, ctx),
            // Dannex for Android's card in the main window's corner (phone_card.rs).
            "phone-card" => self.run(Cmd::PhoneCard, None, ctx),
            "updates" => self.run(Cmd::CheckUpdates, None, ctx),
            // The note a new version shows once after an update (notes.rs), with this version's
            // notes or the newest the CHANGELOG has; `whats-new:1.1.5` as after an update from
            // that version (every release's notes since).
            "whats-new" => self.whats_new = crate::notes::WhatsNew::latest(tab),
            "checksum" if first.is_some() => self.run(Cmd::VerifyChecksum, first, ctx),
            "gallery" => {
                let dir = self
                    .settings
                    .category_dir(Category::General, &self.downloads);
                self.gallery_dlg = Some(crate::gallerydlg::GalleryDialog::new(
                    dir,
                    "https://commons.wikimedia.org/wiki/Category:Sunsets",
                ));
            }
            // Download a post, as found (screenshots without the network): a post of several,
            // `post:looking`, `post:sign-in`, `post:nothing`.
            "post" => self.show_post_sample(tab),
            "speedlimit" => self.run(Cmd::LimiterSettings, None, ctx),
            "statistics" => self.run(Cmd::Statistics, None, ctx),
            // The first download's, or `properties:<id>` that download's (screenshots of each
            // kind: a video, a file from a page, one not started yet).
            "properties" if first.is_some() => {
                let id = tab
                    .parse()
                    .ok()
                    .filter(|id| model::row(&self.items, *id).is_some());
                self.run(Cmd::Properties, id.or(first), ctx);
            }
            "delete" if first.is_some() => self.run(Cmd::Remove, first, ctx),
            // The first download's Open, as its right-click menu's (#5: a finished one whose
            // file is gone asks File missing; one whose file is there opens it with its program).
            "open" if first.is_some() => self.run(Cmd::Open, first, ctx),
            // The last download's progress window, as its Show progress opens it (opened, or back
            // from the notification area).
            "progress" => {
                if let Some(id) = last {
                    self.show_progress(id);
                }
                // progress:peers and so on: a torrent's details tab (the docs' screenshots).
                if let Some(id) = last
                    && let Some(p) = self.progress.iter_mut().find(|p| p.id == id)
                {
                    p.show_tab(tab);
                }
            }
            // View → Theme → Add a theme file, as its dialog answers (#45):
            // `theme-add:<path>` (tests of a scheme's import without the system's dialog).
            "theme-add" => {
                self.add_theme_file(std::path::Path::new(tab));
            }
            // View → Theme → a theme, as the menu picks it (#45): `theme:native` (tests of the
            // live switch without a click).
            "theme" => {
                let id = crate::chrome::label(tab);
                self.run(Cmd::Theme(id), None, ctx);
            }
            // View → Theme → Choose a theme... (its screenshots); `accent:#107c10` picks an
            // accent for the theme in use as the picker does.
            "theme-picker" => self.run(Cmd::ThemePicker, None, ctx),
            "accent" => {
                let accent = crate::palette::parse_hex(tab);
                self.run(Cmd::Accent(accent), None, ctx);
            }
            "density" => {
                let d = if tab == "comfortable" {
                    crate::look::Density::Comfortable
                } else {
                    crate::look::Density::Compact
                };
                self.run(Cmd::Density(d), None, ctx);
            }
            // View → Toolbar → Neon / 3D style, as the menu picks it: `toolbar-icons:3d` (both
            // looks in one run of screenshots).
            "toolbar-icons" => {
                let style = match tab {
                    "3d" => crate::icons::ToolbarIcons::ThreeD,
                    _ => crate::icons::ToolbarIcons::Neon,
                };
                self.run(Cmd::ToolbarIcons(style), None, ctx);
            }
            // Downloads → Clean Up Temporary Files, as if chosen: its answer, for screenshots.
            "clean-up" => self.run(Cmd::CleanUpTemp, None, ctx),
            // A menu of the menu bar open (menu:0 is Tasks), for screenshots; menu:3:draw opens
            // View with its Draw with submenu (#89).
            "menu" => {
                self.popup = None;
                let (index, sub) = tab.split_once(':').unwrap_or((tab, ""));
                let index = index.parse().unwrap_or(0);
                self.open_menu = Some(index);
                // menu:3:theme opens View → Theme (#45), menu:3:size View → Interface size (#262),
                // menu:3:toolbar View → Toolbar, menu:3:tray View → Tray icon.
                let wanted = match sub {
                    "draw" => "Draw with",
                    "theme" => "Theme",
                    "size" => "&Interface size",
                    "toolbar" => "Toolbar",
                    "tray" => "DDM &tray icon",
                    "export" => "E&xport",
                    "import" => "&Import",
                    "done" => "&When all downloads are done",
                    _ => "",
                };
                let at = self
                    .menu_entries(index)
                    .iter()
                    .position(|e| matches!(e, MenuEntry::Sub(name, ..) if *name == wanted));
                if let Some(at) = at {
                    chrome::open_sub_at(ctx, &format!("menu-{index}"), at);
                }
            }
            // Every download selected and the right-click menu open on them (Move/Rename, #333).
            "context" if tab == "all" => {
                self.run(Cmd::SelectAll, None, ctx);
                self.open_menu = None;
                if let Some(id) = self.shown_ids().first().copied() {
                    self.open_popup(Popup::Item(Some(id)), egui::pos2(360.0, 220.0));
                }
            }
            // The list header's right-click menu on column `header-menu:<slot>` (3: Status), and
            // `filter:<slot>` that column's filter box open, for screenshots.
            "header-menu" => {
                self.open_menu = None;
                let col = tab.parse().ok().filter(|c| *c < list::COLS);
                self.open_popup(Popup::Columns(col), egui::pos2(480.0, 140.0));
            }
            // `filter:<slot>:<text>` filters by that text instead (the filtered look).
            "filter" => {
                let (col, text) = tab.split_once(':').unwrap_or((tab, ""));
                if let Ok(c) = col.parse::<usize>()
                    && c < list::COLS
                {
                    if text.is_empty() {
                        self.list.open_filter(c);
                    } else {
                        self.list.filters[c] = Some(list::Filter::Text(text.to_owned()));
                    }
                }
            }
            // `context:<id>`: that download's right-click menu (Show progress on an unfinished
            // one), for screenshots.
            "context"
                if tab
                    .parse::<u64>()
                    .is_ok_and(|id| model::row(&self.items, id).is_some()) =>
            {
                let id = tab.parse::<u64>().unwrap_or_default();
                self.open_menu = None;
                self.selection.set(id);
                self.open_popup(Popup::Item(Some(id)), egui::pos2(360.0, 220.0));
            }
            // A finished archive's right-click menu (Extract, #37), for screenshots.
            "context" => {
                let archive = self
                    .items
                    .iter()
                    .rev()
                    .find(|i| {
                        i.status == Status::Complete
                            && crate::extractq::archive_name(&i.file_name)
                            && mdm_extract::volume_key(&i.file_name).is_none_or(|v| v.is_first())
                    })
                    .or(self.items.last())
                    .map(|i| i.id);
                self.open_menu = None;
                if let Some(id) = archive {
                    self.selection.set(id);
                    self.open_popup(Popup::Item(Some(id)), egui::pos2(360.0, 220.0));
                }
            }
            // Site grabber's list of files found (its screenshots); site-grabber:start (save,
            // explore, run, files-early) on that page.
            "site-grabber" => self.grab_sample(tab),
            // Off-screen test copies: Site grabber on an address with the offline template, as
            // its Start does, then its Download all (tests/site_grab.rs).
            "site-grabber-run" if crate::offscreen() => self.grab_test_run(tab),
            "site-grabber-download" if crate::offscreen() => self.grab_test_download(),
            // Link grabber with a page's links, looked up (the docs' screenshots, #37);
            // `grabber:videos`: a channel's page, its videos; `grabber:pages`: a page with
            // nothing but links to other pages.
            // The small window of the running downloads; `small-window:passing`: as a click on the
            // notification-area icon shows it.
            "small-window" if tab == "passing" => {
                self.desk.small = Some(crate::smallwin::Small::passing(None));
                ctx.request_ui_pass(egui::ViewportId::ROOT);
            }
            "small-window" => {
                self.settings.desk.small_window = true;
                ctx.request_ui_pass(egui::ViewportId::ROOT);
            }
            "grabber" => {
                self.show_import(Vec::new(), String::new(), false);
                if let Some(g) = &mut self.grabber {
                    match tab {
                        "videos" => g.sample_videos(),
                        "pages" => g.sample_pages(),
                        "folder" => g.sample_folder(),
                        "tabs" => g.sample_tabs(),
                        // Empty, as its window opens (screenshots).
                        "empty" => {}
                        _ => g.sample(),
                    }
                }
            }
            "options" => {
                let page = match tab {
                    "types" | "addresses" => 1,
                    "saveto" => 2,
                    "downloads" | "progress" | "virus" => 3,
                    "connection" | "dns" | "exception" => 4,
                    "proxy" | "socks" => 5,
                    "logins" | "login" => 6,
                    "accounts" => 7,
                    "archives" => 10,
                    "sounds" => 8,
                    "regional" => 9,
                    "remote" | "pair" | "aria2" => 11,
                    t if t.starts_with("lanpair") => 11,
                    "phones" => 11,
                    "ed2k" => 12,
                    _ => 0,
                };
                self.run(Cmd::Options, None, ctx);
                self.options = self.options.take().map(|o| o.on_page(page));
                self.raise_options = true;
                // General → Download panels → Edit... (the video button's settings).
                if tab == "panels" {
                    self.options = self.options.take().map(|o| o.with_panels());
                }
                // A window over a page (screenshots, #192): options:test, options:account.
                self.options = self.options.take().map(|o| o.with_window(tab));
                // Remote → Pair a device... (the docs' screenshots, #141).
                if tab == "pair" {
                    self.options = self.options.take().map(|o| o.with_pairing());
                }
                // Remote → Pair with DDM... (LAN Boost's screenshots).
                // "lanpair:NAME": the DDM of that name picked once listed.
                // Remote → Files and reach... (Tasks → Send to phone... opens it too).
                if tab == "phones" {
                    self.options = self.options.take().map(|o| o.with_phones());
                }
                // Remote → aria2 programs...
                if tab == "aria2" {
                    self.options = self.options.take().map(|o| o.with_aria2_window());
                }
                if let Some(rest) = tab.strip_prefix("lanpair") {
                    let to = rest.strip_prefix(':').map(str::to_owned);
                    self.options = self.options.take().map(|o| o.with_lan_pairing(to));
                    // "lanpair-joining", "lanpair-waiting": its waits, made up (off the screens).
                    if let Some(sample) = rest.strip_prefix('-') {
                        self.options = self.options.take().map(|o| o.with_lan_sample(sample));
                    }
                }
            }
            // The network's windows (app/why_slow.rs): why-slow, cert-ask, cap-ask, wait-ask,
            // cap-notice.
            _ => self.show_network(window, tab),
        }
    }

    /// Open (or bring back) the File Properties of a download.
    pub(super) fn properties(&mut self, id: u64) {
        if self.properties.iter().any(|p| p.id == id) {
            dialogs::raise(
                &self.ui_ctx,
                dialogs::dialog_viewport(&format!("properties-{id}")),
            );
            return;
        }
        let route = self.debrid_route();
        if let Some(item) = model::row(&self.items, id) {
            self.properties
                .push(crate::properties::Properties::new(item, route));
        }
    }

    /// File Properties → OK.
    pub(super) fn apply_properties(&mut self, c: crate::properties::Changes) {
        let Some(item) = self.item(c.id) else { return };
        item.description = c.description;
        item.login = c.login;
        item.context.referer = c.referer;
        if let Some(request) = c.request {
            request.apply(item);
        }
        // "Through …" changed (#44): the next start goes the new way. The service's link is
        // dropped from the resume state: directly, it continues from the host's own address;
        // through the account, from a new link the service gives. The size and validators
        // still have to match.
        let state = mdm_engine::state::state_path(&item.dest);
        if let Some(direct) = c.direct {
            item.direct = direct;
            item.note(if direct {
                // i18n: event log: File Properties: the download no longer goes through the debrid account
                crate::i18n::t("Set to download directly, not through the debrid account")
                    .to_owned()
            } else {
                // i18n: event log: File Properties: the download goes through the debrid account again
                crate::i18n::t("Set to download through the debrid account").to_owned()
            });
        }
        // The resume state follows "Through…" and Refresh download address (`follow_state`),
        // rewritten beside the window (#743: its folder may be on a drive slow to answer); the
        // row's next start waits for it, as for Redownload's removal (`StartLook::clearing`).
        if c.direct.is_some() || c.address.is_some() {
            let (direct, address) = (c.direct.is_some(), c.address.clone());
            let before = self.clearing.remove(&c.id);
            let (done, clearing) = std::sync::mpsc::channel();
            crate::launch::blocking(&self.rt, move || {
                if let Some(before) = before {
                    let _ = before.recv();
                }
                follow_state(&state, direct, address.as_ref());
                let _ = done.send(());
            });
            self.clearing.insert(c.id, clearing);
        }
        let Some(item) = self.item(c.id) else { return };
        if let Some(url) = c.address {
            // Refresh download address: the resume state follows (above), so the download
            // continues from the new address (its size and validators still have to match).
            // Where the browser's download of the old address ended isn't this one's (#630).
            item.context.final_url = None;
            item.note(crate::i18n::fmt(
                crate::i18n::t("Address changed to {host}"),
                &[("host", &crate::i18n::ltr(url.host_str().unwrap_or("?")))],
            ));
            item.url = url;
            item.error = None;
            if item.status == Status::Error {
                item.status = Status::Stopped;
            }
        }
        // Moved into the folder it is already in: nothing to do (it became "a (1).zip"). Its
        // free name there is looked for beside the window (#743); it moves once found.
        let move_to = c
            .move_to
            .filter(|dir| item.dest.parent() != Some(dir.as_path()));
        let name = item.file_name.clone();
        self.dirty = true;
        if let Some(dir) = move_to {
            let id = c.id;
            self.ask_beside(move || {
                Beside::Moves(vec![(id, mdm_engine::naming::destination(&dir, &name))])
            });
        }
    }

    /// Download `id`'s progress window on the screen, as the person asked (the row's Show
    /// progress, the tray's Downloads in progress, a double-click set to Open): opened when it
    /// has none, back from the notification area when hidden there (#63), in front when behind.
    /// Whatever the progress window's start view (Options → Downloads → Customize).
    pub(super) fn show_progress(&mut self, id: u64) {
        if !self.progress.iter().any(|p| p.id == id) {
            let p = self.new_progress(id);
            self.progress.push(p);
        } else if let Some(p) = self.progress.iter_mut().find(|p| p.id == id && p.hidden) {
            // Hidden in the tray (#63): back, as it was.
            p.hidden = false;
        } else {
            // Open already, behind or minimized: to the front.
            dialogs::raise(
                &self.ui_ctx,
                egui::ViewportId::from_hash_of(("progress", id)),
            );
        }
    }

    /// The progress window of download `id`, just started or resumed by the person (Start
    /// Download, Resume, the browser's download with no dialog): opened as Options → Downloads
    /// → Customize "Download progress" dialog says (shown, minimized, or hidden in the
    /// notification area), and one hidden there shows again unless that start view is hidden.
    /// A queue's downloads open none: they start hidden, and Show progress or the tray brings
    /// one up.
    pub(super) fn open_started_progress(&mut self, id: u64) {
        let tray = self.tray_available();
        let opens = crate::progress::opens(self.settings.progress_view, tray);
        if let Some(p) = self.progress.iter_mut().find(|p| p.id == id) {
            if p.hidden && opens != crate::progress::Opens::Hidden {
                p.hidden = false;
            }
            return;
        }
        let mut p = self.new_progress(id);
        p.open_as(opens);
        self.progress.push(p);
    }

    /// A new progress window for download id, its tabs as Options → Downloads → Customize
    /// says.
    pub(super) fn new_progress(&self, id: u64) -> Progress {
        let s = &self.settings;
        Progress::new(id, s.show_complete)
            .with_tabs(s.progress_tab_limiter, s.progress_tab_completion)
            .with_details(s.desk.progress_details)
    }

    /// A finished download's progress window closes, and Download complete opens for it (`early`:
    /// the downloads Download File Info windows started early, which stay quiet).
    pub(super) fn close_finished(&mut self, id: u64, early: &[u64]) {
        // This file's "Show download complete dialog" (its progress window's Options on
        // completion tab) once changed there, read before the window closes; else Options' as it
        // is now (a "Don't show this again" meanwhile included).
        let window = self.progress.iter().find(|p| p.id == id);
        let this_file = match window.and_then(Progress::shows_complete) {
            Some(shown) => shown,
            // One of a batch (a grabber's) without a window of its own opens none as it ends.
            None if window.is_none() && self.batch_quiet(id) => false,
            None => self.settings.show_complete,
        };
        if let Some(w) = window.and_then(Progress::when_done) {
            self.when_done(w);
        }
        self.progress.retain(|p| p.id != id);
        if early.contains(&id) {
            return;
        }
        // A torrent watched without saving (Watch now) is no download to announce: it goes when
        // its player closes, unless kept.
        if model::row(&self.items, id).is_some_and(|i| i.only_watched()) {
            return;
        }
        // Notify when downloads complete: those whose Download complete window doesn't open.
        if self.settings.notify_complete
            && !this_file
            && let Some(i) = model::row(&self.items, id)
        {
            self.tray_kept.notifier.done(&i.file_name, Instant::now());
        }
        if this_file && !self.complete.iter().any(|c| c.id == id) {
            self.tell_finished(id);
        }
    }

    /// Download File Info for an address from Add URL, the browser (`context`) or the command
    /// line: a window of its own beside those already open, as IDM opens one per link clicked.
    /// Past [`MAX_FILE_INFOS`] the next waits its turn (the browser has already given its own
    /// copy up, so none may be dropped).
    pub(super) fn open_file_info(
        &mut self,
        new: dialogs::NewUrl,
        context: ipc::Command,
        ctx: &egui::Context,
    ) {
        self.open_file_info_with(new, context, None, ctx);
    }

    /// [`Self::open_file_info`]; `pick`: the one file of a Metalink read from a file (its
    /// first source is `new`'s address), which the dialog downloads with its mirrors and hashes
    /// (`FileInfo::apply_metalink`).
    pub(super) fn open_file_info_with(
        &mut self,
        new: dialogs::NewUrl,
        context: ipc::Command,
        pick: Option<crate::metalinkdlg::Pick>,
        ctx: &egui::Context,
    ) {
        // A link clicked twice: its window comes forward instead of a second one.
        if pick.is_none() {
            let asked = (&new.url, &context);
            let same = |url: &url::Url, context: &ipc::Command| {
                super::duplicates::same_file((url, context), asked)
            };
            if let Some(open) = self.file_infos.iter().find(|f| same(&f.url, &f.context)) {
                tracing::info!("Download File Info: already open for this file: brought forward");
                dialogs::raise(ctx, dialogs::dialog_viewport(&open.window_id()));
                return;
            }
            if self
                .file_info_waiting
                .iter()
                .any(|(n, c, p)| p.is_none() && same(&n.url, c))
            {
                return;
            }
        }
        if self.file_infos.len() >= MAX_FILE_INFOS {
            self.file_info_waiting.push_back((new, context, pick));
            return;
        }
        let direct = crate::debrid::browser_started(&context);
        let request = self.request_parts(&new.url, new.login.as_ref(), &context, direct);
        let mut fi = FileInfo::new(
            new,
            context,
            request,
            self.debrid_route(),
            self.downloads.clone(),
            self.settings.category_dirs.clone(),
            &self.rt,
            ctx,
        );
        // A folder the command line gave (`/p`) is that download's, not the category's from
        // now on.
        fi.remember =
            self.settings.change_folder_on_last && dialogs::given_place(&fi.context).0.is_none();
        fi.folders = self.settings.folder_history.clone();
        if let Some(pick) = pick {
            fi.apply_metalink(pick, ctx);
        }
        // The lowest slot no open window has: its window id and place (a later one opens a
        // little down and right of the first, dialogs::file_info_id).
        fi.slot = (0..)
            .find(|s| self.file_infos.iter().all(|f| f.slot != *s))
            .unwrap_or_default();
        self.file_infos.push(fi);
    }
}

/// File Properties' changes to a download's resume state at `state`, so that it continues as
/// they say: "Through…" changed (`direct`: the service's link dropped, it continues from the
/// host's own address or a new link), a new address (`address`). None there: nothing to change.
/// Reads and writes the disk: for a thread other than the window's (#743).
pub(super) fn follow_state(state: &std::path::Path, direct: bool, address: Option<&url::Url>) {
    use mdm_engine::state::ResumeState;
    if direct && let Ok(mut saved) = ResumeState::load(state) {
        saved.final_url = saved.url.clone();
        let _ = saved.write(state);
    }
    if let Some(url) = address
        && let Ok(mut saved) = ResumeState::load(state)
    {
        saved.url = url.clone();
        saved.final_url = url.clone();
        let _ = saved.write(state);
    }
}

/// The finished downloads whose progress windows close at `now` (then Download complete opens):
/// of the ones just `finished`, those without a window on screen (`shown`), at once. A window on
/// screen first shows its download whole for a moment ([`progress::SHOWN_WHOLE`]; its bar glides
/// a little behind the figures and would close short of the end): kept in `finishing` with when
/// it finished, it closes once that moment is over, unless the download was started again
/// meanwhile (no longer `complete`): its window stays for the new run.
pub(super) fn finished_windows(
    finished: Vec<u64>,
    shown: impl Fn(u64) -> bool,
    complete: impl Fn(u64) -> bool,
    finishing: &mut Vec<(u64, Instant)>,
    now: Instant,
) -> Vec<u64> {
    let mut close = Vec::new();
    for id in finished {
        if shown(id) {
            finishing.push((id, now));
        } else {
            close.push(id);
        }
    }
    finishing.retain(|&(id, at)| {
        let wait = now.duration_since(at) < progress::SHOWN_WHOLE;
        if !wait && complete(id) {
            close.push(id);
        }
        wait
    });
    close
}
