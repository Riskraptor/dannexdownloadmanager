//! A page's links with the words the page shows for each, as the browser's "Download all links"
//! reads them in the page itself: what Link grabber lists when it is given a page's address.

use std::collections::HashMap;

use crate::extract::{Piece, Tag, decode, scan};

/// The longest text kept for a link, in characters, and how much of the page after a link's tag
/// is read for it, in bytes.
const TEXT_MAX: usize = 200;
const INSIDE_MAX: usize = 16 << 10;

/// One link as written on the page (character references decoded, not yet resolved), and the
/// page's words for it ("" when it has none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub href: String,
    pub text: String,
}

/// What a page links to: its `<base href>`, and each link once, in the order written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Links {
    pub base: Option<String>,
    pub links: Vec<Shown>,
}

/// The links of the HTML `page` (its videos' and sounds' files too), at most `most`.
pub fn links(page: &str, most: usize) -> Links {
    let bytes = page.as_bytes();
    let mut out = Links::default();
    let mut at: HashMap<String, usize> = HashMap::new();
    scan(bytes, |piece| {
        let Piece::Tag(tag) = piece else { return };
        let (attr, text) = match tag.name.as_str() {
            "base" => {
                if out.base.is_none() {
                    out.base = tag.attr("href").map(|v| decode(v.trim()));
                }
                return;
            }
            "a" | "area" => ("href", None),
            "video" | "audio" | "source" => ("src", Some(label(&tag))),
            _ => return,
        };
        let Some(href) = tag.attr(attr).map(|v| decode(v.trim())) else {
            return;
        };
        if href.is_empty() || href.starts_with('#') {
            return;
        }
        let text = text.unwrap_or_else(|| words_of(bytes, &tag));
        match at.get(&href) {
            // A picture's link first, its words further on: the words.
            Some(&k) => {
                if !says(&out.links[k].text) && says(&text) {
                    out.links[k].text = text;
                }
            }
            None if out.links.len() < most => {
                at.insert(href.clone(), out.links.len());
                out.links.push(Shown { href, text });
            }
            None => {}
        }
    });
    out
}

/// Whether a link's text says what it leads to: neither nothing nor a video's length (`12:34`,
/// `12:34 Now playing`).
fn says(text: &str) -> bool {
    text.split_whitespace()
        .next()
        .is_some_and(|w| !(w.contains(':') && w.bytes().all(|b| b.is_ascii_digit() || b == b':')))
}

/// The words between the link `tag` and its end; else its picture's description; else its own
/// title.
fn words_of(page: &[u8], tag: &Tag) -> String {
    let rest = &page[tag.end.min(page.len())..];
    let inside = &rest[..link_end(rest)];
    let text = plain(inside);
    if says(&text) {
        return text;
    }
    let mut picture = String::new();
    scan(inside, |piece| {
        if let Piece::Tag(t) = piece
            && t.name == "img"
            && picture.is_empty()
        {
            picture = [t.attr("alt"), t.attr("title")]
                .into_iter()
                .flatten()
                .map(one_line)
                .find(|s| !s.is_empty())
                .unwrap_or_default();
        }
    });
    [picture, label(tag), text]
        .into_iter()
        .find(|s| says(s))
        .unwrap_or_default()
}

/// Where the text of a link ends in `rest`: its end tag, or another link's start (one is never
/// in another), or `INSIDE_MAX`.
fn link_end(rest: &[u8]) -> usize {
    let most = rest.len().min(INSIDE_MAX);
    let is_a = |at: usize| {
        rest.get(at).is_some_and(|b| b.eq_ignore_ascii_case(&b'a'))
            && rest
                .get(at + 1)
                .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
    };
    (0..most)
        .find(|&i| {
            rest[i] == b'<' && (is_a(i + 1) || (rest.get(i + 1) == Some(&b'/') && is_a(i + 2)))
        })
        .unwrap_or(most)
}

/// The text of `html` without its tags.
fn plain(html: &[u8]) -> String {
    let mut text = Vec::with_capacity(html.len().min(1024));
    let mut tag = false;
    for &b in html {
        match b {
            // A tag parts words, as most do on the page (a line, a cell, a picture).
            b'<' => {
                tag = true;
                text.push(b' ');
            }
            b'>' if tag => tag = false,
            b if !tag => text.push(b),
            _ => {}
        }
    }
    one_line(&String::from_utf8_lossy(&text))
}

/// A tag's own name for itself: its title, else its label.
fn label(tag: &Tag) -> String {
    [tag.attr("title"), tag.attr("aria-label")]
        .into_iter()
        .flatten()
        .map(one_line)
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}

/// `s` decoded, on one line, at most `TEXT_MAX` characters.
fn one_line(s: &str) -> String {
    let words = decode(s);
    let line = words.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(TEXT_MAX).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(page: &str) -> Vec<(String, String)> {
        let got = links(page, 100);
        got.links.into_iter().map(|l| (l.href, l.text)).collect()
    }

    #[test]
    fn each_link_with_the_pages_words_for_it() {
        let page = r##"<base href="https://cdn.example/root/"><h1>Files</h1>
            <a href="9f3c.zip"><b>Holiday</b>
                pictures &amp; more</A>
            <a href=/b.pdf><img src=x.png alt="The report"></a>
            <a href="c.bin" title="The tool"></a><a href="d.iso">
            <article>The disc</article></a>
            <a href="#top">Up</a> <a name=here>not a link</a>
            <video src="film.mp4" title="The film"><source src="film.webm"></video>
            <script>var s = '<a href="no.zip">no</a>';</script>"##;
        assert_eq!(
            links(page, 100).base.as_deref(),
            Some("https://cdn.example/root/")
        );
        let want = [
            ("9f3c.zip", "Holiday pictures & more"),
            ("/b.pdf", "The report"),
            ("c.bin", "The tool"),
            ("d.iso", "The disc"),
            ("film.mp4", "The film"),
            ("film.webm", ""),
        ];
        let got = read(page);
        let got: Vec<(&str, &str)> = got.iter().map(|(h, t)| (h.as_str(), t.as_str())).collect();
        assert_eq!(got, want);
    }

    /// A video's picture says its length; its title is in the link's title, or in another link.
    #[test]
    fn a_links_better_words_win() {
        let page = r#"<a href="/v/1"><img src=1.jpg><span>12:34</span></a>
            <a href="/v/1">A walk by the sea</a>
            <a href="/v/2" title="The harbour at night"><span>1:02:03 Now playing</span></a>"#;
        let got = read(page);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].1, "A walk by the sea");
        assert_eq!(got[1].1, "The harbour at night");
    }

    #[test]
    fn a_page_without_ends_is_read_all_the_same() {
        let page = "<a href=a.zip>One <a href=b.zip>Two\u{e9}".to_owned() + &"x ".repeat(20_000);
        let got = read(&page);
        assert_eq!(got[0], ("a.zip".into(), "One".into()));
        assert_eq!(got[1].1.chars().count(), TEXT_MAX);
        assert!(got[1].1.starts_with("Two\u{e9}x x"));
        assert_eq!(links(&page, 1).links.len(), 1);
        assert!(read("<a href=").is_empty());
        assert_eq!(read("<a href=a.zip"), [("a.zip".into(), String::new())]);
    }
}
