//! A service's records (DNS-SD, RFC 6763) and what this responder says: the answers to a query
//! for them, an announcement, a goodbye. Pure, tested without a network.
//!
//! - `_ddm._tcp.local. PTR <instance>._ddm._tcp.local.` (shared: every DDM answers it)
//! - `<instance>._ddm._tcp.local. SRV 0 0 <port> <host>.local.` and `TXT` (unique to this DDM)
//! - `<host>.local. A / AAAA`: only the addresses on the network the question came from (a
//!   phone on the Wi-Fi is never given a cable's or a virtual machine's address).

use std::net::IpAddr;

use crate::message::{
    Data, Message, Name, Question, Record, TYPE_A, TYPE_AAAA, TYPE_ANY, TYPE_PTR, TYPE_SRV,
    TYPE_TXT,
};

/// How long the records stay in other computers' caches (RFC 6762 §10): the host's addresses
/// and its SRV two minutes, the rest 75.
pub const HOST_TTL: u32 = 120;
pub const OTHER_TTL: u32 = 4500;

/// The longest an answer to a legacy (one-shot) query may be cached (RFC 6762 §6.7).
const LEGACY_TTL: u32 = 10;

/// What DNS-SD lists every service type under.
pub fn services_name() -> Name {
    Name::parse("_services._dns-sd._udp.local.")
}

/// A service this computer offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    /// Its type, as `_ddm._tcp.local.`.
    pub ty: String,
    /// Its instance's name ("LIVING-ROOM-PC"): a label of its own, unique on the network
    /// (`crate::run` renames it when another computer has it).
    pub instance: String,
    /// The host name's first label (`ddm-0123abcd` for `ddm-0123abcd.local.`).
    pub host: String,
    pub port: u16,
    /// Its TXT record's pairs.
    pub txt: Vec<(String, String)>,
    /// The addresses it is reached at (each network is told its own).
    pub addrs: Vec<IpAddr>,
}

impl Service {
    pub fn ty_name(&self) -> Name {
        Name::parse(&self.ty)
    }

    pub fn instance_name(&self) -> Name {
        Name::under(&crate::message::label(&self.instance), &self.ty_name())
    }

    pub fn host_name(&self) -> Name {
        Name(vec![crate::message::label(&self.host), "local".into()])
    }

    fn ptr(&self, ttl: u32) -> Record {
        Record {
            name: self.ty_name(),
            data: Data::Ptr(self.instance_name()),
            flush: false,
            ttl,
        }
    }

    fn srv(&self, ttl: u32) -> Record {
        Record {
            name: self.instance_name(),
            data: Data::Srv {
                priority: 0,
                weight: 0,
                port: self.port,
                target: self.host_name(),
            },
            flush: true,
            ttl,
        }
    }

    fn txt(&self, ttl: u32) -> Record {
        Record {
            name: self.instance_name(),
            data: Data::Txt(
                self.txt
                    .iter()
                    .map(|(k, v)| format!("{k}={v}").into_bytes())
                    .collect(),
            ),
            flush: true,
            ttl,
        }
    }

    /// The host's address records for `addrs` (of one family when `only` says so).
    fn addresses(&self, addrs: &[IpAddr], only: Option<u16>, ttl: u32) -> Vec<Record> {
        addrs
            .iter()
            .filter_map(|ip| {
                let data = match ip {
                    IpAddr::V4(v) => Data::A(*v),
                    IpAddr::V6(v) => Data::Aaaa(*v),
                };
                only.is_none_or(|t| t == data.rtype()).then(|| Record {
                    name: self.host_name(),
                    data,
                    flush: true,
                    ttl,
                })
            })
            .collect()
    }

    /// Everything this service says on a network whose addresses are `addrs`: an announcement
    /// (`goodbye`: the same, its TTLs 0).
    pub fn announcement(&self, addrs: &[IpAddr], goodbye: bool) -> Message {
        let ttl = |t: u32| if goodbye { 0 } else { t };
        let mut answers = vec![
            self.ptr(ttl(OTHER_TTL)),
            self.srv(ttl(HOST_TTL)),
            self.txt(ttl(OTHER_TTL)),
        ];
        answers.extend(self.addresses(addrs, None, ttl(HOST_TTL)));
        Message {
            response: true,
            answers,
            ..Message::default()
        }
    }

    /// A goodbye for its instance's SRV and TXT only (it took another name: the PTR is
    /// shared with the host that keeps this one).
    pub fn names_gone(&self) -> Message {
        Message {
            response: true,
            answers: vec![self.srv(0), self.txt(0)],
            ..Message::default()
        }
    }

    /// A goodbye for these addresses only (the service stays; they left).
    pub fn addresses_gone(&self, gone: &[IpAddr]) -> Message {
        Message {
            response: true,
            answers: self.addresses(gone, None, 0),
            ..Message::default()
        }
    }

    /// The answer to `query`, giving `addrs` (the network's own) as the host's addresses; None
    /// when nothing asked is this service's. `legacy`: a one-shot querier (not from port 5353)
    /// gets its id and questions back, and short TTLs.
    pub fn answer(&self, query: &Message, addrs: &[IpAddr], legacy: bool) -> Option<Message> {
        let (ty, instance, host) = (self.ty_name(), self.instance_name(), self.host_name());
        let mut answers: Vec<Record> = Vec::new();
        let mut additional: Vec<Record> = Vec::new();
        let mut questions: Vec<Question> = Vec::new();
        let any = |q: &Question, t: u16| q.qtype == t || q.qtype == TYPE_ANY;
        for q in &query.questions {
            let before = answers.len();
            if q.name == ty && any(q, TYPE_PTR) && !self.known(query, &instance) {
                answers.push(self.ptr(OTHER_TTL));
                additional.push(self.srv(HOST_TTL));
                additional.push(self.txt(OTHER_TTL));
                additional.extend(self.addresses(addrs, None, HOST_TTL));
            }
            if q.name == services_name() && any(q, TYPE_PTR) {
                answers.push(Record {
                    name: services_name(),
                    data: Data::Ptr(ty.clone()),
                    flush: false,
                    ttl: OTHER_TTL,
                });
            }
            if q.name == instance {
                if any(q, TYPE_SRV) {
                    answers.push(self.srv(HOST_TTL));
                    additional.extend(self.addresses(addrs, None, HOST_TTL));
                }
                if any(q, TYPE_TXT) {
                    answers.push(self.txt(OTHER_TTL));
                }
            }
            if q.name == host {
                let only = match q.qtype {
                    TYPE_A | TYPE_AAAA => Some(q.qtype),
                    TYPE_ANY => None,
                    _ => Some(0),
                };
                answers.extend(self.addresses(addrs, only, HOST_TTL));
                // The other family's, besides (RFC 6762 §6.2).
                if let Some(t) = only.filter(|t| *t != 0) {
                    let other = if t == TYPE_A { TYPE_AAAA } else { TYPE_A };
                    additional.extend(self.addresses(addrs, Some(other), HOST_TTL));
                }
            }
            if answers.len() > before {
                questions.push(q.clone());
            }
        }
        if answers.is_empty() {
            return None;
        }
        // An additional record that is an answer already goes once.
        additional.retain(|r| !answers.contains(r));
        let mut kept: Vec<Record> = Vec::new();
        for r in additional {
            if !kept.contains(&r) {
                kept.push(r);
            }
        }
        let mut m = Message {
            response: true,
            answers,
            additional: kept,
            ..Message::default()
        };
        if legacy {
            m.id = query.id;
            m.questions = questions;
            for r in m.answers.iter_mut().chain(m.additional.iter_mut()) {
                r.ttl = r.ttl.min(LEGACY_TTL);
                // A one-shot querier is no cache to flush (RFC 6762 §6.7).
                r.flush = false;
            }
        }
        Some(m)
    }

    /// Whether `query` says it knows this service's PTR already, for at least half its time
    /// (known-answer suppression, RFC 6762 §7.1).
    fn known(&self, query: &Message, instance: &Name) -> bool {
        query.answers.iter().any(|r| {
            r.name == self.ty_name()
                && matches!(&r.data, Data::Ptr(n) if n == instance)
                && r.ttl >= OTHER_TTL / 2
        })
    }

    /// Whether `record` (heard from another computer) says another host has this service's
    /// instance name: a name conflict (RFC 6762 §9).
    pub fn conflicts(&self, record: &Record) -> bool {
        record.ttl > 0
            && record.name == self.instance_name()
            && matches!(&record.data, Data::Srv { target, .. } if *target != self.host_name())
    }
}

/// The query this responder sends before it announces a name (a probe, RFC 6762 §8.1): does any
/// other computer have it?
pub fn probe(name: &Name) -> Message {
    Message::query(vec![Question {
        name: name.clone(),
        qtype: TYPE_ANY,
        unicast: true,
    }])
}

/// The next name to try after `name` was found taken: "PC (2)", "PC (3)"…
pub fn renamed(name: &str) -> String {
    if let Some(open) = name.rfind(" (")
        && let Some(n) = name[open + 2..]
            .strip_suffix(')')
            .and_then(|n| n.parse::<u32>().ok())
    {
        return format!("{} ({})", &name[..open], n + 1);
    }
    format!("{name} (2)")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> Service {
        Service {
            ty: "_ddm._tcp.local.".into(),
            instance: "LIVING-ROOM-PC".into(),
            host: "ddm-0123abcd".into(),
            port: 8463,
            txt: vec![("ca".into(), "ab".into()), ("id".into(), "cd".into())],
            addrs: vec!["192.168.1.20".parse().unwrap(), "fd12::5".parse().unwrap()],
        }
    }

    fn ask(name: &str, qtype: u16) -> Message {
        Message::query(vec![Question {
            name: Name::parse(name),
            qtype,
            unicast: false,
        }])
    }

    /// A browse (PTR) is answered with the instance, and everything needed to reach it.
    #[test]
    fn a_browse_gets_the_whole_service() {
        let s = service();
        let m = s
            .answer(&ask("_ddm._tcp.local", TYPE_PTR), &s.addrs, false)
            .unwrap();
        assert!(m.response && m.questions.is_empty() && m.id == 0);
        assert_eq!(m.answers.len(), 1);
        assert_eq!(m.answers[0].data, Data::Ptr(s.instance_name()));
        assert!(!m.answers[0].flush, "a shared record");
        let types: Vec<u16> = m.additional.iter().map(|r| r.data.rtype()).collect();
        assert_eq!(types, vec![TYPE_SRV, TYPE_TXT, TYPE_A, TYPE_AAAA]);
        assert!(m.additional.iter().all(|r| r.flush), "unique records");
        // Read back as the network would.
        assert_eq!(Message::parse(&m.to_bytes()).unwrap(), m);
    }

    /// Only the network's own addresses: a query from the Wi-Fi isn't given the cable's.
    #[test]
    fn each_network_gets_its_own_addresses() {
        let s = service();
        let wifi = ["192.168.1.20".parse().unwrap()];
        let m = s
            .answer(&ask("ddm-0123abcd.local", TYPE_A), &wifi, false)
            .unwrap();
        assert_eq!(m.answers.len(), 1);
        assert!(m.additional.is_empty(), "no IPv6 address on that network");
        let m = s
            .answer(&ask("ddm-0123abcd.local", TYPE_AAAA), &s.addrs, false)
            .unwrap();
        assert_eq!(m.answers[0].data.rtype(), TYPE_AAAA);
        assert_eq!(
            m.additional[0].data.rtype(),
            TYPE_A,
            "the other family besides"
        );
    }

    #[test]
    fn what_isnt_ours_is_not_answered() {
        let s = service();
        assert!(
            s.answer(&ask("_http._tcp.local", TYPE_PTR), &s.addrs, false)
                .is_none()
        );
        assert!(
            s.answer(&ask("other.local", TYPE_A), &s.addrs, false)
                .is_none()
        );
        // Its own name, any case, and the instance asked directly.
        let m = s
            .answer(
                &ask("living-room-pc._DDM._tcp.local", TYPE_ANY),
                &s.addrs,
                false,
            )
            .unwrap();
        let types: Vec<u16> = m.answers.iter().map(|r| r.data.rtype()).collect();
        assert_eq!(types, vec![TYPE_SRV, TYPE_TXT]);
        // DNS-SD's list of types.
        let m = s
            .answer(
                &ask("_services._dns-sd._udp.local", TYPE_PTR),
                &s.addrs,
                false,
            )
            .unwrap();
        assert_eq!(m.answers[0].data, Data::Ptr(s.ty_name()));
    }

    /// A querier that knows the PTR already isn't told again; a one-shot querier gets its id,
    /// its question and short TTLs.
    #[test]
    fn known_answers_and_legacy_queries() {
        let s = service();
        let mut q = ask("_ddm._tcp.local", TYPE_PTR);
        q.answers.push(Record {
            name: s.ty_name(),
            data: Data::Ptr(s.instance_name()),
            flush: false,
            ttl: OTHER_TTL,
        });
        assert!(s.answer(&q, &s.addrs, false).is_none());
        q.answers[0].ttl = 100;
        assert!(s.answer(&q, &s.addrs, false).is_some(), "about to run out");
        let mut q = ask("_ddm._tcp.local", TYPE_PTR);
        q.id = 4242;
        let m = s.answer(&q, &s.addrs, true).unwrap();
        assert_eq!(m.id, 4242);
        assert_eq!(m.questions, q.questions);
        assert!(m.records().all(|r| r.ttl <= 10 && !r.flush));
    }

    #[test]
    fn announcements_goodbyes_and_conflicts() {
        let s = service();
        let a = s.announcement(&s.addrs, false);
        assert_eq!(a.answers.len(), 5);
        assert!(a.answers.iter().all(|r| r.ttl > 0));
        let g = s.announcement(&s.addrs, true);
        assert!(g.answers.iter().all(|r| r.ttl == 0));
        let gone = s.addresses_gone(&["192.168.1.20".parse().unwrap()]);
        assert_eq!(gone.answers.len(), 1);
        assert_eq!(gone.answers[0].ttl, 0);
        // Another host with this instance's name.
        let mut other = s.clone();
        other.host = "ddm-ffff".into();
        assert!(s.conflicts(&other.srv(120)));
        assert!(!s.conflicts(&s.srv(120)), "its own");
        assert!(!s.conflicts(&other.srv(0)), "a goodbye");
        assert_eq!(renamed("PC"), "PC (2)");
        assert_eq!(renamed("PC (2)"), "PC (3)");
        assert_eq!(renamed("PC (x)"), "PC (x) (2)");
    }
}
