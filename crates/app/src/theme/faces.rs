//! Which face of a font collection (a `.ttc`, several fonts in one file) is its plain one.

/// The face to draw `font` with: in a collection the upright one whose weight is nearest to
/// regular, the first of them; 0 for a single font, or one that can't be read. A collection's
/// first face isn't always its regular one: a Mac's Songti begins with its black, and Chinese
/// names were drawn very bold where the font before it in the list is missing.
pub(super) fn regular_face(font: &[u8]) -> u32 {
    if font.get(..4) != Some(b"ttcf") {
        return 0;
    }
    let faces = u32_at(font, 8).unwrap_or(0).min(64);
    (0..faces)
        .filter_map(|i| {
            let at = u32_at(font, 12 + 4 * i as usize)? as usize;
            Some((distance(font, at)?, i))
        })
        .min()
        .map_or(0, |(_, i)| i)
}

/// How far the face whose table directory is at `at` is from an upright regular one.
fn distance(font: &[u8], at: usize) -> Option<(bool, u16)> {
    let tables = u16_at(font, at.checked_add(4)?)? as usize;
    let os2 = (0..tables).find_map(|i| {
        let entry = at.checked_add(12 + 16 * i)?;
        (font.get(entry..entry.checked_add(4)?)? == b"OS/2")
            .then(|| u32_at(font, entry + 8))
            .flatten()
    })? as usize;
    // usWeightClass, 400 for regular; fsSelection, whose first bit is italic.
    let weight = u16_at(font, os2.checked_add(4)?)?;
    let italic = u16_at(font, os2.checked_add(62)?)? & 1 != 0;
    Some((italic, weight.abs_diff(400)))
}

fn u16_at(font: &[u8], at: usize) -> Option<u16> {
    let b = font.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

fn u32_at(font: &[u8], at: usize) -> Option<u32> {
    let b = font.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

#[cfg(test)]
mod tests {
    use super::regular_face;

    /// A collection of faces of these weights (and whether each is italic): only what is read.
    fn collection(faces: &[(u16, bool)]) -> Vec<u8> {
        let mut font = b"ttcf\0\x01\0\0".to_vec();
        font.extend((faces.len() as u32).to_be_bytes());
        let first = 12 + 4 * faces.len();
        // Each face: a directory of one table, then that table.
        const FACE: usize = 28 + 64;
        for i in 0..faces.len() {
            font.extend(((first + i * FACE) as u32).to_be_bytes());
        }
        for (i, (weight, italic)) in faces.iter().enumerate() {
            let at = first + i * FACE;
            font.extend([0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
            font.extend(b"OS/2");
            font.extend([0; 4]);
            font.extend(((at + 28) as u32).to_be_bytes());
            font.extend(64u32.to_be_bytes());
            let mut os2 = [0u8; 64];
            os2[4..6].copy_from_slice(&weight.to_be_bytes());
            os2[63] = u8::from(*italic);
            font.extend(os2);
        }
        font
    }

    #[test]
    fn the_plain_face_of_a_collection_is_drawn() {
        // A Mac's Songti: black, bold, bold, light, regular...
        let songti = [900, 700, 700, 300, 400, 300, 400].map(|w| (w, false));
        assert_eq!(regular_face(&collection(&songti)), 4);
        assert_eq!(regular_face(&collection(&[(400, true), (500, false)])), 1);
        // Most begin with it.
        assert_eq!(regular_face(&collection(&[(400, false), (400, false)])), 0);
        assert_eq!(regular_face(&collection(&[(500, false), (700, false)])), 0);
    }

    #[test]
    fn a_font_that_cannot_be_read_is_its_first_face() {
        assert_eq!(regular_face(b""), 0);
        assert_eq!(regular_face(b"\0\x01\0\0 a single font"), 0);
        assert_eq!(regular_face(b"ttcf\0\x01\0\0\xff\xff\xff\xff"), 0);
        let mut cut = collection(&[(900, false), (400, false)]);
        cut.truncate(60);
        assert_eq!(regular_face(&cut), 0);
    }
}
