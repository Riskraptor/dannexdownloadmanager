//! Faults by client address: each of 127.0.0.1, 127.0.0.2, 127.0.0.3... can stand for one of a
//! computer's internet connections, with a line of its own speed, a server that refuses only it,
//! or a cable pulled out mid-way ([`LabServer::set_client`]).

use super::*;

/// How the file server treats one client address, on top of its own faults.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Client {
    /// These faults instead of the server's, field by field.
    pub faults: Faults,
    /// Bytes a second all its responses share: its line's speed.
    pub line: Option<u64>,
    /// After this many bytes of files to it in all, its line is dead ([`Client::cut`]) until
    /// the client is set again.
    pub gone_after: Option<u64>,
    /// A dead line breaks its connections (a cable pulled out) instead of going silent (a
    /// router that lost its own line).
    pub cut: bool,
}

impl Client {
    /// `line=2M&gone_after=5M&cut=1&<faults>`.
    pub fn parse(text: &str) -> Result<Client, String> {
        let mut client = Client::default();
        let mut rest = Vec::new();
        for pair in text.split('&').filter(|p| !p.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let size = || content::parse_size(value).ok_or(format!("invalid size `{value}`"));
            match key {
                "line" => client.line = Some(size()?),
                "gone_after" => client.gone_after = Some(size()?),
                "cut" => client.cut = parse_flag(value).ok_or("cut is 1 or 0")?,
                _ => rest.push(pair),
            }
        }
        client.faults = Faults::parse(&rest.join("&")).map_err(|e| e.to_string())?;
        Ok(client)
    }
}

/// A client's line as its responses use it.
pub(super) struct Line {
    rate: Option<u64>,
    gone_after: Option<u64>,
    cut: bool,
    pub(super) sent: AtomicU64,
    /// When the line is free again: each chunk takes its own time on it.
    free_at: Mutex<Instant>,
}

/// What a dead line does to a response.
pub(super) enum Dead {
    Cut,
    Silent,
}

impl Line {
    pub(super) fn new(client: &Client) -> Line {
        Line {
            rate: client.line.filter(|r| *r > 0),
            gone_after: client.gone_after,
            cut: client.cut,
            sent: AtomicU64::new(0),
            free_at: Mutex::new(Instant::now()),
        }
    }

    pub(super) fn dead(&self) -> Option<Dead> {
        self.gone_after
            .filter(|most| self.sent.load(Ordering::SeqCst) >= *most)
            .map(|_| if self.cut { Dead::Cut } else { Dead::Silent })
    }

    /// The most one chunk may carry (a twentieth of a second's worth).
    pub(super) fn chunk(&self, n: u64) -> u64 {
        self.rate.map_or(n, |r| n.min((r / 20).max(1024)))
    }

    /// Waits until `n` bytes have gone over the line.
    pub(super) async fn carry(&self, n: u64) {
        if let Some(rate) = self.rate {
            let until = {
                let mut free_at = self.free_at.lock().unwrap();
                *free_at = (*free_at).max(Instant::now())
                    + Duration::from_secs_f64(n as f64 / rate as f64);
                *free_at
            };
            tokio::time::sleep_until(until.into()).await;
        }
        self.sent.fetch_add(n, Ordering::SeqCst);
    }
}

impl Shared {
    /// `ip`'s own faults and line, when it was given any.
    pub(super) fn client(&self, ip: IpAddr) -> Option<(Faults, Arc<Line>)> {
        self.clients.read().unwrap().get(&ip).cloned()
    }
}

impl LabServer {
    /// From now on `ip` is treated as `client` says (None: as every other address). Responses
    /// under way keep the line they began on; one waiting on a dead line breaks.
    pub fn set_client(&self, ip: IpAddr, client: Option<Client>) {
        let mut clients = self.shared.clients.write().unwrap();
        match client {
            Some(c) => {
                let line = Arc::new(Line::new(&c));
                clients.insert(ip, (c.faults, line));
            }
            None => {
                clients.remove(&ip);
            }
        }
        drop(clients);
        self.shared.faults_changed.notify_waiters();
    }

    /// The bytes of files sent to `ip` since its line was set.
    pub fn sent_to(&self, ip: IpAddr) -> u64 {
        self.shared
            .client(ip)
            .map_or(0, |(_, line)| line.sent.load(Ordering::SeqCst))
    }
}
