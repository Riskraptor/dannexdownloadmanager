//! The files of a GitHub release, from the part of its page that lists them, with the checksums
//! GitHub shows there (not from its programs' interface, whose few requests an hour are shared by
//! everybody behind one address).

use mdm_engine::verify::Hash;
use url::Url;

use super::{File, Folder, Web, last_part, plain};
use crate::extract::{Piece, decode, resolve, scan};

const HOME: &str = "https://github.com";
/// Files a release's list is read for.
const FILES_MAX: usize = 2_000;

/// A project's release: the one of `tag` (as its address writes it), else the latest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct At {
    owner: String,
    project: String,
    tag: Option<String>,
}

impl At {
    pub(super) fn of(url: &Url) -> Option<At> {
        if !matches!(url.host_str(), Some("github.com" | "www.github.com")) {
            return None;
        }
        let path = url.path().trim_matches('/');
        let mut parts = path.splitn(4, '/');
        let (owner, project) = (parts.next()?, parts.next()?);
        if owner.is_empty() || project.is_empty() || parts.next()? != "releases" {
            return None;
        }
        let tag = match parts.next() {
            // (Further on in the list of releases, the latest isn't what is shown.)
            None | Some("latest") if url.query().is_none() => None,
            None | Some("latest") => return None,
            Some(rest) => Some(rest.strip_prefix("tag/").filter(|t| !t.is_empty())?),
        };
        Some(At {
            owner: owner.to_owned(),
            project: project.to_owned(),
            tag: tag.map(str::to_owned),
        })
    }

    fn address(&self, rest: &str) -> Option<Url> {
        let (owner, project) = (&self.owner, &self.project);
        Url::parse(&format!("{HOME}/{owner}/{project}/releases/{rest}")).ok()
    }

    pub(super) fn page(&self) -> Url {
        self.address("latest")
            .unwrap_or_else(|| HOME.parse().expect("a fixed address"))
    }

    pub(super) async fn read(&self, web: &Web) -> Option<Folder> {
        let tag = match &self.tag {
            Some(tag) => tag.clone(),
            // "latest" leads to the release's own page. None: the project has none.
            None => {
                let page = web.get(&self.page(), "text/html").await.ok()?;
                let (_, tag) = page.at.path().split_once("/releases/tag/")?;
                tag.to_owned()
            }
        };
        let url = self.address(&format!("expanded_assets/{tag}"))?;
        let list = web.get(&url, "text/html").await.ok()?;
        Some(Folder {
            name: format!("{} {}", plain(&self.project), plain(&tag)),
            files: files(&list.text, &list.at),
            cut: false,
        })
    }
}

/// The files the list `html`, read at `at`, has for the release, each with its checksum when
/// it is shown. (The project's own files as they stood then, which GitHub packs for every release,
/// aren't among them.)
pub(super) fn files(html: &str, at: &Url) -> Vec<File> {
    let mut files: Vec<File> = Vec::new();
    scan(html.as_bytes(), |piece| {
        let Piece::Tag(tag) = piece else { return };
        match tag.name.as_str() {
            "a" => {
                let url = tag.attr("href").and_then(|h| resolve(at, &decode(h)));
                let Some(url) = url.filter(|u| {
                    u.origin() == at.origin() && u.path().contains("/releases/download/")
                }) else {
                    return;
                };
                let listed = files.last().is_some_and(|f| f.url == url);
                if !listed
                    && files.len() < FILES_MAX
                    && let Some(name) = last_part(&url)
                {
                    files.push(File::new(url, name));
                }
            }
            // The button that copies the checksum of the file before it.
            "clipboard-copy" => {
                let hash = tag.attr("value").filter(|v| v.starts_with("sha256:"));
                if let (Some(hash), Some(file)) = (hash.and_then(Hash::parse), files.last_mut()) {
                    file.hash.get_or_insert(hash);
                }
            }
            _ => {}
        }
    });
    files
}
