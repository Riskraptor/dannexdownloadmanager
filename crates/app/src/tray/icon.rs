//! The icon in the notification area with its menu: made, kept up to date (its picture, tip and
//! entries, in the user's language) and its commands; on Windows the shell is asked through the
//! watcher's thread.

use super::*;

pub struct Tray {
    limiter_on: CheckMenuItem,
    limiter_off: CheckMenuItem,
    /// The Speed Limiter's speeds (KBytes/sec), each checked while it is the one in force.
    presets: Vec<(u64, CheckMenuItem)>,
    limiter_shown: std::cell::Cell<Option<(bool, u64)>>,
    /// Pause all and Resume all, enabled as there is something to pause or resume.
    pause_all: MenuItem,
    resume_all: MenuItem,
    pause_shown: std::cell::Cell<Option<(bool, bool)>>,
    notify: CheckMenuItem,
    /// Start and Stop main download queue: one of them enabled, as the queue runs.
    start_queue: MenuItem,
    stop_queue: MenuItem,
    queue_running: std::cell::Cell<Option<bool>>,
    /// The icon itself, kept for as long as the tray (Windows asks and tells the shell about it
    /// from the watcher's thread, through its hidden window).
    #[cfg_attr(windows, allow(dead_code))]
    tray: TrayIcon,
    /// The tip shown and when, so the shell is told at most once a second.
    tip: std::cell::RefCell<(String, Option<std::time::Instant>)>,
    rx: Receiver<TrayCmd>,
    /// "Downloads in progress": one entry per running download, rebuilt when they change.
    downloads: Submenu,
    shown_downloads: std::cell::RefCell<Vec<(u64, String)>>,
    download_ids: Arc<Mutex<Vec<(MenuId, u64)>>>,
    /// Every entry with its English text, to translate again when the language changes.
    labels: Vec<(Entry, &'static str)>,
    /// What [`Tray::icon`] last saw and when: the minimize path asks every frame, and the menu
    /// bar shouldn't be asked that often (a second of staleness is enough).
    #[cfg(target_os = "macos")]
    visible_checked: std::cell::Cell<Option<(Icon, std::time::Instant)>>,
    /// The menu bar's last answer, logged when it changes.
    #[cfg(target_os = "macos")]
    answer: std::cell::Cell<Option<bool>>,
    /// The thread that asks the shell about the icon, sets its tip and shows its notifications
    /// (#747: never the window's).
    #[cfg(windows)]
    watch: watch::Watch,
    /// The last answer the window took from it, for a frame where the watcher is busy writing
    /// the next.
    #[cfg(windows)]
    seen: std::cell::Cell<Option<watch::Seen>>,
    /// The picture's look as last given to the shell.
    look: std::cell::Cell<Look>,
    /// The taskbar's icon size and whether it is dark, as last asked (every 2 s: the user can
    /// change either at any time), and when.
    place: std::cell::Cell<(u32, bool, std::time::Instant)>,
    /// When the icon was made: the sweep's clock.
    born: std::time::Instant,
    ctx: egui::Context,
}

/// A menu entry whose text is translated.
enum Entry {
    Item(MenuItem),
    Check(CheckMenuItem),
    Sub(Submenu),
}

impl Tray {
    /// What the shell says of the icon, as the window may act on it: closing, Minimize to the
    /// notification area and the start with the session ask it every frame. Windows: the last
    /// answer of the watcher's thread, never waiting for the shell; macOS: the menu bar item's
    /// frame (AppKit's, asked on the window's thread), a second old at most. Linux has no such
    /// question: its [`available`] stands for it.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    pub fn icon(&self) -> Icon {
        if let Some(v) = test_visible() {
            return v;
        }
        #[cfg(windows)]
        return watch::icon(self.seen(), std::time::Instant::now());
        #[cfg(target_os = "macos")]
        {
            if let Some((icon, checked)) = self.visible_checked.get()
                && checked.elapsed() < std::time::Duration::from_secs(1)
            {
                return icon;
            }
            self.icon_now()
        }
    }

    /// [`Tray::icon`], for closing: on macOS without the one-second cache (an icon gone since must
    /// not hide the window); on Windows the same last answer, whose age it weighs.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    pub fn icon_now(&self) -> Icon {
        if let Some(v) = test_visible() {
            return v;
        }
        #[cfg(windows)]
        return self.icon();
        #[cfg(target_os = "macos")]
        {
            // MDM_TEST_TRAY_RECT=0: the menu bar gives the item no place.
            let placed = self.tray.rect().is_some()
                && std::env::var_os("MDM_TEST_TRAY_RECT").is_none_or(|v| v != "0");
            if self.answer.replace(Some(placed)) != Some(placed) {
                tracing::info!("tray icon: placed {placed}");
            }
            let icon = if placed { Icon::There } else { Icon::Gone };
            self.visible_checked
                .set(Some((icon, std::time::Instant::now())));
            icon
        }
    }

    /// Whether a window hidden in the notification area should come back to the taskbar: the
    /// shell, running and answering, has said for some seconds that it has no icon of DDM's
    /// (`watch::rescue`). Never on no answer. Windows only: macOS leaves a window hidden in the
    /// menu bar as it was.
    #[cfg(windows)]
    pub fn rescue(&self) -> bool {
        test_visible().is_none() && watch::rescue(self.seen(), std::time::Instant::now())
    }

    /// The watcher's last answer, or the one the window took before while it is busy writing.
    #[cfg(windows)]
    fn seen(&self) -> Option<watch::Seen> {
        if let Some(seen) = self.watch.latest() {
            self.seen.set(Some(seen));
        }
        self.seen.get()
    }

    /// The icon and its menu, in `style`; events wake `ctx`. None if the shell refuses the icon
    /// (logged). `limiter`: the Speed Limiter on, and its speed for one file (KBytes/sec);
    /// `notify`: Notify when downloads complete.
    pub fn new(
        ctx: &egui::Context,
        limiter: (bool, u64),
        notify: bool,
        style: TrayStyle,
    ) -> Option<Tray> {
        let menu = Menu::new();
        let mut items = Vec::new();
        let mut labels = Vec::new();
        // Labels are translated here and again by `relabel` when the language changes.
        let mut add = |m: &Menu, label: &'static str, cmd: TrayCmd| {
            let item = MenuItem::new(crate::i18n::t(label), true, None);
            items.push((item.id().clone(), cmd));
            m.append(&item).ok();
            labels.push((Entry::Item(item.clone()), label));
            item
        };
        add(&menu, crate::i18n::mark("Open DDM"), TrayCmd::Show);
        menu.append(&PredefinedMenuItem::separator()).ok();
        let mark = crate::i18n::mark;
        add(&menu, mark("Add new download"), TrayCmd::AddUrl);
        add(&menu, mark("Add batch download"), TrayCmd::Batch);
        // i18n: tray menu: a submenu of the downloads now running; choosing one shows its progress window
        let downloads_label = mark("Downloads in progress");
        let downloads = Submenu::new(crate::i18n::t(downloads_label), false);
        menu.append(&downloads).ok();
        // i18n: tray menu: shows or closes the small window with the running downloads
        add(&menu, mark("Small window"), TrayCmd::SmallWindow);
        menu.append(&PredefinedMenuItem::separator()).ok();
        // i18n: tray menu: pauses every running download (as Stop all), queues too
        let pause_all = add(&menu, mark("Pause all downloads"), TrayCmd::PauseAll);
        // i18n: tray menu: resumes the downloads Pause all downloads paused
        let resume_all = add(&menu, mark("Resume all downloads"), TrayCmd::ResumeAll);
        let limiter_label = mark("Speed Limiter");
        let limiter_menu = Submenu::new(crate::i18n::t(limiter_label), true);
        // i18n: verb: turn the Speed Limiter on
        let on_label = mark("Turn on");
        // i18n: verb: turn the Speed Limiter off
        let off_label = mark("Turn off");
        let (limiter, limit_kb) = limiter;
        let limiter_on = CheckMenuItem::new(crate::i18n::t(on_label), true, limiter, None);
        let limiter_off = CheckMenuItem::new(crate::i18n::t(off_label), true, !limiter, None);
        limiter_menu.append(&limiter_on).ok();
        limiter_menu.append(&limiter_off).ok();
        limiter_menu.append(&PredefinedMenuItem::separator()).ok();
        // Its speeds: chosen, the limiter is on at that speed.
        let presets: Vec<(u64, CheckMenuItem)> = LIMITER_PRESETS
            .iter()
            .map(|kb| {
                let on = limiter && limit_kb == *kb;
                let item = CheckMenuItem::new(preset_label(*kb), true, on, None);
                limiter_menu.append(&item).ok();
                (*kb, item)
            })
            .collect();
        limiter_menu.append(&PredefinedMenuItem::separator()).ok();
        // i18n: tray menu → Speed Limiter: opens its settings (the speed for one file, for all downloads)
        let settings_label = mark("Settings...");
        let settings = MenuItem::new(crate::i18n::t(settings_label), true, None);
        limiter_menu.append(&settings).ok();
        menu.append(&limiter_menu).ok();
        let start_queue = add(
            &menu,
            mark("Start main download queue"),
            TrayCmd::StartQueue,
        );
        let stop_queue = add(&menu, mark("Stop main download queue"), TrayCmd::StopQueue);
        // i18n: noun: opens the Scheduler (the tool that starts queues on time)
        add(&menu, mark("Scheduler"), TrayCmd::Scheduler);
        menu.append(&PredefinedMenuItem::separator()).ok();
        // i18n: tray menu (and View → DDM tray icon): a check item; a small, quiet notification when a download completes
        let notify_label = mark("Notify when downloads complete");
        let notify_item = CheckMenuItem::new(crate::i18n::t(notify_label), true, notify, None);
        menu.append(&notify_item).ok();
        // i18n: plural noun: opens the Options window (settings)
        add(&menu, mark("Options"), TrayCmd::Options);
        menu.append(&PredefinedMenuItem::separator()).ok();
        // i18n: verb: quit the app
        add(&menu, mark("Exit"), TrayCmd::Exit);
        drop(add);
        items.push((limiter_on.id().clone(), TrayCmd::LimiterOn));
        items.push((limiter_off.id().clone(), TrayCmd::LimiterOff));
        items.push((notify_item.id().clone(), TrayCmd::ToggleNotify));
        items.push((settings.id().clone(), TrayCmd::LimiterSettings));
        labels.push((Entry::Item(settings), settings_label));
        for (kb, item) in &presets {
            items.push((item.id().clone(), TrayCmd::LimiterAt(*kb)));
        }

        let (side, dark_bar) = place(ctx);
        let look = Look {
            style,
            side,
            dark_bar,
            template: cfg!(target_os = "macos") && style == TrayStyle::Classic,
            bar: Bar::None,
        };
        let icon = match picture(look) {
            Ok(icon) => icon,
            Err(e) => {
                tracing::warn!("tray icon: no picture: {e}");
                return None;
            }
        };
        let builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip(crate::MAIN_TITLE);
        // macOS: the classic mark as a template image, which the menu bar inks for its look.
        #[cfg(target_os = "macos")]
        let builder = if look.template {
            builder.with_icon_templated(icon)
        } else {
            builder.with_icon(icon)
        };
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_icon(icon);
        let tray = match builder.build() {
            Ok(tray) => tray,
            Err(e) => {
                tracing::warn!("tray icon: not made: {e}");
                return None;
            }
        };

        // Only the hidden window's handle crosses to the watcher's thread: TrayIcon stays here.
        #[cfg(windows)]
        let watch = {
            let wake = ctx.clone();
            watch::Watch::new(
                WindowsShell {
                    hwnd: tray.window_handle() as isize,
                    id: None,
                    // MDM_TEST_TRAY_RECT=0: the shell gives the icon no place, as the reporters'
                    // did for one behind ^ (the close test, with a real icon the shell holds).
                    rect_withheld: std::env::var_os("MDM_TEST_TRAY_RECT").is_some_and(|v| v == "0"),
                    logged: None,
                },
                move || wake.request_repaint(),
            )
        };

        let (tx, rx) = channel();
        let wake = |tx: &Sender<TrayCmd>, ctx: &egui::Context| (tx.clone(), ctx.clone());
        let (icon_tx, icon_ctx) = wake(&tx, ctx);
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            let cmd = match e {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    position: at,
                    ..
                } => {
                    // A desktop that doesn't say where gives the screen's corner.
                    let known = at.x != 0.0 || at.y != 0.0;
                    TrayCmd::Toggle(known.then_some((at.x as i32, at.y as i32)))
                }
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => TrayCmd::Double,
                _ => return,
            };
            let _ = icon_tx.send(cmd);
            icon_ctx.request_repaint();
        }));
        let (menu_tx, menu_ctx) = wake(&tx, ctx);
        let download_ids: Arc<Mutex<Vec<(MenuId, u64)>>> = Arc::default();
        let ids = download_ids.clone();
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            let cmd = items
                .iter()
                .find(|(id, _): &&(MenuId, TrayCmd)| *id == e.id)
                .map(|(_, c)| *c)
                .or_else(|| {
                    ids.lock()
                        .ok()?
                        .iter()
                        .find(|(id, _)| *id == e.id)
                        .map(|(_, d)| TrayCmd::ShowDownload(*d))
                });
            if let Some(cmd) = cmd {
                let _ = menu_tx.send(cmd);
                menu_ctx.request_repaint();
            }
        }));
        labels.push((Entry::Sub(limiter_menu), limiter_label));
        labels.push((Entry::Sub(downloads.clone()), downloads_label));
        labels.push((Entry::Check(limiter_on.clone()), on_label));
        labels.push((Entry::Check(limiter_off.clone()), off_label));
        labels.push((Entry::Check(notify_item.clone()), notify_label));
        Some(Tray {
            tray,
            tip: Default::default(),
            limiter_on,
            limiter_off,
            presets,
            limiter_shown: std::cell::Cell::new(Some((limiter, limit_kb))),
            pause_all,
            resume_all,
            pause_shown: std::cell::Cell::new(None),
            notify: notify_item,
            start_queue,
            stop_queue,
            queue_running: std::cell::Cell::new(None),
            rx,
            downloads,
            shown_downloads: Default::default(),
            download_ids,
            labels,
            #[cfg(target_os = "macos")]
            visible_checked: Default::default(),
            #[cfg(target_os = "macos")]
            answer: Default::default(),
            #[cfg(windows)]
            watch,
            #[cfg(windows)]
            seen: Default::default(),
            look: std::cell::Cell::new(look),
            place: std::cell::Cell::new((side, dark_bar, std::time::Instant::now())),
            born: std::time::Instant::now(),
            ctx: ctx.clone(),
        })
    }

    /// Keep the icon's picture in step: View → DDM tray icon's style, the taskbar's icon size and
    /// light or dark (asked every 2 s), and the running downloads' bar (`activity`: None when
    /// none runs, else their part done when their sizes are known). The shell is told only when
    /// the picture changes: when the bar gains a pixel, or, with no size known, twice a second.
    /// Windows: through the watcher's thread, as the tip (#747).
    pub fn set_look(&self, style: TrayStyle, activity: Option<Option<f64>>) {
        let (mut side, mut dark_bar, asked) = self.place.get();
        if asked.elapsed() >= std::time::Duration::from_secs(2) {
            (side, dark_bar) = place(&self.ctx);
            self.place.set((side, dark_bar, std::time::Instant::now()));
        }
        let bar = Bar::of(activity, side, self.born.elapsed());
        if matches!(bar, Bar::Sweep(_)) {
            self.ctx
                .request_repaint_after(std::time::Duration::from_millis(500));
        }
        let look = Look {
            style,
            side,
            dark_bar,
            template: cfg!(target_os = "macos") && style == TrayStyle::Classic,
            bar,
        };
        if look == self.look.get() {
            return;
        }
        #[cfg(windows)]
        let told = self.watch.picture(watch::Picture {
            rgba: picture_rgba(look),
            side: look.side,
        });
        // Elsewhere set here, as the tray's own calls don't wait for the shell; one it refuses
        // is logged and not asked for again until the picture changes.
        #[cfg(not(windows))]
        let told = {
            let set = picture(look).and_then(|icon| {
                #[cfg(target_os = "macos")]
                if look.template {
                    return self
                        .tray
                        .set_icon_templated(Some(icon))
                        .map_err(|e| e.to_string());
                }
                self.tray.set_icon(Some(icon)).map_err(|e| e.to_string())
            });
            if let Err(e) = set {
                tracing::warn!("tray icon: picture not set: {e}");
            }
            true
        };
        if told {
            self.look.set(look);
        }
    }

    /// The commands since the last call.
    pub fn poll(&self) -> Vec<TrayCmd> {
        self.rx.try_iter().collect()
    }

    /// Translate the menu again (the interface language changed).
    pub fn relabel(&self) {
        for (entry, source) in &self.labels {
            let text = crate::i18n::t(source);
            match entry {
                Entry::Item(i) => i.set_text(text),
                Entry::Check(i) => i.set_text(text),
                Entry::Sub(i) => i.set_text(text),
            }
        }
        for (kb, item) in &self.presets {
            item.set_text(preset_label(*kb));
        }
    }

    /// Keep Pause all and Resume all enabled as there is something to pause (`running`) or
    /// resume (`paused`); the menu is only told when that changes.
    pub fn set_pause(&self, running: bool, paused: bool) {
        if self.pause_shown.replace(Some((running, paused))) != Some((running, paused)) {
            self.pause_all.set_enabled(running);
            self.resume_all.set_enabled(paused);
        }
    }

    /// Keep Notify when downloads complete checked as the setting is.
    pub fn set_notify(&self, on: bool) {
        if self.notify.is_checked() != on {
            self.notify.set_checked(on);
        }
    }

    /// Show a small notification by the icon: `title` and `body`, quiet (no sound, held back
    /// while the system's Do not disturb or focus is on). Windows: the shell's, through the
    /// watcher's thread (it waits for Explorer, #747); Linux: the desktop's notification
    /// service; macOS: the system's (`unix::notify`).
    pub fn notify(&self, title: &str, body: &str) {
        #[cfg(windows)]
        self.watch.notify(title, body);
        #[cfg(not(windows))]
        crate::unix::notify(title, body);
    }

    /// Keep Start / Stop main download queue in step with the queue (the menu is only told
    /// when it changes).
    pub fn set_queue(&self, running: bool) {
        if self.queue_running.replace(Some(running)) != Some(running) {
            self.start_queue.set_enabled(!running);
            self.stop_queue.set_enabled(running);
        }
    }

    /// The icon's tip: the app's name, and while downloads run how many and how fast.
    pub fn set_tooltip(&self, tip: &str) {
        let mut last = self.tip.borrow_mut();
        let due = last
            .1
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1));
        if last.0 != tip && due {
            // Windows: the watcher's thread sets it, as setting it waits for Explorer (#747).
            #[cfg(windows)]
            if !self.watch.tip(tip) {
                return;
            }
            #[cfg(not(windows))]
            let _ = self.tray.set_tooltip(Some(tip));
            *last = (tip.to_owned(), Some(std::time::Instant::now()));
        }
    }

    /// "Downloads in progress": the running downloads (id, name), the menu rebuilt only when they
    /// change; greyed when none runs.
    pub fn set_downloads(&self, running: &[(u64, String)]) {
        if *self.shown_downloads.borrow() == running {
            return;
        }
        for _ in 0..self.downloads.items().len() {
            let _ = self.downloads.remove_at(0);
        }
        let mut ids = Vec::with_capacity(running.len());
        for (id, name) in running {
            let item = MenuItem::new(short(name), true, None);
            ids.push((item.id().clone(), *id));
            self.downloads.append(&item).ok();
        }
        if let Ok(mut d) = self.download_ids.lock() {
            *d = ids;
        }
        self.downloads.set_enabled(!running.is_empty());
        *self.shown_downloads.borrow_mut() = running.to_vec();
    }

    /// Keep the Speed Limiter checks in step with the app: on or off, and its speed for one file
    /// (KBytes/sec), checked among the menu's when it is one of them.
    pub fn set_limiter(&self, on: bool, kb: u64) {
        if self.limiter_shown.replace(Some((on, kb))) == Some((on, kb)) {
            return;
        }
        self.limiter_on.set_checked(on);
        self.limiter_off.set_checked(!on);
        for (preset, item) in &self.presets {
            item.set_checked(on && *preset == kb);
        }
    }
}

/// What the tests say of the icon, as off-screen tests can't make the shell answer reliably
/// (MDM_TEST_TRAY_VISIBLE: 1 there, anything else gone; the startup and close tests use it with
/// MDM_TEST_TRAY).
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn test_visible() -> Option<Icon> {
    std::env::var_os("MDM_TEST_TRAY_VISIBLE")
        .map(|v| if v == "1" { Icon::There } else { Icon::Gone })
}

/// Windows' shell, as the watcher's thread asks it: the tray's hidden window (one icon) and the
/// icon's id once found.
#[cfg(windows)]
struct WindowsShell {
    hwnd: isize,
    id: Option<u32>,
    rect_withheld: bool,
    /// The last picture's side and whether the shell took it, as logged.
    logged: Option<(bool, u32)>,
}

#[cfg(windows)]
impl watch::Port for WindowsShell {
    fn ask(&mut self) -> watch::Shell {
        use crate::win32::TrayAnswer;
        match crate::win32::tray_icon_ask(self.hwnd, self.id, self.rect_withheld) {
            TrayAnswer::NoTaskbar => watch::Shell::NoTaskbar,
            TrayAnswer::Silent => watch::Shell::Silent,
            TrayAnswer::Answered { held, placed } => {
                if held.is_some() {
                    self.id = held;
                }
                watch::Shell::Answered {
                    placed,
                    held: held.is_some(),
                }
            }
        }
    }

    fn tip(&mut self, tip: &str) -> bool {
        self.id
            .is_some_and(|id| crate::win32::tray_icon_tip(self.hwnd, id, tip))
    }

    fn notify(&mut self, title: &str, body: &str) -> bool {
        self.id
            .is_some_and(|id| crate::win32::tray_icon_notify(self.hwnd, id, title, body))
    }

    fn picture(&mut self, picture: &watch::Picture) -> bool {
        let taken = self.id.is_some_and(|id| {
            crate::win32::tray_icon_picture(self.hwnd, id, &picture.rgba, picture.side)
        });
        // In the log when it changes (a new size, or the shell taking it or not), not at each
        // step of the downloads' bar.
        if self.logged.replace((taken, picture.side)) != Some((taken, picture.side)) {
            tracing::info!(
                "tray icon: picture of {} px {}",
                picture.side,
                if taken { "set" } else { "not taken" }
            );
        }
        taken
    }
}
