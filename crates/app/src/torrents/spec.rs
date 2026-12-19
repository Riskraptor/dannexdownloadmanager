//! What a torrent download keeps in the list (`TorrentSpec`), and its sharing: what it sent,
//! its share ratio, and the seeding limits it reached.

use super::*;

/// What a torrent download keeps in the list (downloads.json). `Eq` is not derived: its live
/// `up_speed` is an `f64`, and nothing compares a whole spec for equality.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TorrentSpec {
    /// The info hash, 40 hex digits; the .torrent itself is in [`torrent_file`].
    pub hash: String,
    /// The chosen files (indexes into the torrent's list); None: all of them.
    pub files: Option<Vec<usize>>,
    /// Where its files go (a multi-file torrent's own folder included).
    pub folder: PathBuf,
    /// Bytes sent to peers, in all its runs (librqbit counts only the current one: from 0
    /// again at each resume and each start of the app). Kept by [`Accountant`].
    #[serde(default)]
    pub uploaded: u64,
    /// Seconds it has spent sharing once finished, in all its runs.
    #[serde(default)]
    pub seeded_secs: u64,
    /// Peers connected to it now (#357), for the list's "Peers" column; every connected peer,
    /// seeders and leechers alike. Live only: never saved, and zero whenever there is no torrent
    /// session or the session has no numbers for it.
    #[serde(skip)]
    pub peers: usize,
    /// What it sends to peers right now, bytes/s (#357), for the list's "Upload speed" column.
    /// Live only, like [`peers`](Self::peers): never saved, zero without a session or stats.
    #[serde(skip)]
    pub up_speed: f64,
    /// Its own upload limit, bytes/s (None: only Torrent settings' limit for all torrents).
    #[serde(default)]
    pub upload_limit: Option<u64>,
    /// Downloaded in order (#39): its files' start first, to watch a video while it
    /// downloads. Off: the rarest pieces first, as BitTorrent clients usually do (better for
    /// the swarm, and no slower). Torrents kept from before have it off.
    #[serde(default)]
    pub in_order: bool,
    /// In order: each file's first and last pieces first (a video's index is often at its
    /// end, and a player reads it before anything plays).
    #[serde(default = "first_and_last_first")]
    pub ends_first: bool,
    /// Those of its files downloaded before the others (indexes into the torrent's list).
    #[serde(default)]
    pub first: Vec<usize>,
    /// How many others have the whole of it, as its trackers last said (`Host::others`; None: not
    /// known, or not asked). Kept, so one that stopped being shared for it stays so.
    #[serde(default)]
    pub others: Option<u32>,
    /// What its sharing follows once it has finished: Torrent settings, or its own choice.
    #[serde(default)]
    pub share: OwnShare,
}

pub(super) fn first_and_last_first() -> bool {
    true
}

/// The files of a torrent to download from now on, as chosen in its list of files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileChoice {
    /// Indexes into the torrent's list.
    pub files: Vec<usize>,
    /// They are every file it has.
    pub all: bool,
    /// Their size together.
    pub size: u64,
    /// Those of them downloaded before the others.
    pub first: Vec<usize>,
}

impl FileChoice {
    /// Of `rows`: each file's index in the torrent's list, its size, whether it is ticked and
    /// whether it goes first. None when no file is ticked (a torrent of nothing).
    pub fn of(rows: impl Iterator<Item = (usize, u64, bool, bool)>) -> Option<FileChoice> {
        let mut c = FileChoice {
            all: true,
            ..Default::default()
        };
        for (i, size, ticked, first) in rows {
            if !ticked {
                c.all = false;
                continue;
            }
            c.files.push(i);
            c.size += size;
            if first {
                c.first.push(i);
            }
        }
        c.first.sort_unstable();
        (!c.files.is_empty()).then_some(c)
    }
}

/// What is asked of one file of a torrent (its row's box, or its right-click menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileUse {
    /// Downloaded before the others.
    First,
    Download,
    Skip,
}

impl FileUse {
    /// `(ticked, first)`, as a row of files shows it.
    pub fn marks(self) -> (bool, bool) {
        (self != FileUse::Skip, self == FileUse::First)
    }

    pub fn of(ticked: bool, first: bool) -> FileUse {
        match (ticked, first) {
            (false, _) => FileUse::Skip,
            (true, true) => FileUse::First,
            (true, false) => FileUse::Download,
        }
    }
}

/// A torrent's sharing once finished, chosen in its progress window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OwnShare {
    /// As Torrent settings say, for all torrents.
    #[default]
    AsSettings,
    /// It stops when the download finishes.
    Never,
    /// Shared until it is stopped by hand, whatever the settings' limits.
    Always,
    /// Shared up to this ratio, in hundredths (200 is 2.00).
    Ratio(u32),
    /// Shared for this many minutes.
    Minutes(u32),
}

/// Whether finished torrents are shared, and up to what (Torrent settings', or a torrent's own).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sharing {
    pub keep: bool,
    pub limits: SharingLimits,
}

impl Sharing {
    /// The limit `spec` has reached with `done` bytes there, if any.
    pub fn reached(&self, spec: &TorrentSpec, done: u64) -> Option<Reached> {
        sharing_limit_reached(spec, done, self.limits)
    }

    /// Whether a finished torrent is shared now: kept on, and under its limits.
    pub fn goes_on(&self, spec: &TorrentSpec, done: u64) -> bool {
        self.keep && self.reached(spec, done).is_none()
    }
}

impl TorrentSpec {
    /// The sharing it follows: its own choice, else `all`'s (Torrent settings').
    pub fn sharing(&self, all: Sharing) -> Sharing {
        let own = |ratio, secs| Sharing {
            keep: true,
            limits: SharingLimits {
                ratio,
                secs,
                seeds: None,
            },
        };
        match self.share {
            OwnShare::AsSettings => all,
            OwnShare::Never => Sharing::default(),
            OwnShare::Always => own(None, None),
            OwnShare::Ratio(r) => own(Some(f64::from(r.max(1)) / 100.0), None),
            OwnShare::Minutes(m) => own(None, Some(u64::from(m.max(1)) * 60)),
        }
    }

    /// The order its pieces are downloaded in (#39).
    pub fn order(&self) -> mdm_torrent::PieceOrder {
        if self.in_order {
            mdm_torrent::PieceOrder::InOrder {
                first_and_last_first: self.ends_first,
            }
        } else {
            mdm_torrent::PieceOrder::RarestFirst
        }
    }
}

/// Torrent settings' seeding limits (`Settings::sharing_limits`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SharingLimits {
    /// Stop at this share ratio (sent ÷ what is there).
    pub ratio: Option<f64>,
    /// Stop after this many seconds of sharing once finished.
    pub secs: Option<u64>,
    /// Stop once this many others have the whole of it (`TorrentSpec::others`).
    pub seeds: Option<u32>,
}

/// Which seeding limit a finished torrent reached.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reached {
    /// The share ratio it reached.
    Ratio(f64),
    /// The seconds it shared.
    Time(u64),
    /// How many others share it.
    Others(u32),
}

/// Whether `spec`, with `done` bytes there, has reached a seeding limit (the ratio first).
pub fn sharing_limit_reached(
    spec: &TorrentSpec,
    done: u64,
    limits: SharingLimits,
) -> Option<Reached> {
    let ratio = share_ratio(spec.uploaded, done);
    if let Some(r) = limits.ratio
        && done > 0
        && ratio >= r
    {
        return Some(Reached::Ratio(ratio));
    }
    if let Some(s) = limits.secs
        && spec.seeded_secs >= s
    {
        return Some(Reached::Time(spec.seeded_secs));
    }
    if let (Some(n), Some(others)) = (limits.seeds, spec.others)
        && done > 0
        && others >= n
    {
        return Some(Reached::Others(others));
    }
    None
}

/// No session is running: nothing is connected and nothing is moving, whatever the list last
/// showed (#357).
pub fn clear_live<'a>(specs: impl Iterator<Item = &'a mut TorrentSpec>) {
    specs.for_each(|t| {
        t.peers = 0;
        t.up_speed = 0.0;
    });
}

/// A torrent's share ratio: what it sent to peers against what it has. Zero while it has nothing.
pub fn share_ratio(sent: u64, done: u64) -> f64 {
    if done == 0 {
        0.0
    } else {
        sent as f64 / done as f64
    }
}

/// [`share_ratio`] as the interface writes it, in the list and the progress window's General tab:
/// two decimals, `0.00` while it has nothing.
pub fn share_ratio_text(sent: u64, done: u64) -> String {
    crate::i18n::decimal(share_ratio(sent, done), 2)
}

/// Adds up what each torrent sent, run after run: librqbit's count starts at 0 again each time
/// a torrent resumes (and is 0 while it is paused), so a smaller count than the last one seen
/// is all new.
#[derive(Default)]
pub struct Accountant {
    pub(super) seen: std::collections::HashMap<String, u64>,
}

impl Accountant {
    /// The bytes `hash` sent since it was last seen; `live` is librqbit's count now.
    pub fn sent(&mut self, hash: &str, live: u64) -> u64 {
        let last = self.seen.insert(hash.to_owned(), live);
        match last {
            Some(last) if live >= last => live - last,
            // First seen in this run of the app, or a new count since: all of it is new.
            _ => live,
        }
    }

    /// Forget torrents no longer in the list.
    pub fn keep(&mut self, hashes: &HashSet<String>) {
        self.seen.retain(|h, _| hashes.contains(h));
    }
}
