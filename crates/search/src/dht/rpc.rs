//! The crawler's UDP socket: queries sent within the budget, their answers matched by
//! transaction id and by the address they were sent to (an answer from anywhere else is
//! dropped). Other nodes' queries are answered while it serves ([`Rpc::serve`], `serve.rs`),
//! within the budget too; else ignored (a read-only node answers nothing, BEP 43).

use super::*;

/// How long a node may take to answer. Round trips from a slow line to the far side of the
/// world take up to a second; a node that hasn't answered in three is gone or overloaded.
pub const QUERY_TIMEOUT: Duration = Duration::from_secs(3);

/// What a UDP packet costs on the wire beyond its payload (IPv4 and UDP headers).
const UDP_OVERHEAD: u64 = 28;

/// What an answer is expected to cost when its query is paid for (a reply with nodes and
/// samples is about this; the difference is charged when it comes).
const REPLY_GUESS: u64 = 400;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum QueryError {
    #[error("no answer")]
    Timeout,
    #[error("error {0}")]
    Refused(i64),
    #[error("socket: {0}")]
    Io(String),
    #[error("stopped")]
    Stopped,
}

type Answer = Result<Reply, QueryError>;

struct Pending {
    to: SocketAddrV4,
    tx: oneshot::Sender<Answer>,
}

/// What answering other nodes needs: the answers, and the table they come from.
type Serving = (Arc<Server>, Arc<Mutex<Table>>);

pub struct Rpc {
    sock: UdpSocket,
    /// The network the socket is held to; the peers are asked through it too.
    route: Route,
    me: Id,
    pending: Mutex<HashMap<[u8; 2], Pending>>,
    next_tid: AtomicU16,
    pub(crate) counters: Arc<Counters>,
    budget: Arc<Budget>,
    /// Tests on this computer: loopback and private addresses are nodes too.
    local: bool,
    stop: CancellationToken,
    serving: Mutex<Option<Serving>>,
}

/// What a packet received was.
enum Got {
    /// The answer to one of our queries.
    Ours,
    /// Another node's query.
    Asked(krpc::Asked, SocketAddrV4),
    Other,
}

impl Rpc {
    /// A new node on `addr`, through `route` only.
    pub async fn bind(
        addr: SocketAddr,
        route: &Route,
        counters: Arc<Counters>,
        budget: Arc<Budget>,
        local: bool,
        stop: CancellationToken,
    ) -> std::io::Result<Arc<Rpc>> {
        Rpc::bind_as(addr, route, Id::random(), counters, budget, local, stop).await
    }

    /// [`Rpc::bind`] with this node id (the one kept from the last run).
    pub async fn bind_as(
        addr: SocketAddr,
        route: &Route,
        me: Id,
        counters: Arc<Counters>,
        budget: Arc<Budget>,
        local: bool,
        stop: CancellationToken,
    ) -> std::io::Result<Arc<Rpc>> {
        let sock = mdm_engine::net::udp_bind(route, addr).await?;
        let rpc = Arc::new(Rpc {
            sock,
            route: route.clone(),
            me,
            pending: Mutex::new(HashMap::new()),
            next_tid: AtomicU16::new(rand::random()),
            counters,
            budget,
            local,
            stop,
            serving: Mutex::new(None),
        });
        tokio::spawn(rpc.clone().receive());
        Ok(rpc)
    }

    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.sock.local_addr().ok()
    }

    pub fn local(&self) -> bool {
        self.local
    }

    pub fn route(&self) -> &Route {
        &self.route
    }

    /// Ends when this node is stopped: what was being asked for it ends with it.
    pub async fn stopped(&self) {
        self.stop.cancelled().await;
    }

    /// Our node id.
    pub fn me(&self) -> Id {
        self.me
    }

    /// Answers other nodes' queries from now on (`server`, with the nodes of `table`), or no
    /// longer (None: read-only again).
    pub fn serve(&self, serving: Option<Serving>) {
        *self.serving.lock().unwrap() = serving;
    }

    pub fn serving(&self) -> bool {
        self.serving.lock().unwrap().is_some()
    }

    /// Sends `q` to `to` and waits for its answer.
    pub async fn query(&self, to: SocketAddrV4, q: Query) -> Answer {
        if self.stop.is_cancelled() {
            return Err(QueryError::Stopped);
        }
        let (tid, rx) = self.register(to);
        let packet = krpc::encode_query(tid, &self.me, &q, !self.serving());
        let cost = packet.len() as u64 + UDP_OVERHEAD;
        // The reply paid for as guessed; the difference when it comes (`receive`).
        self.budget.take(cost + REPLY_GUESS).await;
        Counters::add(&self.counters.queries, 1);
        Counters::add(&self.counters.udp_out, cost);
        if let Err(e) = self.sock.send_to(&packet, to).await {
            self.pending.lock().unwrap().remove(&tid);
            return Err(QueryError::Io(e.to_string()));
        }
        let answer = tokio::select! {
            a = tokio::time::timeout(QUERY_TIMEOUT, rx) => a,
            _ = self.stop.cancelled() => {
                self.pending.lock().unwrap().remove(&tid);
                return Err(QueryError::Stopped);
            }
        };
        match answer {
            Ok(Ok(a)) => a,
            _ => {
                self.pending.lock().unwrap().remove(&tid);
                Counters::add(&self.counters.timeouts, 1);
                // The reply that didn't come wasn't received: its guess is given back.
                self.budget.charge_back(REPLY_GUESS);
                Err(QueryError::Timeout)
            }
        }
    }

    fn register(&self, to: SocketAddrV4) -> ([u8; 2], oneshot::Receiver<Answer>) {
        let (tx, rx) = oneshot::channel();
        let mut pending = self.pending.lock().unwrap();
        loop {
            let tid = self.next_tid.fetch_add(1, Ordering::Relaxed).to_be_bytes();
            if let std::collections::hash_map::Entry::Vacant(e) = pending.entry(tid) {
                e.insert(Pending { to, tx });
                return (tid, rx);
            }
        }
    }

    /// Hands a packet to the query it answers, or says it is another node's query.
    fn answer(&self, packet: &[u8], from: SocketAddr) -> Got {
        let Some(from) = krpc::v4(from) else {
            return Got::Other;
        };
        let (tid, answer) = match krpc::decode(packet, self.local) {
            Some(Incoming::Reply { tid, reply }) => (tid, Ok(reply)),
            Some(Incoming::Error { tid, code }) => (tid, Err(QueryError::Refused(code))),
            Some(Incoming::Query(asked)) => return Got::Asked(asked, from),
            None => return Got::Other,
        };
        let Ok(tid) = <[u8; 2]>::try_from(tid.as_slice()) else {
            return Got::Other;
        };
        let mut pending = self.pending.lock().unwrap();
        // Only from where the query went: anyone can send a packet with a guessed id.
        if !pending.get(&tid).is_some_and(|p| p.to == from) {
            return Got::Other;
        }
        let p = pending.remove(&tid).expect("checked");
        drop(pending);
        Counters::add(&self.counters.replies, 1);
        let _ = p.tx.send(answer);
        Got::Ours
    }

    /// Another node's query answered, while serving, if this second and the budget have room
    /// (else dropped: the node asks another).
    async fn answer_query(&self, asked: krpc::Asked, from: SocketAddrV4) {
        if !krpc::routable(&from, self.local) {
            return;
        }
        let Some((server, table)) = self.serving.lock().unwrap().clone() else {
            return;
        };
        match &asked.ask {
            krpc::Ask::GetPeers(_) => Counters::add(&self.counters.heard_get_peers, 1),
            krpc::Ask::AnnouncePeer { .. } => Counters::add(&self.counters.heard_announces, 1),
            _ => {}
        }
        if self.budget.over(2.0) || !server.room() {
            Counters::add(&self.counters.not_answered, 1);
            return;
        }
        let Some(packet) = server.answer(&asked, from, &table) else {
            return;
        };
        let cost = packet.len() as u64 + UDP_OVERHEAD;
        self.budget.charge(cost);
        Counters::add(&self.counters.udp_out, cost);
        Counters::add(&self.counters.answered, 1);
        let _ = self.sock.send_to(&packet, from).await;
    }

    async fn receive(self: Arc<Self>) {
        let mut buf = vec![0u8; 4096];
        loop {
            let got = tokio::select! {
                r = self.sock.recv_from(&mut buf) => r,
                _ = self.stop.cancelled() => break,
            };
            let (n, from) = match got {
                Ok(x) => x,
                // Windows reports an earlier send's ICMP "port unreachable" on the next
                // receive (WSAECONNRESET): nothing wrong with the socket.
                Err(_) => continue,
            };
            let wire = n as u64 + UDP_OVERHEAD;
            Counters::add(&self.counters.udp_in, wire);
            match self.answer(&buf[..n], from) {
                // Paid as guessed when its query went: the difference now.
                Got::Ours if wire >= REPLY_GUESS => self.budget.charge(wire - REPLY_GUESS),
                Got::Ours => self.budget.charge_back(REPLY_GUESS - wire),
                Got::Asked(asked, from) => {
                    self.budget.charge(wire);
                    self.answer_query(asked, from).await;
                }
                Got::Other => self.budget.charge(wire),
            }
        }
        // Whoever waits learns that it stopped.
        for (_, p) in self.pending.lock().unwrap().drain() {
            let _ = p.tx.send(Err(QueryError::Stopped));
        }
    }
}
