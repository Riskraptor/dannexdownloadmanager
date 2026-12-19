//! The server protocol (TCP, 0xE3): the login (DDM's user hash, its port, its name and what it can
//! do), the files offered (only those being downloaded), a file's sources asked by its hash, a
//! low-ID client asked to call back; and the session that keeps one server for the client,
//! trying the list in turn.

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use mdm_engine::dns;
use tokio::sync::mpsc;

use crate::client::{Config, Inner, ToServer};
use crate::link::ServerAddr;
use crate::opcodes::*;
use crate::tags::{self, Tag};
use crate::view::ServerView;
use crate::wire::{Packet, Put, Reader, write_packet};
use crate::{Md4Hash, peer};

/// A source a server named: a client's address, or a low ID (reachable only by a callback).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Found {
    Direct(SocketAddrV4),
    Low(u32),
}

impl Found {
    /// A client ID and port as servers and hellos give them: an ID under `LOW_ID_LIMIT` is a low
    /// one, any other the client's IPv4 address (its bytes in order).
    pub fn of(id: [u8; 4], port: u16) -> Found {
        let n = u32::from_le_bytes(id);
        if n < LOW_ID_LIMIT {
            Found::Low(n)
        } else {
            Found::Direct(SocketAddrV4::new(Ipv4Addr::from(id), port))
        }
    }
}

/// What a server sends.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FromServer {
    Message(String),
    IdChange {
        id: u32,
        flags: u32,
    },
    Status {
        users: u32,
        files: u32,
    },
    Ident {
        name: String,
    },
    Servers(Vec<SocketAddrV4>),
    Sources {
        hash: Md4Hash,
        found: Vec<Found>,
    },
    /// A client wants DDM (low ID) to connect to it.
    CallbackRequested(SocketAddrV4),
    CallbackFailed,
    Reject,
    Other(u8),
}

pub(crate) fn login(user_hash: &Md4Hash, port: u16, name: &str) -> Packet {
    let mut b = Vec::new();
    b.put_hash(user_hash);
    b.put_u32(0);
    b.put_u16(port);
    let flags = SRVCAP_ZLIB | SRVCAP_NEWTAGS | SRVCAP_UNICODE | SRVCAP_LARGEFILES;
    tags::write_list(
        &mut b,
        &[
            Tag::string(CT_NAME, name),
            Tag::int(CT_VERSION, EDONKEY_VERSION),
            Tag::int(CT_PORT, port.into()),
            Tag::int(CT_SERVER_FLAGS, flags),
        ],
    );
    Packet::edonkey(OP_LOGINREQUEST, b)
}

/// One file offered: its hash, name and size.
pub(crate) struct Offered {
    pub hash: Md4Hash,
    pub name: String,
    pub size: u64,
}

pub(crate) fn offer(files: &[Offered], id: u32, port: u16) -> Packet {
    let mut b = Vec::new();
    b.put_u32(files.len() as u32);
    for f in files {
        b.put_hash(&f.hash);
        b.put_u32(id);
        b.put_u16(port);
        let mut list = vec![
            Tag::string(FT_FILENAME, &f.name),
            Tag::int(FT_FILESIZE, f.size as u32),
        ];
        if f.size > u32::MAX as u64 {
            list.push(Tag::int(FT_FILESIZE_HI, (f.size >> 32) as u32));
        }
        tags::write_list(&mut b, &list);
    }
    Packet::edonkey(OP_OFFERFILES, b)
}

pub(crate) fn get_sources(hash: &Md4Hash, size: u64) -> Packet {
    let mut b = Vec::new();
    b.put_hash(hash);
    if size <= u32::MAX as u64 {
        b.put_u32(size as u32);
    } else {
        b.put_u32(0);
        b.put_u64(size);
    }
    Packet::edonkey(OP_GETSOURCES, b)
}

pub(crate) fn callback(id: u32) -> Packet {
    Packet::edonkey(OP_CALLBACKREQUEST, id.to_le_bytes().to_vec())
}

fn ipv4(r: &mut Reader<'_>) -> io::Result<[u8; 4]> {
    Ok(r.bytes(4)?.try_into().expect("4"))
}

pub(crate) fn parse(p: &Packet) -> io::Result<FromServer> {
    if p.proto != crate::wire::PROT_EDONKEY {
        return Ok(FromServer::Other(p.opcode));
    }
    let mut r = p.reader();
    Ok(match p.opcode {
        OP_SERVERMESSAGE => FromServer::Message(r.string()?),
        OP_IDCHANGE => {
            let id = r.u32()?;
            let flags = if r.remaining() >= 4 { r.u32()? } else { 0 };
            FromServer::IdChange { id, flags }
        }
        OP_SERVERSTATUS => FromServer::Status {
            users: r.u32()?,
            files: r.u32()?,
        },
        OP_SERVERIDENT => {
            r.hash()?;
            ipv4(&mut r)?;
            r.u16()?;
            let list = tags::read_list(&mut r)?;
            FromServer::Ident {
                name: tags::find_str(&list, ST_SERVERNAME)
                    .unwrap_or_default()
                    .to_owned(),
            }
        }
        OP_SERVERLIST => {
            let n = r.u8()?;
            let mut servers = Vec::new();
            for _ in 0..n {
                let ip = ipv4(&mut r)?;
                let port = r.u16()?;
                servers.push(SocketAddrV4::new(Ipv4Addr::from(ip), port));
            }
            FromServer::Servers(servers)
        }
        OP_FOUNDSOURCES | OP_FOUNDSOURCES_OBFU => {
            let hash = r.hash()?;
            let n = r.u8()?;
            let mut found = Vec::new();
            for _ in 0..n {
                let id = ipv4(&mut r)?;
                let port = r.u16()?;
                if p.opcode == OP_FOUNDSOURCES_OBFU {
                    let options = r.u8()?;
                    if options & 0x80 != 0 {
                        r.hash()?;
                    }
                }
                let f = Found::of(id, port);
                if !found.contains(&f) {
                    found.push(f);
                }
            }
            FromServer::Sources { hash, found }
        }
        OP_CALLBACKREQUESTED => {
            let ip = ipv4(&mut r)?;
            let port = r.u16()?;
            FromServer::CallbackRequested(SocketAddrV4::new(Ipv4Addr::from(ip), port))
        }
        OP_CALLBACK_FAIL => FromServer::CallbackFailed,
        OP_REJECT => FromServer::Reject,
        other => FromServer::Other(other),
    })
}

/// The server session: the list tried in turn while any download runs.
pub(crate) async fn run(inner: Arc<Inner>, mut rx: mpsc::UnboundedReceiver<ToServer>) {
    // The port the login tells: the listener's, once it has one.
    if inner.cfg().listen {
        let mut ready = inner.listened.subscribe();
        let _ = tokio::time::timeout(Duration::from_secs(2), ready.wait_for(|v| *v)).await;
    }
    let mut turn = 0usize;
    let mut failed_in_a_row = 0usize;
    loop {
        if inner.stop.is_cancelled() {
            return;
        }
        let servers = inner.cfg().servers;
        if inner.downloads.lock().unwrap().is_empty() || servers.is_empty() {
            *inner.server.lock().unwrap() = None;
            for dl in inner.all_downloads() {
                dl.set_no_servers(servers.is_empty());
            }
            idle(&inner, &mut rx, Duration::from_secs(30)).await;
            continue;
        }
        let server = servers[turn % servers.len()].clone();
        turn += 1;
        match session(&inner, &server, &mut rx).await {
            Ok(()) => failed_in_a_row = 0,
            Err(e) => {
                failed_in_a_row += 1;
                tracing::info!("ed2k: server {server}: {e}");
                inner.tell_all(&format!("Server {server}: {e}"));
            }
        }
        inner.id.store(0, Ordering::Relaxed);
        inner.server_ip.store(0, Ordering::Relaxed);
        inner.server_port.store(0, Ordering::Relaxed);
        if let Some(v) = inner.server.lock().unwrap().as_mut() {
            v.connected = false;
        }
        // A whole round and none took DDM: a pause before the next.
        if failed_in_a_row >= servers.len() {
            failed_in_a_row = 0;
            idle(&inner, &mut rx, inner.timings().server_retry).await;
        }
    }
}

/// Waits for `wait`, a download or a change of servers, or the end; commands meanwhile are
/// dropped (they are asked again once logged in).
async fn idle(inner: &Inner, rx: &mut mpsc::UnboundedReceiver<ToServer>, wait: Duration) {
    let until = tokio::time::sleep(wait);
    tokio::pin!(until);
    loop {
        tokio::select! {
            () = &mut until => return,
            () = inner.wake.notified() => return,
            () = inner.stop.cancelled() => return,
            cmd = rx.recv() => match cmd {
                None => return,
                Some(ToServer::Sources(_)) => return,
                Some(_) => {}
            },
        }
    }
}

/// A server's (or a link's own source's) IPv4 address, its name looked up as the settings say:
/// the DNS chosen, through the network adapter chosen.
pub(crate) async fn resolve(server: &ServerAddr, cfg: &Config) -> io::Result<SocketAddrV4> {
    let found = dns::lookup(&cfg.dns, &server.host, server.port, &[], &cfg.route).await;
    found
        .map_err(io::Error::other)?
        .into_iter()
        .find_map(|ip| match ip {
            IpAddr::V4(v4) => Some(SocketAddrV4::new(v4, server.port)),
            IpAddr::V6(_) => None,
        })
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no IPv4 address"))
}

/// One server: logged in, then kept until it goes, the servers change, no download runs or the
/// client ends.
async fn session(
    inner: &Arc<Inner>,
    server: &ServerAddr,
    rx: &mut mpsc::UnboundedReceiver<ToServer>,
) -> io::Result<()> {
    let cfg = inner.cfg();
    let t = cfg.timings.clone();
    let addr = tokio::time::timeout(t.connect, resolve(server, &cfg))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "its name didn't resolve"))??;
    *inner.server.lock().unwrap() = Some(ServerView {
        addr: SocketAddr::V4(addr),
        name: server.to_string(),
        connected: false,
        low_id: false,
        users: 0,
        files: 0,
    });
    let stream = peer::connect(SocketAddr::V4(addr), &cfg.route, t.connect).await?;
    let (rd, mut wr) = stream.into_split();
    let mut packets = peer::reader(rd);
    let port = inner.port.load(Ordering::Relaxed);
    write_packet(&mut wr, &login(&cfg.user_hash, port, &cfg.name)).await?;

    // The login's answer: the client ID, with messages and the server's status around it.
    let deadline = tokio::time::Instant::now() + t.answer;
    let (id, flags) = loop {
        let p = tokio::time::timeout_at(deadline, packets.recv())
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "no answer to the login"))?
            .ok_or_else(|| io::Error::new(io::ErrorKind::ConnectionAborted, "it hung up"))??;
        match parse(&p)? {
            FromServer::IdChange { id, flags } => break (id, flags),
            FromServer::Reject => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "it refused the login",
                ));
            }
            other => noted(inner, other),
        }
    };
    let low = id < LOW_ID_LIMIT;
    inner.id.store(id, Ordering::Relaxed);
    inner
        .server_ip
        .store(u32::from_le_bytes(addr.ip().octets()), Ordering::Relaxed);
    inner.server_port.store(addr.port(), Ordering::Relaxed);
    let large = flags & SRV_TCPFLG_LARGEFILES != 0;
    if let Some(v) = inner.server.lock().unwrap().as_mut() {
        v.connected = true;
        v.low_id = low;
    }
    let name = inner
        .server
        .lock()
        .unwrap()
        .as_ref()
        .map(|v| v.name.clone())
        .unwrap_or_default();
    tracing::info!("ed2k: logged in to {name:?} ({addr}), low id: {low}");
    inner.tell_all(&format!(
        "Logged in to the server {name} ({addr}), {}",
        if low {
            "with a low ID: only clients that take connections can send"
        } else {
            "with a high ID"
        }
    ));
    for dl in inner.all_downloads() {
        dl.set_no_servers(false);
    }

    let mut asked: HashMap<Md4Hash, Instant> = HashMap::new();
    send_offer(inner, &mut wr, id, port).await?;
    for dl in inner.all_downloads() {
        if dl.size() > u32::MAX as u64 && !large {
            dl.event(
                "The server doesn't know files over 4 GB: its sources come from others".into(),
            );
            continue;
        }
        write_packet(&mut wr, &get_sources(&dl.hash(), dl.size())).await?;
        asked.insert(dl.hash(), Instant::now());
    }

    let mut tick = tokio::time::interval(Duration::from_secs(10));
    let mut idle_ticks = 0u32;
    loop {
        tokio::select! {
            p = packets.recv() => {
                let p = p.ok_or_else(|| {
                    io::Error::new(io::ErrorKind::ConnectionAborted, "it closed the connection")
                })??;
                match parse(&p)? {
                    FromServer::Sources { hash, found } => {
                        if let Some(dl) = inner.download(&hash) {
                            dl.add_found(&found, "the server");
                        }
                    }
                    FromServer::CallbackRequested(at) => {
                        peer::call(inner.clone(), SocketAddr::V4(at));
                    }
                    FromServer::Reject => {
                        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "it refused a request"));
                    }
                    other => noted(inner, other),
                }
            }
            cmd = rx.recv() => match cmd {
                None => return Ok(()),
                Some(ToServer::Sources(hash)) => {
                    let recent = asked.get(&hash).is_some_and(|at| at.elapsed() < Duration::from_secs(60));
                    if let Some(dl) = inner.download(&hash).filter(|_| !recent)
                        && (dl.size() <= u32::MAX as u64 || large)
                    {
                        write_packet(&mut wr, &get_sources(&hash, dl.size())).await?;
                        asked.insert(hash, Instant::now());
                    }
                }
                Some(ToServer::Offer) => send_offer(inner, &mut wr, id, port).await?,
                Some(ToServer::Callback(low)) => {
                    if !low_id(id) {
                        write_packet(&mut wr, &callback(low)).await?;
                    }
                }
            },
            () = inner.wake.notified() => {
                if !inner.cfg().servers.contains(server) {
                    return Ok(());
                }
            }
            _ = tick.tick() => {
                if inner.downloads.lock().unwrap().is_empty() {
                    idle_ticks += 1;
                    // Nothing to download for a minute: logged out.
                    if idle_ticks >= 6 {
                        return Ok(());
                    }
                    continue;
                }
                idle_ticks = 0;
                for dl in inner.all_downloads() {
                    let due = asked.get(&dl.hash()).is_none_or(|at| at.elapsed() >= t.sources_again);
                    if due && !dl.done() && (dl.size() <= u32::MAX as u64 || large) {
                        write_packet(&mut wr, &get_sources(&dl.hash(), dl.size())).await?;
                        asked.insert(dl.hash(), Instant::now());
                    }
                }
            }
            () = inner.stop.cancelled() => return Ok(()),
        }
    }
}

fn low_id(id: u32) -> bool {
    id < LOW_ID_LIMIT
}

/// The files offered: those being downloaded, when DDM shares (an upload limit).
async fn send_offer(
    inner: &Inner,
    wr: &mut tokio::net::tcp::OwnedWriteHalf,
    id: u32,
    port: u16,
) -> io::Result<()> {
    // Only files with a checked part: the rest has nothing to give yet.
    let files: Vec<Offered> = if inner.sharing() {
        inner
            .all_downloads()
            .iter()
            .filter(|d| d.shares_any())
            .map(|d| Offered {
                hash: d.hash(),
                name: d.name(),
                size: d.size(),
            })
            .collect()
    } else {
        Vec::new()
    };
    write_packet(wr, &offer(&files, id, port)).await
}

/// What a server said besides the sources: its messages to the log, its status and name to the
/// view, the servers it knows (not used: DDM keeps the person's list).
fn noted(inner: &Inner, said: FromServer) {
    match said {
        FromServer::Message(text) => {
            for line in text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .take(4)
            {
                tracing::info!("ed2k: server says: {line}");
                inner.tell_all(&format!("The server says: {line}"));
            }
        }
        FromServer::Status { users, files } => {
            if let Some(v) = inner.server.lock().unwrap().as_mut() {
                v.users = users;
                v.files = files;
            }
        }
        FromServer::Ident { name } if !name.trim().is_empty() => {
            if let Some(v) = inner.server.lock().unwrap().as_mut() {
                v.name = name.trim().to_owned();
            }
        }
        _ => {}
    }
}

/// What a fake server sends, for the tests.
#[cfg(any(test, feature = "lab"))]
pub(crate) mod fake {
    use super::*;

    pub fn id_change(id: [u8; 4]) -> Packet {
        let mut b = id.to_vec();
        b.put_u32(SRV_TCPFLG_LARGEFILES);
        Packet::edonkey(OP_IDCHANGE, b)
    }

    pub fn message(text: &str) -> Packet {
        let mut b = Vec::new();
        b.put_string(text);
        Packet::edonkey(OP_SERVERMESSAGE, b)
    }

    /// The server's name (and its address, which DDM doesn't read).
    pub fn ident(name: &str) -> Packet {
        let mut b = Vec::new();
        b.put_hash(&[0; 16]);
        b.extend_from_slice(&[127, 0, 0, 1]);
        b.put_u16(0);
        tags::write_list(&mut b, &[Tag::string(ST_SERVERNAME, name)]);
        Packet::edonkey(OP_SERVERIDENT, b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::bad;

    #[test]
    fn login_says_who_and_what() {
        let p = login(&[5; 16], 4662, "Dannex Download Manager");
        assert_eq!(p.opcode, OP_LOGINREQUEST);
        let mut r = p.reader();
        assert_eq!(r.hash().unwrap(), [5; 16]);
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u16().unwrap(), 4662);
        let list = tags::read_list(&mut r).unwrap();
        assert_eq!(
            tags::find_str(&list, CT_NAME),
            Some("Dannex Download Manager")
        );
        assert_eq!(tags::find_int(&list, CT_VERSION), Some(0x3C));
        let flags = tags::find_int(&list, CT_SERVER_FLAGS).unwrap() as u32;
        assert!(flags & SRVCAP_LARGEFILES != 0 && flags & SRVCAP_ZLIB != 0);
    }

    #[test]
    fn sources_are_asked_with_the_size_large_or_not() {
        let small = get_sources(&[1; 16], 1000);
        assert_eq!(small.payload.len(), 20);
        let large = get_sources(&[1; 16], 5 << 30);
        let mut r = large.reader();
        r.hash().unwrap();
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u64().unwrap(), 5 << 30);
    }

    #[test]
    fn found_sources_tell_low_ids_apart() {
        let mut b = Vec::new();
        b.put_hash(&[2; 16]);
        b.put_u8(3);
        b.extend_from_slice(&[10, 0, 0, 7]);
        b.put_u16(4662);
        b.extend_from_slice(&1234u32.to_le_bytes());
        b.put_u16(4662);
        b.extend_from_slice(&[10, 0, 0, 7]);
        b.put_u16(4662);
        let p = Packet::edonkey(OP_FOUNDSOURCES, b);
        assert_eq!(
            parse(&p).unwrap(),
            FromServer::Sources {
                hash: [2; 16],
                found: vec![
                    Found::Direct("10.0.0.7:4662".parse().unwrap()),
                    Found::Low(1234),
                ],
            }
        );
    }

    #[test]
    fn the_rest_of_what_servers_say() {
        assert_eq!(
            parse(&fake::message("welcome\nhave fun")).unwrap(),
            FromServer::Message("welcome\nhave fun".into())
        );
        let FromServer::IdChange { id, flags } = parse(&fake::id_change([127, 0, 0, 1])).unwrap()
        else {
            panic!()
        };
        assert!(id >= LOW_ID_LIMIT && flags & SRV_TCPFLG_LARGEFILES != 0);
        let old = Packet::edonkey(OP_IDCHANGE, 77u32.to_le_bytes().to_vec());
        assert_eq!(
            parse(&old).unwrap(),
            FromServer::IdChange { id: 77, flags: 0 }
        );
        let mut s = Vec::new();
        s.put_u32(10);
        s.put_u32(20);
        assert_eq!(
            parse(&Packet::edonkey(OP_SERVERSTATUS, s)).unwrap(),
            FromServer::Status {
                users: 10,
                files: 20
            }
        );
        assert!(parse(&Packet::edonkey(OP_SERVERSTATUS, vec![1])).is_err());
        let o = offer(
            &[Offered {
                hash: [1; 16],
                name: "a".into(),
                size: 5 << 30,
            }],
            9,
            10,
        );
        let mut r = o.reader();
        assert_eq!(r.u32().unwrap(), 1);
        r.hash().unwrap();
        assert_eq!((r.u32().unwrap(), r.u16().unwrap()), (9, 10));
        let list = tags::read_list(&mut r).unwrap();
        // 5 GiB: 0x1_4000_0000, in two halves.
        assert_eq!(tags::find_int(&list, FT_FILESIZE), Some(0x4000_0000));
        assert_eq!(tags::find_int(&list, FT_FILESIZE_HI), Some(1));
        assert!(bad("x").kind() == io::ErrorKind::InvalidData);
    }
}
