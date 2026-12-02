//! DNS messages as Multicast DNS uses them (RFC 1035, RFC 6762): read from anything the network
//! sends, every length and pointer checked; written without name compression (a DDM's answer is
//! a few hundred bytes).

use std::net::{Ipv4Addr, Ipv6Addr};

pub const TYPE_A: u16 = 1;
pub const TYPE_PTR: u16 = 12;
pub const TYPE_TXT: u16 = 16;
pub const TYPE_AAAA: u16 = 28;
pub const TYPE_SRV: u16 = 33;
pub const TYPE_ANY: u16 = 255;
pub const CLASS_IN: u16 = 1;

/// A question's class's top bit: it asks for a unicast answer (QU); a record's: the receiver
/// replaces what it has of this name and type (cache flush).
const TOP_BIT: u16 = 0x8000;

/// The header's flags of a response: QR and AA.
const FLAGS_RESPONSE: u16 = 0x8400;

/// The longest name (RFC 1035 §2.3.4) and label.
const NAME_MOST: usize = 255;
const LABEL_MOST: usize = 63;

/// The most questions or records read from one message (one from the network can't make this
/// one keep thousands).
const ENTRIES_MOST: usize = 256;

/// A domain name: its labels, as they were sent (an instance's label may hold spaces, dots and
/// any script). Compared without regard to ASCII case, as DNS does.
#[derive(Clone, Debug, Default, Eq)]
pub struct Name(pub Vec<String>);

impl PartialEq for Name {
    fn eq(&self, other: &Name) -> bool {
        self.0.len() == other.0.len()
            && self
                .0
                .iter()
                .zip(&other.0)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
    }
}

impl Name {
    /// `_ddm._tcp.local.` and the like: labels separated by dots (none of them holds one).
    pub fn parse(dotted: &str) -> Name {
        Name(
            dotted
                .trim_end_matches('.')
                .split('.')
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect(),
        )
    }

    /// `label` in front of `rest` (an instance's name in front of its service type).
    pub fn under(label: &str, rest: &Name) -> Name {
        let mut labels = vec![label.to_owned()];
        labels.extend(rest.0.iter().cloned());
        Name(labels)
    }

    /// The first label (an instance's own name).
    pub fn first(&self) -> &str {
        self.0.first().map_or("", String::as_str)
    }

    /// The name without its first label.
    pub fn parent(&self) -> Name {
        Name(self.0.iter().skip(1).cloned().collect())
    }
}

impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for l in &self.0 {
            write!(f, "{l}.")?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub name: Name,
    pub qtype: u16,
    /// A unicast answer is asked for (QU).
    pub unicast: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Data {
    A(Ipv4Addr),
    Aaaa(Ipv6Addr),
    Ptr(Name),
    /// Its strings (`key=value`).
    Txt(Vec<Vec<u8>>),
    Srv {
        priority: u16,
        weight: u16,
        port: u16,
        target: Name,
    },
    /// Any other type, its data as sent.
    Other(u16, Vec<u8>),
}

impl Data {
    pub fn rtype(&self) -> u16 {
        match self {
            Data::A(_) => TYPE_A,
            Data::Aaaa(_) => TYPE_AAAA,
            Data::Ptr(_) => TYPE_PTR,
            Data::Txt(_) => TYPE_TXT,
            Data::Srv { .. } => TYPE_SRV,
            Data::Other(t, _) => *t,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub name: Name,
    pub data: Data,
    /// The cache-flush bit: this set replaces what the receiver had (a unique record).
    pub flush: bool,
    /// Seconds; 0 says goodbye (the record is gone).
    pub ttl: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    pub id: u16,
    pub response: bool,
    pub questions: Vec<Question>,
    pub answers: Vec<Record>,
    pub authority: Vec<Record>,
    pub additional: Vec<Record>,
}

impl Message {
    /// A query for `questions`.
    pub fn query(questions: Vec<Question>) -> Message {
        Message {
            questions,
            ..Message::default()
        }
    }

    /// Every record it carries, answers first.
    pub fn records(&self) -> impl Iterator<Item = &Record> {
        self.answers
            .iter()
            .chain(&self.authority)
            .chain(&self.additional)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(512);
        out.extend(self.id.to_be_bytes());
        let flags = if self.response { FLAGS_RESPONSE } else { 0 };
        out.extend(flags.to_be_bytes());
        for n in [
            self.questions.len(),
            self.answers.len(),
            self.authority.len(),
            self.additional.len(),
        ] {
            out.extend((n.min(u16::MAX as usize) as u16).to_be_bytes());
        }
        for q in &self.questions {
            put_name(&mut out, &q.name);
            out.extend(q.qtype.to_be_bytes());
            let class = CLASS_IN | if q.unicast { TOP_BIT } else { 0 };
            out.extend(class.to_be_bytes());
        }
        for r in self.records() {
            put_record(&mut out, r);
        }
        out
    }

    /// A message read from `bytes`; None for anything that isn't a whole, well-formed one.
    pub fn parse(bytes: &[u8]) -> Option<Message> {
        let mut r = Reader { bytes, at: 0 };
        let id = r.u16()?;
        let flags = r.u16()?;
        let counts = [r.u16()?, r.u16()?, r.u16()?, r.u16()?];
        if counts.iter().any(|c| usize::from(*c) > ENTRIES_MOST) {
            return None;
        }
        let mut m = Message {
            id,
            response: flags & 0x8000 != 0,
            ..Message::default()
        };
        for _ in 0..counts[0] {
            let name = r.name()?;
            let qtype = r.u16()?;
            let class = r.u16()?;
            m.questions.push(Question {
                name,
                qtype,
                unicast: class & TOP_BIT != 0,
            });
        }
        for (k, list) in [&mut m.answers, &mut m.authority, &mut m.additional]
            .into_iter()
            .enumerate()
        {
            for _ in 0..counts[k + 1] {
                list.push(r.record()?);
            }
        }
        Some(m)
    }
}

fn put_name(out: &mut Vec<u8>, name: &Name) {
    let mut total = 1;
    for label in &name.0 {
        let b = clip(label.as_bytes(), LABEL_MOST);
        total += b.len() + 1;
        if b.is_empty() || total > NAME_MOST {
            break;
        }
        out.push(b.len() as u8);
        out.extend_from_slice(b);
    }
    out.push(0);
}

/// At most `most` bytes of `b`, cut where a UTF-8 character begins.
fn clip(b: &[u8], most: usize) -> &[u8] {
    if b.len() <= most {
        return b;
    }
    let mut end = most;
    while end > 0 && (b[end] & 0xc0) == 0x80 {
        end -= 1;
    }
    &b[..end]
}

/// A label of at most 63 bytes, cut where a character begins (an instance's name).
pub fn label(s: &str) -> String {
    String::from_utf8_lossy(clip(s.as_bytes(), LABEL_MOST)).into_owned()
}

fn put_record(out: &mut Vec<u8>, r: &Record) {
    put_name(out, &r.name);
    out.extend(r.data.rtype().to_be_bytes());
    let class = CLASS_IN | if r.flush { TOP_BIT } else { 0 };
    out.extend(class.to_be_bytes());
    out.extend(r.ttl.to_be_bytes());
    let mut data = Vec::new();
    match &r.data {
        Data::A(v) => data.extend(v.octets()),
        Data::Aaaa(v) => data.extend(v.octets()),
        Data::Ptr(n) => put_name(&mut data, n),
        Data::Txt(strings) => {
            for s in strings {
                let s = &s[..s.len().min(255)];
                data.push(s.len() as u8);
                data.extend_from_slice(s);
            }
            // An empty TXT record is one empty string (RFC 6763 §6.1).
            if strings.is_empty() {
                data.push(0);
            }
        }
        Data::Srv {
            priority,
            weight,
            port,
            target,
        } => {
            data.extend(priority.to_be_bytes());
            data.extend(weight.to_be_bytes());
            data.extend(port.to_be_bytes());
            put_name(&mut data, target);
        }
        Data::Other(_, d) => data.extend_from_slice(d),
    }
    out.extend((data.len().min(u16::MAX as usize) as u16).to_be_bytes());
    out.extend(data);
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let s = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(s)
    }

    fn u16(&mut self) -> Option<u16> {
        let b = self.take(2)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Option<u32> {
        let b = self.take(4)?;
        Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// A name at the reader's place, following compression pointers: each must point before the
    /// label that holds it (no loop), and the whole name stays within 255 bytes.
    fn name(&mut self) -> Option<Name> {
        let (name, end) = name_at(self.bytes, self.at)?;
        self.at = end;
        Some(name)
    }

    /// A record (one of a type it doesn't read is kept as `Other`); None for a broken one.
    fn record(&mut self) -> Option<Record> {
        let name = self.name()?;
        let rtype = self.u16()?;
        let class = self.u16()?;
        let ttl = self.u32()?;
        let len = usize::from(self.u16()?);
        let start = self.at;
        let body = self.take(len)?;
        let data = match rtype {
            TYPE_A if len == 4 => Data::A(Ipv4Addr::new(body[0], body[1], body[2], body[3])),
            TYPE_AAAA if len == 16 => {
                let mut o = [0u8; 16];
                o.copy_from_slice(body);
                Data::Aaaa(Ipv6Addr::from(o))
            }
            TYPE_PTR => {
                let (n, end) = name_at(self.bytes, start)?;
                if end > start + len {
                    return None;
                }
                Data::Ptr(n)
            }
            TYPE_SRV if len >= 7 => {
                let (target, end) = name_at(self.bytes, start + 6)?;
                if end > start + len {
                    return None;
                }
                Data::Srv {
                    priority: u16::from_be_bytes([body[0], body[1]]),
                    weight: u16::from_be_bytes([body[2], body[3]]),
                    port: u16::from_be_bytes([body[4], body[5]]),
                    target,
                }
            }
            TYPE_TXT => {
                let mut strings = Vec::new();
                let mut i = 0;
                while i < body.len() {
                    let n = usize::from(body[i]);
                    let s = body.get(i + 1..i + 1 + n)?;
                    if !s.is_empty() {
                        strings.push(s.to_vec());
                    }
                    i += 1 + n;
                }
                Data::Txt(strings)
            }
            TYPE_A | TYPE_AAAA | TYPE_SRV => return None,
            other => Data::Other(other, body.to_vec()),
        };
        Some(Record {
            name,
            data,
            flush: class & TOP_BIT != 0,
            ttl,
        })
    }
}

/// The name at `at` in `bytes`, and where the bytes after it begin.
fn name_at(bytes: &[u8], at: usize) -> Option<(Name, usize)> {
    let mut labels = Vec::new();
    let mut pos = at;
    let mut end = None;
    let mut total = 1;
    // Each pointer must go back from where the label it is in began: at most as many jumps as
    // there are bytes before, and never a loop.
    let mut limit = at;
    loop {
        let len = *bytes.get(pos)?;
        match len & 0xc0 {
            0x00 => {
                if len == 0 {
                    return Some((Name(labels), end.unwrap_or(pos + 1)));
                }
                let n = usize::from(len);
                let label = bytes.get(pos + 1..pos + 1 + n)?;
                total += n + 1;
                if total > NAME_MOST {
                    return None;
                }
                labels.push(String::from_utf8_lossy(label).into_owned());
                pos += 1 + n;
            }
            0xc0 => {
                let lo = *bytes.get(pos + 1)?;
                let to = (usize::from(len & 0x3f) << 8) | usize::from(lo);
                if to >= limit {
                    return None;
                }
                end.get_or_insert(pos + 2);
                limit = to;
                pos = to;
            }
            // 0x40 and 0x80: extended label types, never sent by mDNS.
            _ => return None,
        }
    }
}

/// A TXT record's strings as `key=value` pairs (a string without `=` is a key with no value);
/// keys compared without case, the first of each kept (RFC 6763 §6.4).
pub fn txt_pairs(strings: &[Vec<u8>]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for s in strings {
        let s = String::from_utf8_lossy(s);
        let (k, v) = s.split_once('=').unwrap_or((&s, ""));
        let k = k.to_ascii_lowercase();
        if k.is_empty() || out.iter().any(|(x, _)| *x == k) {
            continue;
        }
        out.push((k, v.to_owned()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(name: &str, data: Data) -> Record {
        Record {
            name: Name::parse(name),
            data,
            flush: true,
            ttl: 120,
        }
    }

    #[test]
    fn a_message_reads_back_as_written() {
        let ty = Name::parse("_ddm._tcp.local.");
        let instance = Name::under("Salon \u{645}\u{643}\u{62a}\u{628}. PC", &ty);
        let m = Message {
            id: 7,
            response: true,
            questions: vec![Question {
                name: ty.clone(),
                qtype: TYPE_PTR,
                unicast: true,
            }],
            answers: vec![Record {
                flush: false,
                ..rec("_ddm._tcp.local", Data::Ptr(instance.clone()))
            }],
            authority: Vec::new(),
            additional: vec![
                Record {
                    name: instance.clone(),
                    data: Data::Srv {
                        priority: 0,
                        weight: 0,
                        port: 8463,
                        target: Name::parse("ddm-0123.local"),
                    },
                    flush: true,
                    ttl: 120,
                },
                Record {
                    name: instance.clone(),
                    data: Data::Txt(vec![b"ca=ab".to_vec(), b"id=cd".to_vec()]),
                    flush: true,
                    ttl: 4500,
                },
                rec("ddm-0123.local", Data::A("192.168.1.20".parse().unwrap())),
                rec("ddm-0123.local", Data::Aaaa("fd12::5".parse().unwrap())),
            ],
        };
        let back = Message::parse(&m.to_bytes()).unwrap();
        assert_eq!(back, m);
        assert_eq!(
            back.additional[0].name.first(),
            "Salon \u{645}\u{643}\u{62a}\u{628}. PC"
        );
        assert_eq!(back.additional[0].name.parent(), ty);
        assert_eq!(Name::parse("_DDM._TCP.Local."), ty, "any case");
    }

    /// A name compressed by a pointer (as every other responder writes them) is read; a pointer
    /// forward, into itself or past the end, and labels past 255 bytes, are refused.
    #[test]
    fn compression_is_read_and_loops_refused() {
        // Header: one answer. Then `_ddm._tcp.local` at 12, and a PTR whose name points to it
        // and whose data is "x" + a pointer to it.
        let mut b = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 0];
        let answer_at = b.len();
        b.extend([4, b'_', b'd', b'd', b'm', 4, b'_', b't', b'c', b'p', 5]);
        b.extend(b"local");
        b.push(0);
        b.extend(TYPE_PTR.to_be_bytes());
        b.extend(CLASS_IN.to_be_bytes());
        b.extend(10u32.to_be_bytes());
        b.extend(4u16.to_be_bytes());
        b.extend([1, b'x', 0xc0, answer_at as u8]);
        let m = Message::parse(&b).unwrap();
        assert_eq!(
            m.answers[0].data,
            Data::Ptr(Name::parse("x._ddm._tcp.local"))
        );
        // A pointer to itself.
        let mut looped = b.clone();
        let at = looped.len() - 2;
        looped[at + 1] = at as u8;
        looped[at] = 0xc0;
        assert!(Message::parse(&looped).is_none());
        // Cut short anywhere: refused, never a panic.
        for n in 0..b.len() {
            assert!(Message::parse(&b[..n]).is_none(), "{n}");
        }
        // Too many records claimed.
        let mut many = b.clone();
        many[6..8].copy_from_slice(&999u16.to_be_bytes());
        assert!(Message::parse(&many).is_none());
        // A name longer than 255 bytes.
        let mut long = vec![0u8; 12];
        long[4..6].copy_from_slice(&1u16.to_be_bytes());
        for _ in 0..5 {
            long.push(63);
            long.extend([b'a'; 63]);
        }
        long.push(0);
        long.extend([0, 12, 0, 1]);
        assert!(Message::parse(&long).is_none());
    }

    /// Bytes from anywhere never make it panic.
    #[test]
    fn junk_never_panics() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        for _ in 0..5000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let len = (seed % 300) as usize;
            let bytes: Vec<u8> = (0..len)
                .map(|i| (seed.rotate_left(i as u32 % 64) & 0xff) as u8)
                .collect();
            let _ = Message::parse(&bytes);
        }
    }

    #[test]
    fn txt_strings_as_pairs() {
        let pairs = txt_pairs(&[
            b"CA=ab".to_vec(),
            b"id=cd".to_vec(),
            b"ca=other".to_vec(),
            b"flag".to_vec(),
            b"=x".to_vec(),
            b"name=Living = room".to_vec(),
        ]);
        assert_eq!(
            pairs,
            vec![
                ("ca".into(), "ab".into()),
                ("id".into(), "cd".into()),
                ("flag".into(), String::new()),
                ("name".into(), "Living = room".into()),
            ]
        );
    }

    #[test]
    fn labels_are_cut_where_a_character_begins() {
        let long = "\u{645}".repeat(40);
        let l = label(&long);
        assert!(l.len() <= 63 && l.chars().all(|c| c == '\u{645}'), "{l}");
        assert_eq!(label("PC"), "PC");
    }
}
