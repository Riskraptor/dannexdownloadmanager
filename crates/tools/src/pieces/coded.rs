//! Answers a server compressed for the way though DDM never asked for it: a key's 16 bytes as a
//! 36-byte gzip file, a playlist kept compressed in a store that can't send it otherwise. Undone
//! as a browser undoes it, within a size.

use super::*;
use std::io::Read;

/// How an answer's bytes were compressed (its `Content-Encoding`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Coding {
    Gzip,
    Deflate,
    Brotli,
}

impl Coding {
    /// The coding `headers` name; None for none, or one DDM can't undo (the bytes are then taken
    /// as they came).
    pub(crate) fn of(headers: &HeaderMap) -> Option<Coding> {
        let name = headers
            .get(reqwest::header::CONTENT_ENCODING)?
            .to_str()
            .ok()?;
        match name.trim().to_ascii_lowercase().as_str() {
            "gzip" | "x-gzip" => Some(Coding::Gzip),
            "deflate" => Some(Coding::Deflate),
            "br" => Some(Coding::Brotli),
            _ => None,
        }
    }
}

/// A gzip file's first bytes.
const GZIP: [u8; 2] = [0x1f, 0x8b];

/// `body`, an answer held whole, as it was before its server compressed it as `coding` says; at
/// most `most` bytes. Bytes named gzip that aren't are taken as they came (a server that names
/// what it didn't do).
pub(crate) fn uncoded(
    body: Vec<u8>,
    coding: Option<Coding>,
    most: usize,
) -> Result<Vec<u8>, String> {
    let read = |from: &mut dyn Read| -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        Read::take(from, most as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|_| "it came compressed, and broken".to_owned())?;
        if out.len() > most {
            return Err("it came compressed, and is too big".into());
        }
        Ok(out)
    };
    match coding {
        Some(Coding::Gzip) if body.starts_with(&GZIP) => {
            read(&mut flate2::read::MultiGzDecoder::new(&body[..]))
        }
        None | Some(Coding::Gzip) => Ok(body),
        // With zlib's header, as the name means, or without, as some servers took it.
        Some(Coding::Deflate) => read(&mut flate2::read::ZlibDecoder::new(&body[..]))
            .or_else(|_| read(&mut flate2::read::DeflateDecoder::new(&body[..]))),
        Some(Coding::Brotli) => read(&mut brotli_decompressor::Decompressor::new(&body[..], 4096)),
    }
}

/// A key's 16 bytes in `body`: as they are, or out of a gzip file its server didn't say it sends.
pub(super) fn key_in(body: &[u8]) -> Option<[u8; 16]> {
    if let Ok(k) = body.try_into() {
        return Some(k);
    }
    if !body.starts_with(&GZIP) {
        return None;
    }
    let plain = uncoded(body.to_vec(), Some(Coding::Gzip), 16).ok()?;
    plain.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(data).unwrap();
        z.finish().unwrap()
    }

    #[test]
    fn what_came_compressed_is_undone_within_its_size() {
        let key = *b"ddm-lab-tube-key";
        let coded = gzip(&key);
        assert_eq!(uncoded(coded.clone(), Some(Coding::Gzip), 64).unwrap(), key);
        // Not named: left alone, but a key is known by its size.
        assert_eq!(uncoded(coded.clone(), None, 64).unwrap(), coded);
        assert_eq!(key_in(&coded), Some(key));
        assert_eq!(key_in(&key), Some(key));
        assert_eq!(key_in(b"<html>no</html>"), None);
        assert_eq!(key_in(&gzip(b"no key at all here")), None);
        // Named gzip and isn't: taken as it came.
        assert_eq!(uncoded(key.to_vec(), Some(Coding::Gzip), 64).unwrap(), key);
        // Both ways "deflate" is sent.
        for wrapped in [true, false] {
            let data = if wrapped {
                let mut z =
                    flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
                z.write_all(&key).unwrap();
                z.finish().unwrap()
            } else {
                let mut z =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
                z.write_all(&key).unwrap();
                z.finish().unwrap()
            };
            assert_eq!(uncoded(data, Some(Coding::Deflate), 64).unwrap(), key);
        }
        // A few bytes that would fill the memory, and a file cut short.
        let bomb = gzip(&vec![0; 1 << 20]);
        assert!(uncoded(bomb, Some(Coding::Gzip), 1 << 10).is_err());
        assert!(uncoded(coded[..20].to_vec(), Some(Coding::Gzip), 64).is_err());
    }

    #[test]
    fn a_coding_is_read_as_servers_write_it() {
        let of = |v: &'static str| {
            let mut h = HeaderMap::new();
            h.insert(
                reqwest::header::CONTENT_ENCODING,
                HeaderValue::from_static(v),
            );
            Coding::of(&h)
        };
        assert_eq!(of("GZIP"), Some(Coding::Gzip));
        assert_eq!(of("br"), Some(Coding::Brotli));
        assert_eq!(of("identity"), None);
        assert_eq!(of("aws-chunked"), None);
        assert_eq!(Coding::of(&HeaderMap::new()), None);
    }
}
