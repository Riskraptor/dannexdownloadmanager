//! Options → Connection → the sites with settings of their own: the list's rows, and the window
//! of one site (New, Edit): its server, number of connections, User-Agent, headers and proxy,
//! and the certificate allowed for it (`settings::Site`).

use super::*;
use crate::settings::{Site, SiteProxy};

/// One site as edited, kept on OK.
pub(super) struct SiteEdit {
    /// The row it is of; None: a new one.
    row: Option<usize>,
    site: Site,
    /// "Connections" is ticked, and its number as typed.
    own_number: bool,
    number: String,
    /// Its allowed certificate stays so.
    certificate: bool,
}

impl SiteEdit {
    pub(super) fn new(row: Option<usize>, site: Site, usual: u32) -> Self {
        let number = match site.connections {
            0 => usual,
            n => n,
        };
        SiteEdit {
            row,
            own_number: site.connections > 0,
            number: number.to_string(),
            certificate: !site.certificate.is_empty(),
            site,
        }
    }

    /// A new one, its number of connections ready to type: what most are added for.
    pub(super) fn blank(usual: u32) -> Self {
        SiteEdit {
            own_number: true,
            ..SiteEdit::new(None, Site::default(), usual)
        }
    }

    /// What stands in the way of OK, if it should be said; `Err(None)` when it is plain to see.
    fn check(&self, limit: u32) -> Result<(), Option<String>> {
        if self.site.site.trim().is_empty() {
            return Err(None);
        }
        let in_range = |n: u32| (1..=limit).contains(&n);
        if self.own_number && !self.number.parse().is_ok_and(in_range) {
            return Err(None);
        }
        if let Err(line) = settings::read_headers(&self.site.headers) {
            return Err(Some(not_a_header(line)));
        }
        if self.site.proxy == SiteProxy::Own
            && mdm_engine::Proxy::read(&self.site.proxy_address).is_none()
        {
            let typed = !self.site.proxy_address.trim().is_empty();
            return Err(typed.then(|| {
                // i18n: Options → Connection → a site's own settings: the proxy's address can't be read; keep the example
                crate::i18n::t("The proxy's address isn't one, e.g. socks5://127.0.0.1:1080")
                    .to_owned()
            }));
        }
        Ok(())
    }

    /// Into the list: over its row, or over the line its site has already.
    pub(super) fn save(mut self, s: &mut Settings) {
        self.site.site = self.site.site.trim().to_owned();
        self.site.user_agent = self.site.user_agent.trim().to_owned();
        self.site.connections = match self.own_number {
            true => self
                .number
                .parse()
                .unwrap_or(1)
                .clamp(1, s.connection_limit()),
            false => 0,
        };
        if self.site.proxy != SiteProxy::Own {
            self.site.proxy_address.clear();
        }
        if !self.certificate {
            self.site.certificate.clear();
        }
        let same = |o: &Site| o.site.trim().eq_ignore_ascii_case(&self.site.site);
        let row = self.row.filter(|i| *i < s.sites.len());
        match row.or_else(|| s.sites.iter().position(same)) {
            Some(i) => s.sites[i] = self.site,
            None => s.sites.push(self.site),
        }
    }
}

/// What is said under a box of headers whose line `line` can't be sent.
pub(crate) fn not_a_header(line: usize) -> String {
    crate::i18n::fmt(
        // i18n: under a box of HTTP headers (a site's own, a download's own): the line {n} isn't one, or is one DDM sets itself; "Name: value" is how a header is written
        crate::i18n::t("Line {n} isn't a header DDM can send (Name: value)"),
        &[("n", &crate::i18n::integer(line as u64))],
    )
}

impl SiteEdit {
    /// The window's size: a line more for a site with a certificate allowed.
    pub(super) fn size(&self) -> [f32; 2] {
        [430.0, 318.0 + self.certificate_line()]
    }

    fn certificate_line(&self) -> f32 {
        match self.site.certificate.is_empty() {
            true => 0.0,
            false => 24.0,
        }
    }
}

/// The choices of `SiteProxy`, in its order.
const PROXIES: [&str; 4] = [
    // i18n: Options → Connection → a site's own settings → Proxy: choice: the one Options → Proxy / Socks says
    crate::i18n::mark("As for every other site"),
    crate::i18n::mark("No proxy"),
    crate::i18n::mark("Use system settings"),
    crate::i18n::mark("Use this proxy server"),
];

pub(super) fn site_dialog(ui: &mut Ui, o: Pos2, e: &mut SiteEdit, limit: u32) -> Outcome<()> {
    let p = ui.painter().clone();
    let label = |y: f32, s: &str| winui::text_right(&p, o.x + 104.0, o.y + y, s, LIGHT_TEXT());
    // i18n: noun: label before a server name
    label(26.0, crate::i18n::t("Server:"));
    let box_ = r(o, 112.0, 12.0, 304.0, 23.0);
    winui::edit_light(ui, box_, &mut e.site.site, true, false).on_hover_text(
        // i18n: tooltip of the server's name in a site's own settings; keep the two examples
        crate::i18n::t("example.com, or *.example.com for every server under it too"),
    );
    winui::checkbox_light_until(
        ui,
        o + vec2(112.0, 46.0),
        &mut e.own_number,
        // i18n: checkbox before a number box: downloads from this site use that many connections
        "Connections:",
        true,
        Some(o.x + 330.0),
    );
    winui::spin_box(
        ui,
        r(o, 336.0, 43.0, 80.0, 23.0),
        &mut e.number,
        1,
        u64::from(limit),
        e.own_number,
        "opt-site-number",
    );
    label(88.0, "User-Agent:");
    winui::edit_light(
        ui,
        r(o, 112.0, 74.0, 304.0, 23.0),
        &mut e.site.user_agent,
        true,
        false,
    );
    // i18n: noun: label before the proxy a site's downloads go through
    label(119.0, crate::i18n::t("Proxy:"));
    let proxies = [
        SiteProxy::AsSet,
        SiteProxy::None,
        SiteProxy::System,
        SiteProxy::Own,
    ];
    if let Some(i) = winui::combo_light(
        ui,
        r(o, 112.0, 105.0, 304.0, 21.0),
        &PROXIES,
        proxies.iter().position(|c| *c == e.site.proxy).unwrap_or(0),
        true,
        "opt-site-proxy",
    ) {
        e.site.proxy = proxies[i];
    }
    let own = e.site.proxy == SiteProxy::Own;
    winui::edit_light(
        ui,
        r(o, 112.0, 133.0, 304.0, 23.0),
        &mut e.site.proxy_address,
        own,
        false,
    )
    .on_hover_text(
        // i18n: tooltip of a site's own proxy's address; keep the example
        crate::i18n::t("http://, https://, socks4:// or socks5://, e.g. socks5://127.0.0.1:1080"),
    );
    text(
        &p,
        o.x + 14.0,
        o.y + 178.0,
        // i18n: Options → Connection → a site's own settings: over a box with HTTP headers, one on a line; "Name: value" is how a header is written
        crate::i18n::t("Headers sent with its requests, one on a line (Name: value):"),
        LIGHT_TEXT(),
    );
    winui::multiline_light(
        ui,
        r(o, 14.0, 184.0, 402.0, 62.0),
        &mut e.site.headers,
        "opt-site-headers",
        true,
    );
    let below = e.certificate_line();
    if below > 0.0 {
        let label = crate::i18n::fmt(
            // i18n: Options → Connection → a site's own settings: checkbox; unticked, DDM no longer takes the certificate the user allowed for this server; {fingerprint} the certificate's SHA-256, cut short (3A:0F:92:…)
            crate::i18n::t("Take its certificate {fingerprint}"),
            &[(
                "fingerprint",
                &crate::i18n::ltr(&short(&e.site.certificate)),
            )],
        );
        let at = o + vec2(14.0, 252.0);
        let shown = winui::checkbox_light(ui, at, &mut e.certificate, &label, true);
        shown.on_hover_text(crate::i18n::ltr(&e.site.certificate));
    }
    let o = o + vec2(0.0, below);
    let check = e.check(limit);
    let (said, ink) = match &check {
        Err(Some(why)) => (why.clone(), crate::theme::colors().error_strong),
        // i18n: Options → Connection → a site's own settings: under its boxes
        _ => (
            crate::i18n::t("Left empty: as for every other site.").to_owned(),
            LIGHT_DISABLED(),
        ),
    };
    winui::fit(
        ui,
        &p,
        o.x + 14.0,
        o.y + 265.0,
        &said,
        ink,
        o.x + 416.0,
        "opt-site-said",
    );
    ok_cancel(ui, o, 261.0, 283.0, check.is_ok())
}

/// The beginning of a fingerprint, which tells it from another.
fn short(fingerprint: &str) -> String {
    match fingerprint.get(..23) {
        Some(start) => format!("{start}:…"),
        None => fingerprint.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_kept_as_edited() {
        let mut s = Settings::default();
        let mut e = SiteEdit::blank(8);
        assert_eq!(e.check(32), Err(None), "no server yet");
        e.site.site = " example.com ".into();
        e.number = "4".into();
        assert_eq!(e.check(32), Ok(()));
        e.save(&mut s);
        assert_eq!(
            (s.sites[0].site.as_str(), s.sites[0].connections),
            ("example.com", 4)
        );
        // The same server added again: its own line, not a second one that would never count.
        let mut e = SiteEdit::blank(8);
        e.site.site = "Example.com".into();
        e.own_number = false;
        e.site.proxy = SiteProxy::None;
        e.save(&mut s);
        assert_eq!(s.sites.len(), 1);
        assert_eq!(
            (s.sites[0].connections, s.sites[0].proxy),
            (0, SiteProxy::None)
        );
        // Edited.
        let mut e = SiteEdit::new(Some(0), s.sites[0].clone(), 8);
        assert!(!e.own_number && e.number == "8");
        e.site.headers = "X-A: 1\nnothing".into();
        assert!(matches!(e.check(32), Err(Some(_))));
        e.site.headers = "X-A: 1".into();
        e.site.proxy = SiteProxy::Own;
        assert_eq!(e.check(32), Err(None), "an address to type");
        e.site.proxy_address = "gopher://x".into();
        assert!(matches!(e.check(32), Err(Some(_))));
        e.site.proxy_address = "socks5://127.0.0.1:1080".into();
        assert_eq!(e.check(32), Ok(()));
        e.save(&mut s);
        assert_eq!(s.sites[0].summary(), "headers, proxy");
        // An allowed certificate stays until its box is unticked.
        s.sites[0].certificate = mdm_engine::tls::shown::written(&[171; 32]);
        let mut e = SiteEdit::new(Some(0), s.sites[0].clone(), 8);
        assert_eq!(short(&e.site.certificate), "AB:AB:AB:AB:AB:AB:AB:AB:…");
        assert_eq!(e.size()[1], 342.0);
        e.certificate = false;
        e.save(&mut s);
        assert_eq!(s.sites[0].summary(), "headers, proxy");
    }
}
