//! A running eD2k download (`Run`): its view read for the list, the progress window and File
//! Properties as the engine's downloads' are (`snapshot_of`), its file marked from the internet
//! once in place.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use mdm_ed2k::{PeerState, Phase, View};
use mdm_engine::Snapshot;
use mdm_engine::download::{ConnStatus, ConnView, Event, SegmentView, State};

/// The origin a finished eD2k file is marked with: not one website (its peers are many
/// computers), as Windows' guidance for an unknown source says; a torrent's are marked so too.
const ED2K_ORIGIN: &str = "about:internet";

/// A running eD2k download.
pub struct Run {
    dl: mdm_ed2k::Download,
    url: url::Url,
    rt: tokio::runtime::Handle,
    /// Its finished file was marked (once).
    marked: AtomicBool,
}

impl Run {
    /// Start (or resume, from its part file) `link` into `dest`, within `opts`' limits. `clearing`:
    /// an earlier run's files being removed (Redownload); its own thread waits for them.
    pub fn start(
        client: &mdm_ed2k::Client,
        rt: &tokio::runtime::Handle,
        link: mdm_ed2k::FileLink,
        dest: PathBuf,
        url: url::Url,
        opts: mdm_ed2k::Options,
        clearing: Option<std::sync::mpsc::Receiver<()>>,
    ) -> Run {
        let _guard = rt.enter();
        let dl = client.download_after(link, dest, opts, move || {
            if let Some(gone) = clearing {
                // Sent once they are gone (or the remover went away).
                let _ = gone.recv();
            }
        });
        Run {
            dl,
            url,
            rt: rt.clone(),
            marked: AtomicBool::new(false),
        }
    }

    /// How it is now (never waits on the network).
    pub fn view(&self) -> View {
        self.dl.view()
    }

    /// What the list shows; its file marked as downloaded from the internet once it is in place.
    pub fn snapshot(&self) -> Snapshot {
        let v = self.dl.view();
        if v.phase == Phase::Done && !self.marked.swap(true, Ordering::SeqCst) {
            let file = v.file.clone();
            crate::launch::blocking(&self.rt, move || {
                #[cfg(windows)]
                crate::win32::mark_downloaded(&file, ED2K_ORIGIN, None);
                #[cfg(unix)]
                crate::unix::mark_downloaded(&file, ED2K_ORIGIN, None);
            });
        }
        snapshot_of(&v, &self.url)
    }

    /// Stop: its part file and state stay, for a later start to go on from.
    pub fn cancel(&self) {
        self.dl.stop();
    }

    pub fn set_speed_limit(&self, rate: Option<u64>) {
        self.dl.set_speed_limit(rate);
    }

    pub fn speed_limit(&self) -> Option<u64> {
        self.dl.speed_limit()
    }
}

/// An eD2k download's view as the engine's: its state, the byte ranges there as segments, the
/// clients it receives from or waits for as connections (numbered by their order of meeting),
/// its events (numbered from its first), its failure in the interface language.
pub fn snapshot_of(v: &View, url: &url::Url) -> Snapshot {
    let state = match v.phase {
        Phase::Starting => State::Probing,
        Phase::Searching | Phase::Queued | Phase::Downloading => State::Downloading,
        Phase::Verifying => State::Verifying,
        Phase::Done => State::Done,
        Phase::Failed => State::Failed,
        Phase::Stopped => State::Cancelled,
    };
    let segments = v
        .ranges
        .iter()
        .map(|&(start, end)| SegmentView {
            start,
            cursor: end,
            end,
        })
        .collect();
    let connections = v
        .peers
        .iter()
        .filter_map(|p| {
            let status = match p.state {
                PeerState::Connecting | PeerState::Asking => ConnStatus::Connecting,
                PeerState::Queued(rank) => ConnStatus::Queued(rank),
                PeerState::Downloading => ConnStatus::Receiving,
                // Not a source of this download now: one with nothing it needs, one it sends to.
                PeerState::NoNeededParts | PeerState::Uploading => return None,
            };
            let speed = if matches!(status, ConnStatus::Receiving) {
                p.speed
            } else {
                0
            };
            Some(ConnView {
                id: u32::try_from(p.id).unwrap_or(u32::MAX),
                downloaded: p.downloaded,
                status,
                speed,
            })
        })
        .collect();
    let first = v.events_total.saturating_sub(v.events.len() as u64);
    let events = v
        .events
        .iter()
        .enumerate()
        .map(|(i, (at, text))| Event {
            seq: first + i as u64 + 1,
            at: *at,
            text: text.clone(),
        })
        .collect();
    let error = match (&v.failure, &v.error) {
        (Some(mdm_ed2k::Failure::HashMismatch), _) => Some(
            // i18n: an eD2k download failed: the finished file isn't the one its link names (its hash differs), and no part could be found wrong to download again
            crate::i18n::t("the file's eD2k hash isn't the link's").to_owned(),
        ),
        (Some(mdm_ed2k::Failure::Disk(why)), _) => Some(crate::i18n::fmt(
            // i18n: an eD2k download failed writing or reading its file on the disk; {error} = the system's reason
            crate::i18n::t("the file couldn't be written: {error}"),
            &[("error", why)],
        )),
        (None, e) => e.clone(),
    };
    Snapshot {
        state,
        url: url.clone(),
        file: Some(v.file.clone()),
        size: Some(v.size),
        downloaded: v.done,
        resumable: Some(true),
        segments,
        connections,
        error,
        failure: None,
        events,
        at_service: None,
        // Its clients are many computers, not one server (#140).
        server: None,
    }
}
