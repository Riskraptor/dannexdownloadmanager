//! LAN Boost's side in the main window's work (crate::lan, crates/lan): the download list handed
//! over as what the paired DDMs may get, and the torrents shared now with the torrent session's
//! port, once a second while LAN Boost is on; and the prompt when another computer's DDM asks to
//! pair (`dialogs::PairAsk`).

use super::*;

/// How often the list is handed over (a finished file, a download started).
const HAND_EVERY: Duration = Duration::from_secs(1);

impl App {
    /// The list as LAN Boost may offer it (`crate::lan::catalog`), while it is on.
    pub(super) fn lan_catalog(&mut self) {
        let Some(lan) = &self.lan else { return };
        if !lan.is_on() || self.lan_handed.elapsed() < HAND_EVERY {
            return;
        }
        self.lan_handed = Instant::now();
        lan.set_catalog(crate::lan::catalog(&self.items));
        // The torrents running now (downloading or shared), as a paired DDM starting one asks.
        let port = self
            .torrent_host
            .get()
            .and_then(|t| t.listen_addr())
            .map(|a| a.port());
        let running = self
            .items
            .iter()
            .filter(|i| i.live.is_some())
            .filter_map(|i| i.torrent.as_ref().map(|t| t.hash.clone()));
        lan.set_torrents(port, running);
    }

    /// Another computer's DDM asks to pair while no Pair with DDM window is open here: its
    /// prompt, until it is answered or the request ends (LAN Boost wakes the app when one comes).
    pub(super) fn lan_prompt(&mut self, ctx: &egui::Context) {
        let Some(lan) = self.lan.clone() else { return };
        if self.lan_ask.is_none() {
            if !lan.is_on() || lan.request().is_none() {
                return;
            }
            self.lan_ask = Some(dialogs::PairAsk::default());
        }
        if let Some(d) = &mut self.lan_ask
            && !matches!(d.show(ctx, &lan), Outcome::Open)
        {
            self.lan_ask = None;
        }
    }

    /// Files from phones whose folder is asked for each time (Options → Remote): one at a time,
    /// the last folder chosen first; Cancel leaves it where it is (the download folder).
    pub(super) fn phone_file_folders(&mut self, ctx: &egui::Context) {
        // The newest file's notice: what its buttons do.
        if let Some(n) = self.phone_file_notices.first_mut() {
            match n.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => {
                    self.phone_file_notices.remove(0);
                }
                Outcome::Done(answer) => {
                    let id = self.phone_file_notices.remove(0).id;
                    match answer {
                        dialogs::PhoneFileAnswer::Open => {
                            if let Some(i) = self.items.iter().find(|i| i.id == id) {
                                let _ = open::that_detached(&i.dest);
                            }
                        }
                        dialogs::PhoneFileAnswer::ShowInFolder => {
                            let _ = self.act("folder", &[id]);
                        }
                        dialogs::PhoneFileAnswer::ChangeFolder => self.phone_file_asks.push(id),
                    }
                }
            }
        }
        if let Some(id) = self.phone_file_asking {
            if let Some(dir) = winui::picked(ctx, "app-phone-file") {
                self.settings.phone_files_last = dir.to_string_lossy().into_owned();
                self.dirty = true;
                self.move_many_to(vec![id], dir);
            }
            // Answered, or cancelled (it stays in the download folder).
            if !winui::picking(ctx, "app-phone-file") {
                self.phone_file_asking = None;
            }
            return;
        }
        let Some(id) = (!self.phone_file_asks.is_empty()).then(|| self.phone_file_asks.remove(0))
        else {
            return;
        };
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        let from = Some(PathBuf::from(&self.settings.phone_files_last))
            .filter(|p| p.is_dir())
            .or_else(|| item.dest.parent().map(PathBuf::from))
            .unwrap_or_default();
        let title = crate::i18n::fmt(
            // i18n: title of the folder picker for a file a paired phone sent (Options → Remote → Files from phones: Ask each time); {file} = its name
            crate::i18n::t("Where should {file} go?"),
            &[("file", &item.file_name)],
        );
        self.phone_file_asking = Some(id);
        winui::start_pick(&self.ui_ctx, "app-phone-file", move || {
            rfd::FileDialog::new()
                .set_title(title)
                .set_directory(from)
                .pick_folder()
        });
    }
}
