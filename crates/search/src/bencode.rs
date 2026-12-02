//! Bencoding (BEP 3), read from what strangers on the network send: every length is checked
//! against what is there, nesting is limited, integers that don't fit are refused. Values borrow
//! the bytes they were read from; [`Out`] writes a message, its dictionaries' keys sorted as the
//! format requires.

use std::collections::BTreeMap;

/// How deep lists and dictionaries may nest: a torrent's info dictionary needs four or five
/// levels, a DHT message three; more is a packet built to exhaust the stack.
const MAX_DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value<'a> {
    Int(i64),
    Bytes(&'a [u8]),
    List(Vec<Value<'a>>),
    /// The pairs in the order they came (a dictionary's keys should be sorted, and some
    /// torrents' aren't; the order matters to nothing read here).
    Dict(Vec<(&'a [u8], Value<'a>)>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The bytes end before the value does (a partial info dictionary, a cut packet).
    #[error("bencode: cut short")]
    Short,
    #[error("bencode: not bencode")]
    Invalid,
    #[error("bencode: nested too deep")]
    TooDeep,
    #[error("bencode: bytes after the value")]
    Trailing,
}

impl<'a> Value<'a> {
    pub fn get(&self, key: &[u8]) -> Option<&Value<'a>> {
        match self {
            Value::Dict(pairs) => pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn bytes(&self) -> Option<&'a [u8]> {
        match self {
            Value::Bytes(b) => Some(b),
            _ => None,
        }
    }

    pub fn int(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }

    pub fn list(&self) -> Option<&[Value<'a>]> {
        match self {
            Value::List(l) => Some(l),
            _ => None,
        }
    }

    pub fn is_dict(&self) -> bool {
        matches!(self, Value::Dict(_))
    }
}

/// One value that is the whole of `input`.
pub fn decode(input: &[u8]) -> Result<Value<'_>, Error> {
    let (v, used) = decode_prefix(input)?;
    if used != input.len() {
        return Err(Error::Trailing);
    }
    Ok(v)
}

/// The value `input` starts with, and how many bytes it took (a metadata piece's message is a
/// dictionary followed by the piece's bytes).
pub fn decode_prefix(input: &[u8]) -> Result<(Value<'_>, usize), Error> {
    let mut r = Reader { input, at: 0 };
    let v = r.value(0)?;
    Ok((v, r.at))
}

struct Reader<'a> {
    input: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn peek(&self) -> Result<u8, Error> {
        self.input.get(self.at).copied().ok_or(Error::Short)
    }

    fn value(&mut self, depth: usize) -> Result<Value<'a>, Error> {
        if depth > MAX_DEPTH {
            return Err(Error::TooDeep);
        }
        match self.peek()? {
            b'i' => {
                self.at += 1;
                self.int(b'e').map(Value::Int)
            }
            b'l' => {
                self.at += 1;
                let mut items = Vec::new();
                while self.peek()? != b'e' {
                    items.push(self.value(depth + 1)?);
                }
                self.at += 1;
                Ok(Value::List(items))
            }
            b'd' => {
                self.at += 1;
                let mut pairs = Vec::new();
                while self.peek()? != b'e' {
                    let key = self.string()?;
                    pairs.push((key, self.value(depth + 1)?));
                }
                self.at += 1;
                Ok(Value::Dict(pairs))
            }
            b'0'..=b'9' => self.string().map(Value::Bytes),
            _ => Err(Error::Invalid),
        }
    }

    /// Digits up to `end`, as an i64: a sign only before a digit other than a leading zero, no
    /// empty number, nothing that overflows.
    fn int(&mut self, end: u8) -> Result<i64, Error> {
        let start = self.at;
        let rest = &self.input[start..];
        let Some(len) = rest.iter().position(|b| *b == end) else {
            // Digits so far and no end yet: more may come; anything else is junk.
            let digits = rest.strip_prefix(b"-").unwrap_or(rest);
            return if digits.iter().all(u8::is_ascii_digit) && rest.len() < 21 {
                Err(Error::Short)
            } else {
                Err(Error::Invalid)
            };
        };
        let text = &rest[..len];
        let digits = text.strip_prefix(b"-").unwrap_or(text);
        let negative = digits.len() != text.len();
        let canonical = !digits.is_empty()
            && digits.iter().all(u8::is_ascii_digit)
            && (digits == b"0" || digits[0] != b'0')
            && !(negative && digits == b"0")
            && !(negative && end == b':');
        if !canonical {
            return Err(Error::Invalid);
        }
        let n = std::str::from_utf8(text)
            .ok()
            .and_then(|t| t.parse::<i64>().ok())
            .ok_or(Error::Invalid)?;
        self.at = start + len + 1;
        Ok(n)
    }

    fn string(&mut self) -> Result<&'a [u8], Error> {
        if !self.peek()?.is_ascii_digit() {
            return Err(Error::Invalid);
        }
        let len = usize::try_from(self.int(b':')?).map_err(|_| Error::Invalid)?;
        let end = self.at.checked_add(len).ok_or(Error::Invalid)?;
        let s = self.input.get(self.at..end).ok_or(Error::Short)?;
        self.at = end;
        Ok(s)
    }
}

/// A value to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    Int(i64),
    Bytes(Vec<u8>),
    List(Vec<Out>),
    Dict(BTreeMap<Vec<u8>, Out>),
}

impl Out {
    /// A dictionary of these pairs (sorted when written).
    pub fn dict<const N: usize>(pairs: [(&str, Out); N]) -> Out {
        Out::Dict(
            pairs
                .into_iter()
                .map(|(k, v)| (k.as_bytes().to_vec(), v))
                .collect(),
        )
    }

    pub fn bytes(b: impl AsRef<[u8]>) -> Out {
        Out::Bytes(b.as_ref().to_vec())
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(128);
        self.write(&mut buf);
        buf
    }

    pub fn write(&self, buf: &mut Vec<u8>) {
        match self {
            Out::Int(i) => {
                buf.push(b'i');
                buf.extend(i.to_string().as_bytes());
                buf.push(b'e');
            }
            Out::Bytes(b) => write_bytes(buf, b),
            Out::List(items) => {
                buf.push(b'l');
                items.iter().for_each(|i| i.write(buf));
                buf.push(b'e');
            }
            Out::Dict(pairs) => {
                buf.push(b'd');
                for (k, v) in pairs {
                    write_bytes(buf, k);
                    v.write(buf);
                }
                buf.push(b'e');
            }
        }
    }
}

fn write_bytes(buf: &mut Vec<u8>, b: &[u8]) {
    buf.extend(b.len().to_string().as_bytes());
    buf.push(b':');
    buf.extend(b);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_read_back_as_written() {
        let out = Out::dict([
            ("t", Out::bytes(b"aa")),
            ("y", Out::bytes("q")),
            (
                "a",
                Out::dict([("id", Out::bytes([7u8; 20])), ("n", Out::Int(-42))]),
            ),
            ("l", Out::List(vec![Out::Int(0), Out::bytes("")])),
        ]);
        let bytes = out.encode();
        // Keys sorted: a, l, t, y.
        assert!(bytes.starts_with(b"d1:ad2:id20:"), "{bytes:?}");
        let v = decode(&bytes).unwrap();
        assert_eq!(v.get(b"t").and_then(Value::bytes), Some(&b"aa"[..]));
        assert_eq!(
            v.get(b"a").and_then(|a| a.get(b"n")).and_then(Value::int),
            Some(-42)
        );
        assert_eq!(v.get(b"l").and_then(Value::list).map(<[_]>::len), Some(2));
    }

    #[test]
    fn a_prefix_says_where_it_ends() {
        let msg = b"d8:msg_typei1e5:piecei0eeRAWBYTES";
        let (v, used) = decode_prefix(msg).unwrap();
        assert_eq!(&msg[used..], b"RAWBYTES");
        assert_eq!(v.get(b"piece").and_then(Value::int), Some(0));
        assert_eq!(decode(msg), Err(Error::Trailing));
    }

    #[test]
    fn what_is_cut_short_is_told_from_junk() {
        for cut in [
            &b"d4:name"[..],
            b"d4:name10:abc",
            b"li12",
            b"l",
            b"5:ab",
            b"i-",
        ] {
            assert_eq!(decode_prefix(cut).map(|_| ()), Err(Error::Short), "{cut:?}");
        }
        for junk in [
            &b"x"[..],
            b"i1x2e",
            b"i01e",
            b"i-0e",
            b"ie",
            b"-1:a",
            b"d i1e",
        ] {
            assert_eq!(
                decode_prefix(junk).map(|_| ()),
                Err(Error::Invalid),
                "{junk:?}"
            );
        }
    }

    #[test]
    fn lengths_and_numbers_never_overflow() {
        assert_eq!(decode(b"i99999999999999999999e"), Err(Error::Invalid));
        assert_eq!(decode(b"18446744073709551616:x"), Err(Error::Invalid));
        assert_eq!(decode(b"9999999999:x"), Err(Error::Short));
        assert_eq!(decode(b"i-9223372036854775808e"), Ok(Value::Int(i64::MIN)));
    }

    #[test]
    fn nesting_is_limited() {
        let deep = [vec![b'l'; 1000], vec![b'e'; 1000]].concat();
        assert_eq!(decode(&deep), Err(Error::TooDeep));
        let ok = [vec![b'l'; 20], vec![b'e'; 20]].concat();
        assert!(decode(&ok).is_ok());
    }
}
