//! What "Why doesn't it connect?" decides from, gathered as the person asks: plain connections
//! to the download's server and its proxy, the page this system itself asks to learn whether the
//! internet is there, and, for a certificate nobody vouches for, who signed it and whether
//! another site shows one by the same. The file itself isn't asked for (its link may work once),
//! nothing is sent of the download but its server's name, and nothing is changed.

use std::error::Error as StdError;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdm_engine::tls::shown::{Shown, shown};
use mdm_engine::{CertFault, DnsError, Error, Options, Route};
use tokio::net::TcpStream;
use url::Url;

use super::{Name, Page, Reach, Seen};
use crate::networks::{self as nets, Kind};

/// How long each answer is waited for.
pub const WAIT: Duration = Duration::from_secs(6);

/// The addresses of one server tried, all at once.
const ADDRESSES: usize = 4;

/// The look, under way; `seen` is filled once it ends.
pub struct Running {
    pub seen: Arc<Mutex<Option<Seen>>>,
    pub asked: Asked,
}

/// Whom it asks, for the window.
#[derive(Clone, Debug, Default)]
pub struct Asked {
    /// The download's server, and the page's.
    pub server: String,
    pub site: String,
}

/// Start looking for what keeps `url` from connecting, asked as the download is (`opts`: its
/// DNS, adapter and proxy).
pub fn start(rt: &tokio::runtime::Handle, url: Url, opts: Options) -> Running {
    let known = Known::of_this_system();
    let asked = asked(url.host_str().unwrap_or_default());
    let seen = Arc::new(Mutex::new(None));
    let into = seen.clone();
    rt.spawn(async move {
        let found = look(&url, &opts, &known).await;
        *into.lock().unwrap() = Some(found);
    });
    Running { seen, asked }
}

/// Whom a look for the download from `server` asks.
pub fn asked(server: &str) -> Asked {
    let page = Url::parse(Known::of_this_system().page).ok();
    let site = page.and_then(|u| u.host_str().map(str::to_owned));
    Asked {
        server: server.to_owned(),
        site: site.unwrap_or_default(),
    }
}

/// What is asked beside the download's own server.
struct Known {
    /// The page this system asks by itself to learn whether the internet is there, and what is
    /// on it.
    page: &'static str,
    says: &'static str,
    /// Another secure site, to compare who signs its certificate: where DDM's own updates come
    /// from.
    other: (&'static str, u16),
    /// Places asked by their number, when no name leads anywhere.
    numbers: Vec<SocketAddr>,
}

impl Known {
    fn of_this_system() -> Known {
        let (page, says) = if cfg!(windows) {
            (
                "http://www.msftconnecttest.com/connecttest.txt",
                "Microsoft Connect Test",
            )
        } else if cfg!(target_os = "macos") {
            ("http://captive.apple.com/hotspot-detect.html", "Success")
        } else {
            (
                "http://nmcheck.gnome.org/check_network_status.txt",
                "NetworkManager is online",
            )
        };
        Known {
            page,
            says,
            other: ("github.com", 443),
            // The DNS services offered in Options: they answer on the web's secure port too.
            numbers: mdm_engine::dns::PRESETS
                .iter()
                .filter_map(|p| p.plain.first()?.parse().ok())
                .map(|ip| SocketAddr::new(ip, 443))
                .take(ADDRESSES)
                .collect(),
        }
    }
}

/// The page the person is sent to for a network's sign-in: any plain page leads there, and this
/// one is made for it.
pub fn sign_in_page() -> &'static str {
    Known::of_this_system().page
}

/// What this computer says of itself.
struct Here {
    network: bool,
    vpn: Option<String>,
    online: Option<bool>,
    proxy: Option<String>,
    rule: bool,
}

/// Read beside everything that draws: the adapters, the firewall's rules and a proxy script take
/// their time.
fn here(url: &Url, opts: &Options) -> Here {
    let found = nets::found(None);
    let main = found.all.iter().find(|a| a.main);
    Here {
        network: !found.read || found.all.iter().any(|a| a.binding().is_some()),
        vpn: main
            .filter(|a| a.kind == Kind::Vpn)
            .map(|a| a.system.clone()),
        online: main.and_then(|a| a.internet),
        proxy: opts.proxy_for(url),
        rule: crate::firewall::stops_out(),
    }
}

async fn look(url: &Url, opts: &Options, known: &Known) -> Seen {
    let host = url.host_str().unwrap_or_default().to_owned();
    let down = match &opts.route {
        Route::Down { label } => Some(label.clone()),
        _ => None,
    };
    if down.is_some() {
        return Seen {
            host,
            adapter: down,
            ..Seen::default()
        };
    }
    let (u, o) = (url.clone(), opts.clone());
    let read = tokio::task::spawn_blocking(move || here(&u, &o));
    // Not read in time (a proxy script that doesn't come): asked as if nothing stood between.
    let here = match tokio::time::timeout(WAIT * 2, read).await {
        Ok(Ok(here)) => here,
        _ => Here {
            network: true,
            vpn: None,
            online: None,
            proxy: None,
            rule: false,
        },
    };
    let through = here.proxy.as_deref().and_then(place);
    let proxy = async {
        let (host, port) = through.as_ref()?;
        let reach = connect(opts, host, *port).await.reach();
        Some((format!("{host}:{port}"), reach))
    };
    let (proxy, page, server) = tokio::join!(
        proxy,
        page(opts, known),
        server(url, opts, through.is_some(), known)
    );
    let open =
        matches!(page.page, Page::Open | Page::SignIn) || server.reach == Some(Reach::Answers);
    let by_number = match open || through.is_some() {
        true => None,
        false => Some(open_one(&known.numbers, opts).await.reach()),
    };
    Seen {
        host,
        adapter: None,
        network: here.network,
        vpn: here.vpn,
        online: here.online,
        proxy,
        proxy_login: page.wants_login,
        page: page.page,
        by_number,
        name: server.name,
        server: server.reach,
        fault: server.fault,
        certificate: server.certificate,
        same_issuer: server.same_issuer,
        clock: page.clock,
        rule: here.rule,
    }
}

/// A proxy's host and port.
fn place(proxy: &str) -> Option<(String, u16)> {
    let url = Url::parse(proxy).ok()?;
    let usual = if url.scheme().starts_with("socks") {
        1080
    } else {
        80
    };
    let port = url.port_or_known_default().unwrap_or(usual);
    Some((url.host_str()?.to_owned(), port))
}

/// What came of connecting to a server by its name.
enum Met {
    NoName(Name),
    Failed(Reach),
    Open(TcpStream),
}

impl Met {
    fn reach(&self) -> Reach {
        match self {
            Met::Open(_) => Reach::Answers,
            Met::Failed(r) => *r,
            Met::NoName(_) => Reach::NoWay,
        }
    }
}

async fn connect(opts: &Options, host: &str, port: u16) -> Met {
    let given = opts.hosts.iter().find(|(h, _)| h == host);
    let found = match given {
        Some((_, ips)) => Ok(ips.clone()),
        None => {
            let (dns, roots, route) = (&opts.dns, &opts.extra_roots, &opts.route);
            let asked = mdm_engine::dns::lookup(dns, host, port, roots, route);
            match tokio::time::timeout(WAIT, asked).await {
                Ok(found) => found,
                Err(_) => return Met::NoName(Name::NoAnswer),
            }
        }
    };
    let ips = match found {
        Ok(ips) if !ips.is_empty() => ips,
        Ok(_) => return Met::NoName(Name::Unknown),
        Err(e) => return Met::NoName(name_of(&e)),
    };
    let places: Vec<SocketAddr> = ips.iter().map(|ip| SocketAddr::new(*ip, port)).collect();
    open_one(&places, opts).await
}

/// Connected to the first of `places` that answers.
async fn open_one(places: &[SocketAddr], opts: &Options) -> Met {
    let mut tries = tokio::task::JoinSet::new();
    for to in places.iter().copied().take(ADDRESSES) {
        let route = opts.route.clone();
        tries.spawn(async move {
            let asked = mdm_engine::net::tcp_connect(&route, to);
            match tokio::time::timeout(WAIT, asked).await {
                Ok(Ok(stream)) => Ok(stream),
                Ok(Err(e)) => Err(Reach::failed(&e)),
                Err(_) => Err(Reach::Silent),
            }
        });
    }
    // What says the most of those that failed: this computer's no, then the server's.
    let weight = |r: Reach| match r {
        Reach::Forbidden => 3,
        Reach::Refused => 2,
        Reach::Silent => 1,
        Reach::NoWay | Reach::Answers => 0,
    };
    let mut worst = Reach::NoWay;
    while let Some(tried) = tries.join_next().await {
        match tried {
            Ok(Ok(stream)) => return Met::Open(stream),
            Ok(Err(r)) if weight(r) > weight(worst) => worst = r,
            _ => {}
        }
    }
    Met::Failed(worst)
}

/// What a failed look-up says. The system's own DNS doesn't tell a name that isn't there from a
/// server that didn't answer; it answers at once for the first (and says it in words), and for
/// the second there are none, or the page's name isn't found either (`causes`).
fn name_of(e: &DnsError) -> Name {
    match e {
        DnsError::NoSuchName { .. } => Name::Unknown,
        DnsError::System { why, .. } if !why.is_empty() => Name::Unknown,
        _ => Name::NoAnswer,
    }
}

#[derive(Default)]
struct Server {
    name: Name,
    reach: Option<Reach>,
    fault: Option<CertFault>,
    certificate: Option<Shown>,
    same_issuer: bool,
}

/// The download's server: a connection, and for a secure one (or one through a proxy) a request
/// for the headers of its front page.
async fn server(url: &Url, opts: &Options, proxied: bool, known: &Known) -> Server {
    let host = url.host_str().unwrap_or_default();
    let port = url.port_or_known_default().unwrap_or(443);
    let mut out = Server::default();
    if !proxied {
        match connect(opts, host, port).await {
            Met::NoName(name) => {
                out.name = name;
                return out;
            }
            met => out.reach = Some(met.reach()),
        }
        if out.reach != Some(Reach::Answers) || url.scheme() != "https" {
            return out;
        }
    }
    match front_page(url, opts).await {
        Ok(reach) => out.reach = Some(reach),
        // It answered, with a certificate that is refused.
        Err(e @ (Error::Certificate { .. } | Error::NoCertificates)) => {
            out.reach = Some(Reach::Answers);
            out.fault = Some(match e {
                Error::Certificate { fault, .. } => fault,
                e => CertFault::Other(e.to_string()),
            });
        }
        Err(Error::Name(e)) => {
            out.name = name_of(&e);
            out.reach = None;
        }
        Err(Error::Http(e)) => out.reach = Some(reach_of(&*e)),
        Err(_) => out.reach = Some(Reach::Silent),
    }
    if out.fault.is_some() && !proxied {
        out.certificate = certificate(opts, host, port).await;
    }
    if let (Some(CertFault::UnknownIssuer), Some(its)) = (&out.fault, &out.certificate) {
        let other = certificate(opts, known.other.0, known.other.1).await;
        out.same_issuer = other.is_some_and(|o| o.issuer == its.issuer);
    }
    out
}

async fn front_page(url: &Url, opts: &Options) -> Result<Reach, Error> {
    let mut front = url.clone();
    front.set_path("/");
    front.set_query(None);
    front.set_fragment(None);
    let _ = front.set_username("");
    let _ = front.set_password(None);
    let client = mdm_engine::hop_client(opts, &front)?;
    let asked = client.head(front).send();
    let Ok(answer) = tokio::time::timeout(WAIT, asked).await else {
        return Ok(Reach::Silent);
    };
    // A proxy's word that it can't reach the server; any other answer is the server's.
    Ok(match answer?.status().as_u16() {
        502 | 504 => Reach::Silent,
        _ => Reach::Answers,
    })
}

async fn certificate(opts: &Options, host: &str, port: u16) -> Option<Shown> {
    match connect(opts, host, port).await {
        Met::Open(stream) => shown(stream, host, WAIT).await,
        _ => None,
    }
}

/// What a request that failed met on its way, from the system's error inside.
fn reach_of(e: &(dyn StdError + 'static)) -> Reach {
    let mut next = Some(e);
    while let Some(e) = next {
        if let Some(io) = e.downcast_ref::<std::io::Error>() {
            return Reach::failed(io);
        }
        next = e.source();
    }
    Reach::Silent
}

struct PageSeen {
    page: Page,
    clock: Option<i64>,
    /// The proxy asked for a login.
    wants_login: bool,
}

async fn page(opts: &Options, known: &Known) -> PageSeen {
    let closed = |r| PageSeen {
        page: Page::Closed(r),
        clock: None,
        wants_login: false,
    };
    let Ok(url) = Url::parse(known.page) else {
        return closed(Reach::NoWay);
    };
    let client = match mdm_engine::hop_client(opts, &url) {
        Ok(c) => c,
        Err(_) => return closed(Reach::NoWay),
    };
    let mut answer = match tokio::time::timeout(WAIT, client.get(url).send()).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(e)) => {
            return match Error::from(e) {
                Error::Name(_) => PageSeen {
                    page: Page::NoName,
                    ..closed(Reach::NoWay)
                },
                Error::Http(e) => closed(reach_of(&*e)),
                _ => closed(Reach::Silent),
            };
        }
        Err(_) => return closed(Reach::Silent),
    };
    match answer.status().as_u16() {
        407 => {
            return PageSeen {
                wants_login: true,
                ..closed(Reach::Refused)
            };
        }
        // Not the network's sign-in page: a proxy or the page's own server is down.
        500 | 502..=504 => return closed(Reach::Silent),
        _ => {}
    }
    let date = answer.headers().get(reqwest::header::DATE);
    let clock = date
        .and_then(|d| d.to_str().ok())
        .and_then(|d| chrono::DateTime::parse_from_rfc2822(d).ok())
        .map(|d| (chrono::Utc::now() - d.to_utc()).num_seconds());
    // As much of it as its own words take.
    let mut text = Vec::new();
    while text.len() < 4096
        && let Ok(Ok(Some(more))) = tokio::time::timeout(WAIT, answer.chunk()).await
    {
        text.extend_from_slice(&more);
    }
    let open = answer.status().is_success() && String::from_utf8_lossy(&text).contains(known.says);
    PageSeen {
        page: if open { Page::Open } else { Page::SignIn },
        // Only the real page's server is believed about the time.
        clock: clock.filter(|_| open),
        wants_login: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A server on this computer that gives `answer` to every request; its address.
    async fn answers(answer: &'static str) -> &'static str {
        let on = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}/check.txt", on.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut s, _)) = on.accept().await {
                let mut ask = [0; 4096];
                let _ = s.read(&mut ask).await;
                let _ = s.write_all(answer.as_bytes()).await;
            }
        });
        at.leak()
    }

    fn known(page: &'static str) -> Known {
        Known {
            page,
            says: "All is well",
            other: ("127.0.0.1", 9),
            numbers: vec!["127.0.0.1:9".parse().unwrap()],
        }
    }

    const OPEN: &str = "HTTP/1.1 200 OK\r\nDate: Tue, 15 Nov 1994 08:12:31 GMT\r\n\
                        Content-Length: 11\r\nConnection: close\r\n\r\nAll is well";
    const PORTAL: &str = "HTTP/1.1 302 Found\r\nLocation: http://hotel.test/login\r\n\
                          Content-Length: 0\r\nConnection: close\r\n\r\n";
    const LOGIN: &str = "HTTP/1.1 407 Proxy Authentication Required\r\n\
                         Content-Length: 0\r\nConnection: close\r\n\r\n";

    #[tokio::test]
    async fn the_page_tells_the_internet_from_a_sign_in() {
        let opts = Options::default();
        let seen = page(&opts, &known(answers(OPEN).await)).await;
        assert_eq!(seen.page, Page::Open);
        assert!(seen.clock.unwrap() > 86_400 * 365, "{:?}", seen.clock);
        let seen = page(&opts, &known(answers(PORTAL).await)).await;
        assert_eq!((seen.page, seen.clock), (Page::SignIn, None));
        let seen = page(&opts, &known(answers(LOGIN).await)).await;
        assert!(seen.wants_login);
        // Nobody listens there.
        let gone = known("http://127.0.0.1:9/check.txt");
        let seen = page(&opts, &gone).await;
        assert!(matches!(seen.page, Page::Closed(_)), "{:?}", seen.page);
    }

    #[tokio::test]
    async fn a_server_is_asked_as_the_download_asks_it() {
        let lab = mdm_labserver::LabServer::start(Default::default())
            .await
            .unwrap();
        let open = known(answers(OPEN).await);
        let opts = Options {
            hosts: vec![("files.test".into(), vec!["127.0.0.1".parse().unwrap()])],
            ..Options::default()
        };
        let port = lab.url("/").parse::<Url>().unwrap().port().unwrap();
        let url: Url = format!("http://files.test:{port}/gen/1M").parse().unwrap();
        let found = look(&url, &opts, &open).await;
        assert_eq!(
            (found.server, found.page),
            (Some(Reach::Answers), Page::Open)
        );
        assert!(lab.log().is_empty(), "the file isn't asked for");
        let shut: Url = "http://files.test:9/a.bin".parse().unwrap();
        let found = look(&shut, &opts, &open).await;
        assert!(
            matches!(found.server, Some(Reach::Refused | Reach::Silent)),
            "{found:?}"
        );
        // The adapter chosen in Options is down: nothing is asked at all.
        let opts = Options {
            route: Route::Down {
                label: "Office".into(),
            },
            ..opts
        };
        let found = look(&url, &opts, &open).await;
        assert_eq!(found.adapter.as_deref(), Some("Office"));
    }

    #[tokio::test]
    async fn who_signs_the_certificates_is_seen() {
        let tls = mdm_labserver::Config {
            tls: true,
            ..Default::default()
        };
        let lab = mdm_labserver::LabServer::start(tls).await.unwrap();
        let url: Url = lab.url("/gen/1M").parse().unwrap();
        let mut asks = known(answers(OPEN).await);
        let alone = look(&url, &Options::default(), &asks).await;
        assert_eq!(alone.fault, Some(CertFault::UnknownIssuer), "{alone:?}");
        assert!(
            alone.certificate.is_some() && !alone.same_issuer,
            "{alone:?}"
        );
        // Another site shows one by the same.
        asks.other = ("localhost", lab.addr().port());
        let opened = look(&url, &Options::default(), &asks).await;
        assert!(opened.same_issuer, "{opened:?}");
        // Allowed by the person, or its issuer known: all is well.
        let allowed = Options {
            allowed: vec![mdm_engine::tls::allowed::Allowed {
                site: "localhost".into(),
                fingerprint: alone.certificate.unwrap().fingerprint,
            }],
            ..Options::default()
        };
        assert_eq!(look(&url, &allowed, &asks).await.fault, None);
        let opts = Options {
            extra_roots: lab.ca_der().into_iter().collect(),
            ..Options::default()
        };
        let fine = look(&url, &opts, &asks).await;
        assert_eq!((fine.server, fine.fault), (Some(Reach::Answers), None));
        assert!(lab.log().iter().all(|e| e.path == "/"), "{:?}", lab.log());
    }

    #[test]
    fn a_proxys_place_is_told_from_its_address() {
        let at = |p: &str| place(p).map(|(h, p)| format!("{h}:{p}"));
        assert_eq!(at("http://10.0.0.1:3128").as_deref(), Some("10.0.0.1:3128"));
        assert_eq!(at("http://proxy.test").as_deref(), Some("proxy.test:80"));
        assert_eq!(
            at("socks5://me:pw@10.0.0.1").as_deref(),
            Some("10.0.0.1:1080")
        );
        assert_eq!(at("nonsense"), None);
    }
}
