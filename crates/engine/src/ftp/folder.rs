//! A folder of an FTP server read whole, the folders in it too: the files Link grabber lists to
//! tick when it is given the folder's address.

use std::collections::VecDeque;

use suppaftp::FtpResult;
use suppaftp::list::{File, ListParser};

use super::*;

/// The most folders read for one address, and how many deep.
const FOLDERS_MAX: usize = 2_000;
const DEPTH_MAX: usize = 20;
/// How long one folder's list may take to arrive: some hold tens of thousands of files.
const LISTING: Duration = Duration::from_secs(120);

/// A file in the folder: its address, the folders it is in there (from the folder given, not
/// named itself), its name as the server has it, and its size if the list says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub url: Url,
    pub folders: Vec<String>,
    pub name: String,
    pub size: Option<u64>,
}

/// What a folder holds; `cut`: it holds more, left out (too many files or folders, one inside the
/// server won't open, or it hung up half-way).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub files: Vec<Listed>,
    pub cut: bool,
}

/// Whether `url` names a folder of an FTP server by itself (it ends with a slash, or is the
/// server's own). One written without the slash is known only by asking.
pub fn names_folder(url: &Url) -> bool {
    let path = url.path();
    is_ftp(url) && (path.is_empty() || path.ends_with('/') || path.ends_with(";type=d"))
}

/// The files in the folder at `url` and in the folders inside it, at most `most`, read on one
/// session. A folder inside that the server won't open is passed over.
pub async fn list_folder(
    url: &Url,
    headers: &HeaderMap,
    opts: &Options,
    most: usize,
) -> Result<Listing, Error> {
    let site = Site::new(url, headers, opts)?;
    let lost = |e| failure(e, NetKind::Lost);
    let mut s = site.connect().await?;
    let features = within(site.read_timeout, async { Ok(site.features(&mut s).await) }).await?;
    let mut machine = has(&features, "MLST", None) || has(&features, "MLSD", None);
    // Where the folder is for the server: each one inside is then entered by its whole path,
    // whatever the login folder is.
    let top = within(site.read_timeout, async {
        let path = match site.path.trim_end_matches('/') {
            "" if site.path.starts_with('/') => "/",
            path => path,
        };
        if !path.is_empty() {
            s.cwd(path).await.map_err(lost)?;
        }
        s.pwd().await.map_err(lost)
    })
    .await?;
    let top = top.replace("\"\"", "\"");
    let mut out = Listing::default();
    let mut waiting = VecDeque::from([Vec::<String>::new()]);
    let mut read = 0;
    while let Some(folders) = waiting.pop_front() {
        if read == FOLDERS_MAX {
            out.cut = true;
            break;
        }
        read += 1;
        let found = within(LISTING, async {
            if !folders.is_empty() {
                let at = format!("{}/{}", top.trim_end_matches('/'), folders.join("/"));
                s.cwd(&at).await.map_err(lost)?;
            }
            entries(&mut s, &mut machine).await.map_err(lost)
        })
        .await;
        let found = match found {
            Ok(found) => found,
            Err(e) if folders.is_empty() => return Err(e),
            Err(Error::FtpReply { code, text }) if code != 421 => {
                tracing::info!("ftp: a folder passed over: {code} {text}");
                out.cut = true;
                continue;
            }
            Err(e) => {
                tracing::info!("ftp: the folder is read in part: {e}");
                out.cut = true;
                break;
            }
        };
        for entry in found {
            let name = entry.name();
            if matches!(name, "" | "." | "..") || name.contains('/') {
                continue;
            }
            if entry.is_directory() {
                if folders.len() < DEPTH_MAX {
                    waiting.push_back(folders.iter().cloned().chain([name.to_owned()]).collect());
                } else {
                    out.cut = true;
                }
                continue;
            }
            if out.files.len() == most {
                out.cut = true;
                return Ok(out);
            }
            out.files.push(Listed {
                url: inside(url, &folders, name),
                folders: folders.clone(),
                name: name.to_owned(),
                // A link's size is its own, not that of the file it leads to.
                size: entry.is_file().then_some(entry.size() as u64),
            });
        }
    }
    let _ = tokio::time::timeout(Duration::from_secs(2), s.quit()).await;
    Ok(out)
}

/// What is in the folder the session is in: by the list made for programs (`MLSD`) where the
/// server has one (`machine`), else by the one for people, in its two usual forms.
async fn entries(s: &mut Session, machine: &mut bool) -> FtpResult<Vec<File>> {
    if *machine {
        match s.mlsd(None).await {
            Ok(lines) => {
                let parsed = lines.iter().filter_map(|l| ListParser::parse_mlsd(l).ok());
                return Ok(parsed.collect());
            }
            // Offered, but not there after all.
            Err(FtpError::UnexpectedResponse(r)) if matches!(r.status.code(), 500..=504) => {
                *machine = false;
            }
            Err(e) => return Err(e),
        }
    }
    let lines = s.list(None).await?;
    let parsed = lines.iter().filter_map(|l| {
        ListParser::parse_posix(l)
            .or_else(|_| ListParser::parse_dos(l))
            .ok()
    });
    Ok(parsed.collect())
}

/// The address of the file `name` in `folders` of the folder at `url`.
fn inside(url: &Url, folders: &[String], name: &str) -> Url {
    let mut at = url.clone();
    if let Some((path, _)) = url.path().rsplit_once(";type=") {
        at.set_path(path);
    }
    if let Ok(mut path) = at.path_segments_mut() {
        path.pop_if_empty().extend(folders).push(name);
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_known_by_its_slash() {
        let names = |s: &str| names_folder(&s.parse().unwrap());
        assert!(names("ftp://ftp.example.com/pub/"));
        assert!(names("ftp://ftp.example.com"));
        assert!(names("ftps://ftp.example.com"));
        assert!(names("ftp://ftp.example.com/pub;type=d"));
        assert!(!names("ftp://ftp.example.com/pub/a.iso"));
        assert!(!names("https://example.com/pub/"));
    }

    #[test]
    fn a_files_address_is_its_folders_and_its_name() {
        let at = |base: &str, folders: &[&str], name: &str| {
            let folders: Vec<String> = folders.iter().map(|s| (*s).to_owned()).collect();
            inside(&base.parse().unwrap(), &folders, name).to_string()
        };
        assert_eq!(
            at("ftp://me@host/pub/", &["a b", "c#1"], "50% off?.txt"),
            "ftp://me@host/pub/a%20b/c%231/50%25%20off%3F.txt"
        );
        assert_eq!(at("ftp://host/pub;type=d", &[], "x"), "ftp://host/pub/x");
        assert_eq!(at("ftps://host", &["d"], "x"), "ftps://host/d/x");
    }
}
