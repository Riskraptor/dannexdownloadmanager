//! What the person typed, read as a search: words (each must be in the name or a file's name;
//! the last one also as the start of a word, while it is being typed: one or two letters checked
//! on the candidates, not looked up), "a phrase" in quotes, -words left out. A magnet link or an
//! info hash is a torrent asked for by itself. Words in scripts written without spaces (Chinese,
//! Japanese, Thai) are looked for inside names.

use crate::id::Id;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    /// The FTS5 query; None when nothing can be looked up by word.
    pub fts: Option<String>,
    /// The words (lower case), for ranking names that hold them all.
    pub words: Vec<String>,
    /// Pieces of text to look for inside names (scripts without spaces).
    pub inside: Vec<String>,
    /// Phrases: their words must come next to each other (the full-text index keeps no
    /// positions; the candidates are checked).
    pub phrases: Vec<Vec<String>>,
    /// The last of `words` is being typed: it matches as the start of a word.
    pub prefix_last: bool,
    /// The last word being typed when it is shorter than [`MIN_PREFIX`]: not in `fts`, the
    /// candidates checked for a word starting with it (or, typed alone, the most seen names).
    pub starts: Option<String>,
}

/// The letters a word being typed is looked up from as the start of a word. The full-text index
/// reads every word starting so for a shorter one (measured at a million torrents: 290 ms for
/// "r", 220 ms for "ra", 280 ms for "raka v", against 10 ms for "lar").
pub const MIN_PREFIX: usize = 3;

/// Whether a character belongs to a script written without spaces between words.
pub(crate) fn unspaced(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF   // Hiragana, Katakana
        | 0x3400..=0x4DBF // CJK Extension A
        | 0x4E00..=0x9FFF // CJK Unified Ideographs
        | 0xF900..=0xFAFF // CJK Compatibility Ideographs
        | 0x0E00..=0x0E7F // Thai
        | 0x0E80..=0x0EFF // Lao
        | 0x1000..=0x109F // Myanmar
        | 0x1780..=0x17FF // Khmer
    )
}

/// Words as FTS5's tokenizer cuts them: runs of letters and digits.
fn words_of(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn quoted(w: &str) -> String {
    format!("\"{}\"", w.replace('"', "\"\""))
}

pub fn parse(text: &str) -> Parsed {
    let mut out = Parsed::default();
    let mut must: Vec<String> = Vec::new();
    let mut not: Vec<String> = Vec::new();
    let typing_last = !text.ends_with(char::is_whitespace);
    let mut rest = text.trim();
    let mut last_word: Option<(usize, String)> = None;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('"') {
            // A phrase, to its closing quote or the end.
            let (phrase, next) = after.split_once('"').unwrap_or((after, ""));
            let ws = words_of(phrase);
            if !ws.is_empty() {
                if ws.iter().any(|w| w.chars().any(unspaced)) {
                    out.inside.push(phrase.trim().to_lowercase());
                } else {
                    must.extend(ws.iter().map(|w| quoted(w)));
                    if ws.len() > 1 {
                        out.phrases.push(ws.clone());
                    }
                }
                out.words.extend(ws);
            }
            rest = next.trim_start();
            last_word = None;
            continue;
        }
        let (token, next) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        rest = next.trim_start();
        let (negative, token) = match token.strip_prefix('-') {
            Some(t) if !t.is_empty() => (true, t),
            _ => (false, token),
        };
        for w in words_of(token) {
            if w.chars().any(unspaced) {
                if !negative {
                    out.inside.push(w.clone());
                    out.words.push(w);
                }
                continue;
            }
            if negative {
                not.push(quoted(&w));
            } else {
                last_word = Some((must.len(), w.clone()));
                must.push(quoted(&w));
                out.words.push(w);
            }
        }
    }
    if let (Some((i, w)), true) = (last_word, typing_last) {
        // Only when it is the query's last term. Too short: checked on the candidates of the
        // rest (kept as typed when only left-out words would be left).
        if i + 1 == must.len() {
            if w.chars().count() >= MIN_PREFIX || (must.len() == 1 && !not.is_empty()) {
                must[i].push('*');
                out.prefix_last = true;
            } else {
                must.pop();
                out.starts = Some(w);
            }
        }
    }
    if !must.is_empty() {
        let mut q = must.join(" ");
        for n in not {
            q = format!("({q}) NOT {n}");
        }
        out.fts = Some(q);
    }
    out
}

/// The torrent a magnet link or an info hash (40 hex digits, or 32 base32 letters) names.
pub fn hash_of(text: &str) -> Option<Id> {
    let t = text.trim();
    let hash = if let Some(i) = t.find("urn:btih:") {
        let rest = &t[i + 9..];
        rest.split(['&', ' ']).next().unwrap_or(rest)
    } else {
        t
    };
    match hash.len() {
        40 => Id::from_hex(hash),
        32 => base32(hash),
        _ => None,
    }
}

/// RFC 4648 base32, as old magnet links write the hash.
fn base32(s: &str) -> Option<Id> {
    let mut bits: u64 = 0;
    let mut n = 0;
    let mut out = Vec::with_capacity(20);
    for c in s.chars() {
        let v = match c.to_ascii_uppercase() {
            c @ 'A'..='Z' => c as u64 - 'A' as u64,
            c @ '2'..='7' => c as u64 - '2' as u64 + 26,
            _ => return None,
        };
        bits = (bits << 5) | v;
        n += 5;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    Id::from_slice(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_must_all_be_there_the_last_as_typed() {
        let p = parse("Big Buck bunn");
        assert_eq!(p.fts.as_deref(), Some("\"big\" \"buck\" \"bunn\"*"));
        assert_eq!(p.words, ["big", "buck", "bunn"]);
        // Once a space follows, the last word is whole.
        assert_eq!(parse("sintel ").fts.as_deref(), Some("\"sintel\""));
    }

    #[test]
    fn a_word_being_typed_is_looked_up_from_its_third_letter() {
        let p = parse("raka v");
        assert_eq!(p.fts.as_deref(), Some("\"raka\""));
        assert_eq!(p.starts.as_deref(), Some("v"));
        assert_eq!(p.words, ["raka", "v"], "still ranked by");
        let p = parse("Ra");
        assert_eq!((p.fts, p.starts.as_deref()), (None, Some("ra")));
        assert_eq!(parse("raka vel").fts.as_deref(), Some("\"raka\" \"vel\"*"));
        // Whole once a space follows.
        let p = parse("raka v ");
        assert_eq!((p.fts.as_deref(), p.starts), (Some("\"raka\" \"v\""), None));
        // Left-out words need a word looked up: kept as typed.
        assert_eq!(
            parse("-trailer r").fts.as_deref(),
            Some("(\"r\"*) NOT \"trailer\"")
        );
    }

    #[test]
    fn phrases_exclusions_and_punctuation() {
        let p = parse("\"tears of steel\" -trailer 1080p.mkv");
        assert_eq!(
            p.fts.as_deref(),
            Some("(\"tears\" \"of\" \"steel\" \"1080p\" \"mkv\"*) NOT \"trailer\"")
        );
        assert_eq!(p.phrases, [["tears", "of", "steel"]]);
        assert_eq!(
            parse("-only -not").fts,
            None,
            "nothing wanted, nothing searched"
        );
        assert_eq!(parse("   ").fts, None);
        // Quotes and FTS5's operators typed are only words.
        assert_eq!(
            parse("a\"b OR c* NEAR(").fts.as_deref(),
            Some("\"a\" \"b\" \"or\" \"c\" \"near\"*")
        );
    }

    #[test]
    fn unspaced_scripts_are_looked_for_inside_names() {
        let p = parse("鬼滅 2020");
        assert_eq!(p.inside, ["鬼滅"]);
        assert_eq!(p.fts.as_deref(), Some("\"2020\"*"));
    }

    #[test]
    fn hashes_and_magnets() {
        let hex = "08ada5a7a6183aae1e09d831df6748d566095a10";
        let id = Id::from_hex(hex).unwrap();
        assert_eq!(hash_of(hex), Some(id));
        assert_eq!(
            hash_of(&format!("magnet:?xt=urn:btih:{hex}&dn=Sintel")),
            Some(id)
        );
        // The same hash in base32.
        assert_eq!(hash_of("BCW2LJ5GDA5K4HQJ3AY56Z2I2VTASWQQ"), Some(id));
        assert_eq!(hash_of("sintel"), None);
    }
}
