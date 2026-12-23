//! The progress window itself: its viewport, the title bar drawn where the frame is ours
//! (Windows, #63), what its ×, Minimize and Escape do, its frame and theme, and the one action
//! it reports a frame.

use super::*;

/// The drawn title bar's height (#63): Windows only, where the frame is ours
/// (win32::progress_frame); Linux and macOS keep the system's decorations, which take no buttons
/// of ours (Wayland even places them itself), so the hide button sits in the tab row there.
const TITLE_H: f32 = if cfg!(windows) {
    crate::winui::caption::CAPTION_H
} else {
    0.0
};

/// The frame applied to a progress window (Windows): its client size, pixels per point × 1000
/// and its system menu's "Hide to the notification area" (translated, when there is one).
type Framed = ([f32; 2], u32, Option<String>);

/// The window's title: IDM truncates the percentage in it (44.51 % → "44%"); without a size to
/// take a share of, only the name. The name keeps its own direction (an Arabic one doesn't pull
/// the percentage after it).
pub(super) fn window_title(frac: Option<f64>, name: &str) -> String {
    // Only where they change something: older systems draw the marks as boxes in a title bar.
    let right_to_left = |c: char| matches!(u32::from(c), 0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF);
    let name = if crate::i18n::rtl() || name.contains(right_to_left) {
        crate::i18n::isolate(name)
    } else {
        name.to_owned()
    };
    match frac {
        Some(f) => format!("{}% {name}", (f * 100.0).floor() as u32),
        None => name,
    }
}

/// What the window's × (and the system's close: Alt+F4, the taskbar's) does, as IDM's: a
/// download under way is stopped (resumable, as Cancel does); a finished, stopped or failed one's
/// window just closes, as does a torrent's that shares after finishing (its sharing goes on).
/// Hiding the window while the download goes on is the title bar's "Hide to the notification
/// area" button, or Minimize.
pub(super) fn closing_action(item: &Item) -> Action {
    if item.live.is_some() && item.status != Status::Complete {
        Action::Cancel
    } else {
        Action::Close
    }
}

/// The title bar's buttons, from the window's end: Close, Maximize (greyed: a fixed size, as
/// IDM's), Minimize, and with a tray our "hide to the notification area". None where the system
/// draws the title bar.
fn caption_buttons(tray: bool) -> Vec<(CaptionButton, bool)> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let mut b = vec![
        (CaptionButton::Close, true),
        (CaptionButton::Maximize, false),
        (CaptionButton::Minimize, true),
    ];
    if tray {
        b.push((CaptionButton::ToTray, true));
    }
    b
}

/// The title bar where it's ours (Windows), `width` points wide at `o`; the button pressed. Where
/// its buttons and icon are goes to the window's hit test (win32::set_caption_hits), in client
/// pixels, each frame (`hwnd`: the window, once its frame is applied).
fn draw_caption(
    ui: &mut Ui,
    o: Pos2,
    width: f32,
    title: &str,
    buttons: &[(CaptionButton, bool)],
    hwnd: Option<isize>,
) -> Option<CaptionButton> {
    if !cfg!(windows) {
        return None;
    }
    // The one drawn title bar of every window (dialogs.rs), with its hit test.
    crate::dialogs::drawn_title(ui, o, width, title, buttons, hwnd)
}

impl Progress {
    pub fn show(&mut self, ctx: &egui::Context, item: &Item, snap: Option<&Snapshot>) -> Action {
        crate::crash::window("progress");
        let frac = item.fraction();
        let title = window_title(frac, &item.file_name);
        // The bar and the segment map glide between the figures (the text shows them as they
        // are): frames come faster for that only while the download runs and its figures move.
        let segments: Vec<(u64, u64)> = match snap {
            Some(s) if !s.segments.is_empty() => s
                .segments
                .iter()
                .map(|g| (g.start, g.cursor.saturating_sub(g.start)))
                .collect(),
            _ => vec![(0, item.downloaded)],
        };
        let drawn = self.glide.step(
            ctx.input(|i| i.time),
            item.downloaded,
            &segments,
            item.status == Status::Complete,
        );
        // Never past the fraction: a video's bar holds short of the end until it is finished,
        // as its percentage does ([`Item::fraction`]); no size, no fill.
        let bar = match (frac, item.size.filter(|t| *t > 0)) {
            (Some(f), Some(t)) => (drawn.done / t as f64).clamp(0.0, 1.0).min(f),
            _ => 0.0,
        };
        // The speed graph's band (beyond IDM) under the tab page: the rest moves down by it.
        let drop = self.status_drop() + GRAPH_BAND;
        let body = if self.details {
            [548.0, 412.0 + drop + torrent_drop(item)]
        } else {
            [548.0, 241.0 + drop]
        };
        // Windows: the title bar is ours (#63), drawn in the client above IDM's layout, so the
        // hide button sits in it, left of Minimize, as in IDM. Elsewhere the system draws it.
        let client = [body[0], body[1] + TITLE_H];
        // As large as the screen allows at the interface size (#262): the rest scrolls.
        let shown = crate::dialogs::shown_size(ctx, client);
        let vid = ViewportId::from_hash_of(("progress", self.id));
        let buttons = caption_buttons(self.tray);
        let key = egui::Id::unique(("progress-pos", self.id));
        let title_now = title.clone();
        // Hidden until dialogs::keep_theme has given it its theme.
        let mut builder = crate::quiet(crate::window_builder())
            .with_visible(false)
            .with_title(title)
            .with_inner_size(shown)
            // IDM's progress window has 2 px borders and a fixed size. On Windows the sizing
            // frame is asked for and win32::progress_frame trims its borders, disables resizing
            // and gives the caption to the client, which draws it; elsewhere the window is simply
            // not resizable (its contents are laid out for one size: Show/Hide details switches
            // between two).
            .with_resizable(cfg!(windows))
            .with_icon(crate::app_icon())
            .with_maximize_button(false);
        // Where the last one was left, those open at once a step apart each.
        let step = crate::dialogs::places::step(ctx, "progress", key);
        let kind = Some(("progress", step));
        let at = crate::dialogs::place_as(ctx, key, [548.0, 412.0 + drop], kind);
        if let Some(p) = at {
            builder = builder.with_position(p);
        }
        // Minimize hides it in the notification area when asked (and a tray can bring it back).
        let minimize_hides = self.tray && self.minimize_to_tray;
        // The window, once its frame is applied (Windows: its caption parts go to its hit test).
        let hwnd = ctx.data(|d| d.get_temp::<isize>(key.with("hwnd")));
        // The × stops a download under way, as IDM's does (`closing_action`): said in its
        // tooltip, where the title bar is ours.
        let x_stops = matches!(closing_action(item), Action::Cancel);
        let tray = self.tray;
        let action = ctx.show_viewport_immediate(vid, builder, |ui, _| {
            crate::instant::input_in(ui);
            let _ui = crate::framestats::span("progress ui");
            crate::dialogs::keep_place(ui.ctx(), key, "progress", None);
            // Painted in the pass that closes it too (see dialogs::close_requested).
            let close = crate::dialogs::close_requested(ui);
            if !close && minimize_hides && ui.ctx().input(|i| i.viewport().minimized == Some(true))
            {
                return Action::Hide;
            }
            if x_stops {
                // i18n: tooltip of the close box (×) of a running download's progress window: it stops the download (which can be resumed later) and closes the window
                winui::caption::close_tip(crate::i18n::mark(
                    "Stop the download and close (Resume continues it)",
                ));
            }
            let action = egui::CentralPanel::no_frame()
                .frame(egui::Frame::new().fill(winui::BG()))
                .show(ui, |ui| {
                    let o = ui.max_rect().min;
                    // The window's width, laid out from the right in a right-to-left
                    // interface (the title bar; the layout under it has its own).
                    let _surface = winui::Surface::enter(o.x, o.x + shown[0]);
                    let caption = draw_caption(ui, o, shown[0], &title_now, &buttons, hwnd);
                    // The layout under the title bar, scrolled when the window is smaller.
                    let below = egui::Rect::from_min_max(o + vec2(0.0, TITLE_H), ui.max_rect().max);
                    let mut rest = ui.new_child(egui::UiBuilder::new().max_rect(below));
                    let action = crate::dialogs::scroll(&mut rest, key, body, |ui, o| {
                        let _surface = winui::Surface::enter(o.x, o.x + body[0]);
                        let _laid = crate::framestats::span("progress layout");
                        self.body(ui, o, item, snap, frac, (bar, &drawn.segments))
                    });
                    // The system menu's "Hide to the notification area" (Alt+Space).
                    #[cfg(windows)]
                    if let Some(h) = hwnd
                        && crate::win32::take_hide_asked(h)
                    {
                        return Action::Hide;
                    }
                    match caption {
                        Some(CaptionButton::Close) => closing_action(item),
                        Some(CaptionButton::ToTray) => Action::Hide,
                        Some(CaptionButton::Minimize) if minimize_hides => Action::Hide,
                        Some(b @ CaptionButton::Minimize) => {
                            winui::caption::resize_command(ui.ctx(), b, hwnd);
                            action
                        }
                        _ => action,
                    }
                })
                .inner;
            // The system's close (Alt+F4, the taskbar's, the window manager's ×): as our ×.
            if close {
                return closing_action(item);
            }
            // Escape puts the window away and the download goes on: hidden in the notification
            // area where a tray can bring it back, else closed (the row's Show progress opens it
            // again). Never a stop: a key pressed by mistake loses nothing.
            if matches!(action, Action::None) && winui::escape_pressed(ui) {
                if tray { Action::Hide } else { Action::Close }
            } else {
                action
            }
        });
        #[cfg(windows)]
        crate::dialogs::places::settle(ctx, key, &title_now, at);
        // Elsewhere the window manager is asked for its size at a new interface size (#262).
        crate::dialogs::follow_scale(ctx, vid, key, shown);
        // The glide's frames: while the download runs, its figures move and the window can be
        // seen (minimized, or hidden in the tray where it isn't drawn at all, it waits).
        let minimized = ctx.input_for(vid, |i| i.viewport().minimized) == Some(true);
        let ppp = ctx.input_for(vid, |i| i.pixels_per_point);
        if item.live.is_some()
            && !minimized
            && let Some(every) = glide_frame(drawn.rate, item.size, ppp, self.main_shown)
        {
            ctx.request_repaint_after(every);
        }
        // Apply the frame while the window is still hidden, and again whenever the client size
        // (details), the scale (another display, the interface size) or the system menu's item
        // changes.
        #[cfg(windows)]
        {
            let scale = ctx.input_for(vid, |i| i.pixels_per_point);
            let hide = buttons
                .iter()
                .any(|(b, _)| *b == CaptionButton::ToTray)
                .then(|| crate::i18n::t("Hide to the notification area").to_owned());
            let want: Framed = (shown, (scale * 1000.0).round() as u32, hide);
            if ctx
                .data(|d| d.get_temp::<Framed>(key.with("framed")))
                .as_ref()
                != Some(&want)
                && let Some(h) =
                    crate::win32::thin_frame(&title_now, shown, scale, want.2.as_deref(), false)
            {
                ctx.data_mut(|d| {
                    d.insert_temp(key.with("framed"), want);
                    d.insert_temp(key.with("hwnd"), h);
                });
            }
            // Its button on the taskbar fills as its bar does, while the download runs.
            if let Some(h) = hwnd {
                let running = self.on_taskbar && item.live.is_some();
                crate::win32::taskbar_progress(h, frac.filter(|_| running));
            }
        }
        let closing = matches!(
            action,
            Action::Close | Action::Cancel | Action::Hide | Action::WithBrowser
        );
        let _theme = crate::framestats::span("progress keep_theme");
        crate::dialogs::keep_theme(
            ctx,
            vid,
            key,
            &title_now,
            crate::theme::dark_surface(),
            !closing,
        );
        // Its start view minimized: in the pass keep_theme shows it, right after (the commands go
        // in order: shown, then minimized), never before (a hidden window that is then shown
        // comes up restored).
        if self.start_minimized && !closing && crate::dialogs::window_shown(ctx, key) {
            self.start_minimized = false;
            ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Minimized(true));
        }
        let action = match (action, self.pending_limit.take()) {
            (Action::None, Some((limit, remember))) => Action::Limit(limit, remember),
            (a, _) => a,
        };
        // An upload change waits a frame when a download one goes first (one action a frame);
        // so does a change of files.
        let action = match action {
            Action::None => self
                .pending_upload
                .take()
                .map_or(Action::None, Action::UploadLimit),
            a => a,
        };
        let action = match action {
            Action::None => self
                .pending_conns
                .take()
                .map_or(Action::None, Action::Connections),
            a => a,
        };
        let action = match action {
            Action::None => self
                .pending_share
                .take()
                .map_or(Action::None, Action::Share),
            a => a,
        };
        let action = match action {
            Action::None => self.pending_choose.take().unwrap_or(Action::None),
            a => a,
        };
        let action = match action {
            Action::None => match self.pending_net.take() {
                Some((net, on)) => Action::Network(net, on),
                None => Action::None,
            },
            a => a,
        };
        let action = match action {
            Action::None => self
                .pending_rename
                .take()
                .map_or(Action::None, Action::Rename),
            a => a,
        };
        if matches!(action, Action::Close | Action::Cancel | Action::WithBrowser) {
            crate::dialogs::forget_place(ctx, key);
        }
        // Gone (hidden keeps its place): the next window gets its thin frame again.
        if closing {
            #[cfg(windows)]
            if let Some(h) = hwnd {
                crate::win32::forget_caption(h);
            }
            ctx.data_mut(|d| {
                d.remove::<Framed>(key.with("framed"));
                d.remove::<isize>(key.with("hwnd"));
            });
        }
        action
    }
}
