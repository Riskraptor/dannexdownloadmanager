//! A torrent's details: its files (ticked, cut in their middle), its peers (their country, speeds
//! and bytes), its trackers (what each says of the swarm, `torrents::scrapes`), its pieces (bar,
//! grid and legend) and its general facts. The tables are `table.rs`'s.

use super::*;

impl Progress {
    /// A torrent's details: a tab strip where the connections caption is, the piece map in
    /// the segment bar, and the tab's table below.
    pub(super) fn torrent_details(&mut self, ui: &mut Ui, p: &egui::Painter, o: Pos2, item: &Item) {
        let d = match &item.live {
            Some(crate::model::Live {
                dl: crate::model::Job::Torrent(run),
                ..
            }) => Some(run.details()),
            // Finished and still shared (no Run): the session has it all the same, so the
            // tabs stay, the General tab's share ratio included.
            _ => self
                .host
                .as_ref()
                .and_then(|h| h.get())
                .zip(item.torrent.as_ref())
                .and_then(|(t, spec)| crate::torrents::details_of(&t, &spec.hash)),
        };
        let tabs = [
            // i18n: tab title: the torrent's files
            (TTab::Files, crate::i18n::mark("Files")),
            // i18n: tab title: the other computers sharing the torrent
            (TTab::Peers, crate::i18n::mark("Peers")),
            // i18n: tab title: the servers that list the peers
            (TTab::Trackers, crate::i18n::mark("Trackers")),
            // i18n: tab title: the parts the torrent is made of
            (TTab::Pieces, crate::i18n::mark("Pieces")),
            // i18n: tab title: general information
            (TTab::General, crate::i18n::mark("General")),
        ];
        // The usual tab control (the Scheduler's and Options' look): tabs sized to their
        // labels from the leading edge, the page under them holding the piece map and the
        // table.
        let english: Vec<&str> = tabs.iter().map(|t| t.1).collect();
        let light: Vec<winui::LightTab> = winui::tab_row(p, &english, 16.0, 530.0, 2.0, 8.0)
            .into_iter()
            .zip(tabs.iter())
            .map(|((x0, x1, _), (_, label))| winui::LightTab {
                label,
                sel: (x0 - 2.0, x1 + 2.0),
                unsel: (x0, x1),
            })
            .collect();
        let current = tabs.iter().position(|t| t.0 == self.ttab).unwrap_or(0);
        // Where the tabs end (English x): Quick select goes after them when there is room.
        let tabs_end = light.last().map_or(0.0, |t| t.sel.1);
        if let Some(i) = winui::tabs_light(ui, o, r(o, 14.0, 226.0, 521.0, 180.0), &light, current)
        {
            self.ttab = tabs[i].0;
        }
        let pieces = d.as_ref().map(|d| d.pieces.as_slice()).unwrap_or(&[]);
        piece_bar(p, o, pieces);
        let Some(d) = &d else {
            table(ui, p, o, "t-none", &[(25.0, "")], &[], &[], false, None);
            text(
                p,
                o.x + 25.0,
                o.y + 312.0,
                crate::i18n::t("Shown while the torrent is downloading."),
                winui::TEXT(),
            );
            return;
        };
        match self.ttab {
            TTab::Files => {
                // Each row made only while it is shown: a torrent may have tens of thousands.
                let row = |k: usize| file_row(d, k);
                let ticked = |k: usize| d.file(k).is_some_and(|f| f.2);
                let clicked = files_table(
                    ui,
                    p,
                    o,
                    PROGRESS_TABLE,
                    "t-files",
                    d.len(),
                    &row,
                    &ticked,
                    6,
                );
                // A box ticked or unticked (#39): the torrent downloads those files from now
                // on; the last one ticked can't be unticked (a torrent of nothing).
                if let Some(row) = clicked {
                    let mut on: Vec<bool> = d.files().map(|f| f.2).collect();
                    on[row] = !on[row];
                    self.choose_ticked(d, &on);
                }
                self.files_quick(ui, p, o, d, tabs_end);
            }
            TTab::Peers => self.peers_tab(ui, p, o, d),
            TTab::Trackers => self.trackers_tab(ui, p, o, item, d),
            TTab::Pieces => {
                let have = pieces.iter().filter(|b| **b).count();
                let head = crate::i18n::fmt(
                    // i18n: {have} and {total} = numbers of pieces; {size} = one piece's size
                    crate::i18n::t("{have} of {total} pieces ({size} each)"),
                    &[
                        ("have", &crate::i18n::integer(have as u64)),
                        ("total", &crate::i18n::integer(pieces.len() as u64)),
                        ("size", &model::size(u64::from(d.piece_length))),
                    ],
                );
                table(
                    ui,
                    p,
                    o,
                    "t-pieces",
                    &[(25.0, head.as_str())],
                    &[],
                    &[],
                    false,
                    None,
                );
                piece_legend(p, o);
                piece_grid(p, o, pieces);
            }
            TTab::General => {
                let st = d.stats.as_ref();
                let have = pieces.iter().filter(|b| **b).count();
                // What it sent in all its runs (#39; librqbit counts only this one), against what
                // it has: the same after a pause or a restart.
                let spec = item.torrent.as_ref();
                let sent = spec.map_or(0, |t| t.uploaded);
                let done = st.map_or(item.downloaded, |s| s.done);
                let ratio = crate::torrents::share_ratio_text(sent, done);
                let shared = spec.map_or(0, |t| t.seeded_secs);
                let hash = item
                    .torrent
                    .as_ref()
                    .map_or(String::new(), |t| t.hash.clone());
                let folder = item
                    .torrent
                    .as_ref()
                    .map_or(String::new(), |t| t.folder.display().to_string());
                let t = |s: &str| crate::i18n::t(s).to_owned();
                let rows = vec![
                    // i18n: the torrent's identifier
                    vec![t("Info hash"), hash],
                    vec![
                        t("Pieces"),
                        crate::i18n::fmt(
                            // i18n: {have} and {total} = numbers of pieces; {size} = one piece's size
                            crate::i18n::t("{have} of {total} ({size} each)"),
                            &[
                                ("have", &crate::i18n::integer(have as u64)),
                                ("total", &crate::i18n::integer(pieces.len() as u64)),
                                ("size", &model::size(u64::from(d.piece_length))),
                            ],
                        ),
                    ],
                    vec![
                        t("Peers"),
                        st.map_or(String::new(), |s| {
                            crate::i18n::fmt(
                                // i18n: {live} = peers connected now; {known} = peers heard of
                                crate::i18n::t("{live} connected, {known} known"),
                                &[
                                    ("live", &crate::i18n::integer(s.peers_live as u64)),
                                    ("known", &crate::i18n::integer(s.peers_seen as u64)),
                                ],
                            )
                        }),
                    ],
                    vec![
                        // i18n: how much was sent to other peers
                        t("Sent"),
                        model::size(sent),
                    ],
                    // i18n: sent divided by received
                    vec![t("Share ratio"), ratio],
                    vec![
                        // i18n: a torrent's General tab: how long it has been shared once finished, in all
                        t("Shared for"),
                        model::time(shared as f64),
                    ],
                    // i18n: label before the folder the torrent is saved in
                    vec![t("Saved in"), folder],
                    vec![
                        // i18n: a torrent's General tab: whether it is private (peers from its trackers only)
                        t("Private"),
                        if d.private {
                            // i18n: a torrent's General tab, "Private": yes, its peers come from its trackers only (no DHT, no local network, no peer exchange)
                            t("Yes: peers from its trackers only")
                        } else {
                            t("No")
                        },
                    ],
                    vec![
                        // i18n: noun: sharing the torrent with others after it is downloaded
                        t("Sharing"),
                        if self.keep_sharing {
                            // i18n: a torrent's sharing, when Torrent settings keep it on
                            t("Goes on after the download finishes")
                        } else {
                            t("Stops when the download finishes")
                        },
                    ],
                ];
                table(
                    ui,
                    p,
                    o,
                    "t-general",
                    &[
                        (25.0, crate::i18n::mark("Property")),
                        (130.0, crate::i18n::mark("Value")),
                    ],
                    &[125.0],
                    &rows,
                    false,
                    None,
                );
            }
        }
    }
}

impl Progress {
    /// The Files tab's files ticked as `on` says (one per row): the torrent downloads those from
    /// now on (`Action::Choose`); never none (a torrent of nothing).
    fn choose_ticked(&mut self, d: &crate::torrents::Details, on: &[bool]) {
        if !on.iter().any(|b| *b) {
            return;
        }
        let chosen = d.files().zip(on).filter(|(_, b)| **b);
        self.pending_choose = Some(Action::Choose {
            files: chosen.clone().map(|(f, _)| f.0).collect(),
            all: on.iter().all(|b| *b),
            size: chosen.map(|(f, _)| f.1.size).sum(),
        });
    }

    /// Quick select at the end of the Files tab's row of tabs, when they leave room for it: a
    /// season, the videos only, without the samples and extras... (`mdm_torrent::media::pick`),
    /// chosen as boxes ticked are.
    fn files_quick(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        o: Pos2,
        d: &crate::torrents::Details,
        tabs_end: f32,
    ) {
        let label = crate::torrentdlg::quick_label();
        let w = winui::button_fit_width(p, &label, 110.0, 170.0);
        let x = 533.0 - w;
        let key = egui::Id::unique(("torrent-files-quick", ui.ctx().viewport_id()));
        if x < tabs_end + 8.0 || d.is_empty() {
            ui.ctx().data_mut(|m| m.remove::<bool>(key));
            return;
        }
        let rect = r(o, x, 225.0, w, 20.0);
        let pressed = winui::button(ui, rect, &label, ButtonKind::Normal, false, None);
        let button = winui::opener_click(ui, pressed);
        crate::torrentdlg::menu_arrow(p, rect, true);
        let mut open = ui.ctx().data(|m| m.get_temp::<bool>(key)).unwrap_or(false);
        if button.clicked() {
            open = !open;
        }
        if open {
            let entries: Vec<mdm_torrent::FileEntry> = d.files().map(|f| f.1.clone()).collect();
            let chosen: Vec<bool> = d.files().map(|f| f.2).collect();
            let menu =
                crate::torrentdlg::quick_entries(&mdm_torrent::media::contents(&entries), true);
            let at = if winui::rtl() {
                rect.right_bottom()
            } else {
                rect.left_bottom()
            };
            let id = format!("torrent-files-quick-{}", self.id);
            match crate::chrome::popup(
                ui.ctx(),
                crate::chrome::MenuKind::Context,
                &id,
                at,
                &menu,
                &|_| None,
            ) {
                crate::chrome::PopupResult::Chosen(pick) => {
                    let on = mdm_torrent::media::pick(&entries, &chosen, pick);
                    if on != chosen {
                        self.choose_ticked(d, &on);
                    }
                    open = false;
                }
                crate::chrome::PopupResult::Dismissed => open = false,
                _ => {}
            }
        }
        ui.ctx().data_mut(|m| m.insert_temp(key, open));
    }
}

/// The segment bar as a piece map: a column is filled when the pieces under it are there.
pub(super) fn piece_bar(p: &egui::Painter, o: Pos2, pieces: &[bool]) {
    let (x0, y0) = (o.x + 17.0, o.y + 249.0);
    let border = crate::theme::colors().segment_border;
    fill(p, x0, y0, x0 + 512.0, y0, border);
    fill(p, x0, y0 + 14.0, x0 + 512.0, y0 + 14.0, border);
    fill(p, x0, y0, x0, y0 + 14.0, border);
    fill(p, x0 + 512.0, y0, x0 + 512.0, y0 + 14.0, border);
    let ix = o.x + 18.0;
    // Runs of equal columns, painted as one rectangle per row.
    let have = |c: usize| {
        if pieces.is_empty() {
            return false;
        }
        let a = c * pieces.len() / 511;
        let b = ((c + 1) * pieces.len() / 511).max(a + 1).min(pieces.len());
        pieces[a..b].iter().all(|x| *x)
    };
    let mut c = 0usize;
    while c < 511 {
        let on = have(c);
        let mut e = c;
        while e + 1 < 511 && have(e + 1) == on {
            e += 1;
        }
        for (row, cols) in seg_rows().enumerate() {
            let v = if on { cols.1 } else { cols.0 };
            let y = y0 + 1.0 + row as f32;
            fill(p, ix + c as f32, y, ix + e as f32, y, v);
        }
        c = e + 1;
    }
}

/// The Pieces tab's key, at the header's right: have / some / missing.
pub(super) fn piece_legend(p: &egui::Painter, o: Pos2) {
    let (done, partial, missing) = piece_colors();
    let mut x = o.x + 505.0;
    for (c, label) in [
        // i18n: legend: pieces not downloaded yet
        (missing, crate::i18n::mark("Missing")),
        // i18n: legend: pieces partly downloaded
        (partial, crate::i18n::mark("Some")),
        // i18n: legend: pieces downloaded
        (done, crate::i18n::mark("Have")),
    ] {
        let label = crate::i18n::t(label);
        x -= winui::text_width(p, label);
        text(p, x, o.y + 290.0, label, winui::TEXT());
        x -= 10.0;
        p.rect_filled(
            winui::rect(egui::Rect::from_min_size(
                egui::pos2(x, o.y + 282.0),
                egui::vec2(7.0, 7.0),
            )),
            1.0,
            c,
        );
        x -= 14.0;
    }
}

/// Pieces there, partly there (a square standing for several), missing.
pub(super) fn piece_colors() -> (Color32, Color32, Color32) {
    let c = crate::theme::colors();
    (c.piece, c.piece_partial, c.piece_missing)
}

/// The Pieces tab: one square per piece (or per group of pieces when there are many).
pub(super) fn piece_grid(p: &egui::Painter, o: Pos2, pieces: &[bool]) {
    if pieces.is_empty() {
        return;
    }
    let (left, top, w, h) = (o.x + 22.0, o.y + 302.0, 498.0, 94.0);
    let cols = (w / 7.0) as usize;
    let rows = (h / 7.0) as usize;
    let cells = (cols * rows).min(pieces.len());
    let (done, partial, missing) = piece_colors();
    for k in 0..cells {
        let a = k * pieces.len() / cells;
        let b = ((k + 1) * pieces.len() / cells)
            .max(a + 1)
            .min(pieces.len());
        let got = pieces[a..b].iter().filter(|x| **x).count();
        let c = if got == b - a {
            done
        } else if got > 0 {
            partial
        } else {
            missing
        };
        let (x, y) = (
            left + (k % cols) as f32 * 7.0,
            top + (k / cols) as f32 * 7.0,
        );
        p.rect_filled(
            winui::rect(egui::Rect::from_min_size(
                egui::pos2(x, y),
                egui::vec2(6.0, 6.0),
            )),
            1.0,
            c,
        );
    }
}

/// The Files tab's row `k`: its path, size and how much is done ("Skipped" when unticked).
fn file_row(d: &crate::torrents::Details, k: usize) -> Vec<String> {
    let Some((_, f, on, done)) = d.file(k) else {
        return vec![String::new(); 3];
    };
    let pct = if !on {
        // i18n: a torrent file the user chose not to download
        crate::i18n::t("Skipped").to_owned()
    } else if f.size == 0 {
        crate::i18n::percent(1.0, 0)
    } else {
        crate::i18n::percent(done as f64 / f.size as f64, 1)
    };
    vec![f.path.display().to_string(), model::size(f.size), pct]
}

/// The Peers tab's columns: header x and column lines (English px from the window's origin).
pub(super) const PEER_HEADS: [(f32, &str); 6] = [
    // i18n: column title in a torrent's Peers tab: the peer's address (its country's flag before it)
    (25.0, crate::i18n::mark("Address")),
    // i18n: column title: the peer's torrent program
    (170.0, crate::i18n::mark("Client")),
    // i18n: column title in a torrent's Peers tab: how fast data comes from the peer
    (290.0, crate::i18n::mark("Down")),
    // i18n: column title in a torrent's Peers tab: how fast data goes to the peer
    (355.0, crate::i18n::mark("Up")),
    // i18n: column title: how much came from the peer
    (415.0, crate::i18n::mark("Received")),
    // i18n: column title: how much went to the peer
    (470.0, crate::i18n::mark("Sent")),
];
pub(super) const PEER_SEPS: [f32; 5] = [165.0, 285.0, 350.0, 410.0, 465.0];

/// A peer's client as the Peers tab shows it: its program, and how it is connected when that
/// isn't plain TCP (uTP, through the proxy).
pub(super) fn peer_client(q: &mdm_torrent::Peer) -> String {
    let client = q.client.clone().unwrap_or_default();
    let via = match q.kind.as_deref() {
        Some("utp") => "uTP",
        Some("socks") => "SOCKS5",
        _ => return client,
    };
    if client.is_empty() {
        via.to_owned()
    } else {
        format!("{client} ({via})")
    }
}

impl Progress {
    /// The Peers tab: each peer's country (its flag), address, client and how it is connected,
    /// its speeds and bytes either way; the fastest first.
    fn peers_tab(&mut self, ui: &mut Ui, p: &egui::Painter, o: Pos2, d: &crate::torrents::Details) {
        let mut peers: Vec<&mdm_torrent::Peer> = d.peers.iter().collect();
        peers.sort_by(|a, b| {
            (b.down_speed + b.up_speed)
                .total_cmp(&(a.down_speed + a.up_speed))
                .then(b.fetched.cmp(&a.fetched))
                .then(a.addr.cmp(&b.addr))
        });
        let speed = |bps: f64| {
            if bps < 1.0 {
                String::new()
            } else {
                model::rate_short(bps)
            }
        };
        let rows: Vec<Vec<String>> = peers
            .iter()
            .map(|q| {
                vec![
                    // Room for the flag before it.
                    format!("     {}", q.addr),
                    peer_client(q),
                    speed(q.down_speed),
                    speed(q.up_speed),
                    model::size(q.fetched),
                    model::size(q.uploaded),
                ]
            })
            .collect();
        table(
            ui,
            p,
            o,
            "t-peers",
            &PEER_HEADS,
            &PEER_SEPS,
            &rows,
            false,
            None,
        );
        // The flags over the room left for them, for the rows shown.
        let first = table_first_row(ui.ctx(), "t-peers");
        let body = r(o, 19.0, 299.0, 508.0, table_body_height(6));
        let clip = p.with_clip_rect(body);
        for (k, q) in peers.iter().enumerate().skip(first).take(7) {
            let Some(ip) = q.addr.parse::<std::net::SocketAddr>().ok().map(|a| a.ip()) else {
                continue;
            };
            let baseline = o.y + 299.0 + TABLE_ROW * (k - first) as f32 + 12.0;
            crate::whereis::peer_flag(ui, &clip, ip, o.x + 24.0, baseline, k);
        }
    }

    /// The Trackers tab: each tracker, whether it works, and what it says of the swarm (peers
    /// that have it all, peers downloading it, downloads it saw finish), asked when the tab shows
    /// and again every few minutes (`torrents::scrapes`).
    fn trackers_tab(
        &mut self,
        ui: &mut Ui,
        p: &egui::Painter,
        o: Pos2,
        item: &Item,
        d: &crate::torrents::Details,
    ) {
        let heads = [
            // i18n: column title: a server that lists the peers
            (25.0, crate::i18n::mark("Tracker")),
            // i18n: column title in a torrent's Trackers tab: whether the tracker answers, or why not
            (260.0, crate::i18n::mark("Status")),
            // i18n: column title in a torrent's Trackers tab: peers that have the whole torrent, as the tracker counts them
            (380.0, crate::i18n::mark("Seeds")),
            // i18n: column title in a torrent's Trackers tab: peers still downloading the torrent, as the tracker counts them
            (425.0, crate::i18n::mark("Peers")),
            // i18n: column title in a torrent's Trackers tab: downloads of the torrent the tracker saw finish
            (470.0, crate::i18n::mark("Done")),
        ];
        let seps = [255.0, 375.0, 420.0, 465.0];
        if d.trackers.is_empty() {
            let rows = vec![vec![
                crate::i18n::t("None: peers come from the DHT and other peers").into(),
            ]];
            table(ui, p, o, "t-trackers", &heads[..1], &[], &rows, false, None);
            return;
        }
        let hash = item.torrent.as_ref().map(|t| t.hash.clone());
        let scraped = match (&self.host, &self.rt, hash) {
            (Some(h), Some(rt), Some(hash)) => h.scrapes(rt, &hash, ui.ctx()),
            _ => Default::default(),
        };
        let rows: Vec<Vec<String>> = d
            .trackers
            .iter()
            .map(|t| {
                let said = scraped.trackers.iter().find(|(u, _)| u == t).map(|s| &s.1);
                let n = |v: u32| crate::i18n::integer(u64::from(v));
                match said {
                    Some(s @ mdm_torrent::Scrape::Counts(c)) => vec![
                        t.clone(),
                        crate::torrents::scrape_status(s),
                        n(c.seeds),
                        n(c.peers),
                        n(c.downloaded),
                    ],
                    Some(s) => vec![t.clone(), crate::torrents::scrape_status(s)],
                    None if scraped.busy => {
                        // i18n: a tracker's status in a torrent's Trackers tab while DDM asks it
                        vec![t.clone(), crate::i18n::t("Asking...").to_owned()]
                    }
                    None => vec![t.clone()],
                }
            })
            .collect();
        table(ui, p, o, "t-trackers", &heads, &seps, &rows, false, None);
    }
}
