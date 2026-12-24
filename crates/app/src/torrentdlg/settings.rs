//! Torrent settings (ours, D-018): sharing after a torrent finishes, the file associations (who
//! opens .torrent files and magnet links now, `crate::assoc`), and the torrent engine's network
//! (#40).

use super::*;

/// Torrent settings (ours, D-018): sharing after a torrent finishes, whether Windows opens
/// magnet links and .torrent files with DDM (both off by default), and the torrent engine's
/// network (#40: what it does on the network is the person's to choose).
pub struct TorrentSettings {
    pub(super) share: bool,
    pub(super) assoc: bool,
    /// The associations' switch as the window showed it before the person touched it: the
    /// setting, ticked once the system says DDM opens them (the setup's "Open .torrent files and
    /// magnet links with DDM" doesn't set the setting), so unticking it hands them back.
    pub(super) assoc_shown: bool,
    /// Whether the switch was set from the system's answer yet (once).
    pub(super) assoc_read: bool,
    /// TORRENT in Options → File types: the browser hands .torrent downloads over, and a copied
    /// magnet link opens Add torrent. Off, with `assoc` off: torrents are another app's.
    pub(super) catch: bool,
    pub(super) net: Net,
    /// The port box's text (digits; empty: any).
    pub(super) port: String,
    /// Proxy / Socks has a SOCKS5 proxy torrents can use.
    pub(super) socks: bool,
    /// "Limit uploading to": on, and the KBytes/sec box's text.
    pub(super) upload_on: bool,
    pub(super) upload_kb: String,
    /// Seeding limits: on, and their boxes' text (the ratio as typed, "2.00"; minutes; others).
    pub(super) stop_ratio_on: bool,
    pub(super) stop_ratio: String,
    pub(super) stop_min_on: bool,
    pub(super) stop_min: String,
    pub(super) stop_seeds_on: bool,
    pub(super) stop_seeds: String,
    /// Who opens .torrent files and magnet links now, read off the window's thread (None until
    /// known, and on macOS).
    pub(super) holders: Holding,
    /// "More..." was pressed (`take_more`).
    pub(super) more: bool,
}

/// Who opens .torrent files and magnet links, as read off the window's thread: None until read,
/// then the system's answer (None where it can't say).
pub(super) type Holding = Arc<Mutex<Option<Option<crate::assoc::Holders>>>>;

/// Torrent settings' seeding limits as OK gives them (`Settings::torrent_stop_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seeding {
    pub ratio_on: bool,
    /// Hundredths: 200 is 2.00.
    pub ratio: u32,
    pub minutes_on: bool,
    pub minutes: u32,
    pub seeds_on: bool,
    pub seeds: u32,
}

/// A typed share ratio ("2", "1.5", "0,75") in hundredths, at least 0.01; None when it isn't a
/// number.
pub fn ratio_hundredths(s: &str) -> Option<u32> {
    let v: f64 = s.trim().replace(',', ".").parse().ok()?;
    (v.is_finite() && v > 0.0).then(|| ((v * 100.0).round() as u32).clamp(1, 1_000_000))
}

/// Torrent settings → its network part: the settings' `torrent_*` fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Net {
    pub incoming: bool,
    pub upnp: bool,
    pub utp: bool,
    pub port: u16,
    pub dht: bool,
    pub lsd: bool,
    pub proxy: bool,
    pub blocklist: String,
    pub stop_idle: bool,
    /// Also ask torrent cache websites for a magnet's file list (`Settings::torrent_cache`).
    pub cache: bool,
}

impl Net {
    pub fn of(s: &crate::settings::Settings) -> Net {
        Net {
            incoming: s.torrent_incoming,
            upnp: s.torrent_upnp,
            utp: s.torrent_utp,
            port: s.torrent_port,
            dht: s.torrent_dht,
            lsd: s.torrent_lsd,
            proxy: s.torrent_proxy,
            blocklist: s.torrent_blocklist.clone(),
            stop_idle: s.torrent_stop_idle,
            cache: s.torrent_cache,
        }
    }

    pub fn apply(self, s: &mut crate::settings::Settings) {
        s.torrent_incoming = self.incoming;
        s.torrent_upnp = self.upnp;
        s.torrent_utp = self.utp;
        s.torrent_port = self.port;
        s.torrent_dht = self.dht;
        s.torrent_lsd = self.lsd;
        s.torrent_proxy = self.proxy;
        s.torrent_blocklist = self.blocklist.trim().to_owned();
        s.torrent_stop_idle = self.stop_idle;
        s.torrent_cache = self.cache;
    }
}

/// What OK gives: keep sharing, associations, the network, the upload limit (on, KBytes/sec).
pub struct TorrentChoice {
    pub share: bool,
    pub assoc: bool,
    /// The associations' switch as the window first showed it (`TorrentSettings::assoc_shown`).
    pub assoc_was: bool,
    /// .torrent downloads and copied magnet links taken (TORRENT in Options → File types).
    pub catch: bool,
    pub net: Net,
    pub upload: (bool, u64),
    pub seeding: Seeding,
}

impl TorrentSettings {
    pub fn new(s: &crate::settings::Settings) -> Self {
        let net = Net::of(s);
        TorrentSettings {
            share: s.torrent_keep_sharing,
            assoc: s.torrent_associations,
            assoc_shown: s.torrent_associations,
            assoc_read: false,
            catch: mdm_ipc::capture::type_listed(&s.auto_types, "a.torrent"),
            port: if net.port == 0 {
                String::new()
            } else {
                net.port.to_string()
            },
            net,
            socks: s.socks5_proxy().is_some(),
            upload_on: s.torrent_upload_on,
            upload_kb: s.torrent_upload_kb.max(1).to_string(),
            stop_ratio_on: s.torrent_stop_ratio_on,
            stop_ratio: format!("{:.2}", f64::from(s.torrent_stop_ratio.max(1)) / 100.0),
            stop_min_on: s.torrent_stop_minutes_on,
            stop_min: s.torrent_stop_minutes.max(1).to_string(),
            stop_seeds_on: s.torrent_stop_seeds_on,
            stop_seeds: s.torrent_stop_seeds.max(1).to_string(),
            holders: read_holders(),
            more: false,
        }
    }

    /// Whether "More..." was pressed since last asked: the app opens that window (`MoreSettings`).
    pub fn take_more(&mut self) -> bool {
        std::mem::take(&mut self.more)
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<TorrentChoice> {
        // The note under the associations' switch takes two lines; a language that needs more
        // moves what is under it down (`grow_to`).
        let grown = crate::dialogs::grow_extra(ctx, NOTE);
        let notes = crate::dialogs::grow_extra(ctx, NOTES);
        window(
            ctx,
            "torrent-settings",
            "Torrent settings",
            [
                470.0,
                545.0 + SEEDS_ROOM + CATCH_ROOM + CACHE_ROOM + grown + notes,
            ],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                // How far the notes of more than one line moved what is under them.
                let mut down = 0.0;
                winui::checkbox(
                    ui,
                    pos2(o.x + 14.0, o.y + 16.0),
                    &mut self.share,
                    "Keep sharing torrents after they finish",
                    true,
                );
                let o = o + note(
                    &p,
                    pos2(o.x + 32.0, o.y + 44.0),
                    o.x + 456.0,
                    crate::i18n::t("Off: a finished torrent stops, like any download."),
                    &mut down,
                );
                // Seeding limits (#39): only while sharing is on; off by default.
                let share = self.share;
                winui::checkbox_until(
                    ui,
                    pos2(o.x + 32.0, o.y + 60.0),
                    &mut self.stop_ratio_on,
                    // i18n: Torrent settings, under "Keep sharing": stop sharing a finished torrent once its share ratio (sent ÷ received) reaches the number in the box after it
                    "Stop sharing at a share ratio of",
                    share,
                    Some(326.0),
                );
                winui::edit_right(
                    ui,
                    r(o, 330.0, 57.0, 60.0, 22.0),
                    &mut self.stop_ratio,
                    share && self.stop_ratio_on,
                );
                self.stop_ratio
                    .retain(|c| c.is_ascii_digit() || c == '.' || c == ',');
                self.stop_ratio.truncate(6);
                winui::checkbox_until(
                    ui,
                    pos2(o.x + 32.0, o.y + 84.0),
                    &mut self.stop_min_on,
                    // i18n: Torrent settings, under "Keep sharing": or stop sharing a finished torrent after sharing it for the number of minutes in the box after it
                    "Stop sharing after sharing for",
                    share,
                    Some(326.0),
                );
                winui::edit_right(
                    ui,
                    r(o, 330.0, 81.0, 60.0, 22.0),
                    &mut self.stop_min,
                    share && self.stop_min_on,
                );
                self.stop_min.retain(|c| c.is_ascii_digit());
                self.stop_min.truncate(6);
                winui::fit(
                    ui,
                    &p,
                    o.x + 396.0,
                    o.y + 96.0,
                    // i18n: Torrent settings: the unit after the minutes box
                    crate::i18n::t("minutes"),
                    if share && self.stop_min_on {
                        winui::TEXT()
                    } else {
                        winui::MUTED()
                    },
                    o.x + 462.0,
                    ("torrent-settings", 8),
                );
                winui::checkbox_until(
                    ui,
                    pos2(o.x + 32.0, o.y + 108.0),
                    &mut self.stop_seeds_on,
                    // i18n: Torrent settings, under "Keep sharing": or stop sharing a finished torrent once the number of other people in the box after it (then the word "others") have all of it and share it
                    "Stop sharing once it is shared by",
                    share,
                    Some(326.0),
                )
                .on_hover_text(crate::i18n::t(
                    // i18n: Torrent settings: the hint of "Stop sharing once it is shared by [10] others"
                    "Others who have all of it, as its trackers count them (asked every half hour).",
                ));
                winui::edit_right(
                    ui,
                    r(o, 330.0, 105.0, 60.0, 22.0),
                    &mut self.stop_seeds,
                    share && self.stop_seeds_on,
                );
                self.stop_seeds.retain(|c| c.is_ascii_digit());
                self.stop_seeds.truncate(5);
                winui::fit(
                    ui,
                    &p,
                    o.x + 396.0,
                    o.y + 120.0,
                    // i18n: Torrent settings: after the box of "Stop sharing once it is shared by": so many other people
                    crate::i18n::t("others"),
                    if share && self.stop_seeds_on {
                        winui::TEXT()
                    } else {
                        winui::MUTED()
                    },
                    o.x + 462.0,
                    ("torrent-settings", 12),
                );
                let o = o + egui::vec2(0.0, SEEDS_ROOM);
                winui::checkbox(
                    ui,
                    pos2(o.x + 14.0, o.y + 108.0),
                    &mut self.assoc,
                    "Open magnet links and .torrent files with Dannex Download Manager",
                    // macOS can't hand them to DDM yet (the note under it says so).
                    !cfg!(target_os = "macos"),
                );
                self.holders_line(ui, &p, o);
                let lines = winui::paragraph(
                    &p,
                    o.x + 32.0,
                    o.y + 152.0,
                    // What the switch does is the system's: Windows protects a choice made in its
                    // settings; Linux takes the person's ask; macOS can't hand them over yet.
                    if cfg!(windows) {
                        // i18n: Torrent settings, under the switch that makes DDM open magnet links and .torrent files (Windows)
                        crate::i18n::t(
                            "For your Windows account. Where another app was chosen in Windows' settings, Default apps opens on DDM.",
                        )
                    } else if cfg!(target_os = "macos") {
                        // i18n: Torrent settings, under the switch that makes DDM open magnet links and .torrent files (macOS: not possible yet)
                        crate::i18n::t(
                            "macOS can't hand them to DDM yet: open them with Add torrent.",
                        )
                    } else {
                        // i18n: Torrent settings, under the switch that makes DDM open magnet links and .torrent files (Linux)
                        crate::i18n::t(
                            "For your account: the desktop opens them with DDM from then on.",
                        )
                    },
                    winui::MUTED(),
                    o.x + 456.0,
                    13.0,
                );
                crate::dialogs::grow_to(ui.ctx(), NOTE, lines, 2);
                let o = o + egui::vec2(0.0, 29.0 + grown);
                // TORRENT in Options → File types, here too: with both switches off, torrents
                // are another app's (the browser keeps .torrent files, a copied magnet link is
                // left alone, and magnet links and .torrent files open with what Windows says).
                winui::checkbox(
                    ui,
                    pos2(o.x + 14.0, o.y + 158.0),
                    &mut self.catch,
                    // i18n: Torrent settings: DDM takes the .torrent files the browser downloads and the magnet links copied to the clipboard (TORRENT in Options → File types)
                    "Take .torrent files from the browser, and copied magnet links",
                    true,
                );
                let o = o
                    + note(
                        &p,
                        pos2(o.x + 32.0, o.y + 186.0),
                        o.x + 456.0,
                        // i18n: Torrent settings, under "Take .torrent files from the browser, and copied magnet links"
                        crate::i18n::t(
                            "Off, with the switch above off too: torrents stay with your other torrent app.",
                        ),
                        &mut down,
                    );
                let o = o + egui::vec2(0.0, CATCH_ROOM);
                winui::etched_h(&p, o.x + 14.0, o.y + 150.0, 442.0);
                let n = &mut self.net;
                winui::checkbox(
                    ui,
                    pos2(o.x + 14.0, o.y + 160.0),
                    &mut n.incoming,
                    // i18n: Torrent settings: other peers may connect to this computer
                    "Accept incoming connections",
                    true,
                );
                winui::text_right(
                    &p,
                    o.x + 380.0,
                    o.y + 174.0,
                    // i18n: Torrent settings: the port to listen on (empty: any)
                    crate::i18n::t("Port:"),
                    winui::TEXT(),
                );
                winui::edit(
                    ui,
                    r(o, 386.0, 158.0, 70.0, 22.0),
                    &mut self.port,
                    n.incoming,
                    false,
                );
                self.port.retain(|c| c.is_ascii_digit());
                self.port.truncate(5);
                winui::checkbox(
                    ui,
                    pos2(o.x + 32.0, o.y + 184.0),
                    &mut n.upnp,
                    // i18n: Torrent settings: ask the router (UPnP) to forward the port
                    "Map the port on the router (UPnP)",
                    n.incoming,
                );
                winui::checkbox(
                    ui,
                    pos2(o.x + 32.0, o.y + 208.0),
                    &mut n.utp,
                    // i18n: Torrent settings: uTP, the protocol most torrent programs prefer (it yields to your other traffic), besides TCP
                    "Use uTP too (it yields to your other traffic)",
                    n.incoming,
                );
                let o = o + egui::vec2(0.0, 24.0);
                winui::checkbox(
                    ui,
                    pos2(o.x + 14.0, o.y + 208.0),
                    &mut n.dht,
                    // i18n: Torrent settings: the DHT, the network peers use to find each other
                    "Find peers through the DHT",
                    true,
                );
                winui::checkbox(
                    ui,
                    pos2(o.x + 14.0, o.y + 232.0),
                    &mut n.lsd,
                    // i18n: Torrent settings: local peer discovery
                    "Find peers on the local network",
                    true,
                );
                let o = o + note(
                    &p,
                    pos2(o.x + 32.0, o.y + 260.0),
                    o.x + 456.0,
                    // i18n: Torrent settings, under "Find peers on the local network"
                    crate::i18n::t(
                        "It tells the computers on your network which torrents you have.",
                    ),
                    &mut down,
                );
                // Off by default: what the sites get is said on hover (the hash and the
                // address, private torrents' too: they can't be known before the file list).
                let cache = winui::checkbox(
                    ui,
                    pos2(o.x + 14.0, o.y + 274.0),
                    &mut n.cache,
                    // i18n: Torrent settings: also ask websites that keep torrents' files (torrent caches) for a magnet link's file list, alongside the peers
                    "Also ask torrent cache websites for a magnet's file list",
                    true,
                );
                cache.on_hover_text(crate::i18n::fmt(
                    // i18n: Torrent settings: the hover text of "Also ask torrent cache websites for a magnet's file list"; {sites} = the websites' addresses
                    crate::i18n::t(
                        "When you look up a magnet link, its info hash goes to {sites} too, with your IP address (or the proxy's). A private torrent can't be recognised before its file list arrives, so its hash is sent as well.",
                    ),
                    &[(
                        "sites",
                        &crate::i18n::ltr(&mdm_torrent::cache::hosts().join(", ")),
                    )],
                ));
                let o = o + note(
                    &p,
                    pos2(o.x + 32.0, o.y + 302.0),
                    o.x + 456.0,
                    // i18n: Torrent settings, under "Also ask torrent cache websites for a magnet's file list"
                    crate::i18n::t("Faster; those sites see what you look up."),
                    &mut down,
                );
                let o = o + egui::vec2(0.0, CACHE_ROOM);
                // Asked for once and since gone from Proxy / Socks: it stays on (and torrents
                // don't start) until turned off here.
                let can_proxy = self.socks || n.proxy;
                let proxy = winui::checkbox(
                    ui,
                    pos2(o.x + 14.0, o.y + 274.0),
                    &mut n.proxy,
                    // i18n: Torrent settings: use the SOCKS5 proxy set in Options → Proxy / Socks
                    "Use the proxy (Options → Proxy / Socks, SOCKS5)",
                    can_proxy,
                );
                winui::why_disabled(
                    proxy,
                    !can_proxy,
                    // i18n: why "Use the proxy" is greyed in Torrent settings
                    "Set a socks5:// proxy in Options → Proxy / Socks first",
                );
                let o = o + note(
                    &p,
                    pos2(o.x + 32.0, o.y + 302.0),
                    o.x + 456.0,
                    // i18n: Torrent settings, under "Use the proxy"
                    crate::i18n::t(
                        "With it, incoming connections, the DHT and local peers are off.",
                    ),
                    &mut down,
                );
                winui::checkbox(
                    ui,
                    pos2(o.x + 14.0, o.y + 316.0),
                    &mut n.stop_idle,
                    // i18n: Torrent settings: stop listening when nothing needs the torrent engine
                    "Stop the torrent engine when no torrent is running",
                    true,
                );
                winui::checkbox_until(
                    ui,
                    pos2(o.x + 14.0, o.y + 340.0),
                    &mut self.upload_on,
                    // i18n: Torrent settings: an upload speed limit for all torrents together, followed by a box with the speed and "KBytes/sec"
                    "Limit uploading for all torrents to",
                    true,
                    Some(326.0),
                );
                winui::edit_right(
                    ui,
                    r(o, 330.0, 337.0, 60.0, 22.0),
                    &mut self.upload_kb,
                    self.upload_on,
                );
                self.upload_kb.retain(|c| c.is_ascii_digit());
                self.upload_kb.truncate(7);
                winui::fit(
                    ui,
                    &p,
                    o.x + 396.0,
                    o.y + 352.0,
                    crate::i18n::t("KBytes/sec"),
                    if self.upload_on {
                        winui::TEXT()
                    } else {
                        winui::MUTED()
                    },
                    o.x + 462.0,
                    ("torrent-settings", 7),
                );
                winui::fit(
                    ui,
                    &p,
                    o.x + 14.0,
                    o.y + 378.0,
                    // i18n: Torrent settings: the address of an IP blocklist (empty: none)
                    crate::i18n::t("Block the addresses in this list (P2P or eMule format):"),
                    winui::TEXT(),
                    o.x + 456.0,
                    ("torrent-settings", 5),
                );
                winui::edit(
                    ui,
                    r(o, 14.0, 384.0, 442.0, 22.0),
                    &mut n.blocklist,
                    true,
                    false,
                );
                let o = o + note(
                    &p,
                    pos2(o.x + 14.0, o.y + 424.0),
                    o.x + 456.0,
                    // i18n: Torrent settings, at the bottom
                    crate::i18n::t(
                        "Fetched again every 7 days. Changes apply when no torrent is running.",
                    ),
                    &mut down,
                );
                crate::dialogs::grow_px(ui.ctx(), NOTES, down);
                // i18n: Torrent settings button: opens a window with more of them (trackers, a watched folder, names to leave out)
                let more = crate::i18n::mark("More...");
                let at = winui::buttons_from_left(&p, 14.0, 6.0, &[(more, 90.0)], 200.0)[0];
                self.more |= winui::button(
                    ui,
                    r(o, at.0, 460.0, at.1, 21.0),
                    more,
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                let ok = winui::button(
                    ui,
                    r(o, 298.0, 460.0, 77.0, 21.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked();
                let cancel = winui::button(
                    ui,
                    r(o, 381.0, 460.0, 77.0, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if ok || winui::enter_pressed(ui) {
                    let mut net = self.net.clone();
                    net.port = self.port.parse().unwrap_or(0);
                    Outcome::Done(TorrentChoice {
                        share: self.share,
                        assoc: self.assoc,
                        assoc_was: self.assoc_shown,
                        catch: self.catch,
                        net,
                        upload: (self.upload_on, self.upload_kb.parse().unwrap_or(0).max(1)),
                        seeding: Seeding {
                            ratio_on: self.stop_ratio_on,
                            // Not a number: the default, 2.00.
                            ratio: ratio_hundredths(&self.stop_ratio).unwrap_or(200),
                            minutes_on: self.stop_min_on,
                            minutes: self.stop_min.parse().unwrap_or(0).max(1),
                            seeds_on: self.stop_seeds_on,
                            seeds: self.stop_seeds.parse().unwrap_or(0).max(1),
                        },
                    })
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// The associations' note's key for the room it takes (`dialogs::grow_to`).
const NOTE: &str = "torrent-settings-assoc-note";

/// The other notes' key, all together.
const NOTES: &str = "torrent-settings-notes";

/// A note under a switch. A language that needs more than the one line planned takes it, and
/// what is under it moves down by the answer (counted in `down`).
fn note(p: &egui::Painter, at: Pos2, right: f32, s: &str, down: &mut f32) -> egui::Vec2 {
    let lines = winui::paragraph(p, at.x, at.y, s, winui::MUTED(), right, LINE);
    let more = lines.saturating_sub(1) as f32 * LINE;
    *down += more;
    egui::vec2(0.0, more)
}

/// From one line of a note to the next.
const LINE: f32 = 13.0;

/// The room "Stop sharing once it is shared by" takes, under the other limits.
const SEEDS_ROOM: f32 = 24.0;

/// The room the .torrent files' switch and its note take, under the associations.
const CATCH_ROOM: f32 = 52.0;

/// The room the torrent cache websites' switch and its note take, under the local network's.
const CACHE_ROOM: f32 = 42.0;

/// The associations' switch as the window shows it: ticked when the setting is on, or when the
/// system opens either with DDM already (the setup's task does it without the setting).
pub(super) fn shown_assoc(setting: bool, h: &crate::assoc::Holders) -> bool {
    setting || h.torrent.ours || h.magnet.ours
}

/// What OK does with the associations' switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssocStep {
    /// Ticked by the person: DDM asks to open them (`assoc::offer`).
    Offer,
    /// Unticked by the person: what points at DDM goes (`assoc::release`).
    Release,
    /// Left as the window showed it: the setting follows it, nothing is written.
    Keep(bool),
}

/// The step for the switch left at `assoc`, shown at `was`.
pub fn assoc_step(assoc: bool, was: bool) -> AssocStep {
    match (assoc, was) {
        (true, false) => AssocStep::Offer,
        (false, true) => AssocStep::Release,
        _ => AssocStep::Keep(assoc),
    }
}

/// Who opens .torrent files and magnet links, read on a thread of its own (Linux asks
/// `xdg-mime`): `Some(None)` once known that the system can't say (macOS).
fn read_holders() -> Holding {
    let slot: Holding = Default::default();
    let out = slot.clone();
    let _ = std::thread::Builder::new()
        .name("torrent handlers".into())
        .spawn(move || {
            let h = crate::assoc::holders();
            *out.lock().unwrap() = Some(h);
        });
    slot
}

impl TorrentSettings {
    /// Who opens them now, under the switch; when it is on and another app has them, the button
    /// that asks the system again (Windows' Default apps on DDM), at once.
    fn holders_line(&mut self, ui: &mut Ui, p: &egui::Painter, o: Pos2) {
        let now = self.holders.lock().unwrap().clone();
        let Some(Some(h)) = now else {
            if now.is_none() {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(200));
            }
            return;
        };
        if !self.assoc_read {
            self.assoc_read = true;
            // Untouched yet: the switch says what the system does.
            if self.assoc == self.assoc_shown {
                self.assoc = shown_assoc(self.assoc, &h);
                self.assoc_shown = self.assoc;
            }
        }
        let line = crate::assoc::status_line(&h);
        let offer = self.assoc && crate::assoc::another_app(&h);
        let right = if offer {
            // i18n: Torrent settings: a button that makes DDM open magnet links and .torrent files again (Windows opens its Default apps on DDM where needed)
            let label = crate::i18n::mark("Make DDM the default");
            let w = winui::button_fit_width(p, crate::i18n::t(label), 120.0, 200.0);
            if winui::button(
                ui,
                r(o, 456.0 - w, 122.0, w, 21.0),
                label,
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked()
            {
                let slot = self.holders.clone();
                *slot.lock().unwrap() = None;
                let _ = std::thread::Builder::new()
                    .name("torrent handlers".into())
                    .spawn(move || {
                        let offered = crate::assoc::offer();
                        tracing::info!("torrent associations: {offered:?}");
                        // Windows' settings take the person's click: read again in a while.
                        if offered == crate::assoc::Offered::Settings {
                            std::thread::sleep(std::time::Duration::from_secs(3));
                        }
                        *slot.lock().unwrap() = Some(crate::assoc::holders());
                    });
            }
            456.0 - w - 8.0
        } else {
            456.0
        };
        winui::fit(
            ui,
            p,
            o.x + 32.0,
            o.y + 136.0,
            &line,
            if offer {
                crate::theme::colors().warning
            } else {
                winui::MUTED()
            },
            o.x + right,
            ("torrent-settings", 9),
        );
    }
}
