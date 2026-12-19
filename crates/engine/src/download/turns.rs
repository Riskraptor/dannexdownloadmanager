//! A server that takes only so many connections from one person, shared by DDM's downloads
//! (`crate::hosts`). One it turns away while the others hold them all waits its turn, however
//! long they take, instead of failing after its few tries; the download with the most of them
//! gives one up for it.

use super::*;
use crate::hosts::{Held, HostLimits, Want};

/// The first wait, doubled each time up to [`MOST`]: a server counts a connection that just
/// closed for a moment more.
const LEAST: Duration = Duration::from_secs(1);
const MOST: Duration = Duration::from_secs(30);

/// A server told to be asked no sooner than this is asked then.
const ASKED: Duration = Duration::from_secs(300);

/// A download turned away while others hold the server's connections.
#[derive(Default)]
pub(super) struct Turn {
    want: Option<Want>,
    waits: u32,
}

impl Turn {
    /// `host` refused a connection of `shared`'s download with `e`, and it has no other. Returns
    /// once it may be asked again; false when none of DDM's other downloads holds a connection
    /// there: the refusal then counts as any failure does.
    pub(super) async fn wait(
        &mut self,
        (opts, shared, cancel): (&Options, &Shared, &CancellationToken),
        id: WorkerId,
        host: &str,
        e: &Error,
    ) -> Result<bool, Error> {
        let Some(limits) = opts.host_limits.as_ref().filter(|_| full(e)) else {
            return Ok(false);
        };
        let who = shared.number();
        let others = limits.others(host, who);
        if others == 0 {
            return Ok(false);
        }
        limits.refused(host, others);
        if self.want.is_none() {
            shared.event(format!(
                "Connection {}: {e}; {host} is busy with {others} connection(s) of other \
                 downloads, waiting for one of them",
                id + 1
            ));
            self.want = Some(limits.want(host, who));
        }
        shared.conn(id, |c| c.status = ConnStatus::Retrying(e.clone()));
        let long = pause(self.waits);
        self.waits += 1;
        cancellable(cancel, async {
            match e.asked_to_wait() {
                Some(after) => tokio::time::sleep(after.min(ASKED)).await,
                None => {
                    let _ = tokio::time::timeout(long, limits.one_ended(host, who)).await;
                }
            }
            Ok(())
        })
        .await?;
        Ok(true)
    }
}

/// The wait after `waits` others in a row.
pub(super) fn pause(waits: u32) -> Duration {
    (LEAST * 2u32.pow(waits.min(5))).min(MOST)
}

/// A refusal that can mean the server has enough connections: it is busy, it doesn't let one
/// more in, or (FTP) it has too many sessions. Not a refusal of the address itself.
pub(super) fn full(e: &Error) -> bool {
    e.refused() && !e.link_dead()
}

impl Shared {
    /// This download's own number while it runs, as [`HostLimits`] knows it.
    pub(super) fn number(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }
}

impl Ctx {
    /// `src` answers one of the download's connections: it counts among its host's until the
    /// answer ends, and among its network's there over several networks.
    pub(super) fn hold(&self, src: &Source) -> (Held, Option<Held>) {
        let who = self.shared.number();
        let host = src.host(self);
        let on_net = self.nets.as_ref().zip(self.net.as_ref()).map(|(n, net)| {
            let caps = &n.choice.board().caps;
            caps.hold(&crate::networks::Board::key(&host, &net.link), who)
        });
        (self.host_limits().hold(&host, who), on_net)
    }

    /// Another download waits for a connection of the server `src` is on, and this one, with the
    /// most there, gives the one it asks about up. Not one over several networks: the server
    /// counts each of its addresses apart.
    pub(super) fn gives_way(&self, src: &Source) -> bool {
        let limits: &HostLimits = self.host_limits();
        self.net.is_none() && limits.give(&src.host(self), self.shared.number())
    }

    /// The connections to its server the download may have, of the `wanted` it wants: no more
    /// than the server is known to allow, less what DDM's other downloads have there and one for
    /// each of them that waits for its first. `above`: that many more than a learned limit (a
    /// limit learned while the server was busy, or one that went up, comes back; a real one
    /// refuses them again), when no other download is there.
    pub(super) fn may_have(&self, wanted: u32, above: u32) -> u32 {
        let (host, who) = (self.host(), self.shared.number());
        let limits = self.host_limits();
        let most = match limits.room(&host, who) {
            // A site that checks for browsers isn't tried again and again for more.
            Some(room) if self.browser.is_some() || limits.others(&host, who) > 0 => room,
            Some(room) => room + above,
            None => wanted,
        };
        let left = most.min(wanted).saturating_sub(limits.wanted(&host, who));
        left.max(1)
    }

    /// The host of the file's address.
    pub(super) fn host(&self) -> String {
        self.target().url.host_str().unwrap_or("").to_owned()
    }
}
