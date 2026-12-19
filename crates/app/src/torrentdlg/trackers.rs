//! A torrent's trackers (#39): one address a line, to add to, change or take out, each checked.

use super::*;

/// Right-click → Torrent → Trackers…: what download `id` has, one a line, to edit. OK gives the
/// lines once each is one DDM may contact (`mdm_torrent::trackers::allowed`).
pub struct Trackers {
    pub id: u64,
    pub(super) name: String,
    pub(super) text: String,
    /// Those it came with: they stay whatever they are.
    pub(super) had: Vec<String>,
    /// Its peers come from its trackers only: it can't be left without one.
    pub(super) private: bool,
    pub(super) error: Option<String>,
    /// The box has had the focus (it takes it once, when the window opens).
    pub(super) focused: bool,
}

impl Trackers {
    pub fn new(id: u64, name: &str, had: Vec<String>, private: bool) -> Self {
        let mut text = had.join("\n");
        if !text.is_empty() {
            // The next address goes under them.
            text.push('\n');
        }
        Trackers {
            id,
            name: name.to_owned(),
            text,
            had,
            private,
            error: None,
            focused: false,
        }
    }

    /// The addresses typed, each once, or why one can't be used.
    pub(super) fn addresses(&self) -> Result<Vec<String>, String> {
        let out = tracker_lines(&self.text, &self.had)?;
        if out.is_empty() && self.private {
            return Err(crate::i18n::t(
                // i18n: Trackers: OK with an empty box, for a private torrent (its peers come from its trackers only)
                "A private torrent needs a tracker: it finds nobody without one",
            )
            .to_owned());
        }
        Ok(out)
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Vec<String>> {
        window(
            ctx,
            "add-trackers",
            "Trackers",
            [520.0, 290.0],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                winui::fit(
                    ui,
                    &p,
                    o.x + 14.0,
                    o.y + 24.0,
                    &crate::i18n::fmt(
                        // i18n: a torrent's Trackers window, above the box; {name} is the torrent's name
                        crate::i18n::t("Trackers of {name}, one address a line:"),
                        &[("name", &crate::i18n::isolate(&self.name))],
                    ),
                    winui::TEXT(),
                    o.x + 506.0,
                    ("add-trackers", 1),
                );
                let before = self.text.clone();
                let field = winui::multiline_light(
                    ui,
                    r(o, 14.0, 32.0, 492.0, 180.0),
                    &mut self.text,
                    "add-trackers",
                    true,
                );
                if !std::mem::replace(&mut self.focused, true) {
                    field.request_focus();
                }
                if self.text != before {
                    self.error = None;
                }
                let (line, color) = match &self.error {
                    Some(e) => (e.clone(), winui::ERROR()),
                    None if self.private => (
                        // i18n: a torrent's Trackers window, under the box, for a private torrent
                        crate::i18n::t(
                            "This torrent is private: its website may not allow other trackers.",
                        )
                        .to_owned(),
                        winui::MUTED(),
                    ),
                    None => (
                        // i18n: a torrent's Trackers window, under the box
                        crate::i18n::t("A tracker tells the torrent who else shares it.")
                            .to_owned(),
                        winui::MUTED(),
                    ),
                };
                // Two lines' room: a translated reason is long.
                winui::paragraph(&p, o.x + 14.0, o.y + 230.0, &line, color, o.x + 506.0, 14.0);
                let ok = winui::button(
                    ui,
                    r(o, 348.0, 258.0, 77.0, 21.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked();
                let cancel = winui::button(
                    ui,
                    r(o, 431.0, 258.0, 77.0, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                // Enter is a new line in the box: only OK takes them.
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if ok {
                    match self.addresses() {
                        Ok(list) => Outcome::Done(list),
                        Err(e) => {
                            self.error = Some(e);
                            Outcome::Open
                        }
                    }
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// The tracker addresses of `text`, one a line, each once; or what is wrong with the first that
/// can't be one. Those of `had` are taken as they are.
pub(super) fn tracker_lines(text: &str, had: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if out.iter().any(|o| o == line) {
            continue;
        }
        if !had.iter().any(|h| h == line) {
            let address = url::Url::parse(line)
                .ok()
                .filter(|u| matches!(u.scheme(), "http" | "https" | "udp") && u.host().is_some());
            if address.is_none() {
                return Err(crate::i18n::fmt(
                    // i18n: Trackers: a line that isn't a tracker's address (http, https or udp)
                    crate::i18n::t("Not a tracker address: {line}"),
                    &[("line", &crate::i18n::ltr(line))],
                ));
            }
            // The rule every torrent's trackers follow (#40), told here rather than dropped
            // out of sight.
            if !mdm_torrent::trackers::allowed(line, false) {
                return Err(crate::i18n::fmt(
                    // i18n: Trackers: DDM never contacts a tracker on this computer or the local network
                    crate::i18n::t(
                        "A tracker on this computer or the local network is never contacted: {line}",
                    ),
                    &[("line", &crate::i18n::ltr(line))],
                ));
            }
        }
        out.push(line.to_owned());
    }
    Ok(out)
}
