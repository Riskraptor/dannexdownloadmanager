//! A fake eD2k network for the tests and mdm-labserver (`--ed2k`), on 127.0.0.1: a server that
//! logs DDM in, names a file's sources and passes DDM's callback requests on; clients that have
//! the file (or some of its parts) and send it as real ones do (whole or zlib-packed blocks, after
//! a while in their queue, one block wrong once); and a client that downloads from DDM.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::net::tcp::OwnedWriteHalf;
use tokio::net::{TcpListener, TcpStream};

use crate::opcodes::*;
use crate::peer::msg::{Hello, Msg};
use crate::wire::{Packet, Put, deflate, read_packet, write_packet};
use crate::{CLIENT_NAME, Md4Hash, PART_SIZE, hash, server, tags};

/// A source the server names.
#[derive(Clone)]
pub enum Named {
    Direct(SocketAddrV4),
    /// A low ID: the client connects to DDM when DDM asks the server for its callback.
    Low(u32, Peer),
}

/// The server, listening; its address.
pub async fn server(named: Vec<Named>) -> SocketAddrV4 {
    server_on(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0), "", named)
        .await
        .unwrap()
}

/// The server on `bind`, `name` its name (none when empty), naming `named` for any file; its
/// address.
pub async fn server_on(
    bind: SocketAddrV4,
    name: &str,
    named: Vec<Named>,
) -> io::Result<SocketAddrV4> {
    let l = TcpListener::bind(bind).await?;
    let SocketAddr::V4(addr) = l.local_addr()? else {
        return Err(io::Error::other("not an IPv4 address"));
    };
    let name = name.to_owned();
    tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            tokio::spawn(server_session(s, name.clone(), named.clone()));
        }
    });
    Ok(addr)
}

async fn server_session(s: TcpStream, name: String, named: Vec<Named>) -> io::Result<()> {
    let (mut rd, mut wr) = s.into_split();
    let login = read_packet(&mut rd).await?;
    if login.opcode != OP_LOGINREQUEST {
        return Ok(());
    }
    let mut r = login.reader();
    r.hash()?;
    r.u32()?;
    let port = r.u16()?;
    let list = tags::read_list(&mut r)?;
    if tags::find_str(&list, CT_NAME) != Some(CLIENT_NAME) {
        return Ok(());
    }
    write_packet(
        &mut wr,
        &server::fake::message("Welcome to the test server"),
    )
    .await?;
    // A high ID: DDM takes connections (and asks low-ID clients to call back).
    write_packet(&mut wr, &server::fake::id_change([127, 0, 0, 1])).await?;
    if !name.is_empty() {
        write_packet(&mut wr, &server::fake::ident(&name)).await?;
    }
    loop {
        let p = read_packet(&mut rd).await?;
        match p.opcode {
            OP_GETSOURCES => {
                let hash = p.reader().hash()?;
                let mut b = Vec::new();
                b.put_hash(&hash);
                b.put_u8(named.len() as u8);
                for n in &named {
                    match n {
                        Named::Direct(a) => {
                            b.extend_from_slice(&a.ip().octets());
                            b.put_u16(a.port());
                        }
                        Named::Low(id, _) => {
                            b.put_u32(*id);
                            b.put_u16(4662);
                        }
                    }
                }
                write_packet(&mut wr, &Packet::edonkey(OP_FOUNDSOURCES, b)).await?;
            }
            OP_CALLBACKREQUEST => {
                let id = p.reader().u32()?;
                let low = named.iter().find_map(|n| match n {
                    Named::Low(i, peer) if *i == id => Some(peer.clone()),
                    _ => None,
                });
                if let Some(peer) = low {
                    let to = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
                    tokio::spawn(async move {
                        if let Ok(s) = TcpStream::connect(to).await {
                            let _ = peer.serve(s, true).await;
                        }
                    });
                }
            }
            _ => {}
        }
    }
}

/// A client with the file.
#[derive(Clone)]
pub struct Peer {
    pub data: Arc<Vec<u8>>,
    pub hash: Md4Hash,
    pub hashes: Vec<Md4Hash>,
    pub user_hash: Md4Hash,
    pub port: u16,
    /// Its client ID: its address, or a low ID.
    pub id: u32,
    /// The parts it has; None: all.
    pub parts: Option<Vec<bool>>,
    /// Its blocks zlib-packed.
    pub compress: bool,
    /// Its queue: the place it tells, then the wait before the slot.
    pub queue: Option<(u32, Duration)>,
    /// A block of this part sent wrong, while the flag is up (once).
    pub corrupt: Option<(usize, Arc<AtomicBool>)>,
    /// A wait after each packet of data (a slow client).
    pub pace: Duration,
    pub sent: Arc<AtomicU64>,
    /// The name in the hello DDM sent it.
    pub met: Arc<Mutex<Option<String>>>,
}

impl Peer {
    pub fn new(data: Arc<Vec<u8>>) -> Peer {
        let mut h = hash::Hasher::default();
        h.update(&data);
        let fh = h.finish();
        Peer {
            data,
            hash: fh.root,
            hashes: fh.parts,
            user_hash: crate::new_user_hash(),
            port: 0,
            id: u32::from_le_bytes([127, 0, 0, 1]),
            parts: None,
            compress: false,
            queue: None,
            corrupt: None,
            pace: Duration::ZERO,
            sent: Arc::new(AtomicU64::new(0)),
            met: Arc::new(Mutex::new(None)),
        }
    }

    /// The bytes of data it sent.
    pub fn sent(&self) -> u64 {
        self.sent.load(Ordering::Relaxed)
    }

    /// The name DDM's hello gave it.
    pub fn met(&self) -> Option<String> {
        self.met.lock().unwrap().clone()
    }

    /// Takes connections; its address.
    pub async fn listen(mut self) -> SocketAddrV4 {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let SocketAddr::V4(addr) = l.local_addr().unwrap() else {
            unreachable!()
        };
        self.port = addr.port();
        tokio::spawn(async move {
            while let Ok((s, _)) = l.accept().await {
                let me = self.clone();
                tokio::spawn(async move { me.serve(s, false).await });
            }
        });
        addr
    }

    fn hello(&self) -> Hello {
        Hello {
            user_hash: self.user_hash,
            client_id: self.id,
            port: self.port,
            name: "test client".into(),
            misc1: MISC1,
            misc2: MISC2,
            server: SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0),
        }
    }

    /// One connection: the hellos (`initiator`: it called), then DDM's questions answered.
    pub async fn serve(&self, s: TcpStream, initiator: bool) -> io::Result<()> {
        let (mut rd, mut wr) = s.into_split();
        let put = |m: Msg| m.packet(false);
        if initiator {
            write_packet(&mut wr, &put(Msg::Hello(self.hello()))).await?;
        }
        let theirs = match Msg::parse(&read_packet(&mut rd).await?)? {
            Msg::Hello(h) if !initiator => h,
            Msg::HelloAnswer(h) if initiator => h,
            _ => return Ok(()),
        };
        *self.met.lock().unwrap() = Some(theirs.name);
        if !initiator {
            write_packet(&mut wr, &put(Msg::HelloAnswer(self.hello()))).await?;
        }
        loop {
            let m = Msg::parse(&read_packet(&mut rd).await?)?;
            match m {
                Msg::RequestFileName(h) | Msg::SetReqFileId(h) if h != self.hash => {
                    write_packet(&mut wr, &put(Msg::NoFile(h))).await?;
                }
                Msg::RequestFileName(h) => {
                    let name = "test.bin".into();
                    write_packet(&mut wr, &put(Msg::FileName { hash: h, name })).await?;
                }
                Msg::SetReqFileId(h) => {
                    let parts = self.parts.clone();
                    write_packet(&mut wr, &put(Msg::FileStatus { hash: h, parts })).await?;
                }
                Msg::HashSetRequest(h) => {
                    let hashes = self.hashes.clone();
                    write_packet(&mut wr, &put(Msg::HashSet { hash: h, hashes })).await?;
                }
                Msg::StartUpload(_) => {
                    if let Some((rank, wait)) = self.queue {
                        write_packet(&mut wr, &put(Msg::QueueRank(rank))).await?;
                        tokio::time::sleep(wait).await;
                    }
                    write_packet(&mut wr, &put(Msg::AcceptUpload)).await?;
                }
                Msg::RequestParts { blocks, .. } => {
                    for (s, e) in blocks {
                        self.send_block(&mut wr, s, e).await?;
                    }
                }
                _ => {}
            }
        }
    }

    async fn send_block(&self, wr: &mut OwnedWriteHalf, start: u64, end: u64) -> io::Result<()> {
        let mut bytes = self.data[start as usize..end as usize].to_vec();
        if let Some((part, once)) = &self.corrupt
            && (start / PART_SIZE) as usize == *part
            && once.swap(false, Ordering::SeqCst)
        {
            bytes.iter_mut().take(64).for_each(|b| *b ^= 0xFF);
        }
        let hash = self.hash;
        if self.compress {
            let packed = deflate(&bytes);
            for chunk in packed.chunks(10 * 1024) {
                let m = Msg::CompressedPart {
                    hash,
                    start,
                    packed: packed.len() as u32,
                    data: chunk.to_vec(),
                };
                write_packet(wr, &m.packet(false)).await?;
                tokio::time::sleep(self.pace).await;
            }
        } else {
            for (i, chunk) in bytes.chunks(10 * 1024).enumerate() {
                let m = Msg::SendingPart {
                    hash,
                    start: start + (i * 10 * 1024) as u64,
                    data: chunk.to_vec(),
                };
                write_packet(wr, &m.packet(false)).await?;
                tokio::time::sleep(self.pace).await;
            }
        }
        self.sent.fetch_add(end - start, Ordering::Relaxed);
        Ok(())
    }
}

/// A client downloading from DDM at `ddm`: it asks about the file, for a slot and for one block;
/// the parts DDM said it has, and the block's bytes.
pub async fn fetch_from(
    ddm: SocketAddrV4,
    hash: Md4Hash,
    block: (u64, u64),
) -> io::Result<(Option<Vec<bool>>, Vec<u8>)> {
    let s = TcpStream::connect(ddm).await?;
    let (mut rd, mut wr) = s.into_split();
    let me = Peer::new(Arc::new(Vec::new()));
    let send = |m: Msg| m.packet(false);
    write_packet(&mut wr, &send(Msg::Hello(me.hello()))).await?;
    write_packet(&mut wr, &send(Msg::RequestFileName(hash))).await?;
    write_packet(&mut wr, &send(Msg::SetReqFileId(hash))).await?;
    write_packet(&mut wr, &send(Msg::StartUpload(Some(hash)))).await?;
    let mut status = None;
    let mut got = Vec::new();
    loop {
        match Msg::parse(&read_packet(&mut rd).await?)? {
            Msg::FileStatus { parts, .. } => status = Some(parts),
            Msg::AcceptUpload => {
                let blocks = vec![block];
                write_packet(&mut wr, &send(Msg::RequestParts { hash, blocks })).await?;
            }
            Msg::NoFile(_) => return Err(io::Error::other("DDM says it hasn't the file")),
            Msg::SendingPart { start, data, .. } => {
                assert_eq!(start, block.0 + got.len() as u64);
                got.extend(data);
                if got.len() as u64 >= block.1 - block.0 {
                    write_packet(&mut wr, &send(Msg::EndOfDownload)).await?;
                    break;
                }
            }
            _ => {}
        }
    }
    let status = status.ok_or_else(|| io::Error::other("no part list came"))?;
    Ok((status, got))
}
