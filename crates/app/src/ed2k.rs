//! eD2k downloads in the app (mdm-ed2k). One eD2k client for the whole app, made the first time
//! an eD2k download starts (no server login, no listening port for people who never use eD2k),
//! as Options → eD2k says. Each eD2k download is a [`Run`]: the list, the progress window and
//! File Properties read it as they read the engine's downloads.
//!
//! An eD2k link of a file goes where any address goes (Download File Info, the queues); a
//! server's or a server list's adds to Options → eD2k's servers (`App::ed2k_command`).

use serde::{Deserialize, Serialize};

mod host;
mod run;
#[cfg(test)]
mod tests;

pub use host::{Fetched, Host, fetch_server_met};
pub use run::Run;

/// An eD2k download's link, kept with its row (`Item::ed2k`). The row's address (`Item::url`) is
/// the link without its sources (`FileLink::to_url`); this is the whole link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ed2kSpec {
    pub link: String,
}

impl Ed2kSpec {
    /// The spec of a row added with `url`, when it is an eD2k file's address: the whole link
    /// handed over with it (`context.url`: the browser's, the command line's, Add URL's) when it
    /// is the same file's, else the address's own.
    pub fn for_row(url: &url::Url, context: &mdm_ipc::Command) -> Option<Ed2kSpec> {
        if url.scheme() != "ed2k" {
            return None;
        }
        let own = mdm_ed2k::FileLink::parse(url.as_str()).ok()?;
        let whole = context
            .url
            .as_deref()
            .and_then(|t| mdm_ed2k::FileLink::parse(t).ok())
            .filter(|l| l.hash == own.hash && l.size == own.size);
        Some(Ed2kSpec {
            link: whole.unwrap_or(own).to_link(),
        })
    }

    pub fn file_link(&self) -> Option<mdm_ed2k::FileLink> {
        mdm_ed2k::FileLink::parse(&self.link).ok()
    }
}

/// The list's Status column for an eD2k download that isn't receiving yet: looking for sources,
/// with no server to ask, or waiting in a source's queue. None once data comes (its percentage
/// shows).
pub fn status(v: &mdm_ed2k::View) -> Option<String> {
    use mdm_ed2k::Phase;
    match v.phase {
        // i18n: an eD2k download's status: no eD2k server is set (Options → eD2k) and its link names no source, so nothing can be found
        Phase::Searching if v.no_servers => Some(crate::i18n::t("No eD2k server").into()),
        // i18n: an eD2k download's status: looking for clients that have the file (asking the server, trying the clients it named)
        Phase::Searching | Phase::Starting => Some(crate::i18n::t("Searching...").into()),
        Phase::Queued => Some(match v.queue_rank {
            Some(rank) => crate::i18n::fmt(
                // i18n: an eD2k download's status: waiting in another client's upload queue; {rank} = its place there (1 is next)
                crate::i18n::t("Queued #{rank}"),
                &[("rank", &crate::i18n::integer(u64::from(rank)))],
            ),
            // i18n: an eD2k download's status: waiting in the upload queues of the clients that have the file
            None => crate::i18n::t("Queued").into(),
        }),
        _ => None,
    }
}

/// The running eD2k download of `item`, as it is now.
fn live_view(item: &crate::model::Item) -> Option<mdm_ed2k::View> {
    match &item.live {
        Some(crate::model::Live {
            dl: crate::model::Job::Ed2k(run),
            ..
        }) => Some(run.view()),
        _ => None,
    }
}

/// What `item`, a running eD2k download, waits for before data comes ([`status`]).
pub fn item_status(item: &crate::model::Item) -> Option<String> {
    status(&live_view(item)?)
}

/// The Server row of eD2k download `item` (File Properties, the progress window), as its running
/// download sees it.
pub fn item_server_line(item: &crate::model::Item) -> String {
    server_line(live_view(item).as_ref())
}

/// File Properties' Server row for an eD2k download: while it runs, the eD2k server DDM is
/// logged in to (a "low ID" said) and its sources; else the network's name.
pub fn server_line(view: Option<&mdm_ed2k::View>) -> String {
    let Some(v) = view.filter(|v| !v.phase.ended()) else {
        // i18n: File Properties → Server, for an eD2k download that isn't running: it comes from the eD2k network's clients, not from one server
        return crate::i18n::t("eD2k network").into();
    };
    let server = match &v.server {
        Some(s) if s.connected => {
            let name = if s.name.is_empty() {
                s.addr.to_string()
            } else {
                format!("{} ({})", s.name, s.addr)
            };
            if s.low_id {
                crate::i18n::fmt(
                    // i18n: File Properties → Server: the eD2k server DDM is logged in to, with a "low ID" (other clients can't connect to DDM); {server} = its name and address
                    crate::i18n::t("{server}, low ID"),
                    &[("server", &crate::i18n::ltr(&name))],
                )
            } else {
                crate::i18n::ltr(&name)
            }
        }
        // i18n: File Properties → Server: DDM is logging in to an eD2k server
        Some(_) => crate::i18n::t("Connecting to an eD2k server...").into(),
        // i18n: File Properties → Server: no eD2k server is set (Options → eD2k) or reached
        None => crate::i18n::t("No eD2k server").into(),
    };
    crate::i18n::fmt(
        // i18n: File Properties → Server, for an eD2k download: {server} = the eD2k server (or that there is none); {sources} = the clients known to have the file; {peers} = how many DDM is connected to now
        crate::i18n::t("{server}; {sources} sources, {peers} connected"),
        &[
            ("server", &server),
            ("sources", &crate::i18n::integer(v.sources as u64)),
            ("peers", &crate::i18n::integer(v.peers.len() as u64)),
        ],
    )
}
