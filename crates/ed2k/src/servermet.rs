//! `server.met`: a list of eD2k servers as clients save and sites publish it. A header byte (0x0E,
//! or 0xE0), a u32 count, then each server's IPv4 address, port and tags (its name, description,
//! users and files). DDM ships no list: the person gives one's address (Options), or a link does
//! (`ed2k://|serverlist|...|/`).

use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};

use crate::opcodes::{ST_DESCRIPTION, ST_SERVERNAME};
use crate::tags::{self, Tag};
use crate::wire::{Put, Reader, bad};

const MET_HEADER: u8 = 0x0E;
const MET_HEADER_I64TAGS: u8 = 0xE0;

/// More servers than this in one file is not a server list.
const MAX_SERVERS: u32 = 100_000;

/// One server of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerInfo {
    pub addr: SocketAddrV4,
    pub name: String,
    pub description: String,
}

/// The servers in a `server.met`'s bytes (those with an address and a port).
pub fn parse_server_met(bytes: &[u8]) -> io::Result<Vec<ServerInfo>> {
    let mut r = Reader::new(bytes);
    let header = r.u8()?;
    if header != MET_HEADER && header != MET_HEADER_I64TAGS {
        return Err(bad("not a server.met file"));
    }
    let count = r.u32()?;
    if count > MAX_SERVERS {
        return Err(bad(format!("{count} servers in one file")));
    }
    let mut out = Vec::new();
    for _ in 0..count {
        let ip = Ipv4Addr::from(<[u8; 4]>::try_from(r.bytes(4)?).expect("4"));
        let port = r.u16()?;
        let tags = tags::read_list(&mut r)?;
        if ip.is_unspecified() || port == 0 {
            continue;
        }
        let text = |id: u8, name: &str| {
            tags.iter()
                .find(|t| t.is(id) || t.named(name))
                .and_then(Tag::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        let info = ServerInfo {
            addr: SocketAddrV4::new(ip, port),
            name: text(ST_SERVERNAME, "name"),
            description: text(ST_DESCRIPTION, "description"),
        };
        if !out.iter().any(|s: &ServerInfo| s.addr == info.addr) {
            out.push(info);
        }
    }
    Ok(out)
}

/// `servers` as a `server.met` (tests, and a list DDM could save).
pub fn write_server_met(servers: &[ServerInfo]) -> Vec<u8> {
    let mut out = vec![MET_HEADER];
    out.put_u32(servers.len() as u32);
    for s in servers {
        out.extend_from_slice(&s.addr.ip().octets());
        out.put_u16(s.addr.port());
        let mut list = vec![Tag::string(ST_SERVERNAME, &s.name)];
        if !s.description.is_empty() {
            list.push(Tag::string(ST_DESCRIPTION, &s.description));
        }
        tags::write_list(&mut out, &list);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_round_trips() {
        let servers = vec![
            ServerInfo {
                addr: "10.1.2.3:4661".parse().unwrap(),
                name: "One".into(),
                description: "first".into(),
            },
            ServerInfo {
                addr: "10.9.8.7:4242".parse().unwrap(),
                name: "Two".into(),
                description: String::new(),
            },
        ];
        assert_eq!(
            parse_server_met(&write_server_met(&servers)).unwrap(),
            servers
        );
    }

    #[test]
    fn duplicates_and_empty_addresses_are_left_out_and_junk_refused() {
        let s = |a: &str| ServerInfo {
            addr: a.parse().unwrap(),
            name: String::new(),
            description: String::new(),
        };
        let bytes = write_server_met(&[s("1.2.3.4:5"), s("1.2.3.4:5"), s("0.0.0.0:7")]);
        assert_eq!(parse_server_met(&bytes).unwrap().len(), 1);
        assert!(parse_server_met(b"<html>not a list</html>").is_err());
        assert!(parse_server_met(&[0x0E, 5, 0, 0, 0]).is_err(), "cut short");
    }
}
