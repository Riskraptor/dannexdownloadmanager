//! Tasks → Export / Import (D-021): the list's addresses to a text file or an IDM export file
//! (`.ef2`), and downloads from either. IDM's import finds every web address in a file and shows
//! them to check before they are added; so does ours (in Link grabber, grabber.rs). An `.ef2` file holds one block per
//! download — `<`, the address, `referer: …` / `cookie: …` / `User-Agent: …` lines, `>` — so a
//! list moves between IDM and DDM with its request context.

use crate::model::Item;

/// A download read from a file: its address and what the browser sent with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Imported {
    pub url: String,
    pub referer: Option<String>,
    pub cookies: Option<String>,
    pub user_agent: Option<String>,
    /// From a private window's page: kept out of the saved list.
    pub private: bool,
    /// The text the page shows for the link (its words, a picture's description): Link
    /// grabber's Link text column. Empty when it came without one (a list file, a drop).
    pub text: String,
    /// The file name the list gives it (an `.ef2` block's `filename:`), one plain name.
    pub name: Option<String>,
}

/// A list file's text: UTF-8, or UTF-16 as Windows' Notepad and IDM write it (its byte order
/// mark says which way round).
pub fn list_text(bytes: &[u8]) -> String {
    let wide = |read: fn([u8; 2]) -> u16| {
        let units = bytes[2..].chunks_exact(2).map(|b| read([b[0], b[1]]));
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    };
    match bytes {
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

impl Imported {
    /// What the browser sent with it, for a request of its own.
    pub fn context(&self) -> mdm_ipc::Command {
        mdm_ipc::Command {
            referer: self.referer.clone(),
            cookies: self.cookies.clone(),
            user_agent: self.user_agent.clone(),
            private: self.private,
            ..Default::default()
        }
    }
}

/// One address per line: the list's downloads (not one waiting for Download File Info's
/// answer, `Item::listed`).
pub fn export_text<'a>(items: impl IntoIterator<Item = &'a Item>) -> String {
    items
        .into_iter()
        .filter(|i| i.listed())
        .map(|i| format!("{}\r\n", i.url))
        .collect()
}

/// IDM's export format.
pub fn export_ef2(items: &[Item]) -> String {
    let mut out = String::new();
    for i in items.iter().filter(|i| i.listed()) {
        out.push_str("<\r\n");
        out.push_str(&format!("{}\r\n", i.url));
        let c = &i.context;
        if let Some(r) = c.referer.as_deref().filter(|r| !r.is_empty()) {
            out.push_str(&format!("referer: {r}\r\n"));
        }
        if let Some(k) = c.cookies.as_deref().filter(|k| !k.is_empty()) {
            out.push_str(&format!("cookie: {k}\r\n"));
        }
        if let Some(u) = c.user_agent.as_deref().filter(|u| !u.is_empty()) {
            out.push_str(&format!("User-Agent: {u}\r\n"));
        }
        out.push_str(">\r\n");
    }
    out
}

/// The downloads in a file: `.ef2` blocks when it has them, else every http(s) and ftp(s)
/// address and magnet link in the text (each once, in order).
pub fn import(text: &str) -> Vec<Imported> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let blocks = ef2_blocks(text);
    if !blocks.is_empty() {
        return blocks;
    }
    let mut seen = std::collections::HashSet::new();
    addresses(text)
        .into_iter()
        .filter(|u| seen.insert(u.clone()))
        .map(|url| Imported {
            url,
            ..Default::default()
        })
        .collect()
}

fn ef2_blocks(text: &str) -> Vec<Imported> {
    let mut out = Vec::new();
    let mut cur: Option<Imported> = None;
    for line in text.lines().map(str::trim) {
        match line {
            "<" => cur = Some(Imported::default()),
            ">" => {
                if let Some(d) = cur.take().filter(|d| downloadable(&d.url)) {
                    out.push(d);
                }
            }
            _ => {
                let Some(d) = cur.as_mut() else { continue };
                if d.url.is_empty() {
                    d.url = line.to_owned();
                } else if let Some((k, v)) = line.split_once(':') {
                    let v = v.trim().to_owned();
                    match k.trim().to_ascii_lowercase().as_str() {
                        "referer" => d.referer = Some(v),
                        "cookie" => d.cookies = Some(v),
                        "user-agent" => d.user_agent = Some(v),
                        "filename" => d.name = file_name(&v),
                        _ => {}
                    }
                }
            }
        }
    }
    out
}

/// A list's `filename:` as one plain name: its last part when it is a path (any system's).
fn file_name(given: &str) -> Option<String> {
    let last = given.rsplit(['/', '\\']).next().unwrap_or_default();
    // `D:name.zip`: a name in that drive's own folder.
    let last = match last.as_bytes() {
        [drive, b':', _, ..] if drive.is_ascii_alphabetic() => &last[2..],
        _ => last,
    };
    let last = last.trim();
    (!last.trim_matches(['.', ' ']).is_empty()).then(|| mdm_engine::naming::sanitize(last))
}

fn downloadable(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| mdm_engine::supported(&u))
}

/// Every http(s) and ftp(s) address and magnet link in free text (a page saved as text, a list,
/// a mail).
fn addresses(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    // The next magnet link, looked for again only once passed (a saved page has thousands of
    // other links).
    let mut magnet = find_magnet(text, 0);
    loop {
        if magnet.is_some_and(|m| m < at) {
            magnet = find_magnet(text, at);
        }
        let next = text[at..].find("://");
        let Some(rel) = next.filter(|r| magnet.is_none_or(|m| at + r < m)) else {
            let Some(start) = magnet else { break };
            let link = &text[start..];
            let end = link
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`'))
                .unwrap_or(link.len());
            let cand = link[..end].trim_end_matches(['.', ',', ';', ')', ']', '}']);
            if cand.to_ascii_lowercase().contains("xt=urn:") {
                // A web page's own `&amp;` between its parts.
                out.push(cand.replace("&amp;", "&"));
            }
            at = start + end.max(1);
            continue;
        };
        let sep = at + rel;
        // The scheme: the letters right before "://".
        let start = text[..sep]
            .char_indices()
            .rev()
            .find(|(_, c)| !c.is_ascii_alphabetic())
            .map_or(0, |(i, c)| i + c.len_utf8());
        let rest = &text[start..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`'))
            .unwrap_or(rest.len());
        let cand = rest[..end].trim_end_matches(['.', ',', ';', ')', ']', '}']);
        if downloadable(cand) {
            out.push(cand.to_owned());
        }
        at = (start + end).max(sep + 3);
    }
    out
}

/// Where the next magnet link of `text` starts, from `at` on.
fn find_magnet(text: &str, at: usize) -> Option<usize> {
    const HEAD: &[u8] = b"magnet:?";
    let found = text.as_bytes()[at..]
        .windows(HEAD.len())
        .position(|w| w.eq_ignore_ascii_case(HEAD))?;
    Some(at + found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list saved as UTF-16 read as nothing at all.
    #[test]
    fn utf16_lists_are_read() {
        let text = "<\r\nhttps://example.org/1.zip\r\nfilename: \u{97f3}\u{697d}.zip\r\n>\r\n";
        for (mark, bytes) in [
            (
                [0xFF, 0xFE],
                text.encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect::<Vec<u8>>(),
            ),
            (
                [0xFE, 0xFF],
                text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            ),
        ] {
            let file = [&mark[..], &bytes].concat();
            let found = import(&list_text(&file));
            assert_eq!(found[0].url, "https://example.org/1.zip");
            assert_eq!(found[0].name.as_deref(), Some("\u{97f3}\u{697d}.zip"));
        }
        assert_eq!(list_text(b"a\xffb"), "a\u{fffd}b");
        assert_eq!(list_text(b"\xff\xfe"), "");
    }

    #[test]
    fn a_lists_names_are_plain_file_names() {
        for (given, name) in [
            ("01 - Title.mp4", Some("01 - Title.mp4")),
            ("C:\\Users\\me\\..\\out\\a.zip", Some("a.zip")),
            ("/home/me/b.zip", Some("b.zip")),
            ("E:c.zip", Some("c.zip")),
            ("folder/", None),
            ("..", None),
            ("", None),
        ] {
            assert_eq!(file_name(given).as_deref(), name, "{given}");
        }
    }

    #[test]
    fn magnet_links_are_found_among_the_rest() {
        let text = "https://a.org/1.zip <a href=\"magnet:?xt=urn:btih:abc&amp;dn=A+film&amp;tr=udp://t.org:1\">x</a>\n\
                    Magnet:?xt=urn:btih:def, magnet:?nothing https://a.org/2.zip";
        let urls: Vec<String> = import(text).into_iter().map(|d| d.url).collect();
        assert_eq!(
            urls,
            [
                "https://a.org/1.zip",
                "magnet:?xt=urn:btih:abc&dn=A+film&tr=udp://t.org:1",
                "Magnet:?xt=urn:btih:def",
                "https://a.org/2.zip",
            ]
        );
    }

    #[test]
    fn idm_export_files_round_trip() {
        let mut a = Item::new(
            1,
            "https://x.org/a.zip".parse().unwrap(),
            "C:\\d\\a.zip".into(),
            crate::model::Category::Compressed,
        );
        a.context.referer = Some("https://x.org/".into());
        a.context.cookies = Some("sid=1".into());
        let b = Item::new(
            2,
            "https://y.org/b.iso".parse().unwrap(),
            "C:\\d\\b.iso".into(),
            crate::model::Category::General,
        );
        let text = export_ef2(&[a, b]);
        assert_eq!(
            import(&text),
            vec![
                Imported {
                    url: "https://x.org/a.zip".into(),
                    referer: Some("https://x.org/".into()),
                    cookies: Some("sid=1".into()),
                    user_agent: None,
                    private: false,
                    text: String::new(),
                    name: None,
                },
                Imported {
                    url: "https://y.org/b.iso".into(),
                    ..Default::default()
                },
            ]
        );
    }

    #[test]
    fn addresses_are_found_in_any_text() {
        let text = "See https://a.org/x.zip, and (http://b.org/y.rar). Again: https://a.org/x.zip\n\
                    <a href=\"https://c.org/z.7z\">z</a> ftp://f.org/f mailto://x httpnot";
        let urls: Vec<String> = import(text).into_iter().map(|d| d.url).collect();
        assert_eq!(
            urls,
            [
                "https://a.org/x.zip",
                "http://b.org/y.rar",
                "https://c.org/z.7z",
                "ftp://f.org/f"
            ]
        );
        assert_eq!(export_text(&[]), "");
    }
}
