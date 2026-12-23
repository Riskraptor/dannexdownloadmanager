//! Resume state: `<…>.ddm.json`, where DDM keeps a download's files until it is complete
//! (`naming::new_state_path`: DDM's temporary folder, or a hidden `.ddm` beside the file; beside
//! the file before 2.2 and on the command line) (notes/ENGINE.md §3).
//!
//! Request headers (cookies, authorization) are deliberately not stored: whoever resumes the
//! download supplies them again, so no credentials sit in the download folder.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::planner::SavedSegment;

const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeState {
    pub version: u32,
    /// The URL the user asked for.
    pub url: Url,
    /// The URL after redirects; segments are fetched from here.
    pub final_url: Url,
    /// The finished file's path (the part file is `naming::part_path(dest)`).
    pub dest: PathBuf,
    pub size: u64,
    /// What identifies the version of the file the data so far was fetched under.
    #[serde(default)]
    pub validators: Validators,
    /// Before `validators`: the one `If-Range` value used (read once, then migrated).
    #[serde(default, rename = "validator", skip_serializing)]
    legacy_validator: Option<String>,
    /// Bytes `[start, cursor)` of each segment are on disk.
    pub segments: Vec<SavedSegment>,
    /// The `Content-Type` the file was first served with (an HTML answer to a file that wasn't
    /// HTML is a sign-in wall, not data).
    #[serde(default)]
    pub content_type: Option<String>,
    /// The hash the finished file must have (the user's or the server's), if known.
    #[serde(default)]
    pub checksum: Option<crate::verify::Hash>,
    /// `checksum` is what the server sent beside the file, not the person's: one that isn't the
    /// file's doesn't fail the download.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub servers_checksum: bool,
    /// The first run got past a refusal by asking with `Options::agent_fallback` instead of the
    /// browser's User-Agent (#372): a resume asks the same way. Saved as `asked_as_ddm`; a state
    /// from Dannex up to 0.6.5 says `asked_as_mdm`.
    #[serde(
        default,
        rename = "asked_as_ddm",
        alias = "asked_as_mdm",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub asked_as_mdm: bool,
    /// The first run asked as DDM itself (`agent::OWN_USER_AGENT`): the server hung up on the
    /// browser's User-Agent without answering. A resume asks the same way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asked_as_own: bool,
    /// The site gave the file over IPv4 or IPv6 only (`crate::family`): a resume asks it there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<crate::family::Family>,
    /// A POST download (`Options::post`, its body not stored) whose redirects turned it into
    /// a GET (301, 302, 303): `final_url` is asked with GET.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub final_get: bool,
    /// Only the browser-like connection got past the site's bot check (#668): a resume goes on
    /// through it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub browser_like: bool,
    /// Where the part file is when it isn't beside the file (Options → Save to → Temporary
    /// directory, `naming::part_path`): a resume after that setting changed finds it, and brings
    /// it to the new place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<PathBuf>,
    /// The bytes other servers with the same file sent (`[from, to)`, `crate::sources`): what
    /// the end's checks look at again after a resume, as they would have without it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub foreign: Vec<(u64, u64)>,
}

impl ResumeState {
    pub fn new(url: Url, final_url: Url, dest: PathBuf, size: u64, validators: Validators) -> Self {
        ResumeState {
            version: VERSION,
            url,
            final_url,
            dest,
            size,
            validators,
            legacy_validator: None,
            segments: Vec::new(),
            content_type: None,
            checksum: None,
            servers_checksum: false,
            asked_as_mdm: false,
            asked_as_own: false,
            family: None,
            final_get: false,
            browser_like: false,
            part: None,
            foreign: Vec::new(),
        }
    }

    /// Keep where the part file is (`part`): None when it is beside the file, as before.
    pub fn set_part(&mut self, part: &Path) {
        self.part = (part != crate::naming::beside_part_path(&self.dest)).then(|| part.to_owned());
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut s: ResumeState =
            serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some(v) = s.legacy_validator.take()
            && s.validators == Validators::default()
        {
            s.validators = Validators::migrate(&v, s.final_url.host_str());
        }
        if s.version != VERSION {
            return Err(format!(
                "{}: unsupported version {}",
                path.display(),
                s.version
            ));
        }
        Ok(s)
    }

    /// Persist with `segments`. `part` is flushed first, so the saved positions never claim
    /// bytes that are not on disk yet — even across a power loss.
    pub fn save(
        &mut self,
        path: &Path,
        segments: Vec<SavedSegment>,
        part: &File,
    ) -> io::Result<()> {
        part.sync_data()?;
        self.segments = segments;
        self.write(path)
    }

    /// Write as is (its segments must already be on disk).
    pub fn write(&self, path: &Path) -> io::Result<()> {
        let json = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        craft_atomic::atomic_write(path, &json)
    }

    /// Bytes already on disk. A part that makes no sense (a damaged file) counts as empty; the
    /// download then starts over (`Planner::resume`).
    pub fn downloaded(&self) -> u64 {
        let written = |s: &SavedSegment| s.cursor.min(s.end).saturating_sub(s.start);
        self.segments
            .iter()
            .fold(0, |sum, s| sum.saturating_add(written(s)).min(self.size))
    }
}

/// What identifies a version of the file, for `If-Range` (RFC 9110 §13.1.5).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Validators {
    /// A strong ETag, and the host that issued it (CDN nodes may each have their own).
    pub etag: Option<String>,
    pub etag_host: Option<String>,
    /// Last-Modified, kept only when it is a strong validator (`Date` at least 1 s later).
    pub last_modified: Option<String>,
    /// What the site's other copies of the file say of themselves, each compared with the bytes on
    /// disk (the machines of a CDN, each with a date or an ETag of its own). With some, `If-Range`,
    /// which names one copy, isn't sent: each answer's own are looked at instead.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<CopyTag>,
    /// The server's own time (`Date`) of the answer they are from: a copy changed after it is a
    /// new version of the file (`replaced_since`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answered: Option<String>,
}

/// What an answer says its copy of the file is: its ETag and Last-Modified as sent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CopyTag {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified: Option<String>,
}

/// With this many copies of one file, its dates and ETags say nothing (a server that makes them
/// up for each answer): its length and the bytes read again at each resume are what is left.
const MOST_COPIES: usize = 12;

impl Validators {
    /// The validators a response offers. A weak ETag means none at all: the server says its
    /// bytes may differ between equivalent versions, and a date may then not stand in for the
    /// ETag (RFC 9110 §13.1.5: no date in If-Range while the client has an entity tag). A
    /// malformed one (unquoted, as Wikimedia's file servers send) is no entity tag at all: left
    /// out, and the date, when strong, still guards a resume against a file changed meanwhile.
    pub fn from_response(
        etag: Option<&str>,
        last_modified: Option<&str>,
        date: Option<&str>,
        host: Option<&str>,
    ) -> Self {
        let etag = match etag.map(str::trim) {
            Some(e) if is_strong_etag(e) => Some(e.to_owned()),
            Some(e) if e.starts_with("W/") => return Validators::default(),
            Some(_) | None => None,
        };
        let last_modified = last_modified
            .filter(|lm| is_strong_date(lm, date))
            .map(str::to_owned);
        // Nothing that tells the file's version: its time says nothing either.
        let told = etag.is_some() || last_modified.is_some();
        Validators {
            etag_host: etag.as_ref().and(host.map(str::to_owned)),
            etag,
            last_modified,
            copies: Vec::new(),
            answered: date
                .filter(|d| told && httpdate::parse_http_date(d).is_ok())
                .map(str::to_owned),
        }
    }

    /// The `If-Range` value for a request to `host`: the ETag only to the host that issued it,
    /// else the date. None when the site has several copies of the file.
    pub fn if_range(&self, host: Option<&str>) -> Option<&str> {
        if !self.copies.is_empty() {
            return None;
        }
        self.etag
            .as_deref()
            .filter(|_| self.etag_host.as_deref() == host)
            .or(self.last_modified.as_deref())
    }

    /// Whether the copy of the file that says `theirs` is the file's own, or one compared with it.
    pub(crate) fn knows(&self, theirs: &CopyTag) -> bool {
        let same = |ours: &Option<String>, theirs: &Option<String>| {
            ours.is_none() || ours.as_deref() == theirs.as_deref()
        };
        let own = (self.etag.is_some() || self.last_modified.is_some())
            && same(&self.etag, &theirs.etag)
            && same(&self.last_modified, &theirs.modified);
        own || self.copies.contains(theirs) || self.copies.len() >= MOST_COPIES
    }

    /// Whether the copy that says `theirs`, in an answer of `date`, was put on the site after the
    /// download began: the file was replaced. Never told from a few of its bytes: a disk image or
    /// a database made anew has the length and most of the bytes it had. All times are the site's,
    /// whatever this computer's clock says. A server that gives every answer the time it is as the
    /// file's says nothing by it.
    pub(crate) fn replaced_since(&self, theirs: &CopyTag, date: Option<&str>) -> bool {
        let Some(modified) = theirs.modified.as_deref() else {
            return false;
        };
        let time = |v: &str| httpdate::parse_http_date(v).ok();
        let began = self.answered.as_deref().and_then(time);
        let later = began.zip(time(modified)).is_some_and(|(b, at)| at > b);
        later && is_strong_date(modified, date)
    }

    /// Copies whose bytes are the file's.
    pub(crate) fn learn(&mut self, copies: impl IntoIterator<Item = CopyTag>) {
        for c in copies {
            if !self.copies.contains(&c) && self.copies.len() < MOST_COPIES {
                self.copies.push(c);
            }
        }
    }

    /// From the single value older versions stored.
    fn migrate(v: &str, host: Option<&str>) -> Self {
        if is_strong_etag(v) {
            Validators {
                etag: Some(v.to_owned()),
                etag_host: host.map(str::to_owned),
                ..Validators::default()
            }
        } else {
            Validators {
                last_modified: httpdate::parse_http_date(v).is_ok().then(|| v.to_owned()),
                ..Validators::default()
            }
        }
    }
}

/// `"…"` without inner quotes (a weak `W/"…"` or an unquoted value is not).
fn is_strong_etag(e: &str) -> bool {
    e.len() >= 2 && e.starts_with('"') && e.ends_with('"') && !e[1..e.len() - 1].contains('"')
}

/// A Last-Modified is strong only if the response's `Date` is at least a second later (RFC
/// 9110 §8.8.2.2): a file modified within the second it was served may change again unseen.
fn is_strong_date(last_modified: &str, date: Option<&str>) -> bool {
    let (Ok(lm), Some(Ok(date))) = (
        httpdate::parse_http_date(last_modified),
        date.map(httpdate::parse_http_date),
    ) else {
        return false;
    };
    date >= lm + std::time::Duration::from_secs(1)
}

/// `dest`'s resume state: the one there is, wherever DDM keeps them (DDM's temporary folder, the
/// hidden `.ddm` in `dest`'s folder, the person's temporary folder, beside `dest` as before 2.2),
/// else where a new download of `dest` saves it (`naming::new_state_path`).
pub fn state_path(dest: &Path) -> PathBuf {
    find_state(dest).unwrap_or_else(|| crate::naming::new_state_path(dest))
}

/// `dest`'s resume state, if there is one in any place DDM keeps them.
pub fn find_state(dest: &Path) -> Option<PathBuf> {
    crate::naming::state_paths(dest)
        .into_iter()
        .find(|p| p.is_file())
}

/// Whether `state_file` is a name DDM gives `dest`'s resume state: beside it, in its folder's
/// hidden `.ddm`, or in a temporary folder under `dest`'s name and the hash of its path (in any
/// folder: the settings may have changed since). What `resume` checks a state file it is given
/// against.
pub fn belongs(dest: &Path, state_file: &Path) -> bool {
    crate::naming::is_state_of(dest, state_file)
}

/// A download's state and part files under their former names, newest first: `<dest>.mdm.json`
/// and `<dest>.mdm.part` (Dannex up to 0.6.5, and Mister Download Manager, whose code DDM's
/// is), then `.idmnext.json` and `.idmnext.part` (the app's first codename).
fn legacy_pairs(dest: &Path) -> [(PathBuf, PathBuf); 2] {
    use crate::naming::{beside, legacy_part_path};
    [
        (beside(dest, ".mdm.json"), legacy_part_path(dest)),
        (beside(dest, ".idmnext.json"), beside(dest, ".idmnext.part")),
    ]
}

/// Every former name of `dest`'s state and part files ([`legacy_pairs`]): Delete with its files
/// and Redownload remove them with today's ones.
pub fn legacy_files(dest: &Path) -> Vec<PathBuf> {
    legacy_pairs(dest)
        .into_iter()
        .flat_map(|(state, part)| [state, part])
        .collect()
}

/// Whether `state_file` is `dest`'s state file under a former name (`<dest>.mdm.json`): what
/// `dannexdownloadmanager-cli resume` may be given for a download from before.
pub fn is_legacy_state(dest: &Path, state_file: &Path) -> bool {
    legacy_pairs(dest)
        .iter()
        .any(|(state, _)| state.as_path() == state_file)
}

/// A download whose files have a former name ([`legacy_pairs`]: `.mdm.json`, `.mdm.part`)
/// takes today's (`.ddm.json`, `.ddm.part`), so it resumes and nothing on the disk keeps the old
/// name. Beside the file, where they are: a download under way keeps its files' place. Only while
/// today's names are free (anywhere DDM keeps them): a file of either is never replaced. Returns
/// true when something was renamed. Called wherever a download's state is looked for: the list as
/// it loads (every unfinished row: one look per former name when there is nothing to rename), a
/// start, a resume, the helpers' own downloads. A part file without its state can't resume
/// under any name: it keeps its own (Delete with its files removes it, `legacy_files`).
pub fn migrate_legacy(dest: &Path) -> bool {
    for (old_state, old_part) in legacy_pairs(dest) {
        if !old_state.exists() {
            continue;
        }
        let new_state = crate::naming::beside(dest, crate::naming::STATE);
        let new_part = crate::naming::beside_part_path(dest);
        if find_state(dest).is_some() || new_part.exists() {
            return false;
        }
        // Part first: a state file without its part would be rejected on resume anyway. None
        // at all: the download completed, its state left by a crash (`run_resume` sees to it).
        let part = old_part.exists();
        if part && std::fs::rename(&old_part, &new_part).is_err() {
            return false;
        }
        if std::fs::rename(&old_state, &new_state).is_err() {
            // Both under one name or neither: the part goes back beside its state.
            if part {
                let _ = std::fs::rename(&new_part, &old_part);
            }
            return false;
        }
        return true;
    }
    false
}

#[cfg(test)]
mod migrate_tests {
    use super::*;

    #[test]
    fn legacy_files_are_renamed_once() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.zip");
        std::fs::write(dir.path().join("a.zip.idmnext.json"), b"{}").unwrap();
        std::fs::write(dir.path().join("a.zip.idmnext.part"), b"data").unwrap();
        assert!(migrate_legacy(&dest));
        assert!(state_path(&dest).exists());
        assert_eq!(
            std::fs::read(crate::naming::part_path(&dest)).unwrap(),
            b"data"
        );
        assert!(!dir.path().join("a.zip.idmnext.json").exists());
        assert!(!migrate_legacy(&dest), "nothing left to migrate");
    }

    /// Dannex up to 0.6.5 wrote `.mdm.json` and `.mdm.part`: they become `.ddm.json` and
    /// `.ddm.part`, the state's `asked_as_mdm` read as before.
    #[test]
    fn mdm_files_become_ddm_files() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.zip");
        let url: Url = "http://x/a.zip".parse().unwrap();
        let mut old = ResumeState::new(url.clone(), url, dest.clone(), 4, Validators::default());
        old.asked_as_mdm = true;
        let text = serde_json::to_string(&old)
            .unwrap()
            .replace("asked_as_ddm", "asked_as_mdm");
        assert!(text.contains("\"asked_as_mdm\":true"), "{text}");
        std::fs::write(dir.path().join("a.zip.mdm.json"), text).unwrap();
        std::fs::write(dir.path().join("a.zip.mdm.part"), b"data").unwrap();
        assert!(is_legacy_state(&dest, &dir.path().join("a.zip.mdm.json")));
        assert!(!is_legacy_state(&dest, &state_path(&dest)));

        assert!(migrate_legacy(&dest));
        assert_eq!(state_path(&dest), dir.path().join("a.zip.ddm.json"));
        let loaded = ResumeState::load(&state_path(&dest)).unwrap();
        assert!(loaded.asked_as_mdm);
        assert_eq!(
            std::fs::read(dir.path().join("a.zip.ddm.part")).unwrap(),
            b"data"
        );
        assert!(legacy_files(&dest).iter().all(|f| !f.exists()));
        assert!(!migrate_legacy(&dest), "nothing left to migrate");
        // Saved again, it says the new name.
        let again = serde_json::to_string(&loaded).unwrap();
        assert!(again.contains("\"asked_as_ddm\":true") && !again.contains("asked_as_mdm"));
    }

    /// Today's files are never replaced by former ones; a former state alone (the download
    /// completed, a crash left it) takes today's name; a former part alone stays as it is.
    #[test]
    fn todays_files_win_and_a_state_alone_is_renamed() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("b.bin");
        std::fs::write(dir.path().join("b.bin.ddm.part"), b"new").unwrap();
        std::fs::write(dir.path().join("b.bin.mdm.part"), b"old").unwrap();
        std::fs::write(dir.path().join("b.bin.mdm.json"), b"{}").unwrap();
        assert!(!migrate_legacy(&dest));
        assert_eq!(
            std::fs::read(crate::naming::part_path(&dest)).unwrap(),
            b"new"
        );
        assert!(dir.path().join("b.bin.mdm.json").exists());

        let done = dir.path().join("c.bin");
        std::fs::write(dir.path().join("c.bin.mdm.json"), b"{}").unwrap();
        assert!(migrate_legacy(&done));
        assert!(state_path(&done).exists() && !crate::naming::part_path(&done).exists());

        let lone = dir.path().join("d.bin");
        std::fs::write(dir.path().join("d.bin.mdm.part"), b"x").unwrap();
        assert!(!migrate_legacy(&lone));
        assert!(crate::naming::has_part(&lone), "its name stays taken");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.bin");
        let part = File::create(dir.path().join("a.bin.part")).unwrap();
        let url: Url = "http://x/a.bin".parse().unwrap();
        let v = Validators::from_response(Some("\"e\""), None, None, Some("x"));
        let mut s = ResumeState::new(url.clone(), url, dest.clone(), 100, v);
        let segs = vec![
            SavedSegment {
                start: 0,
                cursor: 10,
                end: 50,
            },
            SavedSegment {
                start: 50,
                cursor: 60,
                end: 100,
            },
        ];
        s.save(&state_path(&dest), segs, &part).unwrap();
        let loaded = ResumeState::load(&state_path(&dest)).unwrap();
        assert_eq!(loaded, s);
        assert_eq!(loaded.downloaded(), 20);
    }

    /// The list shows an unfinished download's size from here before anything checks the file.
    #[test]
    fn a_part_that_ends_before_it_starts_counts_as_empty() {
        let url: Url = "http://x/a.bin".parse().unwrap();
        let mut s = ResumeState::new(url.clone(), url, "a.bin".into(), 100, Default::default());
        let part = |start, cursor, end| SavedSegment { start, cursor, end };
        s.segments = vec![part(0, 10, 50), part(50, 20, 100)];
        assert_eq!(s.downloaded(), 10);
        s.segments = vec![part(0, 10, 50), part(50, u64::MAX, 70)];
        assert_eq!(s.downloaded(), 30);
        s.segments = vec![part(90, 95, 20), part(0, u64::MAX, u64::MAX)];
        assert_eq!(s.downloaded(), 100);
    }

    const LM: &str = "Wed, 21 Oct 2015 07:28:00 GMT";
    const LATER: &str = "Wed, 21 Oct 2015 07:28:01 GMT";

    #[test]
    fn a_weak_etag_means_no_validator() {
        let v = Validators::from_response(Some("W/\"x\""), Some(LM), Some(LATER), Some("h"));
        assert_eq!(v, Validators::default());
    }

    /// A malformed ETag (Wikimedia's file servers send theirs unquoted) is no entity tag: left
    /// out, the date standing in for it when strong; none without one.
    #[test]
    fn a_malformed_etag_leaves_the_date() {
        for etag in ["5fa5dc1dbaef0db2638780fa5f8c8342", "\"a\"b\"", "\""] {
            let v = Validators::from_response(Some(etag), Some(LM), Some(LATER), Some("h"));
            assert_eq!(v.etag, None, "{etag}");
            assert_eq!(v.if_range(Some("h")), Some(LM), "{etag}");
            let no_date = Validators::from_response(Some(etag), Some(LM), Some(LM), Some("h"));
            assert_eq!(no_date, Validators::default(), "{etag}");
        }
    }

    /// Another server's copy has any date up to the download's start; a later one is a new file.
    #[test]
    fn a_copy_made_after_the_start_is_a_new_version() {
        const AFTER: &str = "Wed, 21 Oct 2015 07:28:02 GMT";
        const NOW: Option<&str> = Some("Wed, 21 Oct 2015 09:00:00 GMT");
        let copy = |modified: Option<&str>| CopyTag {
            etag: Some("\"b\"".into()),
            modified: modified.map(str::to_owned),
        };
        let v = Validators::from_response(Some("\"a\""), Some(LM), Some(LATER), Some("h"));
        assert!(v.replaced_since(&copy(Some(AFTER)), NOW));
        for old in [Some(LM), Some(LATER), None, Some("yesterday")] {
            assert!(!v.replaced_since(&copy(old), NOW), "{old:?}");
        }
        // Each answer's own time given as the file's: nothing to go by.
        assert!(!v.replaced_since(&copy(NOW), NOW) && !v.replaced_since(&copy(NOW), None));
        // Kept for a resume; a state from before has no time to go by.
        let back: Validators = serde_json::from_str(&serde_json::to_string(&v).unwrap()).unwrap();
        assert_eq!(back, v);
        assert!(!Validators::default().replaced_since(&copy(Some(AFTER)), NOW));
    }

    #[test]
    fn a_date_counts_only_when_served_a_second_later() {
        let strong = Validators::from_response(None, Some(LM), Some(LATER), Some("h"));
        assert_eq!(strong.if_range(Some("h")), Some(LM));
        let same_second = Validators::from_response(None, Some(LM), Some(LM), Some("h"));
        assert_eq!(same_second.if_range(Some("h")), None);
        let no_date = Validators::from_response(None, Some(LM), None, Some("h"));
        assert_eq!(no_date.if_range(Some("h")), None);
    }

    #[test]
    fn the_etag_goes_only_to_its_host() {
        let v = Validators::from_response(Some("\"e\""), Some(LM), Some(LATER), Some("cdn1"));
        assert_eq!(v.if_range(Some("cdn1")), Some("\"e\""));
        assert_eq!(v.if_range(Some("cdn2")), Some(LM));
    }

    #[test]
    fn the_old_single_validator_is_migrated() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.bin.mdm.json");
        let old = r#"{"version":1,"url":"http://x/a","final_url":"http://cdn/a","dest":"a.bin",
            "size":5,"validator":"\"e\"","segments":[]}"#;
        std::fs::write(&p, old).unwrap();
        let s = ResumeState::load(&p).unwrap();
        assert_eq!(s.validators.if_range(Some("cdn")), Some("\"e\""));
    }

    #[test]
    fn rejects_garbage_and_other_versions() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("s.json");
        std::fs::write(&p, b"{not json").unwrap();
        assert!(ResumeState::load(&p).is_err());
        std::fs::write(&p, br#"{"version":99}"#).unwrap();
        assert!(ResumeState::load(&p).is_err());
    }
}
