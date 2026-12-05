//! The client-to-client messages DDM sends and reads (TCP, 0xE3 and eMule's 0xC5): the hello and
//! its answer, a file's name, parts and hashes asked and told, an upload slot asked, given or a
//! place in the queue, blocks asked and sent (whole or zlib-compressed).

use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};

use crate::opcodes::*;
use crate::tags::{self, Tag};
use crate::wire::{PROT_EDONKEY, PROT_EMULE, Packet, Put, Reader};
use crate::{Md4Hash, hash};

/// A hello (or its answer): who the client is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hello {
    pub user_hash: Md4Hash,
    pub client_id: u32,
    pub port: u16,
    pub name: String,
    /// eMule's options (CT_EMULE_MISCOPTIONS1, 2): what it can do.
    pub misc1: u32,
    pub misc2: u32,
    /// The server it is logged in to (0.0.0.0:0 when none).
    pub server: SocketAddrV4,
}

impl Hello {
    /// It handles files over 4 GB (the 64-bit messages).
    pub fn large_files(&self) -> bool {
        self.misc2 & (1 << 4) != 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Msg {
    Hello(Hello),
    HelloAnswer(Hello),
    /// eMule's older handshake extension, answered with an empty one.
    EmuleInfo,
    RequestFileName(Md4Hash),
    FileName {
        hash: Md4Hash,
        name: String,
    },
    NoFile(Md4Hash),
    SetReqFileId(Md4Hash),
    /// The parts it has; None: all of them (a complete file).
    FileStatus {
        hash: Md4Hash,
        parts: Option<Vec<bool>>,
    },
    HashSetRequest(Md4Hash),
    HashSet {
        hash: Md4Hash,
        hashes: Vec<Md4Hash>,
    },
    StartUpload(Option<Md4Hash>),
    AcceptUpload,
    QueueRank(u32),
    CancelTransfer,
    OutOfParts,
    EndOfDownload,
    /// Up to three blocks `[start, end)`; empty ones left out.
    RequestParts {
        hash: Md4Hash,
        blocks: Vec<(u64, u64)>,
    },
    SendingPart {
        hash: Md4Hash,
        start: u64,
        data: Vec<u8>,
    },
    /// A piece of a block's zlib stream: the block's start, the stream's whole length.
    CompressedPart {
        hash: Md4Hash,
        start: u64,
        packed: u32,
        data: Vec<u8>,
    },
    Other {
        proto: u8,
        opcode: u8,
    },
}

/// The hello's body as both ways share it (the hello itself starts with the hash's length).
fn hello_body(h: &Hello) -> Vec<u8> {
    let mut b = Vec::new();
    b.put_hash(&h.user_hash);
    b.put_u32(h.client_id);
    b.put_u16(h.port);
    tags::write_list(
        &mut b,
        &[
            Tag::string(CT_NAME, &h.name),
            Tag::int(CT_VERSION, EDONKEY_VERSION),
            Tag::int(CT_PORT, h.port.into()),
            Tag::int(CT_EMULE_MISCOPTIONS1, h.misc1),
            Tag::int(CT_EMULE_MISCOPTIONS2, h.misc2),
        ],
    );
    b.extend_from_slice(&h.server.ip().octets());
    b.put_u16(h.server.port());
    b
}

fn read_hello(r: &mut Reader<'_>) -> io::Result<Hello> {
    let user_hash = r.hash()?;
    let client_id = r.u32()?;
    let port = r.u16()?;
    let list = tags::read_list(r)?;
    // The server's address: some clients leave it out.
    let server = if r.remaining() >= 6 {
        let ip: [u8; 4] = r.bytes(4)?.try_into().expect("4");
        SocketAddrV4::new(Ipv4Addr::from(ip), r.u16()?)
    } else {
        SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)
    };
    Ok(Hello {
        user_hash,
        client_id,
        port,
        name: tags::find_str(&list, CT_NAME)
            .unwrap_or_default()
            .to_owned(),
        misc1: tags::find_int(&list, CT_EMULE_MISCOPTIONS1).unwrap_or(0) as u32,
        misc2: tags::find_int(&list, CT_EMULE_MISCOPTIONS2).unwrap_or(0) as u32,
        server,
    })
}

/// Bits, lowest first in each byte.
fn bits(parts: &[bool]) -> Vec<u8> {
    let mut out = vec![0u8; parts.len().div_ceil(8)];
    for (i, has) in parts.iter().enumerate() {
        if *has {
            out[i / 8] |= 1 << (i % 8);
        }
    }
    out
}

impl Msg {
    /// The packet; `large`: the peer takes the 64-bit messages (needed past 4 GB).
    pub fn packet(&self, large: bool) -> Packet {
        let ed = |op: u8, b: Vec<u8>| Packet::edonkey(op, b);
        let hash_only = |op: u8, h: &Md4Hash| Packet::edonkey(op, h.to_vec());
        match self {
            Msg::Hello(h) => {
                let mut b = vec![16];
                b.extend(hello_body(h));
                ed(OP_HELLO, b)
            }
            Msg::HelloAnswer(h) => ed(OP_HELLOANSWER, hello_body(h)),
            Msg::EmuleInfo => Packet::emule(OP_EMULEINFOANSWER, vec![0x00, 0x01, 0, 0, 0, 0]),
            Msg::RequestFileName(h) => hash_only(OP_REQUESTFILENAME, h),
            Msg::FileName { hash, name } => {
                let mut b = hash.to_vec();
                b.put_string(name);
                ed(OP_REQFILENAMEANSWER, b)
            }
            Msg::NoFile(h) => hash_only(OP_FILEREQANSNOFIL, h),
            Msg::SetReqFileId(h) => hash_only(OP_SETREQFILEID, h),
            Msg::FileStatus { hash, parts } => {
                let mut b = hash.to_vec();
                match parts {
                    None => b.put_u16(0),
                    Some(p) => {
                        b.put_u16(p.len() as u16);
                        b.extend(bits(p));
                    }
                }
                ed(OP_FILESTATUS, b)
            }
            Msg::HashSetRequest(h) => hash_only(OP_HASHSETREQUEST, h),
            Msg::HashSet { hash, hashes } => {
                let mut b = hash.to_vec();
                b.put_u16(hashes.len() as u16);
                for h in hashes {
                    b.put_hash(h);
                }
                ed(OP_HASHSETANSWER, b)
            }
            Msg::StartUpload(h) => ed(OP_STARTUPLOADREQ, h.map(|h| h.to_vec()).unwrap_or_default()),
            Msg::AcceptUpload => ed(OP_ACCEPTUPLOADREQ, Vec::new()),
            Msg::QueueRank(r) => ed(OP_QUEUERANK, r.to_le_bytes().to_vec()),
            Msg::CancelTransfer => ed(OP_CANCELTRANSFER, Vec::new()),
            Msg::OutOfParts => ed(OP_OUTOFPARTREQS, Vec::new()),
            Msg::EndOfDownload => ed(OP_END_OF_DOWNLOAD, Vec::new()),
            Msg::RequestParts { hash, blocks } => {
                let mut b = hash.to_vec();
                let three: Vec<(u64, u64)> = (0..3)
                    .map(|i| blocks.get(i).copied().unwrap_or((0, 0)))
                    .collect();
                let wide = large || three.iter().any(|(_, e)| *e > u32::MAX as u64);
                if wide {
                    three.iter().for_each(|(s, _)| b.put_u64(*s));
                    three.iter().for_each(|(_, e)| b.put_u64(*e));
                    Packet::emule(OP_REQUESTPARTS_I64, b)
                } else {
                    three.iter().for_each(|(s, _)| b.put_u32(*s as u32));
                    three.iter().for_each(|(_, e)| b.put_u32(*e as u32));
                    ed(OP_REQUESTPARTS, b)
                }
            }
            Msg::SendingPart { hash, start, data } => {
                let end = start + data.len() as u64;
                let mut b = hash.to_vec();
                if end > u32::MAX as u64 {
                    b.put_u64(*start);
                    b.put_u64(end);
                    b.extend_from_slice(data);
                    Packet::emule(OP_SENDINGPART_I64, b)
                } else {
                    b.put_u32(*start as u32);
                    b.put_u32(end as u32);
                    b.extend_from_slice(data);
                    ed(OP_SENDINGPART, b)
                }
            }
            Msg::CompressedPart {
                hash,
                start,
                packed,
                data,
            } => {
                let mut b = hash.to_vec();
                if *start > u32::MAX as u64 {
                    b.put_u64(*start);
                    b.put_u32(*packed);
                    b.extend_from_slice(data);
                    Packet::emule(OP_COMPRESSEDPART_I64, b)
                } else {
                    b.put_u32(*start as u32);
                    b.put_u32(*packed);
                    b.extend_from_slice(data);
                    Packet::emule(OP_COMPRESSEDPART, b)
                }
            }
            Msg::Other { proto, opcode } => Packet::new(*proto, *opcode, Vec::new()),
        }
    }

    pub fn parse(p: &Packet) -> io::Result<Msg> {
        let mut r = p.reader();
        let other = Msg::Other {
            proto: p.proto,
            opcode: p.opcode,
        };
        if p.proto == PROT_EMULE {
            return Ok(match p.opcode {
                OP_EMULEINFO => Msg::EmuleInfo,
                OP_COMPRESSEDPART | OP_COMPRESSEDPART_I64 => {
                    let hash = r.hash()?;
                    let start = if p.opcode == OP_COMPRESSEDPART {
                        r.u32()?.into()
                    } else {
                        r.u64()?
                    };
                    Msg::CompressedPart {
                        hash,
                        start,
                        packed: r.u32()?,
                        data: r.rest().to_vec(),
                    }
                }
                OP_SENDINGPART_I64 => {
                    let hash = r.hash()?;
                    let start = r.u64()?;
                    let end = r.u64()?;
                    sending(hash, start, end, r.rest())?
                }
                OP_REQUESTPARTS_I64 => {
                    let hash = r.hash()?;
                    let starts = [r.u64()?, r.u64()?, r.u64()?];
                    let ends = [r.u64()?, r.u64()?, r.u64()?];
                    request(hash, starts, ends)
                }
                OP_QUEUERANKING => Msg::QueueRank(r.u16()?.into()),
                _ => other,
            });
        }
        if p.proto != PROT_EDONKEY {
            return Ok(other);
        }
        Ok(match p.opcode {
            OP_HELLO => {
                let len = r.u8()?;
                if len != 16 {
                    return Err(crate::wire::bad("a hello with a hash that isn't 16 bytes"));
                }
                Msg::Hello(read_hello(&mut r)?)
            }
            OP_HELLOANSWER => Msg::HelloAnswer(read_hello(&mut r)?),
            OP_REQUESTFILENAME => Msg::RequestFileName(r.hash()?),
            OP_REQFILENAMEANSWER => Msg::FileName {
                hash: r.hash()?,
                name: r.string()?,
            },
            OP_FILEREQANSNOFIL => Msg::NoFile(r.hash()?),
            OP_SETREQFILEID => Msg::SetReqFileId(r.hash()?),
            OP_FILESTATUS => {
                let hash = r.hash()?;
                let n = r.u16()? as usize;
                let parts = if n == 0 {
                    None
                } else {
                    let b = r.bytes(n.div_ceil(8))?;
                    Some((0..n).map(|i| b[i / 8] & (1 << (i % 8)) != 0).collect())
                };
                Msg::FileStatus { hash, parts }
            }
            OP_HASHSETREQUEST => Msg::HashSetRequest(r.hash()?),
            OP_HASHSETANSWER => {
                let hash = r.hash()?;
                let n = r.u16()? as usize;
                let hashes = (0..n).map(|_| r.hash()).collect::<io::Result<_>>()?;
                Msg::HashSet { hash, hashes }
            }
            OP_STARTUPLOADREQ => Msg::StartUpload(if r.remaining() >= 16 {
                Some(r.hash()?)
            } else {
                None
            }),
            OP_ACCEPTUPLOADREQ => Msg::AcceptUpload,
            OP_QUEUERANK => Msg::QueueRank(r.u32()?),
            OP_CANCELTRANSFER => Msg::CancelTransfer,
            OP_OUTOFPARTREQS => Msg::OutOfParts,
            OP_END_OF_DOWNLOAD => Msg::EndOfDownload,
            OP_REQUESTPARTS => {
                let hash = r.hash()?;
                let starts = [r.u32()?.into(), r.u32()?.into(), r.u32()?.into()];
                let ends = [r.u32()?.into(), r.u32()?.into(), r.u32()?.into()];
                request(hash, starts, ends)
            }
            OP_SENDINGPART => {
                let hash = r.hash()?;
                let start: u64 = r.u32()?.into();
                let end: u64 = r.u32()?.into();
                sending(hash, start, end, r.rest())?
            }
            _ => other,
        })
    }
}

fn request(hash: Md4Hash, starts: [u64; 3], ends: [u64; 3]) -> Msg {
    let blocks = starts
        .into_iter()
        .zip(ends)
        .filter(|(s, e)| s < e)
        .collect();
    Msg::RequestParts { hash, blocks }
}

fn sending(hash: Md4Hash, start: u64, end: u64, data: &[u8]) -> io::Result<Msg> {
    if end < start || (end - start) as usize != data.len() {
        return Err(crate::wire::bad("a block whose data isn't its length"));
    }
    Ok(Msg::SendingPart {
        hash,
        start,
        data: data.to_vec(),
    })
}

/// The parts a file of `size` has, as a status tells them: None (all) for a complete file.
pub(crate) fn status_of(size: u64, verified: &[bool]) -> Option<Vec<bool>> {
    if verified.iter().all(|v| *v) {
        None
    } else {
        debug_assert_eq!(verified.len(), hash::part_count(size));
        Some(verified.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(m: Msg, large: bool) -> Msg {
        Msg::parse(&m.packet(large)).unwrap()
    }

    fn hello() -> Hello {
        Hello {
            user_hash: [4; 16],
            client_id: 0x0100_007F,
            port: 4662,
            name: "Dannex Download Manager".into(),
            misc1: MISC1,
            misc2: MISC2,
            server: "10.0.0.1:4661".parse().unwrap(),
        }
    }

    #[test]
    fn hellos_round_trip() {
        let h = hello();
        assert!(h.large_files());
        assert_eq!(round(Msg::Hello(h.clone()), false), Msg::Hello(h.clone()));
        assert_eq!(
            round(Msg::HelloAnswer(h.clone()), false),
            Msg::HelloAnswer(h)
        );
    }

    #[test]
    fn file_questions_round_trip() {
        let hash = [9; 16];
        for m in [
            Msg::RequestFileName(hash),
            Msg::FileName {
                hash,
                name: "debian.iso".into(),
            },
            Msg::NoFile(hash),
            Msg::SetReqFileId(hash),
            Msg::FileStatus { hash, parts: None },
            Msg::FileStatus {
                hash,
                parts: Some(vec![
                    true, false, false, true, true, false, true, false, true,
                ]),
            },
            Msg::HashSetRequest(hash),
            Msg::HashSet {
                hash,
                hashes: vec![[1; 16], [2; 16]],
            },
            Msg::StartUpload(Some(hash)),
            Msg::StartUpload(None),
            Msg::AcceptUpload,
            Msg::QueueRank(42),
            Msg::CancelTransfer,
            Msg::OutOfParts,
        ] {
            assert_eq!(round(m.clone(), false), m);
        }
    }

    #[test]
    fn blocks_32_and_64_bit() {
        let hash = [3; 16];
        let small = Msg::RequestParts {
            hash,
            blocks: vec![(0, 184_320), (184_320, 368_640)],
        };
        let p = small.packet(false);
        assert_eq!((p.proto, p.opcode), (PROT_EDONKEY, OP_REQUESTPARTS));
        assert_eq!(Msg::parse(&p).unwrap(), small);
        // Past 4 GB, the 64-bit form.
        let big = Msg::RequestParts {
            hash,
            blocks: vec![(5 << 30, (5 << 30) + 100)],
        };
        let p = big.packet(true);
        assert_eq!((p.proto, p.opcode), (PROT_EMULE, OP_REQUESTPARTS_I64));
        assert_eq!(Msg::parse(&p).unwrap(), big);
        for m in [
            Msg::SendingPart {
                hash,
                start: 10,
                data: vec![1, 2, 3],
            },
            Msg::SendingPart {
                hash,
                start: 5 << 30,
                data: vec![4; 10],
            },
            Msg::CompressedPart {
                hash,
                start: 184_320,
                packed: 999,
                data: vec![5; 20],
            },
            Msg::CompressedPart {
                hash,
                start: 6 << 30,
                packed: 7,
                data: vec![6; 7],
            },
        ] {
            assert_eq!(round(m.clone(), false), m);
        }
    }

    #[test]
    fn emule_queue_ranking_and_broken_blocks() {
        let mut b = 17u16.to_le_bytes().to_vec();
        b.extend([0u8; 10]);
        assert_eq!(
            Msg::parse(&Packet::emule(OP_QUEUERANKING, b)).unwrap(),
            Msg::QueueRank(17)
        );
        // A block that says it's longer than its data.
        let mut b = [1u8; 16].to_vec();
        b.put_u32(0);
        b.put_u32(100);
        b.extend([0u8; 10]);
        assert!(Msg::parse(&Packet::edonkey(OP_SENDINGPART, b)).is_err());
        assert_eq!(status_of(10, &[true]), None);
        assert_eq!(status_of(10, &[false]), Some(vec![false]));
    }
}
