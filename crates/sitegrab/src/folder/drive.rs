//! A Google Drive folder everybody with the link may open, in the plain view Google has for
//! other sites to show it in: a list of its files and folders with their names. Their sizes
//! aren't in it, and a file is not asked about before it is downloaded: Google counts each
//! look at a file.

use mdm_engine::sites::gdrive;
use url::Url;

use super::{File, Folder, Held, Web, walk};
use crate::extract::decode;

/// A folder: its ID, and the key older shared links have with it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct At {
    id: String,
    key: Option<String>,
}

impl At {
    pub(super) fn of(url: &Url) -> Option<At> {
        let link = gdrive::parse(url).filter(|l| l.kind == gdrive::Kind::Folder)?;
        Some(At {
            id: link.id,
            key: link.resource_key,
        })
    }

    /// Where its plain view is.
    pub(super) fn page(&self) -> Url {
        let mut url: Url = "https://drive.google.com/embeddedfolderview"
            .parse()
            .expect("a fixed address");
        url.query_pairs_mut().append_pair("id", &self.id);
        if let Some(key) = &self.key {
            url.query_pairs_mut().append_pair("resourcekey", key);
        }
        url
    }

    pub(super) async fn read(self, web: Web) -> Option<Folder> {
        let (name, first) = self.list(&web).await?;
        let (files, cut) = walk(first, move |at: At| {
            let web = web.clone();
            async move { at.list(&web).await.map(|(_, held)| held) }
        })
        .await;
        Some(Folder { name, files, cut })
    }

    async fn list(&self, web: &Web) -> Option<(String, Held<At>)> {
        let url = self.page();
        let page = web.get(&url, "text/html").await.ok()?;
        // A folder for members only leads to Google's sign-in.
        (page.at.host_str() == url.host_str()).then(|| listed(&page.text))?
    }
}

/// The folder's name and what is in it, as its plain view lists it. None: the page is no such
/// view.
pub(super) fn listed(html: &str) -> Option<(String, Held<At>)> {
    let name = between(html, "<title>", "<")?;
    let mut held = Held {
        files: Vec::new(),
        folders: Vec::new(),
    };
    for entry in html.split("class=\"flip-entry\"").skip(1) {
        let (Some(href), Some(title)) = (
            between(entry, "href=\"", "\""),
            between(entry, "class=\"flip-entry-title\">", "<"),
        ) else {
            continue;
        };
        let Ok(url) = Url::parse(&href) else {
            continue;
        };
        let Some(link) = gdrive::parse(&url) else {
            continue;
        };
        match link.kind {
            gdrive::Kind::Folder => held.folders.push((
                title,
                At {
                    id: link.id,
                    key: link.resource_key,
                },
            )),
            kind => held.files.push(File {
                // A document's is its title: which file it becomes is Google's answer.
                named: kind == gdrive::Kind::File,
                ask: false,
                ..File::new(url, title)
            }),
        }
    }
    Some((name, held))
}

/// The text of `html` from after `start` to `end`, its character references decoded. None when
/// there is none.
fn between(html: &str, start: &str, end: &str) -> Option<String> {
    let (_, rest) = html.split_once(start)?;
    let (text, _) = rest.split_once(end)?;
    let text = decode(text).trim().to_owned();
    (!text.is_empty()).then_some(text)
}
