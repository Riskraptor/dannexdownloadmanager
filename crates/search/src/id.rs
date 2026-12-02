//! 160-bit identifiers: DHT node ids and torrents' info hashes share one space (BEP 5), and the
//! XOR of two is their distance.

use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Id(pub [u8; 20]);

impl Id {
    pub fn random() -> Id {
        Id(rand::random())
    }

    pub fn from_slice(b: &[u8]) -> Option<Id> {
        b.try_into().ok().map(Id)
    }

    /// 40 hex digits, upper or lower case.
    pub fn from_hex(s: &str) -> Option<Id> {
        let mut out = [0u8; 20];
        hex::decode_to_slice(s.trim(), &mut out).ok()?;
        Some(Id(out))
    }

    pub fn hex(&self) -> String {
        hex::encode(self.0)
    }

    pub fn distance(&self, other: &Id) -> Id {
        let mut d = [0u8; 20];
        for (i, b) in d.iter_mut().enumerate() {
            *b = self.0[i] ^ other.0[i];
        }
        Id(d)
    }

    /// An id that shares this one's first `bits` bits, the rest random: the target of a walk
    /// that should stay near one part of the space.
    pub fn near(&self, bits: usize) -> Id {
        let mut out = Id::random().0;
        let whole = (bits / 8).min(20);
        out[..whole].copy_from_slice(&self.0[..whole]);
        if whole < 20 && !bits.is_multiple_of(8) {
            let mask = 0xffu8 << (8 - bits % 8);
            out[whole] = (self.0[whole] & mask) | (out[whole] & !mask);
        }
        Id(out)
    }
}

impl fmt::Debug for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", &self.hex()[..8])
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.hex())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_orders_by_shared_prefix() {
        let a = Id([0u8; 20]);
        let mut b = [0u8; 20];
        b[19] = 1;
        let mut c = [0u8; 20];
        c[0] = 0x80;
        assert!(a.distance(&Id(b)) < a.distance(&Id(c)));
        assert_eq!(a.distance(&a), Id::default());
    }

    #[test]
    fn near_keeps_the_prefix() {
        let me = Id([0xabu8; 20]);
        for bits in [0, 3, 8, 13, 160] {
            let n = me.near(bits);
            let d = me.distance(&n);
            let lead = d.0.iter().map(|b| b.leading_zeros()).scan(true, |go, z| {
                let r = go.then_some(z);
                *go = *go && z == 8;
                r
            });
            assert!(lead.sum::<u32>() as usize >= bits, "{bits}");
        }
    }

    #[test]
    fn hex_reads_back() {
        let id = Id::random();
        assert_eq!(Id::from_hex(&id.hex()), Some(id));
        assert_eq!(Id::from_hex(&id.hex().to_uppercase()), Some(id));
        assert_eq!(Id::from_hex("abc"), None);
    }
}
