//! A torrent's info dictionary read for the index: its name, size and files (BEP 3; BEP 47's
//! padding files left out). The whole dictionary, or only its start (`parse_prefix`) as far as
//! the names go.

use crate::bencode::{self, Value};

/// Files listed per torrent: the index keeps the first ones (a torrent of a whole site's
/// pages can have tens of thousands) and counts the rest.
pub const MAX_FILES: usize = 1_000;

/// A name or path longer than this is cut (a name is shown on one line).
const MAX_NAME: usize = 400;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// Its path inside the torrent, parts joined by "/".
    pub path: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Torrent {
    pub name: String,
    /// Every file's bytes, padding left out.
    pub size: u64,
    /// The first [`MAX_FILES`] files.
    pub files: Vec<File>,
    /// All of them.
    pub file_count: u64,
}

/// The whole info dictionary.
pub fn parse(info: &[u8]) -> Option<Torrent> {
    let v = bencode::decode(info).ok()?;
    if !v.is_dict() {
        return None;
    }
    from_pairs(&v)
}

/// What the start of an info dictionary says.
#[derive(Debug, PartialEq, Eq)]
pub enum Prefix {
    /// The name and files are all there.
    Done(Torrent),
    /// They go on past what came.
    More,
    /// Not an info dictionary.
    Bad,
}

/// The start of an info dictionary: once its keys are past the name (sorted keys: `files`,
/// `length`, `name`, `name.utf-8`, then `piece length` and `pieces`), the names are all there.
pub fn parse_prefix(prefix: &[u8]) -> Prefix {
    if prefix.first() != Some(&b'd') {
        return Prefix::Bad;
    }
    let mut at = 1;
    let mut pairs: Vec<(&[u8], Value)> = Vec::new();
    loop {
        match prefix.get(at) {
            None => return Prefix::More,
            Some(b'e') => break,
            _ => {}
        }
        let key = match bencode::decode_prefix(&prefix[at..]) {
            Ok((Value::Bytes(k), used)) => {
                at += used;
                k
            }
            Ok(_) => return Prefix::Bad,
            Err(bencode::Error::Short) => return Prefix::More,
            Err(_) => return Prefix::Bad,
        };
        let have_names = pairs.iter().any(|(k, _)| *k == b"name")
            && pairs.iter().any(|(k, _)| *k == b"files" || *k == b"length");
        if key > &b"name.utf-8"[..] && have_names {
            break;
        }
        match bencode::decode_prefix(&prefix[at..]) {
            Ok((v, used)) => {
                at += used;
                pairs.push((key, v));
            }
            Err(bencode::Error::Short) => return Prefix::More,
            Err(_) => return Prefix::Bad,
        }
    }
    match from_pairs(&Value::Dict(pairs)) {
        Some(t) => Prefix::Done(t),
        None => Prefix::Bad,
    }
}

fn from_pairs(v: &Value) -> Option<Torrent> {
    let name = text(v.get(b"name.utf-8").or(v.get(b"name"))?)?;
    let name = if name.trim().is_empty() {
        "(no name)".to_owned()
    } else {
        name
    };
    if let Some(len) = v.get(b"length").and_then(Value::int) {
        let size = u64::try_from(len).ok()?;
        return Some(Torrent {
            files: vec![File {
                path: name.clone(),
                size,
            }],
            name,
            size,
            file_count: 1,
        });
    }
    let list = v.get(b"files").and_then(Value::list)?;
    let mut t = Torrent {
        name,
        size: 0,
        files: Vec::new(),
        file_count: 0,
    };
    for f in list {
        let size = u64::try_from(f.get(b"length").and_then(Value::int)?).ok()?;
        let parts = f
            .get(b"path.utf-8")
            .or(f.get(b"path"))
            .and_then(Value::list)?;
        let path: Vec<String> = parts.iter().filter_map(text).collect();
        if path.is_empty() {
            continue;
        }
        let padding = f
            .get(b"attr")
            .and_then(Value::bytes)
            .is_some_and(|a| a.contains(&b'p'))
            || path
                .last()
                .is_some_and(|p| p.starts_with("_____padding_file_"));
        if padding {
            continue;
        }
        t.size = t.size.saturating_add(size);
        t.file_count += 1;
        if t.files.len() < MAX_FILES {
            t.files.push(File {
                path: clip(path.join("/")),
                size,
            });
        }
    }
    Some(t)
}

/// A name's text: UTF-8 (anything else read as best it can be), without control characters.
fn text(v: &Value) -> Option<String> {
    let b = v.bytes()?;
    let s = String::from_utf8_lossy(b);
    let s: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    Some(clip(s.trim().to_owned()))
}

fn clip(mut s: String) -> String {
    if s.chars().count() > MAX_NAME {
        s = s.chars().take(MAX_NAME).collect();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bencode::Out;

    fn multi() -> Vec<u8> {
        Out::dict([
            (
                "files",
                Out::List(vec![
                    Out::dict([
                        ("length", Out::Int(100)),
                        (
                            "path",
                            Out::List(vec![Out::bytes("a"), Out::bytes("one.mkv")]),
                        ),
                    ]),
                    Out::dict([
                        ("attr", Out::bytes("p")),
                        ("length", Out::Int(5)),
                        ("path", Out::List(vec![Out::bytes(".pad"), Out::bytes("5")])),
                    ]),
                    Out::dict([
                        ("length", Out::Int(50)),
                        ("path", Out::List(vec![Out::bytes("two.srt")])),
                    ]),
                ]),
            ),
            ("name", Out::bytes("Big Buck Bunny")),
            ("piece length", Out::Int(16384)),
            ("pieces", Out::Bytes(vec![7u8; 20 * 400])),
        ])
        .encode()
    }

    #[test]
    fn a_multi_file_torrent() {
        let t = parse(&multi()).unwrap();
        assert_eq!(t.name, "Big Buck Bunny");
        assert_eq!(
            (t.size, t.file_count),
            (150, 2),
            "the padding file left out"
        );
        assert_eq!(t.files[0].path, "a/one.mkv");
        assert_eq!(t.files[1].path, "two.srt");
    }

    #[test]
    fn a_single_file_torrent_prefers_the_utf8_name() {
        let d = Out::dict([
            ("length", Out::Int(7)),
            ("name", Out::bytes(b"caf\xe9.ogg")),
            ("name.utf-8", Out::bytes("café.ogg")),
            ("piece length", Out::Int(16384)),
            ("pieces", Out::Bytes(vec![0; 20])),
        ])
        .encode();
        let t = parse(&d).unwrap();
        assert_eq!(t.name, "café.ogg");
        assert_eq!(
            t.files,
            vec![File {
                path: "café.ogg".into(),
                size: 7
            }]
        );
    }

    #[test]
    fn the_start_is_enough_once_past_the_name() {
        let whole = multi();
        let at_pieces = whole
            .windows(12)
            .position(|w| w == b"12:piece len")
            .unwrap();
        // Cut anywhere before the name ends: more is needed.
        for cut in [1, 10, 60, at_pieces - 3] {
            assert_eq!(parse_prefix(&whole[..cut]), Prefix::More, "{cut}");
        }
        // Once the next key is read, it is done, the piece hashes never needed.
        let Prefix::Done(t) = parse_prefix(&whole[..at_pieces + 15]) else {
            panic!("done");
        };
        assert_eq!(t, parse(&whole).unwrap());
        assert_eq!(parse_prefix(b"l4:spam"), Prefix::Bad);
    }

    #[test]
    fn control_characters_and_long_names_are_tamed() {
        let long = "x".repeat(1000);
        let d = Out::dict([
            ("length", Out::Int(1)),
            ("name", Out::bytes(format!("a\u{0}b\n{long}"))),
        ])
        .encode();
        let t = parse(&d).unwrap();
        assert!(t.name.starts_with("a b x"));
        assert_eq!(t.name.chars().count(), MAX_NAME);
        assert!(parse(b"d4:name3:abce").is_none(), "no length and no files");
        assert!(parse(b"i1e").is_none());
    }
}
