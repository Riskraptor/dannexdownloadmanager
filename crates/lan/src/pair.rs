//! Pairing two DDMs, approved on both (`protocol` has the cryptography): Pair… is opened on both
//! computers, each lists the other (discovery's `pair` announcements), one is picked on either,
//! both show the same six-digit code, and Pair is clicked on both. One side starts it
//! (`start`, the initiator), the other answers (`answer`, the responder, on its listener).

pub(crate) mod answer;
pub mod protocol;
pub(crate) mod start;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use protocol::{Agreed, Ephemeral};

/// How long a code may wait for the two Pair clicks.
pub const CODE_TIME: Duration = Duration::from_secs(300);

/// A DDM whose Pair window is open, as discovery heard it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub addr: SocketAddr,
}

/// Why a pairing didn't end paired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The other side cancelled, or isn't pairing any more.
    Refused,
    /// The other DDM couldn't be reached.
    Unreachable,
    /// The codes weren't approved in time.
    TimedOut,
}

/// What the Pair window shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum View {
    Closed,
    /// Looking: the DDMs found with their Pair window open.
    Looking(Vec<Found>),
    /// Connecting to the one picked.
    Joining(String),
    /// The code both screens show; whether Pair was clicked here and there.
    Code {
        name: String,
        code: String,
        here: bool,
        there: bool,
    },
    Paired(String),
    Failed(Failure),
}

/// One pairing's other side and what both agreed.
pub(crate) struct Session {
    pub(crate) peer: Found,
    /// The responder's own key pair (the initiator's lives in its task).
    pub(crate) eph: Option<Ephemeral>,
    /// The initiator's commitment (the responder's side).
    pub(crate) commit: Vec<u8>,
    pub(crate) initiator: bool,
    pub(crate) agreed: Option<Agreed>,
    pub(crate) peer_ca: Vec<u8>,
    pub(crate) here: bool,
    pub(crate) there: bool,
    pub(crate) since: Instant,
}

/// The pairing's state.
#[derive(Default)]
pub struct State {
    open: bool,
    found: Vec<(Found, Instant)>,
    pub(crate) session: Option<Session>,
    ended: Option<View>,
    /// The last pairing that ended paired here: its DDM's id and the pair's key (the other side
    /// may ask once more whether it did).
    pub(crate) recent: Option<(String, [u8; 32])>,
}

/// A DDM heard from with its window open drops off the list after this long.
const FOUND_FOR: Duration = Duration::from_secs(5);

impl State {
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn open(&mut self) {
        *self = State {
            open: true,
            ..State::default()
        };
    }

    /// Closed: the session's other side, to be told, if one was under way.
    pub(crate) fn close(&mut self) -> Option<(SocketAddr, bool)> {
        let s = self.session.take();
        let recent = self.recent.take();
        *self = State {
            recent,
            ..State::default()
        };
        s.filter(|s| s.agreed.is_some() || s.initiator)
            .map(|s| (s.peer.addr, s.initiator))
    }

    /// Discovery heard `found` with its window open.
    pub(crate) fn heard(&mut self, found: Found) {
        if !self.open {
            return;
        }
        self.found.retain(|(f, _)| f.id != found.id);
        self.found.push((found, Instant::now()));
    }

    /// Picked `id` to pair with: the session starts (None: it isn't listed, or one is under way).
    pub(crate) fn begin(&mut self, id: &str) -> Option<Found> {
        if !self.open || self.session.as_ref().is_some_and(|s| !s.stale()) {
            return None;
        }
        let found = self.found.iter().find(|(f, _)| f.id == id)?.0.clone();
        self.ended = None;
        self.session = Some(Session {
            peer: found.clone(),
            eph: None,
            commit: Vec::new(),
            initiator: true,
            agreed: None,
            peer_ca: Vec::new(),
            here: false,
            there: false,
            since: Instant::now(),
        });
        Some(found)
    }

    /// Pair clicked here: the DDM to keep when the other side had approved already (the
    /// responder's side; the initiator's task tells the other side itself).
    pub(crate) fn approve_here(&mut self) -> Option<crate::peers::Peer> {
        let s = self.session.as_mut()?;
        s.agreed.as_ref()?;
        s.here = true;
        if s.there && !s.initiator {
            return self.finish();
        }
        None
    }

    /// Both approved: the session ends paired, its DDM to keep.
    pub(crate) fn finish(&mut self) -> Option<crate::peers::Peer> {
        let s = self.session.take()?;
        let agreed = s.agreed?;
        let mut peer = crate::peers::Peer::new(&s.peer.id, &s.peer.name, &agreed.key, &s.peer_ca);
        peer.addr = Some(s.peer.addr);
        self.ended = Some(View::Paired(peer.name.clone()));
        self.recent = Some((s.peer.id.clone(), agreed.key));
        Some(peer)
    }

    /// The session ends without pairing.
    pub(crate) fn fail(&mut self, why: Failure) {
        self.session = None;
        self.ended = Some(View::Failed(why));
    }

    pub(crate) fn view(&mut self) -> View {
        if let Some(s) = &self.session
            && s.stale()
        {
            self.fail(Failure::TimedOut);
        }
        if let Some(s) = &self.session {
            return match &s.agreed {
                Some(a) => View::Code {
                    name: s.peer.name.clone(),
                    code: a.code.clone(),
                    here: s.here,
                    there: s.there,
                },
                None => View::Joining(s.peer.name.clone()),
            };
        }
        if let Some(v) = &self.ended {
            return v.clone();
        }
        if !self.open {
            return View::Closed;
        }
        self.found.retain(|(_, t)| t.elapsed() < FOUND_FOR);
        View::Looking(self.found.iter().map(|(f, _)| f.clone()).collect())
    }
}

impl Session {
    /// Waited longer than a code may.
    pub(crate) fn stale(&self) -> bool {
        self.since.elapsed() > CODE_TIME
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(id: &str) -> Found {
        Found {
            id: id.into(),
            name: format!("PC-{id}"),
            addr: "192.168.1.9:8463".parse().unwrap(),
        }
    }

    #[test]
    fn listed_only_while_open_then_one_picked() {
        let mut s = State::default();
        s.heard(found("a"));
        assert_eq!(s.view(), View::Closed, "nothing heard while closed");
        s.open();
        s.heard(found("a"));
        s.heard(found("a"));
        s.heard(found("b"));
        assert!(matches!(s.view(), View::Looking(l) if l.len() == 2));
        assert!(s.begin("zz").is_none(), "not listed");
        assert_eq!(s.begin("a"), Some(found("a")));
        assert_eq!(s.view(), View::Joining("PC-a".into()));
        assert!(s.begin("b").is_none(), "one at a time");
        // Approving before the codes are there does nothing.
        assert!(s.approve_here().is_none());
        s.session.as_mut().unwrap().agreed = Some(Agreed {
            key: [3; 32],
            code: "123456".into(),
        });
        assert!(matches!(s.view(), View::Code { here: false, .. }));
        // The initiator's own click: its task ends the session.
        assert!(s.approve_here().is_none());
        assert!(matches!(s.view(), View::Code { here: true, .. }));
        let peer = s.finish().unwrap();
        assert_eq!(peer.key(), vec![3; 32]);
        assert_eq!(s.view(), View::Paired("PC-a".into()));
    }

    #[test]
    fn the_responder_pairs_when_both_clicked() {
        let mut s = State::default();
        s.open();
        s.session = Some(Session {
            peer: found("c"),
            eph: None,
            commit: Vec::new(),
            initiator: false,
            agreed: Some(Agreed {
                key: [4; 32],
                code: "654321".into(),
            }),
            peer_ca: b"ca".to_vec(),
            here: false,
            there: true,
            since: Instant::now(),
        });
        let peer = s.approve_here().unwrap();
        assert_eq!(peer.ca(), b"ca");
        assert_eq!(peer.addr, Some(found("c").addr));
        s.fail(Failure::Refused);
        assert_eq!(s.view(), View::Failed(Failure::Refused));
        assert_eq!(s.close(), None);
        assert_eq!(s.view(), View::Closed);
    }
}
