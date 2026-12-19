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
    /// It is a file of a folder read whole (`mdm_sitegrab::folder`): what the folder says of it.
    pub inside: Option<InFolder>,
}

/// What the list of a folder says of a file in it.
#[derive(Clone, Debug, PartialEq)]
pub struct InFolder {
    /// The folders it is in, the one given first, as they can be called on the disk.
    pub folders: Vec<String>,
    pub name: String,
    /// The name is the file's (else a title: the server names the file).
    pub named: bool,
    pub size: Option<u64>,
    pub hash: Option<mdm_engine::verify::Hash>,
    /// Its server can say more about it: its size.
    pub ask: bool,
}

impl InFolder {
    /// `file`, of the folder called `folder`.
    pub fn new(folder: &str, file: mdm_sitegrab::folder::File) -> (url::Url, InFolder) {
        let folders = std::iter::once(folder).chain(file.folders.iter().map(String::as_str));
        let inside = InFolder {
            folders: folders.map(mdm_engine::naming::sanitize).collect(),
            name: mdm_engine::naming::sanitize(&file.name),
            named: file.named,
            size: file.size,
            hash: file.hash,
            ask: file.ask,
        };
        (file.url, inside)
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

    /// Where it goes under `dir`: a folder's file keeps the folders it is in.
    pub fn under(&self, dir: &std::path::Path) -> std::path::PathBuf {
        let folders = self.inside.iter().flat_map(|f| &f.folders);
        folders.fold(dir.to_owned(), |dir, f| dir.join(f))
    }
}

/// One address per line: the list's downloads (not one waiting for Download File Info's
/// answer, `Item::listed`).
pub fn export_text(items: &[Item]) -> String {
    items
        .iter()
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
/// address in the text (each once, in order).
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
                        _ => {}
                    }
                }
            }
        }
    }
    out
}

fn downloadable(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| mdm_engine::supported(&u))
}

/// Every http(s) and ftp(s) address in free text (a page saved as text, a list, a mail).
fn addresses(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(rel) = text[at..].find("://") {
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

#[cfg(test)]
mod tests {
    use super::*;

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
                    ..Default::default()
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
