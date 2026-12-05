//! eD2k links: a file (`ed2k://|file|<name>|<size>|<MD4 hash>|/`, with optional `h=` AICH root,
//! `p=` part hashes, `s=` web sources and a `/|sources,<ip:port>,...|/` list after it), a server
//! (`ed2k://|server|<ip>|<port>|/`) and a server list (`ed2k://|serverlist|<url>|/`).
//!
//! Read as people meet them: any case, `|` written `%7C` (a web page's link), without the trailing
//! `/`, and in the form DDM's list keeps (`ed2k:|file|...`, [`FileLink::to_url`]).

use std::fmt;

use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};

use crate::{MAX_FILE_SIZE, Md4Hash};

/// What a name keeps encoded in a link: what would end a field, start a URL's query or fragment,
/// or not survive being pasted (spaces, quotes); non-ASCII is always encoded.
const NAME: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'`')
    .add(b'{')
    .add(b'}')
    .add(b'|')
    .add(b'\\')
    .add(b'^')
    .add(b'[')
    .add(b']');

/// An eD2k link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    File(FileLink),
    /// A server to add to the list.
    Server(ServerAddr),
    /// A `server.met`'s address, whose servers are added to the list.
    ServerList(String),
}

/// A file's link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileLink {
    /// Its name, decoded (as given: the app makes it a safe file name).
    pub name: String,
    pub size: u64,
    /// Its eD2k (MD4) hash.
    pub hash: Md4Hash,
    /// Its AICH root hash (`h=`, base32), kept as given: not used to check the file yet.
    pub aich: Option<String>,
    /// Its parts' hashes (`p=`), when the link carries them: parts are checked without asking a
    /// peer for them.
    pub part_hashes: Vec<Md4Hash>,
    /// Web sources (`s=`): addresses of the same file, kept as given (not used yet).
    pub web_sources: Vec<String>,
    /// Clients that have it (`/|sources,ip:port,...|/`), asked before any server answers.
    pub sources: Vec<ServerAddr>,
}

/// A server's or a client's address: an IPv4 address or a host name, and a port.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ServerAddr {
    pub host: String,
    pub port: u16,
}

/// Why a text isn't an eD2k link DDM can use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkError {
    /// Not an `ed2k:` link at all.
    NotEd2k,
    /// An eD2k link of a kind DDM doesn't take (`search`, `friend`...).
    Unsupported(String),
    BadName,
    BadSize,
    BadHash,
    BadServer,
    BadAddress,
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LinkError::NotEd2k => write!(f, "not an eD2k link"),
            LinkError::Unsupported(kind) => write!(f, "eD2k {kind} links aren't supported"),
            LinkError::BadName => write!(f, "the link has no file name"),
            LinkError::BadSize => write!(f, "the link's size isn't a valid size"),
            LinkError::BadHash => write!(f, "the link's hash isn't 32 hex digits"),
            LinkError::BadServer => write!(f, "the link's server address isn't valid"),
            LinkError::BadAddress => write!(f, "the server list's address isn't http(s)"),
        }
    }
}

impl std::error::Error for LinkError {}

/// Whether `s` is meant as an eD2k link (`ed2k:`, any case), valid or not.
pub fn is_ed2k(s: &str) -> bool {
    let s = s.trim_start();
    s.len() >= 5 && s.is_char_boundary(5) && s[..5].eq_ignore_ascii_case("ed2k:")
}

impl Link {
    pub fn parse(text: &str) -> Result<Link, LinkError> {
        let text = text.trim();
        if !is_ed2k(text) {
            return Err(LinkError::NotEd2k);
        }
        let mut rest = text[5..].to_owned();
        // A web page's link with its bars encoded (`ed2k://%7Cfile%7C...`).
        if !rest.contains('|') {
            rest = replace_ignore_case(&rest, "%7c", "|");
        }
        let rest = rest.trim_start_matches('/');
        let fields: Vec<&str> = rest.split('|').collect();
        if fields.len() < 3 || !fields[0].is_empty() {
            return Err(LinkError::Unsupported(String::new()));
        }
        match fields[1].to_ascii_lowercase().as_str() {
            "file" => file(&fields[2..]).map(Link::File),
            "server" => {
                let host = fields.get(2).copied().unwrap_or_default();
                let port = fields.get(3).copied().unwrap_or_default();
                ServerAddr::new(host, port)
                    .map(Link::Server)
                    .ok_or(LinkError::BadServer)
            }
            "serverlist" => {
                let address = percent_decode_str(fields[2].trim()).decode_utf8_lossy();
                url::Url::parse(&address)
                    .ok()
                    .filter(|u| matches!(u.scheme(), "http" | "https"))
                    .map(|u| Link::ServerList(u.to_string()))
                    .ok_or(LinkError::BadAddress)
            }
            other => Err(LinkError::Unsupported(other.to_owned())),
        }
    }
}

impl FileLink {
    /// A file's link; a server's or a server list's is an error here.
    pub fn parse(text: &str) -> Result<FileLink, LinkError> {
        match Link::parse(text)? {
            Link::File(f) => Ok(f),
            Link::Server(_) => Err(LinkError::Unsupported("server".into())),
            Link::ServerList(_) => Err(LinkError::Unsupported("serverlist".into())),
        }
    }

    /// The hash as links write it: 32 hex digits, upper case.
    pub fn hash_hex(&self) -> String {
        hex::encode_upper(self.hash)
    }

    /// The link as eD2k clients take it, with everything it was given.
    pub fn to_link(&self) -> String {
        let mut s = format!(
            "ed2k://|file|{}|{}|{}|",
            utf8_percent_encode(&self.name, NAME),
            self.size,
            self.hash_hex()
        );
        if let Some(aich) = &self.aich {
            s.push_str(&format!("h={aich}|"));
        }
        if !self.part_hashes.is_empty() {
            let parts: Vec<String> = self.part_hashes.iter().map(hex::encode_upper).collect();
            s.push_str(&format!("p={}|", parts.join(":")));
        }
        for web in &self.web_sources {
            s.push_str(&format!("s={}|", utf8_percent_encode(web, CONTROLS)));
        }
        s.push('/');
        if !self.sources.is_empty() {
            let list: Vec<String> = self.sources.iter().map(ToString::to_string).collect();
            s.push_str(&format!("|sources,{}|/", list.join(",")));
        }
        s
    }

    /// The file's link as an address (DDM's list keeps every download's as one): `ed2k:|file|
    /// <name>|<size>|<hash>|/`, which [`Link::parse`] reads back. Its sources and other parts stay
    /// in [`FileLink::to_link`].
    pub fn to_url(&self) -> url::Url {
        let s = format!(
            "ed2k:|file|{}|{}|{}|/",
            utf8_percent_encode(&self.name, NAME),
            self.size,
            self.hash_hex()
        );
        url::Url::parse(&s).unwrap_or_else(|_| {
            url::Url::parse(&format!("ed2k:|file|_|{}|{}|/", self.size, self.hash_hex()))
                .expect("an ASCII opaque address")
        })
    }
}

impl fmt::Display for FileLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_link())
    }
}

impl ServerAddr {
    /// `host` and `port` as written in a link or typed; None when either isn't one.
    pub fn new(host: &str, port: &str) -> Option<ServerAddr> {
        let host = host.trim();
        let port: u16 = port.trim().parse().ok().filter(|p| *p > 0)?;
        let valid = !host.is_empty()
            && host.len() <= 253
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
        valid.then(|| ServerAddr {
            host: host.to_ascii_lowercase(),
            port,
        })
    }

    /// `host:port` as typed (an IPv4 address or a name).
    pub fn parse(s: &str) -> Option<ServerAddr> {
        let (host, port) = s.trim().rsplit_once(':')?;
        ServerAddr::new(host, port)
    }
}

impl fmt::Display for ServerAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.host, self.port)
    }
}

impl From<std::net::SocketAddrV4> for ServerAddr {
    fn from(a: std::net::SocketAddrV4) -> Self {
        ServerAddr {
            host: a.ip().to_string(),
            port: a.port(),
        }
    }
}

/// A file link's fields after `|file|`.
fn file(fields: &[&str]) -> Result<FileLink, LinkError> {
    let name = fields
        .first()
        .map(|n| percent_decode_str(n).decode_utf8_lossy().into_owned());
    let name = name
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty() && !n.chars().any(char::is_control))
        .ok_or(LinkError::BadName)?;
    let size: u64 = fields
        .get(1)
        .and_then(|s| s.trim().parse().ok())
        .filter(|s| (1..=MAX_FILE_SIZE).contains(s))
        .ok_or(LinkError::BadSize)?;
    let hash = fields
        .get(2)
        .and_then(|h| hash_of(h))
        .ok_or(LinkError::BadHash)?;
    let mut link = FileLink {
        name,
        size,
        hash,
        aich: None,
        part_hashes: Vec::new(),
        web_sources: Vec::new(),
        sources: Vec::new(),
    };
    for field in &fields[3..] {
        let field = field.trim();
        let lower = field.to_ascii_lowercase();
        if let Some(aich) = lower.strip_prefix("h=") {
            let aich = aich.to_ascii_uppercase();
            if !aich.is_empty() && aich.chars().all(|c| c.is_ascii_alphanumeric()) {
                link.aich = Some(aich);
            }
        } else if lower.starts_with("p=") {
            let parts: Option<Vec<Md4Hash>> = field[2..].split(':').map(hash_of).collect();
            link.part_hashes = parts.unwrap_or_default();
        } else if lower.starts_with("s=") {
            let web = percent_decode_str(&field[2..]).decode_utf8_lossy();
            if url::Url::parse(&web).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
                link.web_sources.push(web.into_owned());
            }
        } else if lower.starts_with("sources,") {
            for source in field.split(',').skip(1).filter_map(ServerAddr::parse) {
                if !link.sources.contains(&source) {
                    link.sources.push(source);
                }
            }
        }
    }
    Ok(link)
}

/// 32 hex digits as a hash.
fn hash_of(s: &str) -> Option<Md4Hash> {
    let s = s.trim();
    if s.len() != 32 {
        return None;
    }
    hex::decode(s).ok()?.try_into().ok()
}

fn replace_ignore_case(s: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s.is_char_boundary(i)
            && s.len() - i >= from.len()
            && s.is_char_boundary(i + from.len())
            && s[i..i + from.len()].eq_ignore_ascii_case(from)
        {
            out.push_str(to);
            i += from.len();
        } else {
            let c = s[i..].chars().next().expect("inside the string");
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

#[cfg(test)]
mod tests;
