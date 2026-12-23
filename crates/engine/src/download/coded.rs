//! An answer compressed for the way (`Content-Encoding`). DDM asks for a file's bytes as they
//! are (`Accept-Encoding: identity`, `build`); what a server compresses all the same is undone as
//! it is written, or it would be saved compressed under its plain name. The length such an answer
//! gives is the compressed one's, and so are its ranges: the file comes on one connection, its
//! size unknown, and the compression's own end says whether it came whole.

use std::io::Write;

use brotli_decompressor::DecompressorWriter;
use flate2::write::GzDecoder;
use flate2::{Decompress, FlushDecompress, Status};
use zstd::stream::raw::{Decoder as ZstdDecoder, Operation as _};

use super::*;

/// How an answer is compressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Coding {
    Gzip,
    Deflate,
    Brotli,
    Zstd,
}

impl Coding {
    pub(super) fn name(self) -> &'static str {
        match self {
            Coding::Gzip => "gzip",
            Coding::Deflate => "deflate",
            Coding::Brotli => "br",
            Coding::Zstd => "zstd",
        }
    }

    /// The file is itself of this kind (`backup.tar.gz`): a server that names its compression
    /// then describes the file, not the way it sends it, and browsers save it as it comes.
    fn is_the_files_own(self, h: &HeaderMap, url: &Url) -> bool {
        let name = naming::file_name(header_text(h, header::CONTENT_DISPOSITION).as_deref(), url);
        let ext = Path::new(&name).extension().and_then(|e| e.to_str());
        let mime = header_str(h, header::CONTENT_TYPE).unwrap_or_default();
        let mime = mime.split(';').next().unwrap_or_default().trim();
        let (names, types): (&[&str], &[&str]) = match self {
            Coding::Gzip => (
                &["gz", "tgz", "svgz", "emz", "wmz"],
                &[
                    "application/gzip",
                    "application/x-gzip",
                    "application/x-tgz",
                    "application/x-gtar",
                    "application/x-compressed-tar",
                ],
            ),
            Coding::Brotli => (&["br", "tbr"], &["application/x-brotli"]),
            Coding::Zstd => (
                &["zst", "tzst"],
                &["application/zstd", "application/x-zstd"],
            ),
            Coding::Deflate => (&[], &[]),
        };
        ext.is_some_and(|e| names.iter().any(|n| e.eq_ignore_ascii_case(n)))
            || types.iter().any(|t| mime.eq_ignore_ascii_case(t))
    }

    /// How many of the first bytes tell whether something is compressed so (`begins`).
    pub(super) fn mark(self) -> usize {
        match self {
            Coding::Gzip | Coding::Deflate => 2,
            Coding::Zstd => 4,
            Coding::Brotli => 0,
        }
    }

    /// Whether what starts with `start` is compressed as the server says: some name a
    /// compression and send the file as it is. Brotli has no mark to tell it by.
    pub(super) fn begins(self, start: &[u8]) -> bool {
        match self {
            Coding::Gzip => start.starts_with(&[0x1f, 0x8b]),
            // A frame, or one to skip before it.
            Coding::Zstd => {
                start.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
                    || matches!(start, [0x50..=0x5f, 0x2a, 0x4d, 0x18, ..])
            }
            Coding::Deflate | Coding::Brotli => true,
        }
    }
}

/// How the answer with the headers `h`, from `url`, is compressed for the way: None when it isn't,
/// when its compression is the file's own (`backup.tar.gz`), or when DDM doesn't know it (words
/// that name no compression: `aws-chunked`, a character set). Its bytes are then the file's.
pub(super) fn coding(h: &HeaderMap, url: &Url) -> Option<Coding> {
    let mut found = None;
    for v in h.get_all(header::CONTENT_ENCODING) {
        for name in v.to_str().unwrap_or_default().split(',') {
            let one = match name.trim().to_ascii_lowercase().as_str() {
                "gzip" | "x-gzip" => Coding::Gzip,
                "deflate" => Coding::Deflate,
                "br" => Coding::Brotli,
                "zstd" => Coding::Zstd,
                _ => continue,
            };
            // Compressed twice: no server is known to; left as it comes.
            if found.replace(one).is_some() {
                return None;
            }
        }
    }
    found.filter(|c| !c.is_the_files_own(h, url))
}

/// How much is uncompressed at a time, before it is written.
const STEP: usize = 128 << 10;

/// What can't be uncompressed: cut off, or damaged on the way.
fn damaged() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "damaged compressed data")
}

/// A compressed answer, uncompressed into `W` as it comes.
pub(super) struct Unpack<W: Write> {
    coding: Coding,
    /// The first bytes, until they tell whether it is compressed at all (`Coding::begins`).
    held: Vec<u8>,
    way: Option<Way<W>>,
}

enum Way<W: Write> {
    /// Nothing given yet.
    Start(W),
    /// Not compressed, whatever the server says.
    Plain(W),
    Gzip(Box<GzDecoder<W>>),
    Deflate {
        with: Box<Decompress>,
        to: W,
        ended: bool,
    },
    Brotli {
        with: Box<DecompressorWriter<W>>,
        failed: bool,
    },
    Zstd {
        with: ZstdDecoder<'static>,
        to: W,
        ended: bool,
    },
    /// It ended; whatever follows isn't the file's.
    Ended(W),
}

impl<W: Write> Unpack<W> {
    pub(super) fn new(coding: Coding, to: W) -> Self {
        Unpack {
            coding,
            held: Vec::new(),
            way: Some(Way::Start(to)),
        }
    }

    /// Where it goes.
    pub(super) fn to(&mut self) -> Option<&mut W> {
        Some(match self.way.as_mut()? {
            Way::Start(w) | Way::Plain(w) | Way::Ended(w) => w,
            Way::Gzip(d) => d.get_mut(),
            Way::Deflate { to, .. } | Way::Zstd { to, .. } => to,
            Way::Brotli { with, .. } => with.get_mut(),
        })
    }

    /// The next bytes of the answer.
    pub(super) fn push(&mut self, data: &[u8]) -> io::Result<()> {
        if !matches!(self.way, Some(Way::Start(_))) {
            return self.feed(data);
        }
        self.held.extend_from_slice(data);
        if self.held.len() < self.coding.mark() {
            return Ok(());
        }
        self.start()
    }

    /// Its first bytes are there: how it goes on, and those bytes.
    fn start(&mut self) -> io::Result<()> {
        let Some(Way::Start(to)) = self.way.take() else {
            return Err(damaged());
        };
        let held = std::mem::take(&mut self.held);
        self.way = Some(if !self.coding.begins(&held) {
            Way::Plain(to)
        } else {
            match self.coding {
                Coding::Gzip => Way::Gzip(Box::new(GzDecoder::new(to))),
                Coding::Deflate => Way::Deflate {
                    // With zlib's two bytes around it, as it should be, or bare, as some send it.
                    with: Box::new(Decompress::new(is_zlib(&held))),
                    to,
                    ended: false,
                },
                Coding::Brotli => Way::Brotli {
                    with: Box::new(DecompressorWriter::new(to, STEP)),
                    failed: false,
                },
                Coding::Zstd => Way::Zstd {
                    with: ZstdDecoder::new()?,
                    to,
                    ended: false,
                },
            }
        });
        self.feed(&held)
    }

    fn feed(&mut self, mut data: &[u8]) -> io::Result<()> {
        loop {
            match self.way.as_mut().ok_or_else(damaged)? {
                Way::Start(_) | Way::Ended(_) => return Ok(()),
                Way::Plain(w) => return w.write_all(data),
                Way::Gzip(d) => {
                    data = &data[taken(d, data)?..];
                    if data.is_empty() {
                        return Ok(());
                    }
                    // Its end, and more: another one after it, or nothing of the file's.
                    let Some(Way::Gzip(d)) = self.way.take() else {
                        return Err(damaged());
                    };
                    let to = d.finish()?;
                    self.way = Some(match data[0] {
                        0x1f => Way::Gzip(Box::new(GzDecoder::new(to))),
                        _ => Way::Ended(to),
                    });
                }
                Way::Deflate { with, to, ended } => return inflate(with, to, ended, data),
                Way::Brotli { with, failed } => {
                    let all = taken(with, data);
                    *failed |= all.is_err();
                    return all.map(|_| ());
                }
                Way::Zstd { with, to, ended } => return unzstd(with, to, ended, data),
            }
        }
    }

    /// The answer ended: everything is written, or it was cut off before its own end.
    pub(super) fn end(mut self) -> io::Result<()> {
        // Shorter than its mark: not compressed.
        if matches!(self.way, Some(Way::Start(_))) {
            let held = std::mem::take(&mut self.held);
            return match self.way.as_mut() {
                Some(Way::Start(to)) => to.write_all(&held),
                _ => Ok(()),
            };
        }
        match self.way.take().ok_or_else(damaged)? {
            Way::Start(_) | Way::Plain(_) | Way::Ended(_) => Ok(()),
            Way::Gzip(d) => d.finish().map(|_| ()),
            Way::Deflate { ended, .. } | Way::Zstd { ended, .. } => {
                ended.then_some(()).ok_or_else(damaged)
            }
            Way::Brotli { mut with, failed } => match failed {
                true => Err(damaged()),
                false => with.close(),
            },
        }
    }
}

/// How much of `data` `w` took: all of it, or less once its compressed data has ended.
fn taken(w: &mut impl Write, data: &[u8]) -> io::Result<usize> {
    let mut at = 0;
    while at < data.len() {
        match w.write(&data[at..]) {
            Ok(0) => break,
            Ok(n) => at += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(at)
}

/// zlib's header: its method (8) and its check (a multiple of 31).
fn is_zlib(start: &[u8]) -> bool {
    matches!(start, [a, b, ..] if a & 0x0f == 8 && ((u16::from(*a) << 8) | u16::from(*b)) % 31 == 0)
}

fn inflate(
    with: &mut Decompress,
    to: &mut impl Write,
    ended: &mut bool,
    mut data: &[u8],
) -> io::Result<()> {
    let mut buf = vec![0; STEP];
    while !*ended {
        let (read, made) = (with.total_in(), with.total_out());
        let status = with
            .decompress(data, &mut buf, FlushDecompress::None)
            .map_err(|_| damaged())?;
        let read = (with.total_in() - read) as usize;
        let made = (with.total_out() - made) as usize;
        to.write_all(&buf[..made])?;
        data = &data[read..];
        *ended = status == Status::StreamEnd;
        // Everything it had to say for now: what is left over would have filled the buffer.
        if (data.is_empty() && made < buf.len()) || (read == 0 && made == 0) {
            break;
        }
    }
    Ok(())
}

fn unzstd(
    with: &mut ZstdDecoder<'_>,
    to: &mut impl Write,
    ended: &mut bool,
    mut data: &[u8],
) -> io::Result<()> {
    let mut buf = vec![0; STEP];
    while !data.is_empty() {
        // Nothing of the file's after its end, unless it is another frame.
        if *ended && !matches!(data[0], 0x28 | 0x50..=0x5f) {
            break;
        }
        loop {
            let step = with.run_on_buffers(data, &mut buf).map_err(|_| damaged())?;
            to.write_all(&buf[..step.bytes_written])?;
            data = &data[step.bytes_read..];
            *ended = step.remaining == 0;
            if *ended || (data.is_empty() && step.bytes_written < buf.len()) {
                break;
            }
            if step.bytes_read == 0 && step.bytes_written == 0 {
                return Err(damaged());
            }
        }
    }
    Ok(())
}

/// The start of a compressed answer's file, from its first bytes, for a look at it (`look`): at
/// most `most` bytes; fewer, or none, when so few say nothing yet.
pub(super) fn start_of(coding: Coding, data: &[u8], most: usize) -> Vec<u8> {
    struct Few(Vec<u8>, usize);
    impl Write for Few {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            let n = b.len().min(self.1 - self.0.len());
            self.0.extend_from_slice(&b[..n]);
            // Full: the rest isn't uncompressed.
            if n == 0 { Err(damaged()) } else { Ok(n) }
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut unpack = Unpack::new(coding, Few(Vec::new(), most));
    let _ = unpack.push(data);
    // What it made and still holds.
    if let Some(Way::Gzip(d)) = unpack.way.as_mut() {
        let _ = d.flush();
    }
    unpack
        .to()
        .map(|w| std::mem::take(&mut w.0))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text that compresses, longer than one step.
    fn plain() -> Vec<u8> {
        (0..40_000u32)
            .flat_map(|i| format!("line {} of the file\n", i * 7919 % 10_007).into_bytes())
            .collect()
    }

    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut w = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        w.write_all(data).unwrap();
        w.finish().unwrap()
    }

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut w = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        w.write_all(data).unwrap();
        w.finish().unwrap()
    }

    fn deflate(data: &[u8]) -> Vec<u8> {
        let mut w = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        w.write_all(data).unwrap();
        w.finish().unwrap()
    }

    fn zstd(data: &[u8]) -> Vec<u8> {
        zstd::stream::encode_all(data, 3).unwrap()
    }

    /// Brotli's own bytes for "hello\n" (its unpacker's documentation has them).
    const HELLO_BR: &[u8] = b"\x8f\x02\x80hello\n\x03";

    /// `packed` given in pieces of `by` bytes: the file, or None when it isn't whole.
    fn unpacked(coding: Coding, packed: &[u8], by: usize) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut u = Unpack::new(coding, &mut out);
        for piece in packed.chunks(by) {
            u.push(piece).ok()?;
        }
        u.end().ok()?;
        Some(out)
    }

    #[test]
    fn what_a_server_compresses_is_undone() {
        let file = plain();
        let cases = [
            (Coding::Gzip, gzip(&file)),
            (Coding::Deflate, zlib(&file)),
            (Coding::Deflate, deflate(&file)),
            (Coding::Zstd, zstd(&file)),
        ];
        for (coding, packed) in cases {
            for by in [1, 1000, 16 << 10, usize::MAX >> 1] {
                assert!(
                    unpacked(coding, &packed, by).as_deref() == Some(&file[..]),
                    "{coding:?} in pieces of {by}"
                );
            }
            // Cut off anywhere, even in its last bytes: not the whole file.
            for cut in [packed.len() / 2, packed.len() - 1] {
                assert!(
                    unpacked(coding, &packed[..cut], 1000).is_none(),
                    "{coding:?} cut at {cut} of {}",
                    packed.len()
                );
            }
            // What follows its end isn't the file's.
            let mut more = packed.clone();
            more.extend_from_slice(b"\r\n");
            assert!(
                unpacked(coding, &more, 1000).as_deref() == Some(&file[..]),
                "{coding:?} with more after it"
            );
        }
        assert_eq!(
            unpacked(Coding::Brotli, HELLO_BR, 3).as_deref(),
            Some(&b"hello\n"[..])
        );
        assert!(unpacked(Coding::Brotli, &HELLO_BR[..6], 3).is_none());
        // Two one after the other are one file.
        let two = [gzip(b"one "), gzip(b"two")].concat();
        assert_eq!(
            unpacked(Coding::Gzip, &two, 5).as_deref(),
            Some(&b"one two"[..])
        );
    }

    #[test]
    fn a_file_called_compressed_that_isnt_is_left_alone() {
        for coding in [Coding::Gzip, Coding::Zstd] {
            for file in [&b"PK\x03\x04 a file as it is"[..], b"P", b""] {
                assert_eq!(unpacked(coding, file, 1).as_deref(), Some(file));
            }
        }
    }

    #[test]
    fn a_files_own_compression_stays() {
        let of = |coding: &'static str, mime: &'static str, cd: Option<&'static str>, url: &str| {
            let mut h = HeaderMap::new();
            h.insert(header::CONTENT_ENCODING, HeaderValue::from_static(coding));
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
            if let Some(cd) = cd {
                h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_static(cd));
            }
            super::coding(&h, &url.parse().unwrap())
        };
        let tar = "application/x-tar";
        assert_eq!(
            of("gzip", "text/csv", None, "http://h.test/a.csv"),
            Some(Coding::Gzip)
        );
        assert_eq!(
            of("X-GZIP, identity", tar, None, "http://h.test/a.tar"),
            Some(Coding::Gzip)
        );
        assert_eq!(of("br", tar, None, "http://h.test/a"), Some(Coding::Brotli));
        assert_eq!(of("gzip", tar, None, "http://h.test/a.tar.gz"), None);
        assert_eq!(of("gzip", tar, None, "http://h.test/A.TGZ?x=1"), None);
        assert_eq!(
            of(
                "gzip",
                tar,
                Some("attachment; filename=\"b.tar.gz\""),
                "http://h.test/get?id=1"
            ),
            None
        );
        assert_eq!(
            of("gzip", "application/x-gzip", None, "http://h.test/get"),
            None
        );
        assert_eq!(of("zstd", tar, None, "http://h.test/a.tar.zst"), None);
        // Words that name no compression, and one over another.
        for none in ["identity", "aws-chunked", "UTF-8", "gzip, br"] {
            assert_eq!(of(none, tar, None, "http://h.test/a"), None, "{none}");
        }
    }

    #[test]
    fn the_start_of_a_compressed_answer_can_be_looked_at() {
        let page = [&b"<!DOCTYPE html><html>"[..], &plain()].concat();
        for (coding, packed) in [(Coding::Gzip, gzip(&page)), (Coding::Zstd, zstd(&page))] {
            let start = start_of(coding, &packed, 1000);
            assert!(start.starts_with(b"<!DOCTYPE html>"), "{coding:?}");
            assert!(start.len() <= 1000);
        }
        let small = gzip(b"{\"error\":\"no such file\"}");
        assert_eq!(
            start_of(Coding::Gzip, &small, 1000),
            b"{\"error\":\"no such file\"}"
        );
    }
}
