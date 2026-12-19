//! The windows Options opens over itself (`Sub`): each one shown, and its answer taken back into
//! the draft settings.

use super::*;

/// A small entry dialog opened from a page.
pub(super) enum Sub {
    /// Sites Logins → New / Edit: the login as edited (`logins::edit`).
    Login(Box<LoginEdit>),
    /// Connection → New / Edit exception: (row, server, number).
    Exception(Option<usize>, String, String),
    /// General → Download panels → Edit...: the button over videos, as edited.
    Panels(Box<PanelsEdit>),
    /// General → Keys...: the keys a click is held with, and "Also take files the browser
    /// would open".
    Keys(KeysEdit),
    /// General → Customize DDM menu items... → Edit...: the browsers' right-click items shown
    /// (`mdm_ipc::capture::MENU_ITEMS`' order).
    Menu([bool; 5]),
    /// General → Test browser integration...: the checks and the browsers' rows.
    Test(Box<crate::extension::TestWindow>),
    /// File types → "Don't start downloading automatically from the following addresses" →
    /// Edit list...: one address pattern per line.
    Addresses(String),
    /// Connection → DNS → Settings...: how the DNS is asked, its servers, a test.
    Dns(DnsEdit),
    /// Connection → Internet connections...: which networks downloads use together, as edited.
    Networks(Box<NetsEdit>),
    /// Accounts → Add...: the service, a pasted token, and the sign-in running (#44).
    Account(AccountEdit),
    /// Remote → Pair a device...: the code shown, until a device pairs or it is closed.
    Pair,
    /// Remote → Pair with DDM... (LAN Boost): until it is closed.
    PairLan,
    /// Remote → Files and reach...: until it is closed.
    Phones,
    /// Remote → aria2 programs...: until it is closed.
    Aria2,
    /// General → Add browser...: (the name it is listed by, as typed; its program).
    AddBrowser(String, String),
    /// Proxy / Socks → Advanced / Socks...: the proxy's kind, address and login, as edited.
    Socks(SocksEdit),
    /// Downloads → Virus checking settings → Edit...: as edited.
    Virus(VirusEdit),
    /// Downloads → Customize "Download progress" dialog → Edit...: how a progress window opens,
    /// and which of its tabs show.
    Progress(ProgressEdit),
}

impl OptionsDialog {
    pub(super) fn sub_dialog(&mut self, ctx: &egui::Context) {
        let Some(sub) = self.sub.take() else { return };
        match sub {
            Sub::Pair => {
                if self.pair_window(ctx) {
                    self.sub = Some(Sub::Pair);
                } else if let Some(r) = &self.remote {
                    r.stop_pairing();
                }
            }
            Sub::Phones => {
                if self.phones_window(ctx) {
                    self.sub = Some(Sub::Phones);
                }
            }
            Sub::Aria2 => {
                if self.aria2_window(ctx) {
                    self.sub = Some(Sub::Aria2);
                }
            }
            Sub::PairLan => {
                if self.lan_pair_window(ctx) {
                    self.sub = Some(Sub::PairLan);
                } else if let Some(l) = &self.lan {
                    l.close_pairing();
                }
            }
            Sub::Login(e) => {
                if let Some(e) = self.login_window(ctx, *e) {
                    self.sub = Some(Sub::Login(Box::new(e)));
                }
            }
            Sub::Exception(row, mut server, mut number) => {
                let limit = self.s.connection_limit();
                let title = if row.is_some() {
                    crate::i18n::mark("Edit exception")
                } else {
                    crate::i18n::mark("New exception")
                };
                let out = window(
                    ctx,
                    "opt-exception",
                    title,
                    [300.0, 118.0],
                    false,
                    LIGHT_BG(),
                    |ui, o| {
                        let p = ui.painter().clone();
                        // i18n: noun: label before a server name
                        winui::text_right(
                            &p,
                            o.x + 70.0,
                            o.y + 26.0,
                            crate::i18n::t("Server:"),
                            LIGHT_TEXT(),
                        );
                        winui::edit_light(
                            ui,
                            r(o, 78.0, 12.0, 210.0, 23.0),
                            &mut server,
                            true,
                            false,
                        );
                        // i18n: label before the number of connections allowed
                        winui::text_right(
                            &p,
                            o.x + 70.0,
                            o.y + 57.0,
                            crate::i18n::t("Connections:"),
                            LIGHT_TEXT(),
                        );
                        winui::spin_box(
                            ui,
                            r(o, 78.0, 43.0, 60.0, 23.0),
                            &mut number,
                            1,
                            u64::from(limit),
                            true,
                            "opt-exception-number",
                        );
                        let in_range = number
                            .parse::<u32>()
                            .is_ok_and(|n| (1..=limit).contains(&n));
                        ok_cancel(ui, o, 136.0, 85.0, !server.trim().is_empty() && in_range)
                    },
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Exception(row, server, number)),
                    Outcome::Done(()) => {
                        let entry = (
                            server.trim().to_owned(),
                            number.parse().unwrap_or(1).clamp(1, limit),
                        );
                        match row {
                            Some(i) => self.s.conn_exceptions[i] = entry,
                            None => self.s.conn_exceptions.push(entry),
                        }
                    }
                    Outcome::Closed => {}
                }
            }
            Sub::Panels(mut e) => {
                let out = window(
                    ctx,
                    "opt-panels",
                    // i18n: window title: the download button the extension shows over videos
                    "Download panels",
                    [400.0, 344.0],
                    false,
                    LIGHT_BG(),
                    |ui, o| panels_dialog(ui, o, &mut e),
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Panels(e)),
                    Outcome::Done(()) => (*e).save(&mut self.s),
                    Outcome::Closed => {}
                }
            }
            Sub::Dns(mut e) => {
                let out = window(
                    ctx,
                    "opt-dns",
                    // i18n: window title: the settings of the DNS chosen in Options → Connection
                    "DNS settings",
                    [400.0, 312.0],
                    false,
                    LIGHT_BG(),
                    |ui, o| dns_dialog(ui, o, &mut e),
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Dns(e)),
                    Outcome::Done(()) => e.save(&mut self.s),
                    Outcome::Closed => {}
                }
            }
            Sub::Networks(mut e) => {
                let adapter = self.s.net_adapter.clone();
                let out = window(
                    ctx,
                    "opt-networks",
                    // i18n: window title: the computer's internet connections (Wi-Fi, a cable, a phone) and which of them downloads use together
                    "Internet connections",
                    NETS_SIZE,
                    false,
                    LIGHT_BG(),
                    |ui, o| networks_dialog(ui, o, &mut e, &adapter),
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Networks(e)),
                    Outcome::Done(()) => e.save(&mut self.s),
                    Outcome::Closed => {}
                }
            }
            Sub::Account(mut e) => {
                let out = window(
                    ctx,
                    "opt-account",
                    // i18n: window title: adding a debrid service account (Real-Debrid…)
                    "Add an account",
                    [
                        420.0,
                        300.0 + crate::dialogs::grow_extra(ctx, "opt-account"),
                    ],
                    false,
                    LIGHT_BG(),
                    |ui, o| account_dialog(ui, o, &mut e),
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Account(e)),
                    Outcome::Done(account) => {
                        let mut account = account;
                        account.id = self
                            .s
                            .debrid_accounts
                            .iter()
                            .map(|a| a.id)
                            .max()
                            .unwrap_or(0)
                            + 1;
                        self.s.debrid_accounts.push(account);
                    }
                    Outcome::Closed => e
                        .signin
                        .stop
                        .store(true, std::sync::atomic::Ordering::Relaxed),
                }
            }
            Sub::Addresses(mut list) => {
                let out = window(
                    ctx,
                    "opt-addresses",
                    // i18n: window title: the addresses whose downloads stay with the browser
                    "Addresses left to the browser",
                    [420.0, 230.0],
                    false,
                    LIGHT_BG(),
                    |ui, o| {
                        let p = ui.painter().clone();
                        winui::paragraph(
                            &p,
                            o.x + 14.0,
                            o.y + 20.0,
                            crate::i18n::t(
                                "One address per line; * stands for any text: example.com/private/*",
                            ),
                            LIGHT_TEXT(),
                            o.x + 406.0,
                            14.0,
                        );
                        multiline(
                            ui,
                            r(o, 14.0, 44.0, 392.0, 130.0),
                            &mut list,
                            "addresses",
                            true,
                        );
                        ok_cancel(ui, o, 252.0, 192.0, true)
                    },
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Addresses(list)),
                    Outcome::Done(()) => {
                        self.s.excluded_addresses = list
                            .lines()
                            .map(str::trim)
                            .filter(|l| !l.is_empty())
                            .map(str::to_owned)
                            .collect();
                    }
                    Outcome::Closed => {}
                }
            }
            Sub::Keys(mut e) => {
                let out = window(
                    ctx,
                    "opt-keys",
                    // i18n: window title: the keys that force or prevent downloading with DDM
                    "Keys",
                    [440.0, 318.0],
                    false,
                    LIGHT_BG(),
                    |ui, o| keys_dialog(ui, o, &mut e),
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Keys(e)),
                    Outcome::Done(()) => e.save(&mut self.s),
                    Outcome::Closed => {}
                }
            }
            Sub::Menu(mut shown) => {
                let out = window(
                    ctx,
                    "opt-menu",
                    // i18n: window title: the commands DDM adds to the browsers' right-click menu
                    "Browser menu items",
                    [400.0, 214.0],
                    false,
                    LIGHT_BG(),
                    |ui, o| menu_dialog(ui, o, &mut shown),
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Menu(shown)),
                    Outcome::Done(()) => {
                        self.s.browser_menu_hidden = mdm_ipc::capture::MENU_ITEMS
                            .iter()
                            .zip(shown)
                            .filter(|(_, on)| !on)
                            .map(|(item, _)| (*item).to_owned())
                            .collect();
                    }
                    Outcome::Closed => {}
                }
            }
            Sub::AddBrowser(mut name, program) => {
                let taken = |name: &str| {
                    self.s
                        .browsers
                        .iter()
                        .any(|(b, _)| b.eq_ignore_ascii_case(name.trim()))
                };
                let out = window(
                    ctx,
                    "opt-add-browser",
                    // i18n: window title: Options → General → Add browser... (its name, after its program was chosen)
                    "Add browser",
                    [420.0, 150.0],
                    false,
                    LIGHT_BG(),
                    |ui, o| {
                        let p = ui.painter().clone();
                        winui::text_right(
                            &p,
                            o.x + 80.0,
                            o.y + 26.0,
                            crate::i18n::t("Name:"),
                            LIGHT_TEXT(),
                        );
                        winui::edit_light(
                            ui,
                            r(o, 88.0, 12.0, 318.0, 23.0),
                            &mut name,
                            true,
                            false,
                        );
                        winui::text_right(
                            &p,
                            o.x + 80.0,
                            o.y + 57.0,
                            // i18n: Options → General → Add browser: label before the browser's program (its file)
                            crate::i18n::t("Program:"),
                            LIGHT_TEXT(),
                        );
                        readonly_ltr(ui, r(o, 88.0, 43.0, 318.0, 23.0), &program);
                        let valid = !name.trim().is_empty() && !taken(&name);
                        if taken(&name) {
                            winui::text(
                                &p,
                                o.x + 88.0,
                                o.y + 86.0,
                                // i18n: Options → General → Add browser: why OK is greyed: the name typed is one the browsers list has already
                                crate::i18n::t("The list has a browser of that name already."),
                                winui::ERROR(),
                            );
                        }
                        ok_cancel(ui, o, 256.0, 117.0, valid)
                    },
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::AddBrowser(name, program)),
                    Outcome::Done(()) => {
                        let name = name.trim().to_owned();
                        self.s.custom_browsers.push((name.clone(), program));
                        self.s.browsers.push((name, true));
                        self.browser_rows.selected = Some(self.s.browsers.len() - 1);
                    }
                    Outcome::Closed => {}
                }
            }
            Sub::Socks(mut e) => {
                let out = window(
                    ctx,
                    "opt-socks",
                    // i18n: window title: Options → Proxy / Socks → Advanced / Socks...
                    "Advanced / Socks",
                    [420.0, 262.0],
                    false,
                    LIGHT_BG(),
                    |ui, o| socks_dialog(ui, o, &mut e),
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Socks(e)),
                    Outcome::Done(()) => e.save(&mut self.s),
                    Outcome::Closed => {}
                }
            }
            Sub::Virus(mut e) => {
                let out = window(
                    ctx,
                    "opt-virus",
                    // i18n: window title: Options → Downloads → Virus checking settings → Edit...
                    "Virus checking",
                    [470.0, 262.0 + SAFETY_H],
                    false,
                    LIGHT_BG(),
                    |ui, o| virus_dialog(ui, o, &mut e),
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Virus(e)),
                    Outcome::Done(()) => e.save(&mut self.s),
                    Outcome::Closed => {}
                }
            }
            Sub::Progress(mut e) => {
                let out = window(
                    ctx,
                    "opt-progress",
                    // i18n: window title: how a download's progress window opens (Options → Downloads → The progress window → Edit...)
                    "Progress window",
                    [380.0, 280.0],
                    false,
                    LIGHT_BG(),
                    |ui, o| progress_dialog(ui, o, &mut e),
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Progress(e)),
                    Outcome::Done(()) => e.save(&mut self.s),
                    Outcome::Closed => {}
                }
            }
            Sub::Test(mut w) => {
                let mut asked = crate::extension::Asked::default();
                let out = w.show(ctx, &mut self.s, &mut asked);
                // The app opens the extension's window (`offer_extension`).
                self.offer_extension |= asked.offer;
                if matches!(out, Outcome::Open) {
                    self.sub = Some(Sub::Test(w));
                }
            }
        }
    }
}
