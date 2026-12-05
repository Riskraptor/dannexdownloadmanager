//! eD2k's packets on TCP: a protocol byte (0xE3 eDonkey, 0xC5 eMule's extensions, 0xD4 those
//! zlib-packed), the length of what follows (little-endian u32: the opcode and its payload), the
//! opcode, the payload. Numbers are little-endian; strings are a u16 length and UTF-8 bytes.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::Md4Hash;

pub(crate) const PROT_EDONKEY: u8 = 0xE3;
pub(crate) const PROT_EMULE: u8 = 0xC5;
pub(crate) const PROT_PACKED: u8 = 0xD4;

/// The largest packet taken: a part's data comes in packets of about 10 KB, a server's list of
/// sources or servers in a few KB; anything this large is a broken or hostile peer.
pub(crate) const MAX_PACKET: usize = 2 << 20;

/// A packet: its protocol (after unpacking: never `PROT_PACKED`), opcode and payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Packet {
    pub proto: u8,
    pub opcode: u8,
    pub payload: Vec<u8>,
}

impl Packet {
    pub fn new(proto: u8, opcode: u8, payload: Vec<u8>) -> Packet {
        Packet {
            proto,
            opcode,
            payload,
        }
    }

    pub fn edonkey(opcode: u8, payload: Vec<u8>) -> Packet {
        Packet::new(PROT_EDONKEY, opcode, payload)
    }

    pub fn emule(opcode: u8, payload: Vec<u8>) -> Packet {
        Packet::new(PROT_EMULE, opcode, payload)
    }

    /// The bytes on the wire.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(6 + self.payload.len());
        out.push(self.proto);
        out.extend_from_slice(&(self.payload.len() as u32 + 1).to_le_bytes());
        out.push(self.opcode);
        out.extend_from_slice(&self.payload);
        out
    }

    pub fn reader(&self) -> Reader<'_> {
        Reader::new(&self.payload)
    }
}

/// The next packet from `r`, unpacked.
pub(crate) async fn read_packet<R: AsyncRead + Unpin>(r: &mut R) -> io::Result<Packet> {
    let mut head = [0u8; 5];
    r.read_exact(&mut head).await?;
    let proto = head[0];
    let len = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if !matches!(proto, PROT_EDONKEY | PROT_EMULE | PROT_PACKED) {
        return Err(bad(format!("unknown protocol byte {proto:#04x}")));
    }
    if len == 0 || len > MAX_PACKET {
        return Err(bad(format!("a packet of {len} bytes")));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body).await?;
    let opcode = body[0];
    body.remove(0);
    if proto == PROT_PACKED {
        let payload = inflate(&body, MAX_PACKET)?;
        return Ok(Packet::new(PROT_EMULE, opcode, payload));
    }
    Ok(Packet::new(proto, opcode, body))
}

pub(crate) async fn write_packet<W: AsyncWrite + Unpin>(w: &mut W, p: &Packet) -> io::Result<()> {
    w.write_all(&p.encode()).await
}

/// A zlib stream inflated, at most `max` bytes.
pub(crate) fn inflate(data: &[u8], max: usize) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(data)
        .take(max as u64 + 1)
        .read_to_end(&mut out)?;
    if out.len() > max {
        return Err(bad("a packed packet inflates past its limit"));
    }
    Ok(out)
}

/// `data` as a zlib stream (as other clients send blocks).
#[cfg(any(test, feature = "lab"))]
pub(crate) fn deflate(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(data).expect("writes into memory");
    z.finish().expect("writes into memory")
}

pub(crate) fn bad(why: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.into())
}

/// A payload read from the front, every length checked.
pub(crate) struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Reader<'a> {
        Reader { buf, pos: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    pub fn bytes(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if self.remaining() < n {
            return Err(bad("a packet shorter than its fields"));
        }
        let b = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(b)
    }

    pub fn rest(&mut self) -> &'a [u8] {
        let b = &self.buf[self.pos..];
        self.pos = self.buf.len();
        b
    }

    pub fn u8(&mut self) -> io::Result<u8> {
        Ok(self.bytes(1)?[0])
    }

    pub fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_le_bytes(self.bytes(2)?.try_into().expect("2")))
    }

    pub fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().expect("4")))
    }

    pub fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.bytes(8)?.try_into().expect("8")))
    }

    pub fn hash(&mut self) -> io::Result<Md4Hash> {
        Ok(self.bytes(16)?.try_into().expect("16"))
    }

    /// A u16-length string.
    pub fn string(&mut self) -> io::Result<String> {
        let n = self.u16()? as usize;
        Ok(text(self.bytes(n)?))
    }
}

/// eD2k text: UTF-8 (a leading byte order mark dropped), anything else replaced.
pub(crate) fn text(b: &[u8]) -> String {
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    String::from_utf8_lossy(b).into_owned()
}

/// A payload written field by field.
pub(crate) trait Put {
    fn put_u8(&mut self, v: u8);
    fn put_u16(&mut self, v: u16);
    fn put_u32(&mut self, v: u32);
    fn put_u64(&mut self, v: u64);
    fn put_hash(&mut self, h: &Md4Hash);
    fn put_string(&mut self, s: &str);
}

impl Put for Vec<u8> {
    fn put_u8(&mut self, v: u8) {
        self.push(v);
    }
    fn put_u16(&mut self, v: u16) {
        self.extend_from_slice(&v.to_le_bytes());
    }
    fn put_u32(&mut self, v: u32) {
        self.extend_from_slice(&v.to_le_bytes());
    }
    fn put_u64(&mut self, v: u64) {
        self.extend_from_slice(&v.to_le_bytes());
    }
    fn put_hash(&mut self, h: &Md4Hash) {
        self.extend_from_slice(h);
    }
    fn put_string(&mut self, s: &str) {
        let b = s.as_bytes();
        let n = b.len().min(u16::MAX as usize);
        self.put_u16(n as u16);
        self.extend_from_slice(&b[..n]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn packets_round_trip_and_packed_ones_unpack() {
        let p = Packet::edonkey(0x01, vec![1, 2, 3]);
        let bytes = p.encode();
        assert_eq!(bytes, vec![0xE3, 4, 0, 0, 0, 0x01, 1, 2, 3]);
        let mut r = &bytes[..];
        assert_eq!(read_packet(&mut r).await.unwrap(), p);

        let payload = vec![7u8; 5000];
        let packed = Packet::new(PROT_PACKED, 0x40, deflate(&payload)).encode();
        let mut r = &packed[..];
        assert_eq!(
            read_packet(&mut r).await.unwrap(),
            Packet::emule(0x40, payload)
        );
    }

    #[tokio::test]
    async fn broken_packets_are_refused() {
        for bytes in [
            vec![0x99, 1, 0, 0, 0, 1],                // unknown protocol
            vec![0xE3, 0, 0, 0, 0],                   // no opcode
            vec![0xE3, 0xFF, 0xFF, 0xFF, 0x7F, 1, 2], // far too long
            vec![0xE3, 9, 0, 0, 0, 1, 2],             // cut short
        ] {
            let mut r = &bytes[..];
            assert!(read_packet(&mut r).await.is_err(), "{bytes:?}");
        }
    }

    #[test]
    fn reader_checks_lengths() {
        let mut v = Vec::new();
        v.put_u16(0x0201);
        v.put_u32(7);
        v.put_string("dé");
        v.put_hash(&[9; 16]);
        let mut r = Reader::new(&v);
        assert_eq!(r.u16().unwrap(), 0x0201);
        assert_eq!(r.u32().unwrap(), 7);
        assert_eq!(r.string().unwrap(), "dé");
        assert_eq!(r.hash().unwrap(), [9; 16]);
        assert!(r.u8().is_err());
        assert_eq!(text(&[0xEF, 0xBB, 0xBF, b'a']), "a");
    }
}
