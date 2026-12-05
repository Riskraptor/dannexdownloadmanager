//! Tags: the named values in a hello, a login, a file offered and `server.met`. A tag is its type,
//! its name (a one-byte id, or text) and its value. DDM writes the old form (a u16 name length);
//! it reads that and the compact one (type with its high bit set, a one-byte name), and the short
//! strings whose length is in their type (0x11 to 0x20).

use std::io;

use crate::wire::{Put, Reader, bad, text};

const TAGTYPE_HASH: u8 = 0x01;
const TAGTYPE_STRING: u8 = 0x02;
const TAGTYPE_UINT32: u8 = 0x03;
const TAGTYPE_FLOAT32: u8 = 0x04;
const TAGTYPE_BOOL: u8 = 0x05;
const TAGTYPE_BOOLARRAY: u8 = 0x06;
const TAGTYPE_BLOB: u8 = 0x07;
const TAGTYPE_UINT16: u8 = 0x08;
const TAGTYPE_UINT8: u8 = 0x09;
const TAGTYPE_BSOB: u8 = 0x0A;
const TAGTYPE_UINT64: u8 = 0x0B;
const TAGTYPE_STR1: u8 = 0x11;
const TAGTYPE_STR16: u8 = 0x20;

/// More tags than this in one list is a broken or hostile peer.
const MAX_TAGS: u32 = 512;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Name {
    Id(u8),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Hash([u8; 16]),
    Str(String),
    Int(u64),
    Float(f32),
    Bool(bool),
    Blob(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tag {
    pub name: Name,
    pub value: Value,
}

impl Tag {
    pub fn int(id: u8, v: u32) -> Tag {
        Tag {
            name: Name::Id(id),
            value: Value::Int(v.into()),
        }
    }

    pub fn string(id: u8, s: &str) -> Tag {
        Tag {
            name: Name::Id(id),
            value: Value::Str(s.to_owned()),
        }
    }

    pub fn is(&self, id: u8) -> bool {
        self.name == Name::Id(id)
    }

    /// Named `name` (text, any case), or with the one-byte id written as text.
    pub fn named(&self, name: &str) -> bool {
        matches!(&self.name, Name::Text(t) if t.eq_ignore_ascii_case(name))
    }

    pub fn as_int(&self) -> Option<u64> {
        match self.value {
            Value::Int(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match &self.value {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        let (kind, body): (u8, Vec<u8>) = match &self.value {
            Value::Hash(h) => (TAGTYPE_HASH, h.to_vec()),
            Value::Str(s) => {
                let mut b = Vec::new();
                b.put_string(s);
                (TAGTYPE_STRING, b)
            }
            Value::Int(v) if *v > u32::MAX as u64 => (TAGTYPE_UINT64, v.to_le_bytes().to_vec()),
            Value::Int(v) => (TAGTYPE_UINT32, (*v as u32).to_le_bytes().to_vec()),
            Value::Float(f) => (TAGTYPE_FLOAT32, f.to_le_bytes().to_vec()),
            Value::Bool(b) => (TAGTYPE_BOOL, vec![u8::from(*b)]),
            Value::Blob(b) => {
                let mut v = Vec::new();
                v.put_u32(b.len() as u32);
                v.extend_from_slice(b);
                (TAGTYPE_BLOB, v)
            }
        };
        out.put_u8(kind);
        match &self.name {
            Name::Id(id) => {
                out.put_u16(1);
                out.put_u8(*id);
            }
            Name::Text(t) => out.put_string(t),
        }
        out.extend_from_slice(&body);
    }

    pub fn read(r: &mut Reader<'_>) -> io::Result<Tag> {
        let first = r.u8()?;
        let (kind, name) = if first & 0x80 != 0 {
            (first & 0x7F, Name::Id(r.u8()?))
        } else {
            let len = r.u16()? as usize;
            let raw = r.bytes(len)?;
            let name = if len == 1 {
                Name::Id(raw[0])
            } else {
                Name::Text(text(raw))
            };
            (first, name)
        };
        let value = match kind {
            TAGTYPE_HASH => Value::Hash(r.hash()?),
            TAGTYPE_STRING => Value::Str(r.string()?),
            TAGTYPE_UINT32 => Value::Int(r.u32()?.into()),
            TAGTYPE_UINT16 => Value::Int(r.u16()?.into()),
            TAGTYPE_UINT8 => Value::Int(r.u8()?.into()),
            TAGTYPE_UINT64 => Value::Int(r.u64()?),
            TAGTYPE_FLOAT32 => Value::Float(f32::from_le_bytes(r.bytes(4)?.try_into().expect("4"))),
            TAGTYPE_BOOL => Value::Bool(r.u8()? != 0),
            TAGTYPE_BOOLARRAY => {
                let bits = r.u16()? as usize;
                Value::Blob(r.bytes(bits.div_ceil(8))?.to_vec())
            }
            TAGTYPE_BLOB => {
                let n = r.u32()? as usize;
                Value::Blob(r.bytes(n)?.to_vec())
            }
            TAGTYPE_BSOB => {
                let n = r.u8()? as usize;
                Value::Blob(r.bytes(n)?.to_vec())
            }
            TAGTYPE_STR1..=TAGTYPE_STR16 => {
                let n = (kind - TAGTYPE_STR1 + 1) as usize;
                Value::Str(text(r.bytes(n)?))
            }
            other => return Err(bad(format!("a tag of unknown type {other:#04x}"))),
        };
        Ok(Tag { name, value })
    }
}

/// A u32 count of tags, then the tags.
pub(crate) fn read_list(r: &mut Reader<'_>) -> io::Result<Vec<Tag>> {
    let n = r.u32()?;
    if n > MAX_TAGS {
        return Err(bad(format!("{n} tags in one list")));
    }
    (0..n).map(|_| Tag::read(r)).collect()
}

pub(crate) fn write_list(out: &mut Vec<u8>, tags: &[Tag]) {
    out.put_u32(tags.len() as u32);
    for t in tags {
        t.write(out);
    }
}

pub(crate) fn find_int(tags: &[Tag], id: u8) -> Option<u64> {
    tags.iter().find(|t| t.is(id)).and_then(Tag::as_int)
}

pub(crate) fn find_str(tags: &[Tag], id: u8) -> Option<&str> {
    tags.iter().find(|t| t.is(id)).and_then(Tag::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_round_trip() {
        let tags = vec![
            Tag::string(0x01, "Dannex Download Manager"),
            Tag::int(0x11, 0x3C),
            Tag {
                name: Name::Text("users".into()),
                value: Value::Int(5_000_000_000),
            },
            Tag {
                name: Name::Id(0x0B),
                value: Value::Hash([3; 16]),
            },
        ];
        let mut out = Vec::new();
        write_list(&mut out, &tags);
        let back = read_list(&mut Reader::new(&out)).unwrap();
        assert_eq!(back, tags);
        assert_eq!(find_int(&back, 0x11), Some(0x3C));
        assert_eq!(find_str(&back, 0x01), Some("Dannex Download Manager"));
        assert!(back[2].named("USERS"));
    }

    #[test]
    fn compact_and_short_string_tags_are_read() {
        // Compact: type 0x83 (u32, high bit), name 0x0F, value 4662.
        let mut b = vec![0x83, 0x0F];
        b.extend_from_slice(&4662u32.to_le_bytes());
        // Short string of 3 bytes: type 0x13, compact name 0x01.
        b.extend_from_slice(&[0x80 | 0x13, 0x01, b'a', b'b', b'c']);
        // u8 and u16 in the old form.
        b.extend_from_slice(&[0x09, 1, 0, 0x20, 7]);
        b.extend_from_slice(&[0x08, 1, 0, 0x21, 0x34, 0x12]);
        let mut r = Reader::new(&b);
        assert_eq!(Tag::read(&mut r).unwrap(), Tag::int(0x0F, 4662));
        assert_eq!(Tag::read(&mut r).unwrap(), Tag::string(0x01, "abc"));
        assert_eq!(Tag::read(&mut r).unwrap().as_int(), Some(7));
        assert_eq!(Tag::read(&mut r).unwrap().as_int(), Some(0x1234));
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn unknown_types_and_huge_lists_are_refused() {
        assert!(Tag::read(&mut Reader::new(&[0x55, 1, 0, 1])).is_err());
        let mut b = Vec::new();
        b.put_u32(100_000);
        assert!(read_list(&mut Reader::new(&b)).is_err());
    }
}
