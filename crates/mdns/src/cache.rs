//! What a browser heard (RFC 6762 §10): each record kept for its TTL, a goodbye (TTL 0) taking
//! it away, and the services put together from them (`found`): PTR → instance, its SRV (port
//! and host), its TXT, the host's addresses. Bounded: a flood of answers can't fill memory.

use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use crate::message::{Data, Message, Name, Question, TYPE_A, TYPE_AAAA, TYPE_SRV, TYPE_TXT};

/// The most instances, and host addresses, kept.
const INSTANCES_MOST: usize = 256;
const ADDRESSES_MOST: usize = 1024;

/// A cache-flush record replaces what the same sender said of that name more than this long
/// ago (RFC 6762 §10.2: answers in one burst add up).
const FLUSH_AFTER: Duration = Duration::from_secs(1);

/// A service found on the network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Its instance's name ("LIVING-ROOM-PC").
    pub instance: String,
    /// Its host's name, as `ddm-0123abcd.local.`.
    pub host: String,
    pub port: u16,
    /// Its TXT record's pairs (keys in lower case).
    pub txt: Vec<(String, String)>,
    /// The host's addresses heard, the ones from the computer that answered first.
    pub addrs: Vec<IpAddr>,
    /// Who answered last (its address on this network).
    pub from: Option<IpAddr>,
}

impl Found {
    /// A TXT value.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.txt
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }
}

fn key(n: &Name) -> String {
    n.to_string().to_ascii_lowercase()
}

struct Entry<T> {
    value: T,
    until: Instant,
    from: IpAddr,
    at: Instant,
}

#[derive(Default)]
pub struct Cache {
    /// (type, instance) → its PTR.
    ptrs: HashMap<(String, String), Entry<Name>>,
    srv: HashMap<String, Entry<(Name, u16)>>,
    txt: HashMap<String, Entry<Vec<(String, String)>>>,
    /// (host, address).
    addrs: HashMap<(String, IpAddr), Entry<()>>,
}

impl Cache {
    /// Takes what `m` (a response from `from`) says, at `now`.
    pub fn take(&mut self, m: &Message, from: IpAddr, now: Instant) {
        self.expire(now);
        for r in m.records() {
            let until = now + Duration::from_secs(u64::from(r.ttl));
            let name = key(&r.name);
            fn entry<T>(value: T, until: Instant, from: IpAddr, at: Instant) -> Entry<T> {
                Entry {
                    value,
                    until,
                    from,
                    at,
                }
            }
            match &r.data {
                Data::Ptr(instance) => {
                    let k = (name, key(instance));
                    if r.ttl == 0 {
                        self.ptrs.remove(&k);
                    } else if self.ptrs.contains_key(&k) || self.ptrs.len() < INSTANCES_MOST {
                        self.ptrs
                            .insert(k, entry(instance.clone(), until, from, now));
                    }
                }
                Data::Srv { port, target, .. } => {
                    if r.ttl == 0 {
                        self.srv.remove(&name);
                    } else if self.srv.contains_key(&name) || self.srv.len() < INSTANCES_MOST {
                        self.srv
                            .insert(name, entry((target.clone(), *port), until, from, now));
                    }
                }
                Data::Txt(strings) => {
                    if r.ttl == 0 {
                        self.txt.remove(&name);
                    } else if self.txt.contains_key(&name) || self.txt.len() < INSTANCES_MOST {
                        let pairs = crate::message::txt_pairs(strings);
                        self.txt.insert(name, entry(pairs, until, from, now));
                    }
                }
                Data::A(_) | Data::Aaaa(_) => {
                    let ip = match r.data {
                        Data::A(v) => IpAddr::V4(v),
                        Data::Aaaa(v) => IpAddr::V6(v),
                        _ => continue,
                    };
                    if r.ttl == 0 {
                        self.addrs.remove(&(name, ip));
                        continue;
                    }
                    // A cache flush: what this sender said of this name's family before this
                    // burst is replaced (the host's address changed).
                    if r.flush {
                        let v4 = ip.is_ipv4();
                        self.addrs.retain(|(h, a), e| {
                            !(*h == name
                                && a.is_ipv4() == v4
                                && e.from == from
                                && now.duration_since(e.at) > FLUSH_AFTER)
                        });
                    }
                    let k = (name, ip);
                    if self.addrs.contains_key(&k) || self.addrs.len() < ADDRESSES_MOST {
                        self.addrs.insert(k, entry((), until, from, now));
                    }
                }
                Data::Other(..) => {}
            }
        }
    }

    fn expire(&mut self, now: Instant) {
        self.ptrs.retain(|_, e| e.until > now);
        self.srv.retain(|_, e| e.until > now);
        self.txt.retain(|_, e| e.until > now);
        self.addrs.retain(|_, e| e.until > now);
    }

    /// The services of type `ty` known whole now (an SRV and at least one address).
    pub fn found(&mut self, ty: &Name, now: Instant) -> Vec<Found> {
        self.expire(now);
        let ty = key(ty);
        let mut out = Vec::new();
        for ((t, inst), e) in &self.ptrs {
            if *t != ty {
                continue;
            }
            let Some(srv) = self.srv.get(inst) else {
                continue;
            };
            let (host, port) = &srv.value;
            let host_key = key(host);
            let mut addrs: Vec<(&IpAddr, &Entry<()>)> = self
                .addrs
                .iter()
                .filter(|((h, _), _)| *h == host_key)
                .map(|((_, a), e)| (a, e))
                .collect();
            if addrs.is_empty() {
                continue;
            }
            // Those from the computer that answered come first, the newest first.
            addrs.sort_by_key(|(a, x)| (x.from != srv.from, std::cmp::Reverse(x.at), **a));
            out.push(Found {
                instance: e.value.first().to_owned(),
                host: host.to_string(),
                port: *port,
                txt: self
                    .txt
                    .get(inst)
                    .map(|t| t.value.clone())
                    .unwrap_or_default(),
                addrs: addrs.into_iter().map(|(a, _)| *a).collect(),
                from: Some(srv.from),
            });
        }
        out.sort_by(|a, b| a.instance.cmp(&b.instance));
        out
    }

    /// What to ask about the services of type `ty` not known whole yet: their SRV and TXT, their
    /// hosts' addresses.
    pub fn missing(&mut self, ty: &Name, now: Instant) -> Vec<Question> {
        self.expire(now);
        let ty = key(ty);
        let ask = |name: &Name, qtype| Question {
            name: name.clone(),
            qtype,
            unicast: false,
        };
        let mut out = Vec::new();
        for ((t, inst), e) in &self.ptrs {
            if *t != ty {
                continue;
            }
            match self.srv.get(inst) {
                None => out.push(ask(&e.value, TYPE_SRV)),
                Some(s) => {
                    let host = key(&s.value.0);
                    if !self.addrs.keys().any(|(h, _)| *h == host) {
                        out.push(ask(&s.value.0, TYPE_A));
                        out.push(ask(&s.value.0, TYPE_AAAA));
                    }
                }
            }
            if !self.txt.contains_key(inst) {
                out.push(ask(&e.value, TYPE_TXT));
            }
        }
        out.truncate(32);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::Service;

    fn service(instance: &str, host: &str, addrs: &[&str]) -> Service {
        Service {
            ty: "_ddm._tcp.local.".into(),
            instance: instance.into(),
            host: host.into(),
            port: 8463,
            txt: vec![("id".into(), host.into())],
            addrs: addrs.iter().map(|a| a.parse().unwrap()).collect(),
        }
    }

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn services_are_put_together_and_say_goodbye() {
        let ty = Name::parse("_ddm._tcp.local");
        let mut c = Cache::default();
        let t0 = Instant::now();
        let a = service("WORK-PC", "ddm-a", &["192.168.1.20", "fd12::20"]);
        c.take(&a.announcement(&a.addrs, false), ip("192.168.1.20"), t0);
        let found = c.found(&ty, t0);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].instance, "WORK-PC");
        assert_eq!(found[0].port, 8463);
        assert_eq!(found[0].get("ID"), Some("ddm-a"));
        assert_eq!(found[0].addrs.len(), 2);
        // Another type isn't this one.
        assert!(c.found(&Name::parse("_http._tcp.local"), t0).is_empty());
        // Its address changed: the old one is replaced (a flush, a moment later).
        let mut moved = a.clone();
        moved.addrs = vec![ip("192.168.1.21")];
        let t1 = t0 + Duration::from_secs(5);
        c.take(
            &moved.announcement(&moved.addrs, false),
            ip("192.168.1.20"),
            t1,
        );
        let found = c.found(&ty, t1);
        assert_eq!(found[0].addrs, vec![ip("192.168.1.21"), ip("fd12::20")]);
        // A goodbye: gone at once.
        c.take(&a.announcement(&a.addrs, true), ip("192.168.1.20"), t1);
        assert!(c.found(&ty, t1).is_empty());
    }

    /// Records run out with their TTL; a PTR alone asks for the rest.
    #[test]
    fn records_run_out_and_what_is_missing_is_asked() {
        let ty = Name::parse("_ddm._tcp.local");
        let mut c = Cache::default();
        let t0 = Instant::now();
        let a = service("WORK-PC", "ddm-a", &["192.168.1.20"]);
        let mut only_ptr = a.announcement(&a.addrs, false);
        only_ptr.answers.truncate(1);
        c.take(&only_ptr, ip("192.168.1.20"), t0);
        assert!(c.found(&ty, t0).is_empty());
        let asks: Vec<u16> = c.missing(&ty, t0).iter().map(|q| q.qtype).collect();
        assert_eq!(asks, vec![TYPE_SRV, TYPE_TXT]);
        c.take(&a.announcement(&a.addrs, false), ip("192.168.1.20"), t0);
        assert!(c.missing(&ty, t0).is_empty());
        // The host's addresses (2 minutes) run out first.
        let later = t0 + Duration::from_secs(121);
        assert!(c.found(&ty, later).is_empty());
        let asks: Vec<u16> = c.missing(&ty, later).iter().map(|q| q.qtype).collect();
        assert_eq!(asks, vec![TYPE_SRV]);
    }

    /// Two computers' answers on two networks: each one's addresses kept; a flood is bounded.
    #[test]
    fn answers_from_several_networks_add_up_and_floods_are_bounded() {
        let ty = Name::parse("_ddm._tcp.local");
        let mut c = Cache::default();
        let t0 = Instant::now();
        let a = service("WORK-PC", "ddm-a", &["192.168.1.20", "169.254.7.7"]);
        c.take(
            &a.announcement(&a.addrs[..1], false),
            ip("192.168.1.20"),
            t0,
        );
        let t1 = t0 + Duration::from_secs(3);
        c.take(&a.announcement(&a.addrs[1..], false), ip("169.254.7.7"), t1);
        let found = c.found(&ty, t1);
        assert_eq!(found[0].addrs.len(), 2, "{:?}", found[0].addrs);
        for k in 0..2000u32 {
            let s = service(&format!("X{k}"), &format!("h{k}"), &["10.0.0.1"]);
            c.take(&s.announcement(&s.addrs, false), ip("10.0.0.1"), t1);
        }
        assert!(c.found(&ty, t1).len() <= INSTANCES_MOST);
        assert!(c.addrs.len() <= ADDRESSES_MOST);
    }
}
