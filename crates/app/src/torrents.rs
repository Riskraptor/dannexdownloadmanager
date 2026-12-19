//! Torrents in the app (M15, D-014). One librqbit session for the whole app, started the first
//! time a torrent needs it (no listening port or DHT for people who never use torrents). Each
//! torrent download is a [`Run`]: it starts the session if needed, adds or resumes its torrent,
//! and reads its progress for the list and the progress window, as the engine's downloads do.
//!
//! The download list is the truth: on start, torrents the session restored but the list no
//! longer has are forgotten (their files stay), and the rest wait paused until started.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use mdm_engine::Snapshot;
use mdm_engine::download::State;
use mdm_torrent::{Config, Phase, Torrents};
use serde::{Deserialize, Serialize};

mod blocklist;
mod host;
mod kept;
mod lonely;
mod rest;
mod run;
mod scrapes;
mod spec;
#[cfg(test)]
mod tests;
mod watched;

pub use blocklist::{BLOCKLIST_FILE, refresh_blocklist};
pub use host::{Act, Done, Host, route_bind, wanted_config};
pub use kept::{
    Remote, chosen_set, dest_for, fetch_small, fetch_torrent, is_torrent_url, keep_torrent,
    magnet_of, magnet_url, new_trackers, read_torrent, state_dir,
};
pub use lonely::{List as TrackerList, Lonely, published as published_trackers};
pub use rest::{Rest, Turn};
pub use run::{Details, Run, details_of};
pub use scrapes::{Scraped, scrape_status};
pub use spec::{
    Accountant, FileChoice, FileUse, OwnShare, Reached, Sharing, SharingLimits, TorrentSpec,
    clear_live, share_ratio, share_ratio_text, sharing_limit_reached,
};
pub use watched::Watched;
