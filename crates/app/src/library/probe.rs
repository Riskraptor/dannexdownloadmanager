//! What a video file really holds, read from its container's header (a few small reads, no
//! process started): whether it has a picture to show (a track of video that is on, not a
//! cover) and how long it is. MP4 and its kin (`.mp4`, `.m4a`, `.mov`: the `moov` box's tracks
//! and length) and Matroska (`.mkv`, `.webm`, `.mka`: the segment's Info and Tracks). Anything
//! else, or a file cut short, says nothing ([`Probe::default`]), and the Library goes by the
//! file's name as before.
//!
//! So a YouTube download saved as `.webm` or `.mp4` that holds only Opus or AAC is a song, and
//! a short clip is told from a film by its length.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// What a file's header says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Probe {
    /// It has a picture to show (Some(false): only sound); None when it couldn't be read.
    pub video: Option<bool>,
    /// Its length in seconds, when the header says it.
    pub length: Option<f64>,
}

/// At most this many boxes or elements looked at in one file (a broken one never spins).
const MOST: usize = 20_000;

/// The file at `path`, read (nothing when it can't be opened).
pub fn file(path: &Path) -> Probe {
    let Ok(mut f) = std::fs::File::open(path) else {
        return Probe::default();
    };
    let len = f.metadata().map_or(0, |m| m.len());
    read(&mut f, len)
}

/// What `r` (`len` bytes) holds: MP4 or Matroska, by its first bytes.
pub fn read<R: Read + Seek>(r: &mut R, len: u64) -> Probe {
    let mut head = [0u8; 8];
    if r.seek(SeekFrom::Start(0)).is_err() || r.read_exact(&mut head).is_err() {
        return Probe::default();
    }
    if head[..4] == [0x1A, 0x45, 0xDF, 0xA3] {
        return Matroska::default().read(r, len).unwrap_or_default();
    }
    let mp4_start = [
        b"ftyp", b"moov", b"mdat", b"free", b"skip", b"wide", b"pnot",
    ];
    if mp4_start.iter().any(|t| head[4..8] == **t) {
        return Mp4::default().read(r, len).unwrap_or_default();
    }
    Probe::default()
}

fn u32_at(b: &[u8], at: usize) -> u64 {
    u64::from(u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]))
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    let mut x = [0u8; 8];
    x.copy_from_slice(&b[at..at + 8]);
    u64::from_be_bytes(x)
}

/// `n` bytes at `at` (a few dozen at most: a leaf's start).
fn bytes_at<R: Read + Seek>(r: &mut R, at: u64, n: usize) -> Option<Vec<u8>> {
    r.seek(SeekFrom::Start(at)).ok()?;
    let mut b = vec![0u8; n];
    r.read_exact(&mut b).ok()?;
    Some(b)
}

/// One `trak` of an MP4, as its boxes say.
#[derive(Default)]
struct Track {
    enabled: bool,
    handler: [u8; 4],
    codec: [u8; 4],
}

/// An MP4's boxes walked: its tracks, its timescale and lengths.
#[derive(Default)]
struct Mp4 {
    seen: usize,
    moov: bool,
    tracks: usize,
    video: bool,
    timescale: u64,
    duration: u64,
    fragments: u64,
    track: Option<Track>,
}

impl Mp4 {
    fn read<R: Read + Seek>(mut self, r: &mut R, len: u64) -> Option<Probe> {
        self.walk(r, 0, len, 0)?;
        if !self.moov || self.tracks == 0 {
            return None;
        }
        let ticks = if self.duration > 0 && self.duration != u64::from(u32::MAX) {
            self.duration
        } else {
            self.fragments
        };
        let length =
            (self.timescale > 0 && ticks > 0).then(|| ticks as f64 / self.timescale as f64);
        Some(Probe {
            video: Some(self.video),
            length,
        })
    }

    /// The boxes from `start` to `end`, `depth` down.
    fn walk<R: Read + Seek>(&mut self, r: &mut R, start: u64, end: u64, depth: u32) -> Option<()> {
        let mut at = start;
        while at + 8 <= end {
            self.seen += 1;
            if self.seen > MOST {
                return None;
            }
            let h = bytes_at(r, at, 8)?;
            let mut size = u32_at(&h, 0);
            let kind: [u8; 4] = [h[4], h[5], h[6], h[7]];
            let mut body = at + 8;
            if size == 1 {
                size = u64_at(&bytes_at(r, at + 8, 8)?, 0);
                body += 8;
            } else if size == 0 {
                size = end - at;
            }
            if size < body - at {
                return None;
            }
            let next = at.saturating_add(size).min(end);
            match &kind {
                b"moov" if depth == 0 => {
                    self.walk(r, body, next, 1)?;
                    self.moov = true;
                    // All that is wanted is in it.
                    return Some(());
                }
                b"mdia" | b"minf" | b"stbl" | b"mvex" if depth < 6 => {
                    self.walk(r, body, next, depth + 1)?;
                }
                b"trak" if depth == 1 => {
                    self.track = Some(Track::default());
                    self.walk(r, body, next, depth + 1)?;
                    if let Some(t) = self.track.take() {
                        self.tracks += 1;
                        // A cover kept as a track (one JPEG or PNG) isn't a picture to watch.
                        let cover = matches!(&t.codec, b"jpeg" | b"png " | b"mjpg");
                        if t.enabled && &t.handler == b"vide" && !cover {
                            self.video = true;
                        }
                    }
                }
                b"mvhd" => {
                    let b = bytes_at(r, body, 32)?;
                    if b[0] == 1 {
                        self.timescale = u32_at(&b, 20);
                        self.duration = u64_at(&b, 24);
                    } else {
                        self.timescale = u32_at(&b, 12);
                        self.duration = u32_at(&b, 16);
                    }
                }
                b"mehd" => {
                    let b = bytes_at(r, body, 8)?;
                    self.fragments = if b[0] == 1 {
                        u64_at(&bytes_at(r, body + 4, 8)?, 0)
                    } else {
                        u32_at(&b, 4)
                    };
                }
                b"tkhd" => {
                    let b = bytes_at(r, body, 4)?;
                    if let Some(t) = &mut self.track {
                        t.enabled = b[3] & 1 == 1;
                    }
                }
                b"hdlr" => {
                    let b = bytes_at(r, body, 12)?;
                    if let Some(t) = &mut self.track {
                        t.handler = [b[8], b[9], b[10], b[11]];
                    }
                }
                b"stsd" => {
                    let b = bytes_at(r, body, 16)?;
                    if let Some(t) = &mut self.track {
                        t.codec = [b[12], b[13], b[14], b[15]];
                    }
                }
                _ => {}
            }
            if next <= at {
                return None;
            }
            at = next;
        }
        Some(())
    }
}

// Matroska's element ids (with their length bits, as written).
const SEGMENT: u64 = 0x1853_8067;
const INFO: u64 = 0x1549_A966;
const TIMESCALE: u64 = 0x2A_D7B1;
const DURATION: u64 = 0x4489;
const TRACKS: u64 = 0x1654_AE6B;
const TRACK_ENTRY: u64 = 0xAE;
const TRACK_TYPE: u64 = 0x83;
const FLAG_ENABLED: u64 = 0xB9;
const CLUSTER: u64 = 0x1F43_B675;

/// A Matroska file's elements walked: its Info and its Tracks.
#[derive(Default)]
struct Matroska {
    seen: usize,
    tracks: usize,
    video: bool,
    info: bool,
    timescale: Option<u64>,
    duration: Option<f64>,
}

/// An element's header: its id, where its body starts, its size (None: unknown).
struct Element {
    id: u64,
    body: u64,
    size: Option<u64>,
}

/// An EBML number at `at`: its value (the length bits kept for an id, taken off for a size), how
/// many bytes, and whether every bit of a size is set (an unknown size).
fn vint<R: Read + Seek>(r: &mut R, at: u64, id: bool) -> Option<(u64, u64, bool)> {
    let first = bytes_at(r, at, 1)?[0];
    let n = first.leading_zeros() as usize + 1;
    if first == 0 || (id && n > 4) {
        return None;
    }
    let rest = if n > 1 {
        bytes_at(r, at + 1, n - 1)?
    } else {
        Vec::new()
    };
    let mut v = if id {
        u64::from(first)
    } else {
        u64::from(first) & (0xFF_u64 >> n)
    };
    for b in rest {
        v = (v << 8) | u64::from(b);
    }
    let all_ones = !id && v == (1u64 << (7 * n)) - 1;
    Some((v, n as u64, all_ones))
}

fn element<R: Read + Seek>(r: &mut R, at: u64) -> Option<Element> {
    let (id, n, _) = vint(r, at, true)?;
    let (size, m, unknown) = vint(r, at + n, false)?;
    Some(Element {
        id,
        body: at + n + m,
        size: (!unknown).then_some(size),
    })
}

/// A Matroska unsigned number's body.
fn uint(b: &[u8]) -> u64 {
    b.iter().fold(0, |v, &x| (v << 8) | u64::from(x))
}

impl Matroska {
    fn read<R: Read + Seek>(mut self, r: &mut R, len: u64) -> Option<Probe> {
        // The EBML header, then the segment.
        let head = element(r, 0)?;
        let mut at = head.body + head.size?;
        while at < len {
            let e = element(r, at)?;
            if e.id == SEGMENT {
                let end = e.size.map_or(len, |s| (e.body + s).min(len));
                let _ = self.segment(r, e.body, end);
                break;
            }
            at = e.body + e.size?;
        }
        if self.tracks == 0 {
            return None;
        }
        let length = self
            .duration
            .map(|d| d * self.timescale.unwrap_or(1_000_000) as f64 / 1e9)
            .filter(|l| *l > 0.0 && l.is_finite());
        Some(Probe {
            video: Some(self.video),
            length,
        })
    }

    /// The segment's elements until its Info and Tracks are read (or its clusters start).
    fn segment<R: Read + Seek>(&mut self, r: &mut R, start: u64, end: u64) -> Option<()> {
        let mut at = start;
        while at < end && !(self.info && self.tracks > 0) {
            self.seen += 1;
            if self.seen > MOST {
                return None;
            }
            let e = element(r, at)?;
            match e.id {
                CLUSTER if self.tracks > 0 => return Some(()),
                INFO => self.info(r, e.body, e.body + e.size?)?,
                TRACKS => self.tracks(r, e.body, e.body + e.size?)?,
                _ => {}
            }
            // An unknown size past here: nothing more can be skipped.
            at = e.body + e.size?;
        }
        Some(())
    }

    fn info<R: Read + Seek>(&mut self, r: &mut R, start: u64, end: u64) -> Option<()> {
        self.info = true;
        let mut at = start;
        while at < end {
            self.seen += 1;
            if self.seen > MOST {
                return None;
            }
            let e = element(r, at)?;
            let size = e.size?;
            match e.id {
                TIMESCALE if size <= 8 => {
                    self.timescale = Some(uint(&bytes_at(r, e.body, size as usize)?));
                }
                DURATION if size == 4 => {
                    let b = bytes_at(r, e.body, 4)?;
                    self.duration = Some(f64::from(f32::from_be_bytes([b[0], b[1], b[2], b[3]])));
                }
                DURATION if size == 8 => {
                    let b = bytes_at(r, e.body, 8)?;
                    self.duration = Some(f64::from_bits(u64_at(&b, 0)));
                }
                _ => {}
            }
            at = e.body + size;
        }
        Some(())
    }

    fn tracks<R: Read + Seek>(&mut self, r: &mut R, start: u64, end: u64) -> Option<()> {
        let mut at = start;
        while at < end {
            self.seen += 1;
            if self.seen > MOST {
                return None;
            }
            let e = element(r, at)?;
            let size = e.size?;
            if e.id == TRACK_ENTRY {
                let (mut kind, mut enabled) = (0, true);
                let mut inner = e.body;
                while inner < e.body + size {
                    self.seen += 1;
                    if self.seen > MOST {
                        return None;
                    }
                    let f = element(r, inner)?;
                    let fs = f.size?;
                    if matches!(f.id, TRACK_TYPE | FLAG_ENABLED) && fs <= 8 {
                        let v = uint(&bytes_at(r, f.body, fs as usize)?);
                        if f.id == TRACK_TYPE {
                            kind = v;
                        } else {
                            enabled = v != 0;
                        }
                    }
                    inner = f.body + fs;
                }
                self.tracks += 1;
                // 1: video (2: audio, 17: subtitles...).
                if kind == 1 && enabled {
                    self.video = true;
                }
            }
            at = e.body + size;
        }
        Some(())
    }
}

/// Made-up files for the tests: the smallest MP4s and Matroska files that say what is wanted.
#[cfg(test)]
pub mod fake {
    fn mp4_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        b.extend_from_slice(kind);
        b.extend_from_slice(body);
        b
    }

    fn trak(handler: &[u8; 4], codec: &[u8; 4], enabled: bool) -> Vec<u8> {
        let tkhd = mp4_box(b"tkhd", &[0, 0, 0, u8::from(enabled), 0, 0, 0, 0]);
        let mut hdlr = vec![0u8; 8];
        hdlr.extend_from_slice(handler);
        hdlr.extend_from_slice(&[0u8; 12]);
        let hdlr = mp4_box(b"hdlr", &hdlr);
        let mut entry = 16u32.to_be_bytes().to_vec();
        entry.extend_from_slice(codec);
        entry.extend_from_slice(&[0u8; 8]);
        let mut stsd = vec![0, 0, 0, 0, 0, 0, 0, 1];
        stsd.extend_from_slice(&entry);
        let stbl = mp4_box(b"stbl", &mp4_box(b"stsd", &stsd));
        let minf = mp4_box(b"minf", &stbl);
        let mdia = mp4_box(b"mdia", &[hdlr, minf].concat());
        mp4_box(b"trak", &[tkhd, mdia].concat())
    }

    /// An MP4 of `secs` seconds with a video track (`video`) and a sound track; `moov` after
    /// a big `mdat` when `moov_last` (as a file not made for streaming has it).
    pub fn mp4(video: bool, secs: u32, moov_last: bool) -> Vec<u8> {
        let mut mvhd = vec![0u8; 12];
        mvhd.extend_from_slice(&1000u32.to_be_bytes());
        mvhd.extend_from_slice(&(secs * 1000).to_be_bytes());
        mvhd.extend_from_slice(&[0u8; 80]);
        let mut moov = mp4_box(b"mvhd", &mvhd);
        if video {
            moov.extend(trak(b"vide", b"avc1", true));
        }
        moov.extend(trak(b"soun", b"mp4a", true));
        // A cover kept as a track never makes it a video.
        moov.extend(trak(b"vide", b"jpeg", true));
        let moov = mp4_box(b"moov", &moov);
        let ftyp = mp4_box(b"ftyp", b"isom\0\0\x02\0isomiso2mp41");
        let mdat = mp4_box(b"mdat", &vec![0u8; 50_000]);
        if moov_last {
            [ftyp, mdat, moov].concat()
        } else {
            [ftyp, moov, mdat].concat()
        }
    }

    fn el(id: &[u8], body: &[u8]) -> Vec<u8> {
        let mut b = id.to_vec();
        // An 8-byte size, as muxers often write it.
        b.push(0x01);
        b.extend_from_slice(&(body.len() as u64).to_be_bytes()[1..]);
        b.extend_from_slice(body);
        b
    }

    /// A WebM of `secs` seconds: a video track (`video`) and an Opus one, then a cluster.
    pub fn webm(video: bool, secs: f64) -> Vec<u8> {
        let ebml = el(&[0x1A, 0x45, 0xDF, 0xA3], &el(&[0x42, 0x82], b"webm"));
        let info = el(
            &[0x15, 0x49, 0xA9, 0x66],
            &[
                el(&[0x2A, 0xD7, 0xB1], &[0x0F, 0x42, 0x40]),
                el(&[0x44, 0x89], &(secs * 1000.0).to_be_bytes()),
            ]
            .concat(),
        );
        let entry = |kind: u8| {
            el(
                &[0xAE],
                &[el(&[0xD7], &[1]), el(&[0x83], &[kind]), el(&[0x86], b"X")].concat(),
            )
        };
        let mut tracks = Vec::new();
        if video {
            tracks.extend(entry(1));
        }
        tracks.extend(entry(2));
        let tracks = el(&[0x16, 0x54, 0xAE, 0x6B], &tracks);
        let cluster = el(&[0x1F, 0x43, 0xB6, 0x75], &[0u8; 64]);
        // The segment's size unknown (as a live recording writes it).
        let mut seg = vec![
            0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        ];
        seg.extend([info, tracks, cluster].concat());
        [ebml, seg].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn probe(bytes: Vec<u8>) -> Probe {
        let len = bytes.len() as u64;
        read(&mut Cursor::new(bytes), len)
    }

    #[test]
    fn mp4_tracks_and_length() {
        for moov_last in [false, true] {
            let v = probe(fake::mp4(true, 600, moov_last));
            assert_eq!(v.video, Some(true), "moov last: {moov_last}");
            assert_eq!(v.length, Some(600.0));
            let a = probe(fake::mp4(false, 215, moov_last));
            assert_eq!(
                a.video,
                Some(false),
                "only sound (its cover isn't a picture)"
            );
            assert_eq!(a.length, Some(215.0));
        }
    }

    #[test]
    fn matroska_tracks_and_length() {
        let v = probe(fake::webm(true, 95.5));
        assert_eq!(v.video, Some(true));
        assert!((v.length.unwrap() - 95.5).abs() < 0.01, "{v:?}");
        let a = probe(fake::webm(false, 240.0));
        assert_eq!(a.video, Some(false));
        assert!((a.length.unwrap() - 240.0).abs() < 0.01);
    }

    #[test]
    fn anything_else_says_nothing() {
        assert_eq!(probe(b"RIFF\0\0\0\0AVI LIST".to_vec()), Probe::default());
        assert_eq!(probe(Vec::new()), Probe::default());
        // Cut short in its moov: nothing, not a guess.
        let mut cut = fake::mp4(true, 60, false);
        cut.truncate(40);
        assert_eq!(probe(cut).video, None);
        let mut cut = fake::webm(true, 60.0);
        cut.truncate(30);
        assert_eq!(probe(cut).video, None);
        assert_eq!(file(Path::new("no/such/file.mp4")), Probe::default());
    }
}
