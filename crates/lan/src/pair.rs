//! Pairing two DDMs, approved on both (`protocol` has the cryptography): Pair… is opened on one
//! computer, which lists the others (discovery's `pair` announcements, and the DDMs heard by their
//! name: `discovery::nearby`); one is picked, both show the same six-digit code, and Pair is
//! clicked on both. One side starts it (`start`, the initiator), the other answers (`answer`, the
//! responder, on its listener). When the responder's Pair window isn't open, its person is asked
//! by a prompt with the code ([`State::request`]): Pair, Codes differ, or Not now.
//!
//! A try that failed once a code was shown on this screen (Codes differ, cancelled, run out)
//! counts; after `TRIES` of them within `TRIES_WITHIN` the Pair window locks for `LOCKED_FOR`, and
//! says so. What another device sends before any code was shown never counts (anyone on the
//! network could, to lock the person out), nor a prompt left unanswered or declined: a reveal
//! that doesn't hold together, or a declined request, holds back that device's network only
//! (`limit`), and leaves nothing on the screen.

pub(crate) mod answer;
pub mod limit;
pub mod protocol;
pub(crate) mod start;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use protocol::{Agreed, Ephemeral};

/// How long a code may wait for the two Pair clicks.
pub const CODE_TIME: Duration = Duration::from_secs(300);

/// How long the exchange before the code may take (a session that gets no further is let go).
const JOIN_TIME: Duration = Duration::from_secs(30);

/// Failed tries before the Pair window locks, within this long, and for how long it does.
pub const TRIES: usize = 3;
pub const TRIES_WITHIN: Duration = Duration::from_secs(1800);
pub const LOCKED_FOR: Duration = Duration::from_secs(600);

/// The most DDMs the Pair window lists (a flood of announcements pushes the oldest out).
const FOUND_MOST: usize = 8;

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
    /// The person said the two codes differ.
    Mismatch,
}

/// What the Pair window shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum View {
    Closed,
    /// Looking: the DDMs found with their Pair window open.
    Looking(Vec<Found>),
    /// Connecting to the one picked.
    Joining(String),
    /// The code both screens show; whether Pair was clicked here and there; `prompted`: the
    /// other DDM's window was closed, so its person is asked by a prompt there.
    Code {
        name: String,
        code: String,
        here: bool,
        there: bool,
        prompted: bool,
    },
    Paired(String),
    Failed(Failure),
    /// Too many failed tries: no pairing for this long.
    Locked(Duration),
}

/// One pairing's other side and what both agreed.
pub(crate) struct Session {
    pub(crate) peer: Found,
    /// The responder's own key pair (the initiator's lives in its task).
    pub(crate) eph: Option<Ephemeral>,
    /// The initiator's commitment (the responder's side).
    pub(crate) commit: Vec<u8>,
    /// The name this side gave in the exchange (the responder's side).
    pub(crate) own_name: String,
    pub(crate) initiator: bool,
    pub(crate) agreed: Option<Agreed>,
    pub(crate) peer_ca: Vec<u8>,
    pub(crate) here: bool,
    pub(crate) there: bool,
    pub(crate) since: Instant,
    /// The responder's side: its Pair window wasn't open when the other DDM asked, so its person
    /// is asked by a prompt; a failure counts only once they answered it (`engaged`).
    pub(crate) asked: bool,
    pub(crate) engaged: bool,
    /// The initiator's side: the other DDM asks its person by a prompt.
    pub(crate) prompted: bool,
}

/// A pairing another DDM asked for while this one's Pair window was closed: what its prompt
/// shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// The other computer's name.
    pub name: String,
    pub code: String,
    /// Pair was clicked here, and there.
    pub here: bool,
    pub there: bool,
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
    /// When tries failed lately, and until when pairing is locked.
    failed: Vec<Instant>,
    locked_until: Option<Instant>,
}

/// A DDM heard from with its window open drops off the list after this long.
const FOUND_FOR: Duration = Duration::from_secs(5);

/// A DDM id as compared: 32 hex digits, lower case.
pub(crate) fn id_of(id: &str) -> Option<String> {
    let id = id.trim();
    (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then(|| id.to_ascii_lowercase())
}

impl State {
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Pairing is locked now (too many failed tries): for how long still.
    pub(crate) fn locked(&mut self) -> Option<Duration> {
        let until = self.locked_until?;
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.locked_until = None;
            return None;
        }
        Some(left)
    }

    /// The Pair window opened (a request its prompt shows stays: both show the same pairing).
    pub(crate) fn open(&mut self) {
        let asked = self.session.take().filter(|s| s.asked && !s.stale());
        *self = State {
            open: true,
            session: asked,
            recent: self.recent.take(),
            failed: std::mem::take(&mut self.failed),
            locked_until: self.locked_until,
            ..State::default()
        };
    }

    /// Closed: the session's other side and the pair's key, to be told, if one was under way.
    /// One closed with its code shown counts as a failed try. A request its prompt shows, not
    /// answered yet, stays (the prompt is a window of its own).
    pub(crate) fn close(&mut self) -> Option<(SocketAddr, Option<[u8; 32]>)> {
        if self.session.as_ref().is_some_and(|s| s.asked && !s.engaged) {
            *self = State {
                session: self.session.take(),
                recent: self.recent.take(),
                failed: std::mem::take(&mut self.failed),
                locked_until: self.locked_until,
                ..State::default()
            };
            return None;
        }
        let s = self.session.take();
        if s.as_ref().is_some_and(|s| s.agreed.is_some()) {
            self.count_failure();
        }
        *self = State {
            recent: self.recent.take(),
            failed: std::mem::take(&mut self.failed),
            locked_until: self.locked_until,
            ..State::default()
        };
        s.filter(|s| s.agreed.is_some() || s.initiator)
            .map(|s| (s.peer.addr, s.agreed.map(|a| a.key)))
    }

    /// Discovery heard `found` with its window open. Each address is listed for itself (one
    /// that claims another's id shows as a second entry, not in its place); the oldest go first.
    pub(crate) fn heard(&mut self, found: Found) {
        if !self.open {
            return;
        }
        self.found.retain(|(f, t)| {
            t.elapsed() < FOUND_FOR && !(f.id == found.id && f.addr == found.addr)
        });
        self.found.push((found, Instant::now()));
        while self.found.len() > FOUND_MOST {
            self.found.remove(0);
        }
    }

    /// Picked `id` at `addr` to pair with: the session starts (None: it isn't listed, one is
    /// under way, or pairing is locked). The person's own pick goes before a session another
    /// device started that has shown no code yet (anyone on the network can start one).
    pub(crate) fn begin(&mut self, id: &str, addr: Option<SocketAddr>) -> Option<Found> {
        if !self.open
            || self.locked().is_some()
            || self
                .session
                .as_ref()
                .is_some_and(|s| !s.stale() && (s.initiator || s.agreed.is_some()))
        {
            return None;
        }
        let id = id_of(id)?;
        let found = self
            .found
            .iter()
            .rev()
            .find(|(f, _)| f.id == id && addr.is_none_or(|a| a == f.addr))?
            .0
            .clone();
        self.ended = None;
        self.session = Some(Session {
            peer: found.clone(),
            eph: None,
            commit: Vec::new(),
            own_name: String::new(),
            initiator: true,
            agreed: None,
            peer_ca: Vec::new(),
            here: false,
            there: false,
            since: Instant::now(),
            asked: false,
            engaged: false,
            prompted: false,
        });
        Some(found)
    }

    /// Pair clicked here: the DDM to keep when the other side had approved already (the
    /// responder's side; the initiator's task tells the other side itself).
    pub(crate) fn approve_here(&mut self) -> Option<crate::peers::Peer> {
        let s = self.session.as_mut()?;
        s.agreed.as_ref()?;
        s.here = true;
        s.engaged = true;
        if s.there && !s.initiator {
            return self.finish();
        }
        None
    }

    /// Codes differ, clicked here: the try fails (and counts); the other side and the pair's
    /// key, to be told.
    pub(crate) fn reject(&mut self) -> Option<(SocketAddr, Option<[u8; 32]>)> {
        let s = self.session.as_mut().filter(|s| s.agreed.is_some())?;
        s.engaged = true;
        let told = (s.peer.addr, s.agreed.as_ref().map(|a| a.key));
        self.fail(Failure::Mismatch);
        Some(told)
    }

    /// What the prompt shows of a pairing another DDM asked for while the Pair window was
    /// closed, once its code is there (one that ran out ends here, uncounted).
    pub(crate) fn request(&mut self) -> Option<Request> {
        if self.session.as_ref().is_some_and(|s| s.asked && s.stale()) {
            self.fail(Failure::TimedOut);
        }
        let s = self.session.as_ref().filter(|s| s.asked)?;
        let a = s.agreed.as_ref()?;
        Some(Request {
            name: s.peer.name.clone(),
            code: a.code.clone(),
            here: s.here,
            there: s.there,
        })
    }

    /// Not now, on the prompt: the request ends, uncounted and with nothing on the screen; the
    /// other side (and the pair's key, once there is one) to be told.
    pub(crate) fn decline(&mut self) -> Option<(SocketAddr, Option<[u8; 32]>)> {
        let s = self.session.as_ref().filter(|s| s.asked)?;
        let told = (s.peer.addr, s.agreed.as_ref().map(|a| a.key));
        self.session = None;
        Some(told)
    }

    /// Both approved: the session ends paired, its DDM to keep.
    pub(crate) fn finish(&mut self) -> Option<crate::peers::Peer> {
        let s = self.session.take()?;
        let agreed = s.agreed?;
        let mut peer = crate::peers::Peer::new(&s.peer.id, &s.peer.name, &agreed.key, &s.peer_ca);
        peer.addr = Some(s.peer.addr);
        self.ended = Some(View::Paired(peer.name.clone()));
        self.recent = Some((s.peer.id.clone(), agreed.key));
        self.failed.clear();
        Some(peer)
    }

    /// The session ends without pairing; once its code was shown (and, on a prompt, answered),
    /// the try counts. One another device started that never got as far as that leaves nothing
    /// on the screen.
    pub(crate) fn fail(&mut self, why: Failure) {
        let s = self.session.take();
        let shown = s
            .as_ref()
            .is_some_and(|s| s.agreed.is_some() && (!s.asked || s.engaged));
        if s.is_some_and(|s| !s.initiator) && !shown {
            return;
        }
        self.ended = Some(View::Failed(why));
        if shown || why == Failure::Mismatch {
            self.count_failure();
        }
    }

    fn count_failure(&mut self) {
        let now = Instant::now();
        self.failed
            .retain(|t| now.duration_since(*t) < TRIES_WITHIN);
        self.failed.push(now);
        if self.failed.len() >= TRIES {
            self.failed.clear();
            self.locked_until = Some(now + LOCKED_FOR);
        }
    }

    pub(crate) fn view(&mut self) -> View {
        if let Some(s) = &self.session
            && s.stale()
        {
            self.fail(Failure::TimedOut);
        }
        if let Some(left) = self.locked() {
            return View::Locked(left);
        }
        if let Some(s) = &self.session {
            return match &s.agreed {
                Some(a) => View::Code {
                    name: s.peer.name.clone(),
                    code: a.code.clone(),
                    here: s.here,
                    there: s.there,
                    prompted: s.prompted,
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
        // A DDM heard both over a cable and over the home network is listed once, at its home
        // network address: pairing there works as it always did, where a firewall may keep the
        // cable out (LAN Boost moves to the cable afterwards when it answers there). Only its
        // cable listing is left out, and only beside one with its name: an announcement from
        // another home network address is still listed beside it, never in its place.
        let shadowed = |f: &Found| {
            crate::on_cable(f.addr)
                && self
                    .found
                    .iter()
                    .any(|(g, _)| g.id == f.id && g.name == f.name && !crate::on_cable(g.addr))
        };
        View::Looking(
            self.found
                .iter()
                .map(|(f, _)| f)
                .filter(|f| !shadowed(f))
                .cloned()
                .collect(),
        )
    }
}

impl Session {
    /// Waited longer than it may: a code for its clicks, an exchange for its code.
    pub(crate) fn stale(&self) -> bool {
        let limit = if self.agreed.is_some() {
            CODE_TIME
        } else {
            JOIN_TIME
        };
        self.since.elapsed() > limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(id: char) -> Found {
        Found {
            id: id.to_string().repeat(32),
            name: format!("PC-{id}"),
            addr: "192.168.1.9:8463".parse().unwrap(),
        }
    }

    /// A session another device started (this side answering), no code yet.
    fn answering(id: char) -> Session {
        Session {
            peer: found(id),
            eph: None,
            commit: vec![0; 32],
            own_name: String::new(),
            initiator: false,
            agreed: None,
            peer_ca: Vec::new(),
            here: false,
            there: false,
            since: Instant::now(),
            asked: false,
            engaged: false,
            prompted: false,
        }
    }

    fn agreed(s: &mut State) {
        s.session.as_mut().unwrap().agreed = Some(Agreed {
            key: [3; 32],
            code: "123456".into(),
        });
    }

    #[test]
    fn listed_only_while_open_then_one_picked() {
        let mut s = State::default();
        s.heard(found('a'));
        assert_eq!(s.view(), View::Closed, "nothing heard while closed");
        s.open();
        s.heard(found('a'));
        s.heard(found('a'));
        s.heard(found('b'));
        assert!(matches!(s.view(), View::Looking(l) if l.len() == 2));
        assert!(s.begin(&"c".repeat(32), None).is_none(), "not listed");
        assert_eq!(s.begin(&"A".repeat(32), None), Some(found('a')), "any case");
        assert_eq!(s.view(), View::Joining("PC-a".into()));
        assert!(s.begin(&"b".repeat(32), None).is_none(), "one at a time");
        // Approving before the codes are there does nothing.
        assert!(s.approve_here().is_none());
        agreed(&mut s);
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
            peer: found('c'),
            eph: None,
            commit: Vec::new(),
            own_name: String::new(),
            initiator: false,
            agreed: Some(Agreed {
                key: [4; 32],
                code: "654321".into(),
            }),
            peer_ca: b"ca".to_vec(),
            here: false,
            there: true,
            since: Instant::now(),
            asked: false,
            engaged: false,
            prompted: false,
        });
        let peer = s.approve_here().unwrap();
        assert_eq!(peer.ca(), b"ca");
        assert_eq!(peer.addr, Some(found('c').addr));
        s.fail(Failure::Refused);
        assert_eq!(s.view(), View::Failed(Failure::Refused));
        assert_eq!(s.close(), None);
        assert_eq!(s.view(), View::Closed);
    }

    /// Codes differ, abandoned codes and broken exchanges count; at the third the window locks,
    /// and says for how long; a try before a code was shown doesn't count.
    #[test]
    fn failed_tries_lock_pairing() {
        let mut s = State::default();
        s.open();
        let try_once = |s: &mut State, how: u8| {
            s.heard(found('a'));
            s.begin(&"a".repeat(32), None).expect("a try");
            agreed(s);
            match how {
                0 => assert!(s.reject().is_some()),
                1 => {
                    s.close();
                    s.open();
                }
                _ => s.fail(Failure::Refused),
            }
        };
        // Unreachable before any code: not counted.
        s.heard(found('a'));
        s.begin(&"a".repeat(32), None).unwrap();
        s.fail(Failure::Unreachable);
        try_once(&mut s, 0);
        assert_eq!(s.view(), View::Failed(Failure::Mismatch));
        try_once(&mut s, 1);
        assert!(matches!(s.view(), View::Looking(_)));
        try_once(&mut s, 2);
        let View::Locked(left) = s.view() else {
            panic!("{:?}", s.view());
        };
        assert!(left > LOCKED_FOR - Duration::from_secs(5));
        s.heard(found('a'));
        assert!(s.begin(&"a".repeat(32), None).is_none(), "locked");
        // Closing and opening the window again keeps it locked.
        s.close();
        s.open();
        assert!(matches!(s.view(), View::Locked(_)));
    }

    /// A session another device started, ended before any code was shown (its reveal didn't
    /// hold together, it cancelled, it ran out): never counted, nothing on the screen, as often
    /// as it happens.
    #[test]
    fn what_another_device_breaks_before_a_code_never_locks() {
        let mut s = State::default();
        s.open();
        for why in [
            Failure::Refused,
            Failure::Refused,
            Failure::TimedOut,
            Failure::Refused,
        ] {
            s.session = Some(answering('c'));
            s.fail(why);
            assert!(matches!(s.view(), View::Looking(_)), "{:?}", s.view());
        }
        s.heard(found('a'));
        assert!(s.begin(&"a".repeat(32), None).is_some(), "not locked");
    }

    /// Finding: a hello alone (no code ever shown) held the person's own pick back. Their pick goes
    /// first; a session whose code is shown doesn't give way.
    #[test]
    fn the_persons_own_pick_goes_before_a_hello_without_a_code() {
        let mut s = State::default();
        s.open();
        s.heard(found('a'));
        s.session = Some(answering('c'));
        assert_eq!(s.begin(&"a".repeat(32), None), Some(found('a')));
        assert!(s.session.as_ref().is_some_and(|x| x.initiator));
        let mut t = State::default();
        t.open();
        t.heard(found('a'));
        t.session = Some(answering('c'));
        agreed(&mut t);
        assert_eq!(t.begin(&"a".repeat(32), None), None, "a code is shown");
    }

    /// A pairing another DDM asked for while the window was closed: its prompt shows the code.
    /// Not now, or no answer until it runs out, ends it uncounted with nothing on the screen,
    /// however often; Pair pairs; Codes differ on the prompt counts. Opening and closing the
    /// Pair window meanwhile keeps it.
    #[test]
    fn a_request_is_prompted_and_only_an_answer_counts() {
        fn asked(s: &mut State) {
            let mut a = answering('c');
            a.asked = true;
            s.session = Some(a);
            agreed(s);
        }
        let mut s = State::default();
        assert!(s.request().is_none());
        for _ in 0..=TRIES {
            asked(&mut s);
            let r = s.request().unwrap();
            assert_eq!((r.name.as_str(), r.code.as_str()), ("PC-c", "123456"));
            assert!(!r.here && !r.there);
            assert!(s.decline().is_some());
            assert!(s.request().is_none());
            assert_eq!(s.view(), View::Closed, "nothing on the screen");
        }
        for _ in 0..=TRIES {
            asked(&mut s);
            s.session.as_mut().unwrap().since = Instant::now() - CODE_TIME - Duration::from_secs(1);
            assert!(s.request().is_none(), "ran out");
            assert_eq!(s.view(), View::Closed);
        }
        assert!(s.locked().is_none(), "never counted");
        asked(&mut s);
        s.open();
        assert!(matches!(s.view(), View::Code { .. }));
        assert!(
            s.close().is_none(),
            "nothing to tell: the prompt still asks"
        );
        assert!(s.request().is_some());
        // Pair here; the other side's click (its confirm) ends it paired.
        assert!(s.approve_here().is_none());
        assert!(s.request().unwrap().here);
        s.session.as_mut().unwrap().there = true;
        assert!(s.finish().is_some());
        assert_eq!(s.view(), View::Paired("PC-c".into()));
        // Codes differ, answered on the prompt: counted.
        for _ in 0..TRIES {
            asked(&mut s);
            assert!(s.reject().is_some());
        }
        assert!(s.locked().is_some());
    }

    /// A DDM heard over a cable and over the home network is listed once, at its home network
    /// address; one heard only over a cable is listed there; a cable announcement with another
    /// name is listed beside it.
    #[test]
    fn a_ddm_on_a_cable_and_the_home_network_is_listed_once() {
        let mut s = State::default();
        s.open();
        let cable = Found {
            addr: "169.254.88.16:8463".parse().unwrap(),
            ..found('a')
        };
        s.heard(cable.clone());
        let View::Looking(l) = s.view() else { panic!() };
        assert_eq!(l, vec![cable.clone()], "a cable alone is listed");
        s.heard(found('a'));
        let View::Looking(l) = s.view() else { panic!() };
        assert_eq!(l, vec![found('a')]);
        let other = Found {
            name: "Not PC-a".into(),
            addr: "169.254.1.2:8463".parse().unwrap(),
            ..cable.clone()
        };
        s.heard(other.clone());
        let View::Looking(l) = s.view() else { panic!() };
        assert_eq!(l, vec![found('a'), other]);
        // Still picked by its cable address when asked so.
        assert_eq!(s.begin(&cable.id, Some(cable.addr)), Some(cable));
    }

    /// A flood of announcements can't push the list past its size; one that claims another's id
    /// from another address is listed beside it, never in its place.
    #[test]
    fn the_list_is_bounded_and_ids_are_not_taken_over() {
        let mut s = State::default();
        s.open();
        for k in 0..100u16 {
            s.heard(Found {
                id: format!("{:032x}", k),
                name: "X".into(),
                addr: format!("192.168.1.{}:8463", k % 250).parse().unwrap(),
            });
        }
        assert!(matches!(s.view(), View::Looking(l) if l.len() == FOUND_MOST));
        let mut t = State::default();
        t.open();
        t.heard(found('a'));
        let spoof = Found {
            addr: "192.168.1.66:8463".parse().unwrap(),
            ..found('a')
        };
        t.heard(spoof.clone());
        let View::Looking(l) = t.view() else { panic!() };
        assert_eq!(l, vec![found('a'), spoof.clone()]);
        // Picked by its address.
        assert_eq!(
            t.begin(&found('a').id, Some(found('a').addr)),
            Some(found('a'))
        );
    }
}
