//! A repository at Hugging Face (a model, a dataset, a space), from the list of files it has for
//! programs: their folders, sizes, and the checksums of the large ones.

use mdm_engine::verify::Hash;
use reqwest::header::{HeaderMap, LINK};
use serde::Deserialize;
use url::Url;

use super::{FILES_MAX, File, Folder, Web, plain};

const HOME: &str = "https://huggingface.co";
/// Lists of a thousand files each.
const LISTS_MAX: usize = 20;
/// Pages of the site that are no one's repositories.
const SITES_OWN: [&str; 22] = [
    "api",
    "blog",
    "changelog",
    "chat",
    "collections",
    "datasets",
    "docs",
    "enterprise",
    "join",
    "learn",
    "login",
    "models",
    "new",
    "organizations",
    "papers",
    "posts",
    "pricing",
    "search",
    "settings",
    "spaces",
    "support",
    "tasks",
];

/// A repository, or a folder in it, at one of its versions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct At {
    /// `models`, `datasets` or `spaces`.
    kind: &'static str,
    owner: String,
    name: String,
    /// The version (a branch, a tag, a commit).
    version: String,
    folders: Vec<String>,
}

#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "type")]
    kind: String,
    path: String,
    #[serde(default)]
    size: u64,
    lfs: Option<Large>,
}

/// A large file: its SHA-256.
#[derive(Deserialize)]
struct Large {
    oid: String,
}

impl At {
    pub(super) fn of(url: &Url) -> Option<At> {
        if !matches!(url.host_str(), Some("huggingface.co" | "hf.co")) {
            return None;
        }
        let parts: Vec<String> = (url.path().split('/').filter(|p| !p.is_empty()))
            .map(plain)
            .collect();
        let (kind, rest) = match parts.first().map(String::as_str)? {
            "datasets" => ("datasets", &parts[1..]),
            "spaces" => ("spaces", &parts[1..]),
            own if SITES_OWN.contains(&own) => return None,
            _ => ("models", &parts[..]),
        };
        let (owner, name, rest) = match rest {
            [owner, name, rest @ ..] => (owner, name, rest),
            _ => return None,
        };
        let (version, folders) = match rest {
            [] => ("main", rest),
            [tree, version, folders @ ..] if tree == "tree" => (version.as_str(), folders),
            _ => return None,
        };
        Some(At {
            kind,
            owner: owner.clone(),
            name: name.clone(),
            version: version.to_owned(),
            folders: folders.to_vec(),
        })
    }

    /// The address of `parts` at the site.
    fn address(parts: &[&str]) -> Url {
        let mut url: Url = HOME.parse().expect("a fixed address");
        if let Ok(mut path) = url.path_segments_mut() {
            path.clear().extend(parts);
        }
        url
    }

    /// The list of its files, those in its folders too.
    pub(super) fn page(&self) -> Url {
        let mut parts: Vec<&str> = vec!["api", self.kind, &self.owner, &self.name, "tree"];
        parts.push(&self.version);
        parts.extend(self.folders.iter().map(String::as_str));
        let mut url = Self::address(&parts);
        url.set_query(Some("recursive=true"));
        url
    }

    pub(super) async fn read(&self, web: &Web) -> Option<Folder> {
        let mut files = Vec::new();
        let mut next = Some(self.page());
        let mut lists = 0;
        while let Some(url) = next.take() {
            if lists == LISTS_MAX || files.len() >= FILES_MAX {
                next = Some(url);
                break;
            }
            let list = match web.get(&url, "application/json").await {
                Ok(list) => list,
                Err(_) if lists > 0 => {
                    next = Some(url);
                    break;
                }
                Err(_) => return None,
            };
            lists += 1;
            files.extend(self.files(&list.text)?);
            next = next_list(&list.headers, &url);
        }
        let cut = next.is_some() || files.len() > FILES_MAX;
        files.truncate(FILES_MAX);
        Some(Folder {
            name: self.folders.last().unwrap_or(&self.name).clone(),
            files,
            cut,
        })
    }

    /// The files of one list. None: it isn't one.
    pub(super) fn files(&self, json: &str) -> Option<Vec<File>> {
        let entries: Vec<Entry> = serde_json::from_str(json).ok()?;
        let files = entries.into_iter().filter(|e| e.kind == "file");
        Some(files.filter_map(|e| self.file(e)).collect())
    }

    fn file(&self, entry: Entry) -> Option<File> {
        let path: Vec<&str> = entry.path.split('/').collect();
        let (name, folders) = path.split_last().filter(|(name, _)| !name.is_empty())?;
        // From the folder given, not from the repository.
        let inside = folders.get(self.folders.len()..)?;
        let mut parts = Vec::new();
        if self.kind != "models" {
            parts.push(self.kind);
        }
        parts.extend([self.owner.as_str(), &self.name, "resolve", &self.version]);
        parts.extend(&path);
        Some(File {
            folders: inside.iter().map(|f| (*f).to_owned()).collect(),
            size: Some(entry.size),
            hash: (entry.lfs).and_then(|l| Hash::parse(&format!("sha256:{}", l.oid))),
            ask: false,
            ..File::new(Self::address(&parts), (*name).to_owned())
        })
    }
}

/// The list that follows, as the answer's `Link` header says it (`<address>; rel="next"`), on
/// the same server as `url`.
fn next_list(headers: &HeaderMap, url: &Url) -> Option<Url> {
    let links = headers.get(LINK)?.to_str().ok()?;
    let next = links.split(',').find(|l| l.contains("rel=\"next\""))?;
    let (_, rest) = next.split_once('<')?;
    let (address, _) = rest.split_once('>')?;
    Url::parse(address)
        .ok()
        .filter(|u| u.origin() == url.origin())
}
