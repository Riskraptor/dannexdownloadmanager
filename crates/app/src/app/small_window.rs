//! The small window of the running downloads (`crate::smallwin`): there while View → Small window
//! says so, or after a click on the notification-area icon, and what is asked in it.

use super::*;
use crate::smallwin::{Event, Small};

/// A click on the icon takes the focus from the window beside it first, which closes it: one this
/// soon after means that, not "open it again". A double click's second click comes as late.
const GRACE: Duration = Duration::from_millis(400);

/// What a click on the icon does.
#[derive(Debug, PartialEq, Eq)]
enum Click {
    /// The running downloads beside the icon.
    Open,
    /// The ones it showed go.
    Close,
    /// They just went, for this very click.
    Nothing,
    /// DDM's window, shown or hidden.
    Main,
}

/// `wanted`: View → DDM tray icon → A click shows the running downloads; `there`: the small window
/// and whether it stays; `shut`: how long ago it went; `running`: something downloads.
fn click(wanted: bool, there: Option<bool>, shut: Option<Duration>, running: bool) -> Click {
    match there {
        Some(false) => Click::Close,
        None if shut.is_some_and(|t| t < GRACE) => Click::Nothing,
        None if wanted && running => Click::Open,
        // With nothing to show, or the downloads in sight already, the way to DDM.
        _ => Click::Main,
    }
}

impl App {
    /// View → Small window.
    pub(super) fn toggle_small_window(&mut self) {
        let on = !self.settings.desk.small_window;
        self.settings.desk.small_window = on;
        self.dirty = true;
        // One beside the icon stays from now on, or goes with it.
        self.desk.small = None;
        self.desk.small_shut = None;
    }

    /// At every tick: its window needs the passes of the main window's UI, which a hidden or
    /// minimized one only gets when asked.
    pub(super) fn small_window_tick(&mut self, ctx: &egui::Context) {
        if self.headless || !(self.settings.desk.small_window || self.desk.small.is_some()) {
            return;
        }
        if self.hidden || ctx.input(|i| i.viewport().minimized) == Some(true) {
            ctx.request_ui_pass(egui::ViewportId::ROOT);
        }
    }

    /// In the main window's UI: shown, and what was asked in it done.
    pub(super) fn small_window(&mut self, ctx: &egui::Context) {
        if self.settings.desk.small_window && self.desk.small.is_none() {
            self.desk.small = Some(Small::staying(self.settings.desk.small_on_top));
        }
        // Settings brought in or reset turned it off.
        if !self.settings.desk.small_window && self.desk.small.as_ref().is_some_and(Small::stays) {
            self.desk.small = None;
        }
        // It makes way for what fills the screen, as the windows that come by themselves wait.
        let aside = self.desk.small.as_ref().is_some_and(Small::stays) && self.windows_wait();
        let Some(mut small) = self.desk.small.take() else {
            return;
        };
        if aside {
            small.away();
            self.desk.small = Some(small);
            ctx.request_repaint_after(Duration::from_secs(1));
            return;
        }
        let resumable = self.something_paused();
        let events = small.show(ctx, &self.items, resumable);
        self.desk.small = Some(small);
        for event in events {
            self.small_window_event(event, ctx);
        }
    }

    fn small_window_event(&mut self, event: Event, ctx: &egui::Context) {
        match event {
            Event::Pause(id) => self.stop_by_hand(id),
            Event::Resume(id) => {
                self.stopped_by_hand.remove(&id);
                self.start(id, true);
            }
            Event::Open(id) => self.open_item(id),
            Event::PauseAll => self.pause_all(),
            Event::ResumeAll => self.resume_all(),
            Event::Main => self.show_window(ctx),
            Event::Stay => {
                self.settings.desk.small_window = true;
                self.dirty = true;
            }
            Event::OnTop(on) => {
                self.settings.desk.small_on_top = on;
                self.dirty = true;
            }
            Event::Close => {
                let gone = self.desk.small.take();
                self.desk.small_shut = Some(Instant::now());
                if gone.is_some_and(|s| s.stays()) {
                    self.settings.desk.small_window = false;
                    self.dirty = true;
                }
            }
        }
    }

    /// A click on the notification-area icon, `at` the screen's own pixels: whether the small
    /// window answered it.
    pub(super) fn tray_click(&mut self, at: Option<(i32, i32)>, ctx: &egui::Context) -> bool {
        let soon = |t: Option<Instant>| t.is_some_and(|t| t.elapsed() < GRACE);
        // The second half of a double click, which has shown the window.
        if soon(self.desk.icon_double) {
            return true;
        }
        let running = self.items.iter().any(|i| i.live.is_some() && i.listed());
        let there = self.desk.small.as_ref().map(Small::stays);
        let shut = self.desk.small_shut.map(|t| t.elapsed());
        match click(self.settings.desk.tray_downloads, there, shut, running) {
            Click::Main => return false,
            Click::Nothing => {}
            Click::Close => {
                self.desk.small = None;
                self.desk.small_shut = Some(Instant::now());
            }
            Click::Open => {
                let per = dialogs::places::per_point(ctx, egui::ViewportId::ROOT);
                let at = at.map(|(x, y)| pos2(x as f32 / per, y as f32 / per));
                self.desk.small = Some(Small::passing(at));
                ctx.request_ui_pass(egui::ViewportId::ROOT);
                ctx.request_repaint();
            }
        }
        true
    }

    /// A double click on the icon: DDM's window, whatever the first click did.
    pub(super) fn tray_double_click(&mut self, ctx: &egui::Context) {
        self.desk.icon_double = Some(Instant::now());
        if !self.desk.small.as_ref().is_some_and(Small::stays) {
            self.desk.small = None;
        }
        self.show_window(ctx);
    }

    /// Whether something Pause all paused waits to go on.
    pub(super) fn something_paused(&self) -> bool {
        let kept = &self.tray_kept;
        !kept.paused_queues.is_empty()
            || kept.paused.iter().any(|id| {
                self.items
                    .iter()
                    .any(|i| i.id == *id && i.live.is_none() && i.can_start())
            })
    }

    /// Pause all (the tray's menu, the small window): every running download and queue, kept to
    /// go on with Resume all.
    pub(super) fn pause_all(&mut self) {
        self.tray_kept.paused = self
            .items
            .iter()
            .filter(|i| i.live.is_some() && i.listed())
            .map(|i| i.id)
            .collect();
        self.tray_kept.paused_queues = (0..self.queues.len())
            .filter(|q| self.queues[*q].running)
            .collect();
        self.stop_all();
    }

    /// What Pause all paused goes on.
    pub(super) fn resume_all(&mut self) {
        for id in std::mem::take(&mut self.tray_kept.paused) {
            if self
                .item(id)
                .is_some_and(|i| i.live.is_none() && i.can_start())
            {
                self.stopped_by_hand.remove(&id);
                self.start(id, true);
            }
        }
        for q in std::mem::take(&mut self.tray_kept.paused_queues) {
            if q < self.queues.len() && !self.queues[q].running {
                self.start_queue(q);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The icon shows the running downloads only when that is wanted and there are some; a click
    /// while they show closes them once, whether the focus left them first or not.
    #[test]
    fn a_click_on_the_icon_shows_the_downloads_or_ddm() {
        let long = Some(Duration::from_secs(5));
        let just = Some(Duration::from_millis(80));
        assert_eq!(click(false, None, None, true), Click::Main);
        assert_eq!(click(true, None, None, true), Click::Open);
        assert_eq!(click(true, None, long, true), Click::Open);
        assert_eq!(click(true, None, None, false), Click::Main, "nothing runs");
        assert_eq!(click(true, None, just, true), Click::Nothing);
        assert_eq!(click(true, Some(false), None, true), Click::Close);
        assert_eq!(click(true, Some(false), None, false), Click::Close);
        // One that stays shows them already.
        assert_eq!(click(true, Some(true), None, true), Click::Main);
    }
}
