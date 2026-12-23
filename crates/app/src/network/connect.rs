//! Why a download doesn't connect: the other half of "Why is it slow?", for one that receives
//! nothing. Told from what was seen while asking (`look`), never guessed: the download's server,
//! the page the system itself asks to learn whether the internet is there, the proxy, the names,
//! the certificate, and this computer's own firewall.
//!
//! Pure: `look` gathers, the tests feed situations, `words` says it.

pub mod certificate;
pub mod look;
pub mod words;

use std::io;

use mdm_engine::tls::shown::Shown;
use mdm_engine::{CertFault, DnsError, Error};
use url::Url;

use super::diagnose::{Fix, SystemPage};

/// How an address took a plain connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Answers,
    /// The computer there answered that nobody listens, or hung up.
    Refused,
    /// Nothing came back.
    Silent,
    /// This computer knows no way there.
    NoWay,
    /// This computer doesn't let DDM go there (its firewall's, an antivirus' answer).
    Forbidden,
}

/// Whether a download that failed on `e` is one to ask "Why doesn't it connect?" of: it never
/// got through to its server, or lost it.
pub fn concerns(e: &Error) -> bool {
    e.network_lost()
        || matches!(
            e,
            Error::Adapter(_)
                | Error::NoCertificates
                | Error::Certificate { .. }
                | Error::Net { .. }
        )
}

/// The address to ask about for a download of `url` that failed on `e`: a link often leads on to
/// another server, and that one's failure is what counts.
pub fn failed_at(url: &Url, e: Option<&Error>) -> Url {
    let host = match e {
        Some(Error::Http(e)) => return e.url().unwrap_or(url).clone(),
        Some(Error::Name(
            DnsError::NoSuchName { host, .. }
            | DnsError::Unreachable { host, .. }
            | DnsError::System { host, .. },
        )) => host,
        Some(Error::Certificate { host, .. }) => host,
        _ => return url.clone(),
    };
    let known = url.host_str() == Some(host.as_str()) || host.is_empty();
    match Url::parse(&format!("https://{host}/")) {
        Ok(other) if !known => other,
        _ => url.clone(),
    }
}

impl Reach {
    pub fn failed(e: &io::Error) -> Reach {
        use io::ErrorKind as K;
        match e.kind() {
            K::PermissionDenied => Reach::Forbidden,
            K::ConnectionRefused | K::ConnectionReset | K::ConnectionAborted => Reach::Refused,
            K::NetworkUnreachable | K::HostUnreachable | K::NetworkDown | K::AddrNotAvailable => {
                Reach::NoWay
            }
            _ => Reach::Silent,
        }
    }
}

/// Whether a server's name was found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Name {
    /// Or it is a number, or the proxy looks it up.
    #[default]
    Found,
    /// The DNS answered that there is no such name.
    Unknown,
    /// The DNS didn't answer.
    NoAnswer,
}

/// What came of the page the system asks to learn whether the internet is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Open,
    /// Another page came in its place: the network wants a sign-in first.
    SignIn,
    NoName,
    Closed(Reach),
}

/// What was seen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// The download's server.
    pub host: String,
    /// The network adapter chosen in Options, when it is down.
    pub adapter: Option<String>,
    /// This computer has a way out: a network that gave it an address.
    pub network: bool,
    /// The VPN everything goes through.
    pub vpn: Option<String>,
    /// The system says the internet is reached.
    pub online: Option<bool>,
    /// The proxy the download goes through, and how it took a connection.
    pub proxy: Option<(String, Reach)>,
    /// It asked for a name and a password it didn't get.
    pub proxy_login: bool,
    pub page: Page,
    /// A place known by its number, asked when neither the page nor the server opens: it tells
    /// an internet that is gone from names that aren't found.
    pub by_number: Option<Reach>,
    pub name: Name,
    /// The server itself; None: not asked (its name wasn't found).
    pub server: Option<Reach>,
    /// What is wrong with its certificate, and the certificate; None: it couldn't be looked at.
    pub fault: Option<CertFault>,
    pub certificate: Option<Shown>,
    /// Another, unrelated site shows a certificate signed by the same.
    pub same_issuer: bool,
    /// How far this computer's clock is ahead (minus: behind), in seconds.
    pub clock: Option<i64>,
    /// The system's firewall has a rule that keeps DDM from going out.
    pub rule: bool,
}

impl Default for Seen {
    /// All well.
    fn default() -> Self {
        Seen {
            host: String::new(),
            adapter: None,
            network: true,
            vpn: None,
            online: None,
            proxy: None,
            proxy_login: false,
            page: Page::Open,
            by_number: None,
            name: Name::Found,
            server: Some(Reach::Answers),
            fault: None,
            certificate: None,
            same_issuer: false,
            clock: None,
            rule: false,
        }
    }
}

/// What keeps it from connecting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cause {
    /// The network adapter chosen in Options is down.
    Adapter(String),
    NoNetwork,
    /// The network wants a sign-in first (a hotel's, a train's).
    SignIn,
    /// A rule of the system's firewall.
    Firewall,
    /// Something on this computer stops DDM alone: a firewall, an antivirus.
    Stopped,
    Proxy(String, Proxied),
    /// The DNS server finds no names, or didn't answer for this one.
    Dns,
    Vpn(String),
    /// A network, and no internet behind it.
    NoInternet,
    /// No server has this name.
    NoSuchName(String),
    /// This computer's clock, ahead by so many seconds (minus: behind).
    Clock(i64),
    /// A program or a network that opens secure connections, whose certificate this computer
    /// doesn't know.
    Opened(String),
    Certificate(String, CertFault),
    /// The internet is there, its server isn't; `refused`: it answered, and turned away.
    Server {
        host: String,
        refused: bool,
    },
    /// It answers now.
    Answers(String),
}

/// What is wrong with a proxy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proxied {
    Silent,
    /// It wants a name and a password.
    Login,
    /// It answers, and nothing behind it does.
    NoWayOut,
}

/// A clock this far off makes good certificates look out of date.
const CLOCK_OFF: i64 = 600;

/// The causes, the main one first, each with what one click can do about it.
pub fn causes(s: &Seen) -> Vec<(Cause, Option<Fix>)> {
    if let Some(label) = &s.adapter {
        let cause = Cause::Adapter(label.clone());
        return vec![(cause, Some(Fix::ConnectionSettings))];
    }
    let through = s.server == Some(Reach::Answers);
    let numbers = s.by_number == Some(Reach::Answers);
    let open = through || numbers || matches!(s.page, Page::Open | Page::SignIn);
    let asked = [
        s.server,
        s.proxy.as_ref().map(|p| p.1),
        s.by_number,
        match s.page {
            Page::Closed(r) => Some(r),
            _ => None,
        },
    ];
    let forbidden = !through && asked.contains(&Some(Reach::Forbidden));
    if forbidden || (!open && s.rule) {
        return vec![match s.rule {
            true => (Cause::Firewall, Some(Fix::System(SystemPage::Firewall))),
            false => (Cause::Stopped, None),
        }];
    }
    if !open && !s.network {
        return vec![(Cause::NoNetwork, Some(Fix::System(SystemPage::Network)))];
    }
    // The network's own page answers for every other: it says what to do first.
    if s.page == Page::SignIn && (!through || s.fault.is_some()) {
        return vec![(Cause::SignIn, Some(Fix::SignIn))];
    }
    if let Some((proxy, reach)) = &s.proxy {
        let wrong = match reach {
            _ if s.proxy_login => Some(Proxied::Login),
            Reach::Answers if open => None,
            Reach::Answers => Some(Proxied::NoWayOut),
            _ => Some(Proxied::Silent),
        };
        if let Some(wrong) = wrong {
            let cause = Cause::Proxy(proxy.clone(), wrong);
            return vec![(cause, Some(Fix::ProxySettings))];
        }
    }
    if !open {
        return vec![match &s.vpn {
            Some(vpn) => (
                Cause::Vpn(vpn.clone()),
                Some(Fix::System(SystemPage::Network)),
            ),
            // The system gets through, DDM doesn't.
            None if s.online == Some(true) => (Cause::Stopped, None),
            None => (Cause::NoInternet, Some(Fix::System(SystemPage::Network))),
        }];
    }
    if s.name == Name::NoAnswer || (s.name == Name::Unknown && s.page == Page::NoName) {
        return vec![(Cause::Dns, Some(Fix::DnsSettings))];
    }
    // The internet is there.
    if s.name == Name::Unknown {
        let cause = Cause::NoSuchName(s.host.clone());
        return vec![(cause, Some(Fix::DnsSettings))];
    }
    if let Some(fault) = &s.fault {
        let off = s.clock.filter(|c| c.abs() > CLOCK_OFF);
        let signed_by = s.certificate.as_ref().map(|c| c.issuer.clone());
        let opened = signed_by.filter(|by| s.same_issuer && !by.is_empty());
        // One its issuer took back is nobody's to allow.
        let allow = s.certificate.is_some() && *fault != CertFault::Revoked;
        return vec![match (fault, off, opened) {
            (CertFault::Expired, Some(off), _) => {
                (Cause::Clock(off), Some(Fix::System(SystemPage::Clock)))
            }
            (CertFault::UnknownIssuer, _, Some(by)) => (Cause::Opened(by), None),
            _ => {
                let cause = Cause::Certificate(s.host.clone(), fault.clone());
                (cause, allow.then_some(Fix::Certificate))
            }
        }];
    }
    if through || s.server.is_none() {
        return vec![(Cause::Answers(s.host.clone()), Some(Fix::TryAgain))];
    }
    let cause = Cause::Server {
        host: s.host.clone(),
        refused: s.server == Some(Reach::Refused),
    };
    let mut out = vec![(cause, None)];
    // Some servers turn away what comes from a VPN.
    if let Some(vpn) = &s.vpn {
        out.push((Cause::Vpn(vpn.clone()), None));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "files.test";

    fn seen() -> Seen {
        Seen {
            host: HOST.into(),
            ..Seen::default()
        }
    }

    /// Nothing gets out at all.
    fn shut(reach: Reach) -> Seen {
        Seen {
            page: Page::Closed(reach),
            server: Some(reach),
            ..seen()
        }
    }

    fn main(s: Seen) -> (Cause, Option<Fix>) {
        causes(&s).remove(0)
    }

    #[test]
    fn what_this_computer_stops_is_told_from_what_the_network_does() {
        let s = shut(Reach::Forbidden);
        assert_eq!(main(s.clone()), (Cause::Stopped, None));
        let s = Seen { rule: true, ..s };
        assert_eq!(
            main(s),
            (Cause::Firewall, Some(Fix::System(SystemPage::Firewall)))
        );
        // Nothing said no, but the system gets through and DDM doesn't.
        let s = Seen {
            online: Some(true),
            ..shut(Reach::Silent)
        };
        assert_eq!(main(s).0, Cause::Stopped);
        let s = shut(Reach::Silent);
        let no_internet = (Cause::NoInternet, Some(Fix::System(SystemPage::Network)));
        assert_eq!(main(s.clone()), no_internet);
        let s = Seen {
            network: false,
            ..s
        };
        assert_eq!(main(s).0, Cause::NoNetwork);
        // A rule that stops nothing now (another kind of network's) isn't the cause.
        let s = Seen {
            rule: true,
            server: Some(Reach::Silent),
            ..seen()
        };
        assert!(matches!(main(s).0, Cause::Server { .. }));
    }

    #[test]
    fn what_stands_between_is_named() {
        let s = Seen {
            page: Page::SignIn,
            ..shut(Reach::Silent)
        };
        assert_eq!(main(s), (Cause::SignIn, Some(Fix::SignIn)));
        // It answers secure connections too, as somebody else.
        let s = Seen {
            page: Page::SignIn,
            fault: Some(CertFault::OtherName),
            ..seen()
        };
        assert_eq!(main(s).0, Cause::SignIn);
        let proxy = |r| Some(("10.0.0.1:3128".to_owned(), r));
        let says = |why| Cause::Proxy("10.0.0.1:3128".into(), why);
        let s = Seen {
            proxy: proxy(Reach::Refused),
            ..shut(Reach::Refused)
        };
        let silent = (says(Proxied::Silent), Some(Fix::ProxySettings));
        assert_eq!(main(s.clone()), silent);
        let behind = Seen {
            proxy: proxy(Reach::Answers),
            online: Some(true),
            ..s.clone()
        };
        assert_eq!(main(behind.clone()).0, says(Proxied::NoWayOut));
        let login = Seen {
            proxy_login: true,
            ..behind
        };
        assert_eq!(main(login).0, says(Proxied::Login));
        let s = Seen {
            proxy: proxy(Reach::Answers),
            page: Page::Open,
            ..s
        };
        assert!(matches!(main(s).0, Cause::Server { refused: true, .. }));
        let vpn = Seen {
            vpn: Some("Tunnel".into()),
            ..shut(Reach::Silent)
        };
        assert_eq!(main(vpn.clone()).0, Cause::Vpn("Tunnel".into()));
        // Through it everything else works: the server, and a word about the VPN.
        let vpn = Seen {
            page: Page::Open,
            ..vpn
        };
        let all = causes(&vpn);
        assert!(matches!(all[0].0, Cause::Server { refused: false, .. }));
        assert_eq!(all[1].0, Cause::Vpn("Tunnel".into()));
    }

    #[test]
    fn names_not_found_are_told_from_an_internet_that_is_gone() {
        let names = Seen {
            page: Page::NoName,
            name: Name::Unknown,
            server: None,
            by_number: Some(Reach::Answers),
            ..seen()
        };
        assert_eq!(main(names.clone()).0, Cause::Dns);
        let gone = Seen {
            by_number: Some(Reach::Silent),
            ..names.clone()
        };
        assert_eq!(main(gone).0, Cause::NoInternet);
        // The page alone is kept out (a list of addresses does that): the server is asked about.
        let listed = Seen {
            name: Name::Found,
            server: Some(Reach::Silent),
            ..names
        };
        assert!(matches!(main(listed).0, Cause::Server { .. }));
    }

    #[test]
    fn the_server_that_failed_is_the_one_asked_about() {
        let url: Url = "https://files.test:8443/a.bin?key=1".parse().unwrap();
        let name = |host: &str| {
            Error::Name(DnsError::System {
                host: host.into(),
                why: String::new(),
            })
        };
        let own = failed_at(&url, Some(&name(HOST)));
        assert_eq!(own, url);
        let led = failed_at(&url, Some(&name("cdn.files.test")));
        assert_eq!(led.as_str(), "https://cdn.files.test/");
        assert_eq!(failed_at(&url, None), url);
        assert!(concerns(&name(HOST)));
        assert!(!concerns(&Error::FileChanged));
        assert!(!concerns(&Error::LinkExpired));
    }

    #[test]
    fn the_servers_own_fault_is_its_own() {
        let unknown = Seen {
            name: Name::Unknown,
            server: None,
            ..seen()
        };
        assert_eq!(main(unknown).0, Cause::NoSuchName(HOST.into()));
        let old = Seen {
            fault: Some(CertFault::Expired),
            clock: Some(20),
            ..seen()
        };
        let certificate = Cause::Certificate(HOST.into(), CertFault::Expired);
        assert_eq!(main(old.clone()).0, certificate);
        let late = Seen {
            clock: Some(-86_400 * 400),
            ..old
        };
        let clock = (
            Cause::Clock(-86_400 * 400),
            Some(Fix::System(SystemPage::Clock)),
        );
        assert_eq!(main(late), clock);
        let signed = Seen {
            fault: Some(CertFault::UnknownIssuer),
            certificate: Some(Shown {
                issuer: "Office Filter CA".into(),
                owner: HOST.into(),
                until: None,
                fingerprint: [1; 32],
            }),
            ..seen()
        };
        let (cause, fix) = main(signed.clone());
        assert!(matches!(cause, Cause::Certificate(..)));
        assert_eq!(fix, Some(Fix::Certificate));
        let revoked = Seen {
            fault: Some(CertFault::Revoked),
            ..signed.clone()
        };
        assert_eq!(main(revoked).1, None);
        let opened = Seen {
            same_issuer: true,
            ..signed
        };
        assert_eq!(main(opened).0, Cause::Opened("Office Filter CA".into()));
        assert_eq!(
            main(seen()),
            (Cause::Answers(HOST.into()), Some(Fix::TryAgain))
        );
        // A page its network blocks says nothing of a server that answers.
        let s = Seen {
            page: Page::Closed(Reach::Silent),
            ..seen()
        };
        assert!(matches!(main(s).0, Cause::Answers(_)));
    }
}
