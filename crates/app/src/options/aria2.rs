//! Options → Remote → aria2 programs... (beyond IDM): the aria2-compatible endpoint
//! (crates/remote aria2.rs), so AriaNg and aria2's browser add-ons send downloads to DDM: on or
//! off, its address and port, aria2's secret (made when it is turned on), and the local network.

use super::*;

impl OptionsDialog {
    /// With Remote → aria2 programs... open (`/show options:aria2`).
    pub fn with_aria2_window(mut self) -> Self {
        self.page = REMOTE_PAGE;
        self.sub = Some(Sub::Aria2);
        self
    }

    /// With the app's aria2 endpoint (its state).
    pub fn with_aria2(mut self, aria2: Option<mdm_remote::aria2::Aria2>) -> Self {
        self.aria2 = aria2;
        self
    }

    /// The port as typed, or the one saved when it isn't a port DDM takes.
    pub(super) fn aria2_port(&self) -> u16 {
        self.aria2_port
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|p| *p >= 1024)
            .unwrap_or(self.from.aria2_port)
    }

    /// The aria2 programs window. False when it closes.
    pub(super) fn aria2_window(&mut self, ctx: &egui::Context) -> bool {
        let out = window(
            ctx,
            "opt-aria2",
            // i18n: window title: Options → Remote → aria2 programs... (AriaNg and the browser add-ons made for the aria2 download program send downloads to DDM); keep "aria2" as it is
            "aria2 programs",
            [440.0, 330.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let was_on = self.s.aria2_on;
                winui::checkbox_light(
                    ui,
                    o + vec2(14.0, 14.0),
                    &mut self.s.aria2_on,
                    // i18n: Options → Remote → aria2 programs: check box (off by default): programs made for the aria2 download program send downloads to DDM instead; keep "aria2" as it is
                    "Let programs made for aria2 send downloads to DDM",
                    true,
                );
                // Turned on without a secret: one is made, so no web page can use it.
                if self.s.aria2_on && !was_on && self.s.aria2_secret.is_empty() {
                    self.s.aria2_secret = new_secret();
                }
                winui::paragraph(
                    &p,
                    o.x + 32.0,
                    o.y + 40.0,
                    // i18n: Options → Remote → aria2 programs: what it does; keep "AriaNg" and "aria2" as they are
                    crate::i18n::t(
                        "AriaNg and aria2's browser add-ons connect to DDM as they would to aria2: give them this address and the secret below.",
                    ),
                    LIGHT_DISABLED(),
                    o.x + 426.0,
                    13.0,
                );
                let on = self.s.aria2_on;
                let color = if on { LIGHT_TEXT() } else { LIGHT_DISABLED() };
                let port = self.aria2_port();
                // This computer's address (another device uses the computer's own, same port).
                readonly_ltr(
                    ui,
                    r(o, 32.0, 72.0, 394.0, 21.0),
                    &format!("http://127.0.0.1:{port}/jsonrpc"),
                );
                // i18n: Options → Remote → aria2 programs: label before the port number box
                text(&p, o.x + 32.0, o.y + 115.0, crate::i18n::t("Port:"), color);
                winui::spin_box(
                    ui,
                    r(o, 130.0, 102.0, 80.0, 21.0),
                    &mut self.aria2_port,
                    1024,
                    65535,
                    on,
                    "opt-aria2-port",
                );
                text(
                    &p,
                    o.x + 32.0,
                    o.y + 146.0,
                    // i18n: Options → Remote → aria2 programs: label before aria2's secret (the password its programs send with each request; aria2 calls it the RPC secret)
                    crate::i18n::t("Secret:"),
                    color,
                );
                winui::edit(
                    ui,
                    r(o, 130.0, 133.0, 210.0, 21.0),
                    &mut self.s.aria2_secret,
                    on,
                    false,
                );
                if winui::button_light(
                    ui,
                    r(o, 348.0, 133.0, 78.0, 21.0),
                    // i18n: Options → Remote → aria2 programs: button: make a new random secret
                    "New",
                    if on {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                )
                .clicked()
                {
                    self.s.aria2_secret = new_secret();
                }
                self.s.aria2_secret = self.s.aria2_secret.trim().to_owned();
                let can_lan = on && self.aria2_lan_secret();
                let mut shown_lan = self.s.aria2_lan && can_lan;
                let resp = winui::checkbox_light(
                    ui,
                    o + vec2(32.0, 166.0),
                    &mut shown_lan,
                    // i18n: Options → Remote → aria2 programs: check box (off by default): accept them from other devices on the local network too, not only this computer
                    "Also from other devices on the local network",
                    can_lan,
                );
                winui::why_disabled(
                    resp,
                    on && !can_lan,
                    // i18n: why "Also from other devices on the local network" is greyed: the secret typed is too short (12 characters at least)
                    "Type a secret of 12 characters or more first.",
                );
                if can_lan {
                    self.s.aria2_lan = shown_lan;
                }
                group(ui, o, 14.0, 196.0, 412.0, 60.0, "Status");
                let line = self.aria2_line();
                let (rect, cut) = winui::label_into(
                    &p,
                    o.x + 28.0,
                    o.y + 225.0,
                    &line.0,
                    if line.1 {
                        LIGHT_TEXT()
                    } else {
                        crate::theme::colors().error_strong
                    },
                    o.x + 418.0,
                    o.x + 28.0,
                );
                if cut {
                    winui::full_on_hover(ui, rect, "opt-aria2-state", &line.0);
                }
                winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 272.0,
                    // i18n: Options → Remote → aria2 programs, at the bottom: why a secret matters
                    crate::i18n::t(
                        "Without a secret, web pages could send downloads too: only programs on this computer and browser add-ons are let in then.",
                    ),
                    LIGHT_DISABLED(),
                    o.x + 340.0,
                    13.0,
                );
                let close = winui::button_light(
                    ui,
                    r(o, 354.0, 300.0, 73.0, 21.0),
                    "Close",
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                if close || winui::escape_pressed(ui) {
                    Outcome::<()>::Closed
                } else {
                    Outcome::Open
                }
            },
        );
        let open = matches!(out, Outcome::Open);
        // Closed with too short a secret: not from the network, as the box showed.
        if !open && self.s.aria2_on && !self.aria2_lan_secret() {
            self.s.aria2_lan = false;
        }
        open
    }

    /// Whether the secret as typed is long enough to let the local network in: other devices
    /// could guess a short one. One that lets it in already, unchanged, still does.
    fn aria2_lan_secret(&self) -> bool {
        let secret = &self.s.aria2_secret;
        secret.chars().count() >= mdm_remote::aria2::LAN_SECRET
            || (self.from.aria2_on
                && self.from.aria2_lan
                && !secret.is_empty()
                && *secret == self.from.aria2_secret)
    }

    /// The endpoint's state in a line, and whether all is well: what OK changes, else as it runs.
    fn aria2_line(&self) -> (String, bool) {
        let mut s = self.s.clone();
        s.aria2_port = self.aria2_port();
        if crate::remote::aria2_config(&s) != crate::remote::aria2_config(&self.from) {
            return (
                crate::i18n::t("The changes apply when you click OK.").to_owned(),
                true,
            );
        }
        use mdm_remote::aria2::Status;
        match self.aria2.as_ref().map(|a| a.status()) {
            Some(Status::Listening(addr)) => (
                crate::i18n::fmt(
                    // i18n: Options → Remote → aria2 programs → Status: on; {address} = where it listens (127.0.0.1:6800)
                    crate::i18n::t("On, at {address}."),
                    &[("address", &crate::i18n::ltr(&addr.to_string()))],
                ),
                true,
            ),
            Some(Status::PortInUse(port)) => (
                crate::i18n::fmt(
                    crate::i18n::t("Port {port} is used by another program: choose another."),
                    &[("port", &port.to_string())],
                ),
                false,
            ),
            Some(Status::Failed(e)) => (
                crate::i18n::fmt(
                    crate::i18n::t("It could not start: {error}"),
                    &[("error", &e)],
                ),
                false,
            ),
            // i18n: Options → Remote → aria2 programs → Status: it is off
            _ => (crate::i18n::t("Off.").to_owned(), true),
        }
    }
}

/// A new secret: 20 random letters and digits, easy to copy into AriaNg.
fn new_secret() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    mdm_remote::devices::random(20)
        .iter()
        .map(|b| ALPHABET[usize::from(*b) % ALPHABET.len()] as char)
        .collect()
}
