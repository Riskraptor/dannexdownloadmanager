//! ffmpeg for merging video and audio (D-011, user 2026-10-30): BtbN's LGPL "shared" Windows
//! build of the newest stable line (`ffmpeg-nX.Y-latest-win64-lgpl-shared-X.Y.zip`), shipped with
//! DDM's Windows downloads (`shipped`) and, where that copy is missing, downloaded on first need
//! from BtbN's `latest` release at its fixed address, checked against that release's
//! `checksums.sha256`, its `bin/` unpacked into `tools/ffmpeg/<version>/` with its licence,
//! switched to atomically, the previous version kept.

use std::path::{Path, PathBuf};

use crate::{Error, Installed, make_current, mark_downloaded, newer, sum_for};

/// BtbN's `latest` release, whose files keep their addresses (`<LATEST>/<file>`): its checksum
/// list names the builds in it. Never GitHub's API: its 60 requests an hour are per address,
/// shared by everyone behind one (a whole mobile network), and DDM went without ffmpeg (videos
/// without sound, YouTube at 360p) when they were used up (2.4.0, the owner's report 2026-12-06).
/// BtbN remakes this release every day: a build and a checksum list from two different days
/// don't match, and the install is tried again later.
const LATEST: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest";

/// The stable line of an LGPL shared win64 asset, named as BtbN's `latest` release names it
/// (`ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip`) or as a dated build does
/// (`ffmpeg-n9.0.2-47-gb204e94e90-win64-lgpl-shared-9.0.zip`) → `9.0`. Never the development
/// (`master`, `ffmpeg-N-…`) builds.
fn stable_line(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("ffmpeg-n")?.strip_suffix(".zip")?;
    let (head, line) = rest.rsplit_once("-win64-lgpl-shared-")?;
    let numeric = |v: &str| !v.is_empty() && v.split('.').all(|p| p.parse::<u32>().is_ok());
    let (version, build) = head.split_once('-')?;
    let of_line = version == line || version.starts_with(&format!("{line}."));
    let build_ok = build == "latest"
        || build.split_once("-g").is_some_and(|(n, hash)| {
            n.parse::<u32>().is_ok() && hash.chars().all(|c| c.is_ascii_hexdigit())
        });
    (numeric(line) && numeric(version) && of_line && build_ok).then_some(line)
}

/// The LGPL shared win64 build of the newest stable line among a checksum list's `names`.
fn best_build<'a>(names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let parts = |v: &str| -> Vec<u32> { v.split('.').filter_map(|p| p.parse().ok()).collect() };
    names
        .filter_map(|n| stable_line(n).map(|l| (parts(l), n)))
        .max_by(|(a, _), (b, _)| a.cmp(b))
        .map(|(_, n)| n)
}

/// The file names a `hash  name` checksum list lists.
fn names_in(sums: &str) -> impl Iterator<Item = &str> {
    sums.lines()
        .filter_map(|l| l.split_whitespace().nth(1))
        .map(|n| n.trim_start_matches('*'))
}

/// `YYYYMMDD` of an HTTP date (`Tue, 08 Dec 2026 13:57:41 GMT`): the day BtbN built the release.
fn date_digits(http_date: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut parts = http_date.split_whitespace().skip(1);
    let day: u32 = parts.next()?.parse().ok()?;
    let name = parts.next()?;
    let month = MONTHS.iter().position(|m| *m == name)? + 1;
    let year: u32 = parts.next()?.parse().ok()?;
    ((1..=31).contains(&day) && year >= 2000).then(|| format!("{year:04}{month:02}{day:02}"))
}

/// The ffmpeg to use: the person's own (`chosen`, #51), else DDM's install in `dir`
/// (`dir/ffmpeg/current.json`), if any and still there; on Linux and macOS, else the system's
/// own. Its `exe` is `ffmpeg(.exe)`; yt-dlp is given its folder.
pub fn installed(dir: &Path) -> Option<Installed> {
    let own = crate::chosen::chosen(dir, crate::chosen::Helper::Ffmpeg)
        .or_else(|| crate::shipped::own_or_shipped(dir, own));
    #[cfg(unix)]
    return own.or_else(|| crate::system::installed("ffmpeg"));
    #[cfg(not(unix))]
    own
}

/// DDM's own install in `dir`.
fn own(dir: &Path) -> Option<Installed> {
    crate::read_current(&dir.join("ffmpeg")).filter(|i| i.exe.is_file())
}

/// Install the newest stable LGPL build into `dir` unless the installed one is as new, the zip
/// downloaded with DDM's engine (`net`), counted into `progress`.
pub async fn install_latest(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
) -> Result<Installed, Error> {
    // The person's own copy: theirs to update (#51).
    if let Some(mine) = crate::chosen::chosen(dir, crate::chosen::Helper::Ffmpeg) {
        return Ok(mine);
    }
    if !cfg!(windows) {
        return Err(Error::Missing(
            "ffmpeg build for this system (install ffmpeg)".into(),
        ));
    }
    let sums_url = format!("{LATEST}/checksums.sha256");
    let client = crate::release_client(net, &sums_url)?;
    let answer = client.get(&sums_url).send().await?.error_for_status()?;
    let date = answer
        .headers()
        .get(reqwest::header::LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .and_then(date_digits);
    let sums = answer.text().await?;
    let name = best_build(names_in(&sums))
        .ok_or_else(|| Error::Missing("LGPL Windows build".into()))?
        .to_owned();
    let line = stable_line(&name).unwrap_or_default();
    // `9.1.20261208`: the line, then the day it was built (the release is rebuilt daily).
    let version = match date {
        Some(d) => format!("{line}.{d}"),
        None => line.to_owned(),
    };
    // The newer of the data folder's copy and the one shipped with DDM.
    if let Some(current) = crate::shipped::own_or_shipped(dir, own)
        && !newer(&version, &current.version)
    {
        return Ok(current);
    }
    let expected =
        sum_for(&sums, &name).ok_or_else(|| Error::Missing(format!("checksum for {name}")))?;
    let url = format!("{LATEST}/{name}");

    // Download to a file beside the install (about 80 MB), checked against the checksum.
    let root = dir.join("ffmpeg");
    std::fs::create_dir_all(&root)?;
    // Named by its checksum: one release's cut-off download resumes, never another's.
    let zip_path = root.join(format!("ffmpeg-{}.zip", hex::encode(&expected[..8])));
    crate::fetch_verified(&url, &zip_path, expected, net, progress).await?;
    let res = unpack(&zip_path, &root, &version, &url);
    let _ = std::fs::remove_file(&zip_path);
    let exe = res?;
    make_current(&root, Installed { version, exe })
}

/// Unpack the zip's `bin/` (ffmpeg.exe, ffprobe.exe and their DLLs; not ffplay.exe, which DDM
/// never runs) and its licence (LICENSE.txt: the LGPL, which goes wherever DDM ships the build)
/// into `root/<version>/`.
fn unpack(zip_path: &Path, root: &Path, version: &str, from: &str) -> Result<PathBuf, Error> {
    if version.is_empty() || version.contains(['/', '\\', ':']) || version.starts_with('.') {
        return Err(Error::BadRelease(format!("version {version:?}")));
    }
    let folder = root.join(version);
    std::fs::create_dir_all(&folder)?;
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip_path)?)
        .map_err(|e| Error::BadRelease(e.to_string()))?;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| Error::BadRelease(e.to_string()))?;
        // Only plain files directly in a `bin` folder, by their own name (nothing can climb out),
        // and the licence at the build's top.
        let Some(path) = entry.enclosed_name() else {
            continue;
        };
        let in_bin = path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|p| p == "bin");
        let Some(name) = path.file_name().map(|n| n.to_owned()) else {
            continue;
        };
        let licence = name == "LICENSE.txt" && path.components().count() <= 2;
        if !entry.is_file() || !(in_bin || licence) || name == "ffplay.exe" {
            continue;
        }
        let dest = folder.join(&name);
        let mut out = std::fs::File::create(&dest)?;
        std::io::copy(&mut entry, &mut out)?;
        if Path::new(&name).extension().is_some_and(|e| e == "exe") {
            mark_downloaded(&dest, from);
        }
    }
    let exe = folder.join("ffmpeg.exe");
    if !exe.is_file() {
        return Err(Error::Missing("ffmpeg.exe in the build".into()));
    }
    Ok(exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_stable_lgpl_shared_builds_only() {
        assert_eq!(
            stable_line("ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip"),
            Some("9.0")
        );
        assert_eq!(stable_line("ffmpeg-n9.0-latest-win64-lgpl-9.0.zip"), None);
        assert_eq!(
            stable_line("ffmpeg-master-latest-win64-lgpl-shared.zip"),
            None
        );
        assert_eq!(
            stable_line("ffmpeg-n9.0-latest-win64-gpl-shared-9.0.zip"),
            None
        );
        assert_eq!(
            stable_line("ffmpeg-n8.1-latest-win64-lgpl-shared-9.0.zip"),
            None
        );
        // A dated build's names (what GitHub calls "latest" while BtbN remakes its own).
        assert_eq!(
            stable_line("ffmpeg-n9.0.2-47-gb204e94e90-win64-lgpl-shared-9.0.zip"),
            Some("9.0")
        );
        assert_eq!(
            stable_line("ffmpeg-n8.1.3-34-ga35157abb9-win64-lgpl-shared-8.1.zip"),
            Some("8.1")
        );
        for other in [
            "ffmpeg-N-128406-g1fe6854fd9-win64-lgpl-shared.zip",
            "ffmpeg-n9.0.2-47-gb204e94e90-win64-lgpl-9.0.zip",
            "ffmpeg-n9.0.2-47-gb204e94e90-win64-gpl-shared-9.0.zip",
            "ffmpeg-n9.0.2-47-gb204e94e90-linux64-lgpl-shared-9.0.tar.xz",
            "ffmpeg-n8.1.3-34-ga35157abb9-win64-lgpl-shared-9.0.zip",
            "ffmpeg-n9.0.2-x-gzz-win64-lgpl-shared-9.0.zip",
        ] {
            assert_eq!(stable_line(other), None, "{other}");
        }
    }

    /// The `latest` release's checksum list names its builds: the newest stable line's LGPL
    /// shared one is taken, never the development build or another licence's.
    #[test]
    fn the_newest_stable_build_from_the_checksum_list() {
        let sums = "0bf8  ffmpeg-master-latest-win64-lgpl-shared.zip\n\
                    dae8  ffmpeg-n8.1-latest-win64-lgpl-shared-8.1.zip\n\
                    69cf *ffmpeg-n9.1-latest-win64-lgpl-shared-9.1.zip\n\
                    aaaa  ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip\n\
                    bbbb  ffmpeg-n9.1-latest-linux64-lgpl-shared-9.1.tar.xz\n";
        assert_eq!(
            best_build(names_in(sums)),
            Some("ffmpeg-n9.1-latest-win64-lgpl-shared-9.1.zip")
        );
        assert_eq!(best_build(names_in("")), None);
        assert!(LATEST.starts_with("https://github.com/") && !LATEST.contains("api.github"));
    }

    /// The version's date is the day the release's files were made (their Last-Modified).
    #[test]
    fn the_build_day_from_an_http_date() {
        assert_eq!(
            date_digits("Tue, 08 Dec 2026 13:57:41 GMT").as_deref(),
            Some("20261208")
        );
        assert_eq!(
            date_digits("Sun, 1 Feb 2027 00:00:00 GMT").as_deref(),
            Some("20270201")
        );
        for bad in [
            "",
            "yesterday",
            "Tue, 08 Dez 2026 13:57:41 GMT",
            "Tue, 40 Dec 2026",
        ] {
            assert_eq!(date_digits(bad), None, "{bad}");
        }
        // A rebuilt release is newer than the day before's.
        assert!(newer("9.1.20261208", "9.1.20261205"));
        assert!(newer("9.1.20261208", "9.1"));
    }

    #[test]
    fn unpacks_only_bin_files() {
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("b.zip");
        {
            use std::io::Write;
            let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            for (name, data) in [
                ("ffmpeg-n9.0/bin/ffmpeg.exe", "exe"),
                ("ffmpeg-n9.0/bin/avcodec-62.dll", "dll"),
                ("ffmpeg-n9.0/bin/ffplay.exe", "player"),
                ("ffmpeg-n9.0/doc/readme.txt", "doc"),
                ("ffmpeg-n9.0/LICENSE.txt", "lic"),
            ] {
                w.start_file(name, opts).unwrap();
                w.write_all(data.as_bytes()).unwrap();
            }
            w.finish().unwrap();
        }
        let exe = unpack(&zip_path, dir.path(), "9.0.20261028", "https://x/").unwrap();
        let folder = exe.parent().unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "exe");
        assert!(folder.join("avcodec-62.dll").is_file());
        assert!(!folder.join("readme.txt").exists());
        assert!(!folder.join("ffplay.exe").exists());
        // The LGPL goes with the build.
        assert_eq!(
            std::fs::read_to_string(folder.join("LICENSE.txt")).unwrap(),
            "lic"
        );
    }
}
