//! "Index of" pages: the list of a folder a web server writes by itself, where nobody made a
//! page for it.

use url::Url;

use super::{File, Held, plain};
use crate::extract::{Piece, decode, resolve, scan};

/// The most links read of one list.
const LINKS_MAX: usize = 50_000;

/// What the list `html`, read at `at`, holds. None: it isn't such a list.
pub(super) fn read(html: &str, at: &Url) -> Option<Held<Url>> {
    if !at.path().ends_with('/') || !is_index(html, at) {
        return None;
    }
    let links = crate::shown::links(html, LINKS_MAX);
    let base = links.base.as_deref().and_then(|b| at.join(b).ok());
    let base = base.as_ref().unwrap_or(at);
    let mut held = Held {
        files: Vec::new(),
        folders: Vec::new(),
    };
    for link in links.links {
        let Some(url) = resolve(base, &link.href) else {
            continue;
        };
        // What is in the folder: one step further in, on the same server. The rest of the page
        // sorts the list (`?C=N;O=D`) or leads up.
        let Some(inside) = (url.origin() == at.origin() && url.query().is_none())
            .then(|| url.path().strip_prefix(at.path()))
            .flatten()
        else {
            continue;
        };
        match inside.strip_suffix('/') {
            _ if inside.is_empty() => {}
            Some(name) if !name.is_empty() && !name.contains('/') => {
                held.folders.push((plain(name), url.clone()));
            }
            None if !inside.contains('/') => {
                let name = plain(inside);
                held.files.push(File::new(url, name));
            }
            _ => {}
        }
    }
    Some(held)
}

/// Whether the page says it is a folder's list, as the web servers in use write it: "Index of",
/// "Directory listing for", or the folder's path for its title.
fn is_index(html: &str, at: &Url) -> bool {
    let path = plain(at.path());
    [text_of(html, "title"), text_of(html, "h1")]
        .into_iter()
        .flatten()
        .any(|title| {
            let low = title.to_lowercase();
            let says = [
                "index of ",
                "directory listing for ",
                "directory listing of ",
            ];
            says.iter().any(|s| low.starts_with(s))
                || (path != "/" && (title == path || title.ends_with(&format!(" - {path}"))))
        })
}

/// The text right after the page's first `name` tag, on one line.
fn text_of(html: &str, name: &str) -> Option<String> {
    let mut from = None;
    scan(html.as_bytes(), |piece| {
        if let Piece::Tag(tag) = piece
            && tag.name == name
            && from.is_none()
        {
            from = Some(tag.end);
        }
    });
    let rest = html.get(from?..)?;
    let text = decode(&rest[..rest.find('<').unwrap_or(rest.len())]);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}
