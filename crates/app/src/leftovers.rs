//! DDM's own temporary files that no download owns any more (beyond IDM, which leaves them): part
//! and state files (`.ddm.part`, `.ddm.json`) and the engine's pieces folders (`.ddm.pieces`,
//! #769), with their former `.mdm.` names, left by a crash, a power cut, a row removed while its
//! drive was unplugged, or a list restored from an older copy. Wherever DDM keeps them
//! (`mdm_engine::naming`): beside a download's file, in its folder's hidden `.ddm` (which goes
//! once empty), in DDM's own temporary folder and in Options' temporary folder (there named after
//! their file and a hash of its path). Found and removed beside the window (#743): at start (old
//! ones only) and on the user's command (Downloads → Clean Up Temporary Files). With them go the
//! hidden files a save that was cut short leaves beside what it saved (the list, a setting, a
//! download's state: each is written beside its file, then put in its place), there and in DDM's
//! data folder. Nothing else is ever touched: never the user's files, never a browser's or
//! yt-dlp's `.part` file, never inside a folder other than a pieces folder or DDM's own.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A download in the list, as far as its temporary files go: where its file is, and whether it
/// is a video (yt-dlp's formats' pieces folders take its stem, `<stem>.f137.mp4.ddm.pieces`).
pub struct Owner {
    pub dest: PathBuf,
    pub video: bool,
}

/// Where to look and what is owned: the download folders (each looked into, and its hidden
/// `.ddm`, not below), Options' temporary folder and DDM's own (their files are named after
/// their file and a hash of its path), the data folder (saves cut short only), every download in
/// the list, and how old a leftover must be (one being made now is no leftover).
pub struct Plan {
    pub folders: Vec<PathBuf>,
    pub temp: Option<PathBuf>,
    pub own: Option<PathBuf>,
    pub data: Option<PathBuf>,
    pub owners: Vec<Owner>,
    pub older_than: Duration,
}

/// What a sweep removed: how many, how many bytes, and how many couldn't go (in use).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Swept {
    pub count: usize,
    pub bytes: u64,
    pub failed: usize,
}

/// Comparison key: letter case aside (Windows' and macOS' file systems ignore it; on Linux it
/// only ever keeps more files, never removes one owned).
fn key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

/// DDM's temporary endings: a file's part or state, a pieces folder (`dir`).
const FILE_ENDINGS: [&str; 4] = [".ddm.part", ".ddm.json", ".mdm.part", ".mdm.json"];
const DIR_ENDINGS: [&str; 2] = [".ddm.pieces", ".mdm.pieces"];

/// `name` (lowercase) without DDM's temporary ending, if it has one: a file's part or state, or
/// a pieces folder (`dir`).
fn ddm_stem(name: &str, dir: bool) -> Option<&str> {
    let endings: &[&str] = if dir { &DIR_ENDINGS } else { &FILE_ENDINGS };
    endings.iter().find_map(|e| name.strip_suffix(e))
}

/// The name of the file a save cut short was writing, if `name` is such a save's (craft-atomic's
/// `.<name>.<program>-<n>.craft_tmp`, the name cut at 64 letters).
fn cut_short(name: &str) -> Option<&str> {
    let (of, by) = name
        .strip_prefix('.')?
        .strip_suffix(".craft_tmp")?
        .rsplit_once('.')?;
    let (program, n) = by.split_once('-')?;
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (number(program) && number(n)).then_some(of)
}

/// How far below the data folder a save may have been, and how many entries are looked at: its
/// torrents' and tools' folders can hold many.
const DATA_DEPTH: usize = 3;
const DATA_ENTRIES: usize = 50_000;

/// The saves cut short in `dir`, DDM's own, and below.
fn cut_short_in(dir: &Path, found: &mut Vec<(PathBuf, std::fs::Metadata)>) {
    let mut left = DATA_ENTRIES;
    let mut folders = vec![(dir.to_path_buf(), 0)];
    while let Some((folder, depth)) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for e in entries.flatten() {
            let Some(n) = left.checked_sub(1) else {
                return;
            };
            left = n;
            // `file_type` is the entry's own: a link is neither a folder nor a file.
            let Ok(kind) = e.file_type() else {
                continue;
            };
            if kind.is_dir() && depth < DATA_DEPTH {
                folders.push((e.path(), depth + 1));
            } else if kind.is_file()
                && cut_short(&e.file_name().to_string_lossy()).is_some()
                && let Ok(meta) = e.metadata()
            {
                found.push((e.path(), meta));
            }
        }
    }
}

/// A folder to look into, and how its DDM files are told to be a download's.
enum Kind {
    /// A download folder, or its hidden `.ddm` (`parent`: the download folder): named after
    /// their file (`<name>.`, a video's `<stem>.` too).
    Downloads(String),
    /// A temporary folder of many folders' downloads: named after their file and its path's hash.
    Temp,
}

/// The leftovers `plan` finds, each with its size: DDM's temporary names in its folders that no
/// download owns, older than `plan.older_than`. Reads the disk: beside the window.
pub fn find(plan: &Plan) -> Vec<(PathBuf, u64)> {
    // Per folder, the names its downloads' temporary files start with (`<name>.`, a video's
    // `<stem>.` too); in the temporary folders, the names they have there (`<name>.<hash>`).
    let mut prefixes: HashMap<String, Vec<String>> = HashMap::new();
    let mut hashed: HashSet<String> = HashSet::new();
    let mut owned: HashSet<String> = HashSet::new();
    for o in &plan.owners {
        hashed.insert(mdm_engine::naming::hashed_name(&o.dest).to_lowercase());
        let (Some(dir), Some(name)) = (o.dest.parent(), o.dest.file_name()) else {
            continue;
        };
        let list = prefixes.entry(key(dir)).or_default();
        list.push(format!("{}.", name.to_string_lossy().to_lowercase()));
        if o.video
            && let Some(stem) = o.dest.file_stem()
        {
            list.push(format!("{}.", stem.to_string_lossy().to_lowercase()));
        }
    }
    let mut looked = Vec::new();
    for folder in &plan.folders {
        looked.push((folder.clone(), Kind::Downloads(key(folder))));
        looked.push((
            folder.join(mdm_engine::naming::HIDDEN),
            Kind::Downloads(key(folder)),
        ));
    }
    for temp in plan.temp.iter().chain(plan.own.iter()) {
        looked.push((temp.clone(), Kind::Temp));
    }
    let mut seen = HashSet::new();
    let mut candidates = Vec::new();
    for (folder, kind) in &looked {
        if !seen.insert(key(folder)) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for e in entries.flatten() {
            // Never a link: what it points at isn't DDM's to remove.
            let Ok(meta) = std::fs::symlink_metadata(e.path()) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_lowercase();
            // A download's state, its save cut short: a save of another program's stays.
            if meta.is_file() && cut_short(&name).is_some_and(|of| ddm_stem(of, false).is_some()) {
                candidates.push((e.path(), meta));
                continue;
            }
            let Some(stem) = ddm_stem(&name, meta.is_dir()) else {
                continue;
            };
            let path = e.path();
            let mine = match kind {
                Kind::Downloads(parent) => prefixes
                    .get(parent)
                    .is_some_and(|m| m.iter().any(|p| name.starts_with(p.as_str()))),
                Kind::Temp => hashed.contains(stem),
            };
            if mine || owned.contains(&key(&path)) {
                // A download's own state says where its part file is (an earlier temporary
                // folder kept it there).
                if name.ends_with(".json")
                    && let Some(part) = mdm_engine::state::ResumeState::load(&path)
                        .ok()
                        .and_then(|s| s.part)
                {
                    owned.insert(key(&part));
                }
                continue;
            }
            candidates.push((path, meta));
        }
    }
    if let Some(data) = &plan.data {
        cut_short_in(data, &mut candidates);
    }
    let now = SystemTime::now();
    let mut counted = HashSet::new();
    candidates
        .into_iter()
        .filter(|(p, _)| !owned.contains(&key(p)) && counted.insert(key(p)))
        .filter(|(_, meta)| {
            meta.modified()
                .ok()
                .and_then(|m| now.duration_since(m).ok())
                .is_some_and(|age| age >= plan.older_than)
        })
        .map(|(p, meta)| {
            let size = if meta.is_dir() {
                size_of_dir(&p)
            } else {
                meta.len()
            };
            (p, size)
        })
        .collect()
}

/// The bytes of the files in `dir` and below (a pieces folder holds files only).
fn size_of_dir(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| std::fs::symlink_metadata(e.path()).ok().map(|m| (e, m)))
                .map(|(e, m)| {
                    if m.is_dir() {
                        size_of_dir(&e.path())
                    } else if m.is_file() {
                        m.len()
                    } else {
                        0
                    }
                })
                .sum()
        })
        .unwrap_or(0)
}

/// Remove the leftovers `plan` finds ([`find`]), and each hidden `.ddm` left empty. Beside the
/// window.
pub fn sweep(plan: &Plan) -> Swept {
    let mut swept = Swept::default();
    for (path, size) in find(plan) {
        let gone = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        match gone {
            Ok(()) => {
                swept.count += 1;
                swept.bytes += size;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                tracing::debug!("leftover {} not removed: {e}", path.display());
                swept.failed += 1;
            }
        }
    }
    for folder in &plan.folders {
        // Only an empty one goes (`remove_dir`).
        let _ = std::fs::remove_dir(folder.join(mdm_engine::naming::HIDDEN));
    }
    swept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(p: &Path, bytes: usize) {
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(p, vec![0u8; bytes]).unwrap();
    }

    /// Only DDM's own names that no download owns go; a download's own files, the user's files
    /// and other programs' `.part` files stay, and so does one too new to be a leftover.
    #[test]
    fn only_unowned_ddm_files_go() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let temp = d.join("temp");
        std::fs::create_dir_all(&temp).unwrap();
        // Owned: a paused download's part and state (letter case aside), a video's format's
        // pieces folder.
        touch(&d.join("Paused.ZIP.ddm.part"), 5);
        touch(&d.join("paused.zip.ddm.json"), 2);
        std::fs::create_dir_all(d.join("Clip.f137.mp4.ddm.pieces")).unwrap();
        let in_temp = mdm_engine::naming::part_path_in(&d.join("intemp.iso"), Some(&temp));
        touch(&in_temp, 3);
        // Not DDM's: the user's file, a browser's and yt-dlp's part files.
        touch(&d.join("photo.jpg"), 1);
        touch(&d.join("film.mkv.part"), 1);
        touch(&d.join("Clip.f137.mp4.part"), 1);
        // Leftovers: a gone download's part, state and pieces folder, one in the temp folder,
        // one under the former name.
        touch(&d.join("gone.bin.ddm.part"), 100);
        touch(&d.join("gone.bin.ddm.json"), 10);
        let pieces = d.join("gone.bin.ddm.pieces");
        std::fs::create_dir_all(&pieces).unwrap();
        touch(&pieces.join("0"), 7);
        touch(&temp.join("old.zip.1f2e3d4c.ddm.part"), 20);
        touch(&d.join("ancient.exe.mdm.part"), 4);
        let plan = |older_than| Plan {
            folders: vec![d.to_owned(), d.to_owned()],
            temp: Some(temp.clone()),
            own: None,
            data: None,
            owners: vec![
                Owner {
                    dest: d.join("paused.zip"),
                    video: false,
                },
                Owner {
                    dest: d.join("Clip.mp4"),
                    video: true,
                },
                Owner {
                    dest: d.join("intemp.iso"),
                    video: false,
                },
            ],
            older_than,
        };
        // All new: none old enough.
        assert!(find(&plan(Duration::from_secs(3600))).is_empty());
        let swept = sweep(&plan(Duration::ZERO));
        assert_eq!(
            swept,
            Swept {
                count: 5,
                bytes: 100 + 10 + 7 + 20 + 4,
                failed: 0
            }
        );
        for stays in [
            d.join("Paused.ZIP.ddm.part"),
            d.join("paused.zip.ddm.json"),
            d.join("Clip.f137.mp4.ddm.pieces"),
            in_temp,
            d.join("photo.jpg"),
            d.join("film.mkv.part"),
            d.join("Clip.f137.mp4.part"),
        ] {
            assert!(stays.exists(), "{} stays", stays.display());
        }
        assert!(!pieces.exists() && !d.join("gone.bin.ddm.part").exists());
        assert_eq!(
            sweep(&plan(Duration::ZERO)),
            Swept::default(),
            "nothing left"
        );
    }

    /// DDM's own temporary folder and a download folder's hidden `.ddm`: a listed download's
    /// files there stay (by its name and path's hash, by its name in its folder's `.ddm`); the
    /// others go, and so does the `.ddm` once empty. A file of another program's in DDM's folder
    /// (not a DDM name) stays.
    #[test]
    fn ddms_own_folders_are_swept_too() {
        let dir = tempfile::tempdir().unwrap();
        let (d, own) = (dir.path().join("dl"), dir.path().join("data").join("temp"));
        let kept = d.join("kept.iso");
        let in_own = |dest: &Path, ending: &str| {
            own.join(format!("{}{ending}", mdm_engine::naming::hashed_name(dest)))
        };
        touch(&in_own(&kept, ".ddm.part"), 3);
        touch(&in_own(&kept, ".ddm.json"), 2);
        let hidden = d.join(".ddm");
        touch(&hidden.join("Other.MKV.ddm.part"), 4);
        // Leftovers: a removed row's files in DDM's folder (the same name, another folder: its
        // hash differs) and in the hidden folder.
        touch(
            &in_own(&dir.path().join("elsewhere").join("kept.iso"), ".ddm.part"),
            50,
        );
        touch(&in_own(&d.join("gone.zip"), ".ddm.json"), 5);
        touch(&hidden.join("gone.zip.ddm.part"), 9);
        touch(&own.join("notes.txt"), 1);
        let owners = |all: bool| {
            let mut o = vec![Owner {
                dest: kept.clone(),
                video: false,
            }];
            if all {
                o.push(Owner {
                    dest: d.join("other.mkv"),
                    video: false,
                });
            }
            o
        };
        let plan = |all| Plan {
            folders: vec![d.clone()],
            temp: None,
            own: Some(own.clone()),
            data: None,
            owners: owners(all),
            older_than: Duration::ZERO,
        };
        assert_eq!(sweep(&plan(true)).count, 3);
        assert!(in_own(&kept, ".ddm.part").exists() && in_own(&kept, ".ddm.json").exists());
        assert!(hidden.join("Other.MKV.ddm.part").exists());
        assert!(own.join("notes.txt").exists());
        // Its row removed: the hidden folder's last file goes, and the folder with it.
        assert_eq!(sweep(&plan(false)).count, 1);
        assert!(!hidden.exists());
    }

    /// A part file kept in an earlier temporary folder is its download's while the state beside
    /// the file says so.
    #[test]
    fn a_state_keeps_its_part_wherever_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let temp = d.join("temp");
        std::fs::create_dir_all(&temp).unwrap();
        let dest = d.join("big.iso");
        let part = temp.join("big.iso.00000000.ddm.part");
        touch(&part, 9);
        let url = url::Url::parse("https://example.com/big.iso").unwrap();
        let mut st = mdm_engine::state::ResumeState::new(
            url.clone(),
            url,
            dest.clone(),
            9,
            Default::default(),
        );
        st.set_part(&part);
        st.write(&mdm_engine::state::state_path(&dest)).unwrap();
        let plan = Plan {
            folders: vec![d.to_owned()],
            temp: Some(temp),
            own: None,
            data: None,
            owners: vec![Owner { dest, video: false }],
            older_than: Duration::ZERO,
        };
        assert_eq!(sweep(&plan).count, 0);
        assert!(part.exists());
    }

    /// What a save that was cut short leaves: gone from DDM's data folder and from beside a
    /// download, also a listed one's; another program's, and everything else, stays.
    #[test]
    fn saves_cut_short_are_cleared_away() {
        let dir = tempfile::tempdir().unwrap();
        let (d, data) = (dir.path().join("dl"), dir.path().join("data"));
        let left = [
            data.join(".downloads.json.4711-12.craft_tmp"),
            data.join("player").join(".positions.json.4711-3.craft_tmp"),
            d.join(".film.mkv.ddm.json.99-0.craft_tmp"),
        ];
        let stays = [
            data.join("downloads.json"),
            data.join("downloads.json.bak"),
            data.join(".notes.craft_tmp"),
            data.join(".a.b-c.craft_tmp"),
            d.join(".drawing.svg.99-0.craft_tmp"),
            d.join("film.mkv.ddm.json"),
        ];
        for f in left.iter().chain(&stays) {
            touch(f, 4);
        }
        let plan = |older_than| Plan {
            folders: vec![d.clone()],
            temp: None,
            own: Some(data.join("temp")),
            data: Some(data.clone()),
            owners: vec![Owner {
                dest: d.join("film.mkv"),
                video: false,
            }],
            older_than,
        };
        // One being written now.
        assert!(find(&plan(Duration::from_secs(60))).is_empty());
        let swept = sweep(&plan(Duration::ZERO));
        assert_eq!((swept.count, swept.bytes, swept.failed), (3, 12, 0));
        assert!(left.iter().all(|f| !f.exists()));
        assert!(stays.iter().all(|f| f.exists()));
        // The name the saves have today.
        let name = craft_atomic::temp_name("downloads.json");
        assert_eq!(cut_short(&name), Some("downloads.json"), "{name}");
    }
}
