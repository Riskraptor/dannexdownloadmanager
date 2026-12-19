//! Torrent settings → More: trackers for the torrents nobody shares, a folder whose new .torrent
//! files are added, the names Add torrent leaves unticked, and encryption.

use super::trackers::tracker_lines;
use super::*;
use mdm_torrent::Encryption;

/// The choices of encryption, in the list's order.
const ENCRYPTION: [(Encryption, &str); 3] = [
    // i18n: More torrent settings → Encryption: encrypt the connections to other computers, but connect without encryption too when they can't
    (
        Encryption::Prefer,
        crate::i18n::mark("Encrypt when the other side can"),
    ),
    // i18n: More torrent settings → Encryption: connect only to computers that encrypt (there are fewer)
    (
        Encryption::Require,
        crate::i18n::mark("Encrypted connections only"),
    ),
    // i18n: More torrent settings → Encryption: never encrypt the connections to other computers
    (Encryption::Disabled, crate::i18n::mark("No encryption")),
];

pub struct MoreSettings {
    now: More,
    error: Option<String>,
}

/// What the window holds: the settings' fields (`Settings::torrent_*`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct More {
    /// Trackers to ask when nobody shares a torrent, one a line.
    pub trackers: String,
    pub public: bool,
    pub watch_on: bool,
    pub watch: String,
    /// Those are started without asking.
    pub watch_start: bool,
    /// Names left unticked ("*.exe; *sample*").
    pub skip: String,
    pub encryption: Encryption,
}

impl More {
    pub fn of(s: &crate::settings::Settings) -> More {
        More {
            trackers: s.torrent_trackers.clone(),
            public: s.torrent_public_trackers,
            watch_on: s.torrent_watch_on,
            watch: s.torrent_watch.clone(),
            watch_start: s.torrent_watch_start,
            skip: s.torrent_skip.clone(),
            encryption: s.torrent_encryption,
        }
    }

    pub fn apply(self, s: &mut crate::settings::Settings) {
        s.torrent_trackers = self.trackers;
        s.torrent_public_trackers = self.public;
        s.torrent_watch_on = self.watch_on && !self.watch.trim().is_empty();
        s.torrent_watch = self.watch.trim().to_owned();
        s.torrent_watch_start = self.watch_start;
        s.torrent_skip = self.skip.trim().to_owned();
        s.torrent_encryption = self.encryption;
    }
}

const W: f32 = 500.0;
const H: f32 = 446.0;

impl MoreSettings {
    pub fn new(s: &crate::settings::Settings) -> Self {
        MoreSettings {
            now: More::of(s),
            error: None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<More> {
        window(
            ctx,
            "torrent-more",
            // i18n: the window's title: more of the settings for torrents
            crate::i18n::mark("More torrent settings"),
            [W, H],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let end = o.x + W - 14.0;
                let line = |ui: &mut Ui, y: f32, s: &str, color, n: u8| {
                    winui::fit(
                        ui,
                        &p,
                        o.x + 14.0,
                        o.y + y,
                        s,
                        color,
                        end,
                        ("torrent-more", n),
                    );
                };
                let n = &mut self.now;
                // i18n: More torrent settings, above a box of addresses: the trackers a torrent asks for other computers when it finds none by itself
                let ask =
                    crate::i18n::t("Trackers to ask when nobody shares a torrent, one a line:");
                line(ui, 24.0, ask, winui::TEXT(), 1);
                let before = n.trackers.clone();
                winui::multiline_light(
                    ui,
                    r(o, 14.0, 32.0, W - 28.0, 84.0),
                    &mut n.trackers,
                    "torrent-more-trackers",
                    true,
                );
                if n.trackers != before {
                    self.error = None;
                }
                winui::checkbox(
                    ui,
                    pos2(o.x + 14.0, o.y + 126.0),
                    &mut n.public,
                    // i18n: More torrent settings: also ask the trackers of a list published on the web
                    "Ask a public list of trackers too",
                    true,
                );
                match &self.error {
                    Some(e) => line(ui, 160.0, e, winui::ERROR(), 2),
                    None => {
                        // i18n: More torrent settings, under the switch for a public list of trackers
                        let note = crate::i18n::t(
                            "Those trackers see what you download. Private torrents never ask them.",
                        );
                        line(ui, 160.0, note, winui::MUTED(), 2);
                    }
                }
                winui::etched_h(&p, o.x + 14.0, o.y + 174.0, W - 28.0);

                winui::checkbox(
                    ui,
                    pos2(o.x + 14.0, o.y + 186.0),
                    &mut n.watch_on,
                    // i18n: More torrent settings: a folder is watched; the .torrent files that appear in it are added to the downloads (the folder's box is under this)
                    "Add the new .torrent files of this folder:",
                    true,
                );
                let browse = r(o, W - 36.0, 210.0, 22.0, 21.0);
                winui::edit(
                    ui,
                    r(o, 32.0, 210.0, W - 74.0, 21.0),
                    &mut n.watch,
                    n.watch_on,
                    false,
                );
                let kind = if n.watch_on {
                    ButtonKind::Normal
                } else {
                    ButtonKind::Disabled
                };
                if winui::button(ui, browse, "...", kind, false, None).clicked() && n.watch_on {
                    let from = n.watch.clone();
                    winui::start_pick(ui.ctx(), "torrent-watch", move || {
                        rfd::FileDialog::new().set_directory(from).pick_folder()
                    });
                }
                if let Some(d) = winui::picked(ui.ctx(), "torrent-watch") {
                    n.watch = d.display().to_string();
                }
                winui::checkbox(
                    ui,
                    pos2(o.x + 32.0, o.y + 240.0),
                    &mut n.watch_start,
                    // i18n: More torrent settings, under the watched folder: its torrents download at once, the Add torrent window doesn't open
                    "Start them without asking",
                    n.watch_on,
                );
                winui::etched_h(&p, o.x + 14.0, o.y + 272.0, W - 28.0);

                // i18n: More torrent settings, above a box: files with these names are left unticked when a torrent is added
                let skip = crate::i18n::t("Files of a torrent to leave unticked:");
                line(ui, 296.0, skip, winui::TEXT(), 3);
                winui::edit(
                    ui,
                    r(o, 14.0, 304.0, W - 28.0, 21.0),
                    &mut n.skip,
                    true,
                    false,
                );
                // i18n: More torrent settings, under the box of names; keep the examples as they are (they are typed so)
                let example = crate::i18n::t("For example: *sample*; *.exe; *.url");
                line(ui, 344.0, example, winui::MUTED(), 4);

                winui::etched_h(&p, o.x + 14.0, o.y + 360.0, W - 28.0);

                // i18n: More torrent settings, before a list: whether the connections to other computers are encrypted
                let caption = crate::i18n::t("Encryption:");
                winui::fit(
                    ui,
                    &p,
                    o.x + 14.0,
                    o.y + 387.0,
                    caption,
                    winui::TEXT(),
                    o.x + 160.0,
                    ("torrent-more", 5u8),
                );
                let at = ENCRYPTION.iter().position(|(e, _)| *e == n.encryption);
                if let Some(i) = winui::combo_light(
                    ui,
                    r(o, 166.0, 373.0, W - 180.0, 21.0),
                    &ENCRYPTION.map(|(_, words)| words),
                    at.unwrap_or(0),
                    true,
                    "torrent-encryption",
                ) && let Some((e, _)) = ENCRYPTION.get(i)
                {
                    n.encryption = *e;
                }

                let mut press = |x: f32, label: &str, kind| {
                    winui::button(ui, r(o, x, H - 32.0, 77.0, 21.0), label, kind, false, None)
                        .clicked()
                };
                let ok = press(W - 174.0, "OK", ButtonKind::Default);
                let cancel = press(W - 91.0, "Cancel", ButtonKind::Normal);
                if cancel || winui::escape_pressed(ui) {
                    return Outcome::Closed;
                }
                if ok {
                    match tracker_lines(&self.now.trackers, &[]) {
                        Ok(list) => {
                            self.now.trackers = list.join("\n");
                            return Outcome::Done(self.now.clone());
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                Outcome::Open
            },
        )
    }
}
