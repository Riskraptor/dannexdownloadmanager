//! Options → eD2k (ours): the eD2k network's servers (typed, or a server list's, fetched with
//! Update), the port and incoming connections, the upload limit, and DDM opening eD2k links
//! (opt-in, as Torrent settings' magnet links).

use std::sync::{Arc, Mutex};

use super::*;

/// Options → eD2k's page number (the tabs' numbers).
pub(super) const ED2K_PAGE: usize = 12;

/// Who opens eD2k links, read on a thread of its own: `Some(None)` once known that the system
/// can't say (macOS).
pub(super) type Ed2kHolding = Arc<Mutex<Option<Option<crate::assoc::Holder>>>>;

/// A server list fetched beside the window (Update), and what came of it.
pub(super) type Ed2kFetch = Arc<Mutex<Option<crate::ed2k::Fetched>>>;

/// Options → eD2k's state beside the settings: the port and the upload limit as typed, the
/// server typed to add, the list's scroll and selection, a server list being fetched, the line
/// on what came of the last (error or not), and who opens eD2k links now.
#[derive(Default)]
pub(super) struct Ed2kPage {
    pub port: String,
    pub upload: String,
    pub add: String,
    pub rows: winui::RowList,
    pub fetch: Option<Ed2kFetch>,
    pub note: Option<(String, bool)>,
    pub holder: Option<Ed2kHolding>,
}

// i18n: Options → eD2k check box: take connections from other eD2k clients (a "high ID": more clients can be downloaded from)
const INCOMING: &str = crate::i18n::mark("Take incoming connections (high ID)");

impl Ed2kPage {
    pub(super) fn from(s: &Settings) -> Ed2kPage {
        Ed2kPage {
            port: s.ed2k_port.to_string(),
            upload: s.ed2k_upload_kb.to_string(),
            ..Default::default()
        }
    }
}

/// Who opens eD2k links, read on a thread of its own (Linux asks `xdg-mime`).
fn read_holder() -> Ed2kHolding {
    let slot: Ed2kHolding = Default::default();
    let out = slot.clone();
    let _ = std::thread::Builder::new()
        .name("ed2k handler".into())
        .spawn(move || {
            *out.lock().unwrap() = Some(crate::assoc::ed2k_holder());
        });
    slot
}

/// Fetch the server list at `address` on a thread of its own (DDM's downloader: its proxy, DNS
/// and network adapter).
fn fetch(address: String) -> Ed2kFetch {
    let slot: Ed2kFetch = Default::default();
    let out = slot.clone();
    let _ = std::thread::Builder::new()
        .name("ed2k server list".into())
        .spawn(move || {
            let got = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt.block_on(crate::ed2k::fetch_server_met(address)),
                Err(e) => crate::ed2k::Fetched::Failed(address, e.to_string()),
            };
            *out.lock().unwrap() = Some(got);
        });
    slot
}

impl OptionsDialog {
    /// The port and the upload limit as typed, into `s` (OK), and a server typed but not added
    /// yet (OK pressed, or Enter, with it in the box).
    pub(super) fn ed2k_typed(&self, s: &mut Settings) {
        if mdm_ed2k::ServerAddr::parse(self.ed2k.add.trim()).is_some() {
            s.add_ed2k_servers(&[self.ed2k.add.trim().to_owned()]);
        }
        s.ed2k_port = self
            .ed2k
            .port
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|p| *p > 0)
            .unwrap_or(self.from.ed2k_port);
        s.ed2k_upload_kb = self
            .ed2k
            .upload
            .trim()
            .parse()
            .unwrap_or(self.from.ed2k_upload_kb);
    }

    /// eD2k (ours): the servers, the connection, eD2k links.
    pub(super) fn ed2k_page(&mut self, ui: &mut Ui, o: Pos2) {
        // i18n: Options page title: the eD2k network (eMule's, the server and client protocols DDM downloads eD2k links with)
        header(ui, o, Icon::PageConnection, "eD2k network");
        self.ed2k_servers(ui, o);
        self.ed2k_connection(ui, o);
        self.ed2k_links(ui, o);
    }

    /// The servers: the list, Add (host:port) and Remove, a server list's address and Update.
    fn ed2k_servers(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        // i18n: Options → eD2k: group box title: the eD2k servers DDM asks for a file's sources
        group(ui, o, 16.0, 92.0, 392.0, 232.0, "Servers");
        let rows: Vec<Vec<String>> = self
            .s
            .ed2k_servers
            .iter()
            .map(|s| vec![s.clone()])
            .collect();
        // i18n: column title: an eD2k server's address and port (host:port), tried in this order
        let col = crate::i18n::mark("Server (tried in this order)");
        let (_, del_key) = report(
            ui,
            o,
            r(o, 30.0, 110.0, 364.0, 110.0),
            &[(col, 393.0)],
            &rows,
            &mut self.ed2k.rows,
            false,
            "opt-ed2k-servers",
        );
        let sel = self.ed2k.rows.selected.filter(|i| *i < rows.len());
        let typed = winui::edit_light(
            ui,
            r(o, 30.0, 227.0, 200.0, 23.0),
            &mut self.ed2k.add,
            true,
            false,
        );
        typed.on_hover_text(crate::i18n::t(
            // i18n: Options → eD2k: the tooltip of the box where a server is typed
            "A server's address and port, as host:port (203.0.113.5:4661).",
        ));
        let valid = mdm_ed2k::ServerAddr::parse(self.ed2k.add.trim()).is_some();
        let add_kind = if valid {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        let add = winui::button_light(
            ui,
            r(o, 238.0, 228.0, 73.0, 21.0),
            // i18n: button: add the server typed to the list
            "Add",
            add_kind,
            false,
        )
        .clicked();
        if add && valid {
            let typed = self.ed2k.add.trim().to_owned();
            self.s.add_ed2k_servers(&[typed]);
            self.ed2k.add.clear();
        }
        let remove_kind = if sel.is_some() {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        let remove = winui::button_light(
            ui,
            r(o, 321.0, 228.0, 73.0, 21.0),
            "Remove",
            remove_kind,
            false,
        )
        .clicked()
            || del_key;
        if let (true, Some(i)) = (remove, sel) {
            self.s.ed2k_servers.remove(i);
            self.ed2k.rows.selected = None;
        }
        // A server list (server.met): its servers added after those there.
        winui::fit(
            ui,
            &p,
            o.x + 30.0,
            o.y + 270.0,
            // i18n: Options → eD2k: label above the box for a server list's web address (a server.met file)
            crate::i18n::t("Add the servers of a server list (server.met) at:"),
            LIGHT_TEXT(),
            o.x + 394.0,
            "opt-ed2k-met",
        );
        let busy = self.ed2k.fetch.is_some();
        winui::edit_light(
            ui,
            r(o, 30.0, 276.0, 283.0, 23.0),
            &mut self.s.ed2k_server_met,
            !busy,
            false,
        );
        let address = self.s.ed2k_server_met.trim().to_owned();
        let can = !busy && (address.starts_with("http://") || address.starts_with("https://"));
        let update_kind = if can {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        if winui::button_light(
            ui,
            r(o, 321.0, 277.0, 73.0, 21.0),
            // i18n: button: fetch the server list (server.met) at the address typed and add its servers
            "Update",
            update_kind,
            false,
        )
        .clicked()
            && can
        {
            self.ed2k.note = None;
            self.ed2k.fetch = Some(fetch(address));
        }
        self.ed2k_fetched(ui);
        let (line, error) = match (&self.ed2k.note, busy) {
            // i18n: Options → eD2k: the server list (server.met) is being fetched
            (_, true) => (
                crate::i18n::t("Fetching the server list...").to_owned(),
                false,
            ),
            (Some((line, error)), false) => (line.clone(), *error),
            (None, false) if self.s.ed2k_servers.is_empty() => (
                // i18n: Options → eD2k: under the servers, when the list is empty
                crate::i18n::t("No server yet: add one, or a server list's.").to_owned(),
                true,
            ),
            (None, false) => (String::new(), false),
        };
        let ink = if error {
            winui::ERROR()
        } else {
            winui::MUTED()
        };
        winui::fit(
            ui,
            &p,
            o.x + 30.0,
            o.y + 316.0,
            &line,
            ink,
            o.x + 394.0,
            "opt-ed2k-note",
        );
    }

    /// What came of Update, once it came: its servers added to this draft (OK keeps them).
    fn ed2k_fetched(&mut self, ui: &Ui) {
        let Some(slot) = &self.ed2k.fetch else {
            return;
        };
        let got = slot.lock().unwrap().take();
        let Some(got) = got else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
            return;
        };
        self.ed2k.fetch = None;
        self.ed2k.note = Some(match got {
            crate::ed2k::Fetched::Servers(list, _) => {
                let added = self.s.add_ed2k_servers(&list);
                let line = crate::i18n::fmt(
                    // i18n: Options → eD2k, after Update: {n} servers of the server list's {total} were new and added
                    &crate::i18n::tn(
                        added as u64,
                        "{n} new server added (of {total} in the list).",
                        "{n} new servers added (of {total} in the list).",
                    ),
                    &[
                        ("n", &crate::i18n::integer(added as u64)),
                        ("total", &crate::i18n::integer(list.len() as u64)),
                    ],
                );
                (line, false)
            }
            crate::ed2k::Fetched::Failed(_, why) => (
                crate::i18n::fmt(
                    // i18n: Options → eD2k, after Update: the server list couldn't be fetched or read; {reason} = why
                    crate::i18n::t("The server list couldn't be read: {reason}."),
                    &[("reason", &why)],
                ),
                true,
            ),
        });
    }

    /// The port, incoming connections and the upload limit.
    fn ed2k_connection(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        // i18n: Options → eD2k: group box title
        group(ui, o, 16.0, 332.0, 392.0, 76.0, "Connection");
        // i18n: Options → eD2k: label before the TCP port number told to other eD2k clients
        let label = crate::i18n::t("Port:");
        // The box and the check box after it start earlier where the check box's caption is
        // longer than the room after their usual place.
        let over = (winui::checkbox_caption_end(&p, 176.0, INCOMING) - 394.0).max(0.0);
        let field_x = (100.0 - over).max(30.0 + winui::text_width(&p, label).ceil() + 8.0);
        let field_x = field_x.min(100.0);
        let (rect, cut) = winui::label_into(
            &p,
            o.x + 30.0,
            o.y + 363.0,
            label,
            LIGHT_TEXT(),
            o.x + field_x,
            o.x + 30.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, ("ed2k-port", 363), label);
        }
        winui::number_field(
            ui,
            r(o, field_x, 350.0, 60.0, 21.0),
            &mut self.ed2k.port,
            1,
            65_535,
            true,
            LIGHT_PAGE(),
        );
        winui::checkbox_light_until(
            ui,
            o + vec2(field_x + 76.0, 352.0),
            &mut self.s.ed2k_incoming,
            INCOMING,
            true,
            Some(o.x + 394.0),
        )
        .on_hover_text(crate::i18n::t(
            // i18n: Options → eD2k: the tooltip of "Take incoming connections"
            "Other clients can then connect to DDM, and many more can be downloaded from. Windows may ask to let DDM through its firewall.",
        ));
        // i18n: Options → eD2k: label before the upload limit for every eD2k upload together
        let label = crate::i18n::t("Upload limit (KB/s, 0 = share nothing):");
        let (rect, cut) = winui::label_into(
            &p,
            o.x + 30.0,
            o.y + 393.0,
            label,
            LIGHT_TEXT(),
            o.x + 316.0,
            o.x + 30.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, ("ed2k-upload", 393), label);
        }
        winui::number_field(
            ui,
            r(o, 316.0, 380.0, 78.0, 21.0),
            &mut self.ed2k.upload,
            0,
            1_000_000,
            true,
            LIGHT_PAGE(),
        )
        .on_hover_text(crate::i18n::t(
            // i18n: Options → eD2k: the tooltip of the upload limit
            "eD2k clients send faster to those who share: the parts of a file DDM has are shared while it downloads, at most this fast.",
        ));
    }

    /// DDM opening eD2k links: the switch, who opens them now, and Make DDM the default when
    /// another app does.
    fn ed2k_links(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        // i18n: Options → eD2k: group box title
        group(ui, o, 16.0, 416.0, 392.0, 70.0, "eD2k links");
        winui::checkbox_light_until(
            ui,
            o + vec2(30.0, 434.0),
            &mut self.s.ed2k_associations,
            // i18n: Options → eD2k check box: make DDM the program that opens ed2k:// links (asks the system on OK)
            "Open eD2k links with Dannex Download Manager",
            true,
            Some(o.x + 394.0),
        );
        let slot = self.ed2k.holder.get_or_insert_with(read_holder);
        let now = slot.lock().unwrap().clone();
        let mut right = 394.0;
        let line = match now {
            None => {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(200));
                return;
            }
            // The system can't say, nor be asked.
            Some(None) => {
                // i18n: Options → eD2k: DDM can't be made what opens eD2k links on this system yet
                crate::i18n::t("Not possible on this system yet.").to_owned()
            }
            Some(Some(h)) => {
                // Asked for, and another app holds them: the system is asked again.
                if self.from.ed2k_associations && !h.ours && h.name.is_some() {
                    // i18n: Options → eD2k: a button that makes DDM open eD2k links again (Windows opens its Default apps on DDM where needed)
                    let label = crate::i18n::mark("Make DDM the default");
                    let w = winui::button_fit_width(&p, crate::i18n::t(label), 120.0, 200.0);
                    right = 394.0 - w - 8.0;
                    if winui::button_light(
                        ui,
                        r(o, 394.0 - w, 456.0, w, 21.0),
                        label,
                        ButtonKind::Normal,
                        false,
                    )
                    .clicked()
                    {
                        offer_again(slot);
                    }
                }
                crate::assoc::ed2k_status_line(&h)
            }
        };
        winui::fit(
            ui,
            &p,
            o.x + 48.0,
            o.y + 471.0,
            &line,
            winui::MUTED(),
            o.x + right,
            "opt-ed2k-holder",
        );
    }
}

/// Make DDM the default: the system asked again on a thread, who opens eD2k links read after
/// (later when Windows' Default apps opened for the person's click).
fn offer_again(slot: &Ed2kHolding) {
    *slot.lock().unwrap() = None;
    let out = slot.clone();
    let _ = std::thread::Builder::new()
        .name("ed2k handler".into())
        .spawn(move || {
            let offered = crate::assoc::offer_ed2k();
            tracing::info!("ed2k association: {offered:?}");
            if offered == crate::assoc::Offered::Settings {
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
            *out.lock().unwrap() = Some(crate::assoc::ed2k_holder());
        });
}
