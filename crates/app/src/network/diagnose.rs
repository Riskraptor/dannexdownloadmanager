//! "Why is it slow?": what holds a download back, from what DDM measured, not guessed: each of
//! its connections' speeds and states as the engine reports them, the server's answers (a
//! refused connection, a file served without ranges), the limits in force, the line's delay
//! (the latency probe), the best speed this line has given all downloads together, the time
//! its connections waited for the disk, a torrent's peers, and a quick sample: one more
//! connection to the same server for a few seconds, which says whether the server limits each
//! connection (the newcomer adds its own speed) or something is shared (it takes from the
//! others: the line, or the server's total).
//!
//! Pure: the window gathers the facts (`app/network.rs`), the tests feed measured situations.

use std::time::Duration;

use super::backoff::Yielding;
use super::gate::Reason;

/// One of the download's connections, as the engine reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Conn {
    /// Bytes/s over its current answer.
    pub speed: u64,
    pub receiving: bool,
}

/// The quick sample's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    /// The server turned the extra connection away (503, 429, 403): it allows no more.
    Refused,
    /// The extra connection's speed, and the download's own speed before and during it.
    Took {
        extra: u64,
        before: u64,
        during: u64,
    },
}

/// A torrent's swarm, as the session reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Swarm {
    pub live: usize,
    pub seen: usize,
}

/// This computer's Wi-Fi, as the system reports it (`crate::win32::wifi`, `crate::unix::wifi`):
/// the signal's quality (0 to 100) and the rate the link runs at on the air, bytes/s, when the
/// system says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wifi {
    pub signal: u8,
    pub rate: Option<u64>,
}

/// Everything measured about one download, and what is around it.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub running: bool,
    /// It waits for the network (metered, cheap hours, a cap).
    pub held: Option<Reason>,
    /// A file download through DDM's engine: its connections are known.
    pub engine: bool,
    pub torrent: Option<Swarm>,
    /// Its speed now, and all downloads' together, bytes/s.
    pub rate: f64,
    pub total: f64,
    pub conns: Vec<Conn>,
    /// The connections it may open (Options → Connection, its site's own), and the
    /// most the settings allow anyone.
    pub max_conns: u32,
    pub ceiling: u32,
    /// The server allows this many connections (learned from its refusals).
    pub server_cap: Option<u32>,
    pub resumable: Option<bool>,
    /// Connections waiting to try again or given up, now.
    pub retries: usize,
    /// Its own limit in force (its progress window's, or the Speed Limiter's for each file), and
    /// the limit for all downloads together.
    pub own_limit: Option<u64>,
    pub all_limit: Option<u64>,
    /// "Leave room for other apps" holds DDM back now.
    pub yielding: Option<Yielding>,
    /// The best speed all downloads together kept up on this line lately.
    pub line_best: Option<u64>,
    /// The share of its connections' time spent waiting for the disk lately (0 to 1).
    pub disk_share: Option<f64>,
    pub sample: Option<Sample>,
    /// How long it has run.
    pub running_for: Duration,
    /// The slowest look-up of its server's name a connection waited for (`mdm_engine::Server`).
    pub dns: Option<Duration>,
    /// Its connections go through a proxy (Options → Proxy / Socks, or the system's).
    pub proxied: bool,
    /// The computer is on Wi-Fi.
    pub wifi: Option<Wifi>,
}

/// What holds it back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Finding {
    Waiting(Reason),
    NotRunning,
    /// Not long enough running to say.
    Starting,
    OwnLimit(u64),
    AllLimit(u64),
    /// Another app needs the line (a call, a stream): DDM leaves it room.
    OtherApps {
        limit: u64,
        queue: Duration,
    },
    Disk(f64),
    FewPeers(Swarm),
    /// The server takes no more connections than these.
    ServerConnections(u32),
    /// The server sends the file over one connection only (no ranges).
    OneConnection,
    /// The server limits each connection to about `each`.
    PerConnection {
        each: u64,
        conns: u32,
    },
    /// The line (or the Wi-Fi) is full: all downloads together get `total`, its best is `best`.
    Line {
        total: u64,
        best: u64,
    },
    /// Shared, but well under the line's best: the server's own speed for this download.
    ServerTotal(u64),
    /// Its connections keep failing and trying again.
    Unstable(usize),
    /// Looking up the server's name takes this long: every new connection waits for it.
    SlowDns(Duration),
    /// Everything goes through a proxy, which gives it this much: the server's speed can't be
    /// told from the proxy's.
    Proxy(u64),
    /// The computer's Wi-Fi is the limit: a weak signal, or a link that carries little more.
    Wifi(Wifi),
    /// Nothing holds it back.
    Fine(u64),
}

/// What one click can do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    /// It waits for the network: let it through.
    DownloadAnyway,
    /// Turn its own limit off (the Speed Limiter's, or the one set in its progress window).
    LimiterOff,
    /// Open Speed Limiter settings (the limit for all downloads together).
    AllLimitSettings,
    /// Untick "Leave room for other apps".
    TakeAllSpeed,
    /// Let it open this many connections to its server (its site's own number).
    Connections(u32),
    /// Add trackers to the torrent (more peers).
    AddTrackers,
    /// Open Options → Connection → DNS (a faster server to look names up with).
    DnsSettings,
    /// Open Options → Proxy / Socks.
    ProxySettings,
    /// Open Options → Connection.
    ConnectionSettings,
    /// Open the page a network's sign-in shows on, in the browser.
    SignIn,
    /// Show the server's certificate, to allow it or not.
    Certificate,
    /// Open the system's own settings.
    System(SystemPage),
    /// Start the download again.
    TryAgain,
}

/// A page of the system's settings that DDM sends people to; what is changed there is theirs to
/// decide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemPage {
    Network,
    Clock,
    /// The firewall's rules.
    Firewall,
}

impl Fix {
    /// Whether it can be done on this system.
    pub fn here(self) -> bool {
        match self {
            Fix::System(page) => crate::launch::has_system_page(page),
            _ => true,
        }
    }
}

/// A look-up slower than this holds connections up noticeably (one usually takes tens of
/// milliseconds, a cached one nothing).
pub const SLOW_DNS: Duration = Duration::from_secs(1);

/// Whether the Wi-Fi is the limit with all downloads together at `total` bytes/s: a weak signal
/// (under 40 %), or a link whose rate on the air they already use half of (Wi-Fi carries about
/// half its link rate as data).
fn wifi_limits(w: Wifi, total: f64) -> bool {
    w.signal < 40 || w.rate.is_some_and(|r| total >= r as f64 * 0.45)
}

/// The findings, the main one first, each with its fix where there is one.
pub fn diagnose(f: &Facts) -> Vec<(Finding, Option<Fix>)> {
    if let Some(r) = f.held {
        return vec![(Finding::Waiting(r), Some(Fix::DownloadAnyway))];
    }
    if !f.running {
        return vec![(Finding::NotRunning, None)];
    }
    let mut out: Vec<(Finding, Option<Fix>)> = Vec::new();
    // The limits DDM sets itself: certain, and one click lifts them. Measured under a limit, a
    // download reads 75 to 100 % of it (the lab: 76 % of 300 KB/s over two seconds, its
    // connections starting and waiting in turn).
    if let Some(l) = f.own_limit.filter(|l| f.rate >= *l as f64 * 0.7) {
        out.push((Finding::OwnLimit(l), Some(Fix::LimiterOff)));
    }
    if let Some(l) = f.all_limit.filter(|l| f.total >= *l as f64 * 0.7) {
        out.push((Finding::AllLimit(l), Some(Fix::AllLimitSettings)));
    }
    if let Some(y) = f.yielding.filter(|y| f.total >= y.limit as f64 * 0.7) {
        out.push((
            Finding::OtherApps {
                limit: y.limit,
                queue: y.queue,
            },
            Some(Fix::TakeAllSpeed),
        ));
    }
    if let Some(d) = f.disk_share.filter(|d| *d >= 0.25) {
        out.push((Finding::Disk(d), None));
    }
    if let Some(s) = f.torrent.filter(|s| s.live < 4) {
        out.push((Finding::FewPeers(s), Some(Fix::AddTrackers)));
    }
    // Something found above holds it already (a limit of DDM's own, the disk).
    let held_by_ddm = !out.is_empty();
    let line_full = |total: f64| f.line_best.is_some_and(|b| total >= b as f64 * 0.75);
    let wifi = f.wifi.filter(|w| wifi_limits(*w, f.total));
    let line = || match wifi {
        Some(w) => Finding::Wifi(w),
        None => Finding::Line {
            total: f.total as u64,
            best: f.line_best.unwrap_or(f.total as u64),
        },
    };
    if f.engine {
        let receiving: Vec<u64> = f
            .conns
            .iter()
            .filter(|c| c.receiving)
            .map(|c| c.speed)
            .collect();
        let n = receiving.len().max(1) as u32;
        let each = receiving.iter().sum::<u64>() / u64::from(n);
        let top = f.ceiling.max(1);
        // Twice what it has, 16 at least, never past the settings' ceiling.
        let more = if top < 16 {
            top
        } else {
            (n * 2).clamp(16, top)
        };
        let can_add = f.max_conns < f.ceiling;
        let per_connection = |out: &mut Vec<(Finding, Option<Fix>)>| {
            out.push((
                Finding::PerConnection { each, conns: n },
                can_add.then_some(Fix::Connections(more.max(f.max_conns + 1))),
            ));
        };
        if matches!(f.sample, Some(Sample::Refused)) || f.server_cap.is_some() {
            // What it allows: at least the connections receiving now (an early refusal can teach
            // less than what then worked).
            out.push((
                Finding::ServerConnections(f.server_cap.unwrap_or(n).max(n)),
                None,
            ));
        } else if f.resumable == Some(false) {
            out.push((Finding::OneConnection, None));
        } else {
            match f.sample {
                // One more connection raised the total: the server limits each connection,
                // and more of them add speed. (Not "the others kept theirs": among eight, a
                // newcomer on a full line takes only a ninth from each.)
                Some(Sample::Took {
                    extra,
                    before,
                    during,
                }) if (during + extra) as f64 > before as f64 * 1.15
                    && extra as f64 >= each.max(1) as f64 * 0.3 =>
                {
                    per_connection(&mut out);
                }
                // The total stayed: the newcomer took from the others, something shared is full
                // (the line when all downloads together are near its best, else the server).
                // Through a proxy, what is shared may be the proxy's speed as much as the server's.
                Some(Sample::Took { .. }) => {
                    out.push(if line_full(f.total) {
                        (line(), None)
                    } else if f.proxied {
                        (Finding::Proxy(f.rate as u64), Some(Fix::ProxySettings))
                    } else {
                        (Finding::ServerTotal(f.rate as u64), None)
                    });
                }
                Some(Sample::Refused) => {}
                // Without a sample: every connection open, all about as slow, well under what
                // the line gives, and no limit of DDM's own holding them (that makes them alike
                // too).
                None => {
                    let similar = similar(&receiving);
                    let all_open = n >= f.max_conns.max(1);
                    let under_line = f.line_best.is_none_or(|b| f.total < b as f64 * 0.5);
                    if all_open && similar && under_line && n > 1 && !held_by_ddm {
                        per_connection(&mut out);
                    }
                }
            }
        }
        if f.retries >= 3 {
            out.push((Finding::Unstable(f.retries), None));
        }
        if let Some(d) = f.dns.filter(|d| *d >= SLOW_DNS) {
            out.push((Finding::SlowDns(d), Some(Fix::DnsSettings)));
        }
    }
    let said_line = |out: &[(Finding, Option<Fix>)]| {
        out.iter()
            .any(|(x, _)| matches!(x, Finding::Line { .. } | Finding::Wifi(_)))
    };
    if !said_line(&out) && line_full(f.total) {
        out.push((line(), None));
    }
    // The Wi-Fi with a weak signal, whatever the line's best says (that best is the Wi-Fi's too).
    if !said_line(&out)
        && let Some(w) = wifi
    {
        out.push((Finding::Wifi(w), None));
    }
    // Nothing else found, through a proxy, and well under what the line gave: the proxy may be it.
    if out.is_empty()
        && f.proxied
        && f.running_for >= Duration::from_secs(3)
        && f.line_best.is_some_and(|b| f.total < b as f64 * 0.5)
    {
        out.push((Finding::Proxy(f.rate as u64), Some(Fix::ProxySettings)));
    }
    if out.is_empty() {
        out.push((
            if f.running_for < Duration::from_secs(3) {
                Finding::Starting
            } else {
                Finding::Fine(f.rate as u64)
            },
            None,
        ));
    }
    out
}

/// The speeds are within about a third of their mean (connections each held to one rate).
fn similar(speeds: &[u64]) -> bool {
    if speeds.len() < 2 {
        return false;
    }
    let n = speeds.len() as f64;
    let mean = speeds.iter().sum::<u64>() as f64 / n;
    if mean <= 0.0 {
        return false;
    }
    let var = speeds
        .iter()
        .map(|s| (*s as f64 - mean).powi(2))
        .sum::<f64>()
        / n;
    var.sqrt() / mean < 0.35
}

#[cfg(test)]
mod tests {
    use super::*;

    const KB: u64 = 1024;

    fn running() -> Facts {
        Facts {
            running: true,
            engine: true,
            max_conns: 8,
            ceiling: 32,
            resumable: Some(true),
            running_for: Duration::from_secs(20),
            ..Facts::default()
        }
    }

    fn conns(speeds: &[u64]) -> Vec<Conn> {
        speeds
            .iter()
            .map(|s| Conn {
                speed: *s,
                receiving: true,
            })
            .collect()
    }

    fn main(f: &Facts) -> (Finding, Option<Fix>) {
        diagnose(f)[0]
    }

    #[test]
    fn waiting_and_stopped_downloads_say_so() {
        let f = Facts {
            held: Some(Reason::Metered),
            ..running()
        };
        assert_eq!(
            main(&f),
            (Finding::Waiting(Reason::Metered), Some(Fix::DownloadAnyway))
        );
        assert_eq!(main(&Facts::default()).0, Finding::NotRunning);
    }

    #[test]
    fn ddms_own_limits_come_first() {
        let f = Facts {
            rate: 98.0 * KB as f64,
            total: 98.0 * KB as f64,
            own_limit: Some(100 * KB),
            conns: conns(&[50 * KB, 48 * KB]),
            ..running()
        };
        assert_eq!(
            main(&f),
            (Finding::OwnLimit(100 * KB), Some(Fix::LimiterOff))
        );
        let f = Facts {
            rate: 300.0 * KB as f64,
            total: 495.0 * KB as f64,
            all_limit: Some(500 * KB),
            ..running()
        };
        assert_eq!(main(&f).1, Some(Fix::AllLimitSettings));
        let f = Facts {
            rate: 900.0 * KB as f64,
            total: 900.0 * KB as f64,
            yielding: Some(Yielding {
                limit: 1000 * KB,
                queue: Duration::from_millis(90),
            }),
            ..running()
        };
        assert_eq!(main(&f).1, Some(Fix::TakeAllSpeed));
        // Held alike by DDM's own limit, its connections don't say the server limits them.
        let f = Facts {
            conns: conns(&[300, 310, 290, 305]),
            max_conns: 4,
            ..f
        };
        assert_eq!(diagnose(&f).len(), 1, "{:?}", diagnose(&f));
    }

    /// The lab server's `rate=200K` (each answer held to 200 KB/s), two connections: the
    /// sample connection gets its own 200 KB/s while the two keep theirs.
    #[test]
    fn a_server_that_limits_each_connection() {
        let f = Facts {
            rate: 400.0 * KB as f64,
            total: 400.0 * KB as f64,
            max_conns: 2,
            conns: conns(&[201 * KB, 198 * KB]),
            sample: Some(Sample::Took {
                extra: 196 * KB,
                before: 400 * KB,
                during: 397 * KB,
            }),
            line_best: Some(12_000 * KB),
            ..running()
        };
        assert_eq!(
            main(&f),
            (
                Finding::PerConnection {
                    each: 199 * KB + 512,
                    conns: 2
                },
                Some(Fix::Connections(16))
            )
        );
        // Without the sample, the connections' own speeds say as much.
        let f = Facts { sample: None, ..f };
        assert!(matches!(main(&f).0, Finding::PerConnection { .. }));
        // Already at the ceiling: no connection to add.
        let f = Facts {
            max_conns: 32,
            ceiling: 32,
            conns: conns(&[100 * KB; 32]),
            ..f
        };
        assert_eq!(main(&f).1, None);
    }

    /// A line full: the sample took from the others, and all downloads together are at the
    /// line's best.
    #[test]
    fn a_full_line() {
        let f = Facts {
            rate: 3900.0 * KB as f64,
            total: 3950.0 * KB as f64,
            conns: conns(&[500 * KB, 480 * KB, 520 * KB, 490 * KB]),
            sample: Some(Sample::Took {
                extra: 800 * KB,
                before: 3900 * KB,
                during: 3150 * KB,
            }),
            line_best: Some(4096 * KB),
            ..running()
        };
        assert!(
            matches!(main(&f).0, Finding::Line { .. }),
            "{:?}",
            diagnose(&f)
        );
        // Eight connections on a full line: a ninth takes a ninth from each, and the total
        // stays (it isn't the server limiting each connection).
        let eight = Facts {
            rate: 11_500.0 * KB as f64,
            total: 11_600.0 * KB as f64,
            conns: conns(&[1500, 1400, 1450, 1500, 1350, 1450, 1400, 1450]),
            sample: Some(Sample::Took {
                extra: 1300 * KB,
                before: 11_500 * KB,
                during: 10_300 * KB,
            }),
            line_best: Some(11_800 * KB),
            ..running()
        };
        assert!(
            matches!(main(&eight).0, Finding::Line { .. }),
            "{:?}",
            diagnose(&eight)
        );
        // Shared, but far under the line's best: the server's total.
        let f = Facts {
            line_best: Some(40_000 * KB),
            ..f
        };
        assert!(matches!(main(&f).0, Finding::ServerTotal(_)));
    }

    #[test]
    fn servers_that_allow_few_connections_or_none_more() {
        let f = Facts {
            rate: 400.0 * KB as f64,
            total: 400.0 * KB as f64,
            conns: conns(&[200 * KB, 200 * KB]),
            sample: Some(Sample::Refused),
            ..running()
        };
        assert_eq!(main(&f), (Finding::ServerConnections(2), None));
        let f = Facts {
            sample: None,
            server_cap: Some(2),
            ..f
        };
        assert_eq!(main(&f).0, Finding::ServerConnections(2));
        let f = Facts {
            server_cap: None,
            resumable: Some(false),
            conns: conns(&[300 * KB]),
            ..f
        };
        assert_eq!(main(&f).0, Finding::OneConnection);
    }

    #[test]
    fn disk_peers_and_failures() {
        let f = Facts {
            rate: 4000.0 * KB as f64,
            total: 4000.0 * KB as f64,
            disk_share: Some(0.6),
            conns: conns(&[1000 * KB, 300 * KB, 2700 * KB]),
            ..running()
        };
        assert_eq!(main(&f).0, Finding::Disk(0.6));
        let f = Facts {
            engine: false,
            torrent: Some(Swarm { live: 1, seen: 3 }),
            rate: 20.0 * KB as f64,
            ..running()
        };
        assert_eq!(
            main(&f),
            (
                Finding::FewPeers(Swarm { live: 1, seen: 3 }),
                Some(Fix::AddTrackers)
            )
        );
        let f = Facts {
            retries: 5,
            conns: conns(&[100 * KB, 900 * KB]),
            rate: 1000.0 * KB as f64,
            ..running()
        };
        assert!(diagnose(&f).iter().any(|(x, _)| *x == Finding::Unstable(5)));
    }

    /// A DNS server that takes seconds to answer: said, with its settings as the fix; a quick
    /// look-up is nothing.
    #[test]
    fn a_slow_name_lookup_is_said() {
        let f = Facts {
            rate: 5000.0 * KB as f64,
            total: 5000.0 * KB as f64,
            conns: conns(&[2500 * KB, 900 * KB, 1600 * KB]),
            dns: Some(Duration::from_millis(2400)),
            ..running()
        };
        assert_eq!(
            main(&f),
            (
                Finding::SlowDns(Duration::from_millis(2400)),
                Some(Fix::DnsSettings)
            )
        );
        let quick = Facts {
            dns: Some(Duration::from_millis(40)),
            ..f.clone()
        };
        assert_eq!(main(&quick).0, Finding::Fine(5000 * KB));
        // After what holds the speed itself (the limiter).
        let limited = Facts {
            own_limit: Some(5000 * KB),
            ..f
        };
        let found = diagnose(&limited);
        assert_eq!(found[0].0, Finding::OwnLimit(5000 * KB));
        assert!(found.iter().any(|(x, _)| matches!(x, Finding::SlowDns(_))));
    }

    /// Through a proxy: a speed shared by every connection, well under the line's best, is the
    /// proxy's as much as the server's (the sample goes through it too); without one, the
    /// server's. Nothing else found and far under the line's best: the proxy is named too.
    #[test]
    fn a_proxy_is_named() {
        let shared = Facts {
            rate: 800.0 * KB as f64,
            total: 800.0 * KB as f64,
            conns: conns(&[200 * KB, 210 * KB, 190 * KB, 200 * KB]),
            sample: Some(Sample::Took {
                extra: 150 * KB,
                before: 800 * KB,
                during: 650 * KB,
            }),
            line_best: Some(10_000 * KB),
            proxied: true,
            ..running()
        };
        assert_eq!(
            main(&shared),
            (Finding::Proxy(800 * KB), Some(Fix::ProxySettings))
        );
        let direct = Facts {
            proxied: false,
            ..shared.clone()
        };
        assert_eq!(main(&direct).0, Finding::ServerTotal(800 * KB));
        let unsampled = Facts {
            sample: None,
            conns: conns(&[100 * KB, 400 * KB, 300 * KB]),
            ..shared
        };
        assert_eq!(main(&unsampled).0, Finding::Proxy(800 * KB));
        let near_best = Facts {
            line_best: Some(1000 * KB),
            ..unsampled
        };
        assert!(!matches!(main(&near_best).0, Finding::Proxy(_)));
    }

    /// The Wi-Fi: a weak signal, or a link whose rate on the air the downloads already use half
    /// of, named instead of "your connection is full"; a strong, fast one isn't.
    #[test]
    fn the_wifi_is_named() {
        let weak = Wifi {
            signal: 25,
            rate: Some(65_000_000 / 8),
        };
        let f = Facts {
            rate: 1500.0 * KB as f64,
            total: 1500.0 * KB as f64,
            conns: conns(&[400 * KB, 1100 * KB]),
            wifi: Some(weak),
            ..running()
        };
        assert_eq!(main(&f).0, Finding::Wifi(weak));
        // 54 Mbit/s on the air, 3.2 MB/s together: the link is full.
        let slow_link = Wifi {
            signal: 80,
            rate: Some(54_000_000 / 8),
        };
        let full = Facts {
            rate: 3200.0 * KB as f64,
            total: 3200.0 * KB as f64,
            conns: conns(&[400 * KB, 1100 * KB, 1700 * KB]),
            wifi: Some(slow_link),
            sample: Some(Sample::Took {
                extra: 500 * KB,
                before: 3200 * KB,
                during: 2700 * KB,
            }),
            line_best: Some(3300 * KB),
            ..running()
        };
        assert_eq!(main(&full).0, Finding::Wifi(slow_link));
        // A strong signal on a fast link: the line is.
        let fast = Facts {
            wifi: Some(Wifi {
                signal: 90,
                rate: Some(866_000_000 / 8),
            }),
            ..full
        };
        assert!(matches!(main(&fast).0, Finding::Line { .. }));
    }

    #[test]
    fn nothing_found_is_said_plainly() {
        let f = Facts {
            rate: 5000.0 * KB as f64,
            total: 5000.0 * KB as f64,
            conns: conns(&[2500 * KB, 900 * KB, 1600 * KB]),
            ..running()
        };
        assert_eq!(main(&f).0, Finding::Fine(5000 * KB));
        let f = Facts {
            running_for: Duration::from_secs(1),
            ..f
        };
        assert_eq!(main(&f).0, Finding::Starting);
        assert!(similar(&[100, 110, 95]));
        assert!(!similar(&[100, 400]));
        assert!(!similar(&[100]));
    }
}
