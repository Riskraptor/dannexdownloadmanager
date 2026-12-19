//! The windows' answers, taken at every pass of the main window: each dialog's outcome acted on,
//! in the order `dialogs` takes them (it decides which window answers first). The parts, by
//! area: the Help menu's windows and the first start's questions (`help`), the windows that add
//! downloads (`adding`), the list's (`list_windows`), Options and the settings'
//! (`settings_windows`), the torrents' (`torrent_windows`), and a download's own as it runs and
//! once it is done (`progress_windows`).

use super::*;

mod adding;
mod help;
mod list_windows;
mod progress_windows;
mod settings_windows;
mod torrent_windows;

impl App {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        self.help_dialogs(ctx);
        self.safety_dialogs(ctx);
        self.missing_dialogs(ctx);
        // What the others bring to the drive, for the windows that add a download.
        if !self.file_infos.is_empty() || self.torrent_dlg.is_some() {
            crate::space::note(&self.items);
        }
        // The window that gets the Dannex Player when it is missing as something plays.
        player::dialogs(ctx, &self.rt);
        self.duplicate_answer(ctx);
        self.queue_pick_answer(ctx);
        self.grabber_checks(ctx);
        self.grab_tick(ctx);
        self.theme_picker(ctx);
        self.show_key_dialog(ctx);
        self.grabber_answer(ctx);
        self.extract_answers(ctx);
        self.category_answers(ctx);
        self.confirm_answers(ctx);
        self.add_url_answer(ctx);
        self.refresh_dialogs(ctx);
        self.confirm_delete_answer(ctx);
        if self.may_open("limit", self.limit_notice.is_some())
            && let Some(n) = &mut self.limit_notice
            && !matches!(n.show(ctx), Outcome::Open)
        {
            self.limit_notice = None;
        }
        self.network_dialogs(ctx);
        self.lan_prompt(ctx);
        self.phone_file_folders(ctx);
        self.search_ask(ctx);
        self.when_done_answer(ctx);
        self.download_answers(ctx);
        self.find_answer(ctx);
        self.view_answers(ctx);
        if let Some((title, text)) = &self.notice
            && !matches!(dialogs::message(ctx, "notice", title, text), Outcome::Open)
        {
            self.notice = None;
            // The next one waiting (dialogs::next_told).
            ctx.request_repaint();
        }
        self.list_trouble_answer(ctx);
        self.cant_save_answer(ctx);
        self.list_copies_answer(ctx);
        self.torrents_at_start();
        self.torrent_settings_answer(ctx);
        self.movies_settings_answer(ctx);
        self.rss_answer(ctx);
        self.subs_windows(ctx);
        self.lists_window(ctx);
        self.torrent_answers(ctx);
        self.metalink_answer(ctx);
        self.gallery_answer(ctx);
        self.post_answer(ctx);
        self.video_answer(ctx);
        self.batch_answer(ctx);
        self.options_answer(ctx);
        self.settings_file_answers(ctx);
        self.tool_answers(ctx);
        self.file_info_answer(ctx);
        self.finish_stopped();
        self.progress_answers(ctx);
        self.complete_answer(ctx);
    }
}
