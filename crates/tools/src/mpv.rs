//! The Dannex Player's engine: mpv (mpv.io, GPL-2.0-or-later), never named to the person (the
//! app calls it "Dannex Player"; ATTRIBUTION.md and the log say what it is).
//!
//! - **Windows and macOS**: the official build from mpv's own GitHub releases
//!   (`mpv-v0.42.0-x86_64-pc-windows-msvc.zip`, `mpv-v0.42.0-macos-15-arm.zip`...), downloaded
//!   by itself while it is wanted ([`wanted`]: by default; the setup's "Install Dannex Player"
//!   unticked, or Options, turn it off), else at the first Play, with DDM's own engine. On
//!   Windows the setup and zips ship it (`shipped`; the setup installs it when its box is
//!   ticked). A download is accepted only when its SHA-256 is the one GitHub publishes for that
//!   release file (the release's list of files, read over TLS from github.com: [`files_in`]; a
//!   file without one is refused), then unpacked into `tools/mpv/<version>/` and switched to
//!   atomically, the previous version kept ([`crate::make_current`]). Kept up to date as yt-dlp
//!   is: the app looks for a newer release once per session, after a first play.
//! - **Linux**: the system's mpv (the .deb and .rpm recommend it; the app offers to install it
//!   through the package manager). Never a download.
//!
//! A macOS build that can't run there (an older macOS than the build's) leaves the system's
//! (Homebrew's) to be found: [`installed`] looks for it after DDM's own.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use crate::{Error, Installed};

/// mpv's newest release's page (not a pre-release: its `git-release` builds are those), which
/// leads to `releases/tag/<tag>`; that release's list of files with their published digests
/// (`<FILES>/<tag>`), and where they are (`<DOWNLOADS>/<tag>/<file>`). Never GitHub's API: its
/// 60 requests an hour are per address, shared by everyone behind one (a whole mobile network).
const LATEST_PAGE: &str = "https://github.com/mpv-player/mpv/releases/latest";
const FILES: &str = "https://github.com/mpv-player/mpv/releases/expanded_assets";
const DOWNLOADS: &str = "https://github.com/mpv-player/mpv/releases/download";

/// A release's files and their SHA-256s from its list of files (`expanded_assets/<tag>`, HTML):
/// each file's entry links `…/releases/download/<tag>/<name>` and shows GitHub's digest of it
/// (`sha256:<hex>`). A file whose entry shows none has `None`.
fn files_in(html: &str, tag: &str) -> Vec<(String, Option<[u8; 32]>)> {
    let link = format!("/releases/download/{tag}/");
    html.split("<li")
        .filter_map(|entry| {
            let at = entry.find(&link)? + link.len();
            let name = &entry[at..at + entry[at..].find('"')?];
            let ok = !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
            if !ok {
                return None;
            }
            let digest = entry[at..].find("sha256:").and_then(|d| {
                let hex = entry[at + d..].get(..71)?;
                digest_sha256(Some(hex))
            });
            Some((name.to_owned(), digest))
        })
        .collect()
}

/// The systems a release names its builds for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    Mac,
    Linux,
}

/// The processors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X64,
    Arm64,
    X86,
}

impl Os {
    pub fn this() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Linux
        }
    }
}

impl Arch {
    pub fn this() -> Arch {
        if cfg!(target_arch = "aarch64") {
            Arch::Arm64
        } else if cfg!(target_arch = "x86") {
            Arch::X86
        } else {
            Arch::X64
        }
    }
}

/// Whether DDM installs the player itself here (Windows and macOS); elsewhere the system's.
pub fn installs() -> bool {
    Os::this() != Os::Linux
}

/// The release file for `os` and `arch` among `names`: Windows' MSVC build (its debug symbols,
/// `-pdb.zip`, never), the 32-bit MinGW build for x86; macOS's build for the oldest macOS the
/// release has one for (it runs on that one and every newer one). None for Linux, or a release
/// without one.
pub fn asset_name<'a>(
    names: impl IntoIterator<Item = &'a str>,
    os: Os,
    arch: Arch,
) -> Option<&'a str> {
    let names: Vec<&str> = names
        .into_iter()
        .filter(|n| n.starts_with("mpv-v") && n.ends_with(".zip"))
        .collect();
    match os {
        Os::Windows => {
            let tail = match arch {
                Arch::X64 => "-x86_64-pc-windows-msvc.zip",
                Arch::Arm64 => "-aarch64-pc-windows-msvc.zip",
                Arch::X86 => "-i686-w64-mingw32.zip",
            };
            names.into_iter().find(|n| n.ends_with(tail))
        }
        Os::Mac => {
            let kind = match arch {
                Arch::Arm64 => "arm",
                Arch::X64 | Arch::X86 => "intel",
            };
            // `mpv-v0.42.0-macos-15-arm.zip`: the macOS version, then the processor.
            names
                .into_iter()
                .filter_map(|n| {
                    let rest = n.strip_suffix(".zip")?;
                    let (head, k) = rest.rsplit_once('-')?;
                    let (_, macos) = head.rsplit_once("-macos-")?;
                    (k == kind).then_some(())?;
                    macos.parse::<u32>().ok().map(|v| (v, n))
                })
                .min_by_key(|(v, _)| *v)
                .map(|(_, n)| n)
        }
        Os::Linux => None,
    }
}

/// A release's version from its tag (`v0.42.0` → `0.42.0`): digits and dots only.
pub fn version_of_tag(tag: &str) -> Option<String> {
    let v = tag.strip_prefix('v').unwrap_or(tag);
    let ok = !v.is_empty()
        && !v.starts_with('.')
        && v.split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    ok.then(|| v.to_owned())
}

/// The SHA-256 a GitHub `digest` gives (`sha256:<64 hex digits>`).
fn digest_sha256(digest: Option<&str>) -> Option<[u8; 32]> {
    hex::decode(digest?.strip_prefix("sha256:")?)
        .ok()?
        .try_into()
        .ok()
}

/// The player to use: DDM's own install in `dir` (`dir/mpv/current.json`) if still there; on
/// Linux and macOS, else the system's (the package manager's, Homebrew's, or an mpv.app in
/// /Applications).
pub fn installed(dir: &Path) -> Option<Installed> {
    let own = crate::shipped::own_or_shipped(dir, own);
    #[cfg(unix)]
    return own.or_else(system);
    #[cfg(not(unix))]
    own
}

/// DDM's own install in `dir`.
fn own(dir: &Path) -> Option<Installed> {
    crate::read_current(&dir.join("mpv")).filter(|i| i.exe.is_file())
}

/// The system's player (the package manager's, Homebrew's, an mpv.app in /Applications).
#[cfg(unix)]
pub fn system() -> Option<Installed> {
    crate::system::installed("mpv").or_else(|| {
        let app = Path::new("/Applications/mpv.app/Contents/MacOS/mpv");
        (cfg!(target_os = "macos") && app.is_file()).then(|| Installed {
            version: crate::SYSTEM.into(),
            exe: app.to_owned(),
        })
    })
}

/// Whether the once-per-session update has a player to refresh: DDM's own (the system's is its
/// package manager's).
pub fn refreshable(dir: &Path) -> bool {
    crate::shipped::own_or_shipped(dir, own).is_some()
}

/// Where the person's choice is kept: "on" or "off" (the setup's "Install Dannex Player", then
/// Options). None written: wanted (2.0's users who update get it too).
fn choice_file(dir: &Path) -> PathBuf {
    dir.join("mpv").join("wanted")
}

/// Keep the person's choice: DDM installs the player by itself, and keeps it up to date, while it
/// is wanted.
pub fn set_wanted(dir: &Path, on: bool) -> Result<(), Error> {
    let file = choice_file(dir);
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    craft_atomic::atomic_write(&file, if on { b"on" } else { b"off" })?;
    Ok(())
}

/// Whether the player is wanted ([`set_wanted`]; wanted until said otherwise).
pub fn wanted(dir: &Path) -> bool {
    std::fs::read_to_string(choice_file(dir)).map_or(true, |s| s.trim() != "off")
}

/// Install the newest release into `dir` unless the installed one is as new, the file downloaded
/// with DDM's engine (`net`), counted into `progress`. Returns what is installed afterwards.
pub async fn install_latest(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
) -> Result<Installed, Error> {
    if !installs() {
        return Err(Error::Missing(
            "player build for this system (install the system's mpv)".into(),
        ));
    }
    let client = crate::release_client(net, LATEST_PAGE)?;
    let page = client.head(LATEST_PAGE).send().await?.error_for_status()?;
    let tag = crate::page_tag(page.url())
        .ok_or_else(|| Error::BadRelease(format!("no version in {}", page.url().as_str())))?;
    let version =
        version_of_tag(&tag).ok_or_else(|| Error::BadRelease(format!("version {tag:?}")))?;
    // The newer of the data folder's copy and the one shipped with DDM.
    if let Some(current) = crate::shipped::own_or_shipped(dir, own)
        && !crate::newer(&version, &current.version)
    {
        // Never older, never the same again.
        return Ok(current);
    }
    let list = client
        .get(format!("{FILES}/{tag}"))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let files = files_in(&list, &tag);
    let name = asset_name(
        files.iter().map(|(n, _)| n.as_str()),
        Os::this(),
        Arch::this(),
    )
    .ok_or_else(|| Error::Missing("player build for this system".into()))?
    .to_owned();
    // GitHub's own digest of the file, read over TLS: nothing is installed without one.
    let expected = files
        .iter()
        .find(|(n, _)| *n == name)
        .and_then(|(_, d)| *d)
        .ok_or_else(|| Error::Missing(format!("published checksum for {name}")))?;
    let url = format!("{DOWNLOADS}/{tag}/{name}");
    let root = dir.join("mpv");
    std::fs::create_dir_all(&root)?;
    // Named by its checksum: one release's cut-off download resumes, never another's.
    let zip = root.join(format!("mpv-{}.zip", hex::encode(&expected[..8])));
    crate::fetch_verified(&url, &zip, expected, net, progress).await?;
    let res = unpack(&zip, &root, &version, &url);
    let _ = std::fs::remove_file(&zip);
    let exe = res?;
    crate::make_current(&root, Installed { version, exe })
}

/// Unpack the release file `zip` into `root/<version>/` (staged beside it, moved into place once
/// whole): Windows' files as they are (mpv.exe, mpv.com, vulkan-1.dll), macOS's `mpv.tar.gz`
/// inside it unpacked in turn (mpv.app, its programs kept runnable). Returns the program.
pub(crate) fn unpack(zip: &Path, root: &Path, version: &str, from: &str) -> Result<PathBuf, Error> {
    if version.is_empty() || version.contains(['/', '\\', ':']) || version.starts_with('.') {
        return Err(Error::BadRelease(format!("version {version:?}")));
    }
    let staged = root.join(format!(".ddm-{version}"));
    let _ = std::fs::remove_dir_all(&staged);
    std::fs::create_dir_all(&staged)?;
    let res = extract_into(zip, &staged).and_then(|()| {
        // macOS: the release's zip holds a tar.gz, which holds the app.
        let tar = staged.join("mpv.tar.gz");
        if tar.is_file() {
            extract_into(&tar, &staged)?;
            std::fs::remove_file(&tar)?;
        }
        program_in(&staged)
            .ok_or_else(|| Error::Missing("the player's program in its build".into()))
    });
    let staged_exe = match res {
        Ok(exe) => exe,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staged);
            return Err(e);
        }
    };
    let folder = root.join(version);
    // A folder of that version from an attempt cut off before it became current.
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::rename(&staged, &folder)?;
    let exe = folder.join(
        staged_exe
            .strip_prefix(&staged)
            .map_err(|e| Error::BadRelease(e.to_string()))?,
    );
    crate::mark_downloaded(&exe, from);
    if let Some(com) = exe.parent().map(|d| d.join("mpv.com"))
        && com.is_file()
    {
        crate::mark_downloaded(&com, from);
    }
    Ok(exe)
}

/// Extract the archive `archive` into `dest`, each entry's path checked (nothing climbs out),
/// links left out, files' modes kept (macOS's programs stay runnable).
fn extract_into(archive: &Path, dest: &Path) -> Result<(), Error> {
    let mut on_file = |_: &Path| {};
    let mut policy = mdm_extract::Policy {
        dest: dest.to_owned(),
        subfolder: mdm_extract::Subfolder::Never,
        password: None,
        limits: mdm_extract::Limits::default(),
        tool: None,
        on_file: &mut on_file,
        cancel: None,
    };
    mdm_extract::extract(archive, &mut policy)
        .map(|_| ())
        .map_err(|e| Error::BadRelease(format!("the player's build: {e}")))
}

/// The player's program in an unpacked build: `mpv.exe` (at its top or in its one folder) on
/// Windows, `mpv.app/Contents/MacOS/mpv` on macOS.
fn program_in(dir: &Path) -> Option<PathBuf> {
    let candidates = if cfg!(windows) {
        vec![PathBuf::from("mpv.exe")]
    } else {
        vec![
            PathBuf::from("mpv.app/Contents/MacOS/mpv"),
            PathBuf::from("mpv"),
        ]
    };
    let mut folders = vec![dir.to_owned()];
    if let Ok(entries) = std::fs::read_dir(dir) {
        folders.extend(entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
    }
    folders
        .iter()
        .flat_map(|f| candidates.iter().map(move |c| f.join(c)))
        .find(|p| p.is_file())
}

/// The version an mpv says it is (`mpv --version`'s first line: `mpv v0.42.0 Copyright…`,
/// `mpv 0.35.1 Copyright…`, `mpv v0.38.0-dirty`): (major, minor).
pub fn parse_version(out: &str) -> Option<(u32, u32)> {
    let first = out.lines().map(str::trim).find(|l| !l.is_empty())?;
    let v = first.strip_prefix("mpv ")?.split_whitespace().next()?;
    let v = v.strip_prefix('v').unwrap_or(v);
    let mut parts = v.split(|c: char| !c.is_ascii_digit());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

/// What `exe` says its version is (`--version`), asked with a time limit. For a thread other than
/// the window's.
pub fn ask_version(exe: &Path) -> Option<(u32, u32)> {
    let mut cmd = Command::new(exe);
    cmd.arg("--version");
    let out = crate::proc::output(cmd, "mpv", std::time::Duration::from_secs(15)).ok()?;
    parse_version(&String::from_utf8_lossy(&out))
}

/// The player running: its process and, on Windows, the job it was put in when it streams from
/// DDM (closing DDM, in any way, ends it: the stream is gone with DDM).
pub struct Launched {
    pub child: Child,
    #[cfg(windows)]
    _job: Option<win32job::Job>,
}

impl Launched {
    /// End it now (and everything it started).
    pub fn kill(&mut self) {
        let _ = self.child.kill();
        #[cfg(windows)]
        drop(self._job.take());
    }
}

/// Start the player `cmd`. `tied`: it plays DDM's stream, and ends with DDM (Windows: a job that
/// closes with DDM's process; elsewhere DDM asks it to quit as it closes).
pub fn launch(mut cmd: Command, tied: bool) -> std::io::Result<Launched> {
    let child = cmd.spawn()?;
    #[cfg(windows)]
    let job = tied
        .then(|| {
            let mut info = win32job::ExtendedLimitInfo::new();
            info.limit_kill_on_job_close();
            win32job::Job::create_with_limit_info(&info).ok()
        })
        .flatten()
        .filter(|job| {
            use std::os::windows::io::AsRawHandle;
            job.assign_process(child.as_raw_handle() as isize).is_ok()
        });
    #[cfg(not(windows))]
    let _ = tied;
    Ok(Launched {
        child,
        #[cfg(windows)]
        _job: job,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A release's list of files as github.com shows it (its HTML, cut to two entries and the
    /// source archives): each file's name and GitHub's digest of it, the one DDM checks.
    #[test]
    fn the_files_and_their_digests_from_the_release_page() {
        let html = r#"<ul data-view-component="true">
<li class="Box-row d-flex flex-column flex-md-row">
  <a href="/mpv-player/mpv/releases/download/v0.42.0/mpv-v0.42.0-x86_64-pc-windows-msvc.zip" rel="nofollow" class="wb-break-all">
    <span class="text-bold">mpv-v0.42.0-x86_64-pc-windows-msvc.zip</span></a>
  <span class="Truncate-text">sha256:8dd69cbab079086765fa5d873c09513b2834b85d146c1301718a757e8c0595ef</span>
  <clipboard-copy aria-label="Copy to clipboard digest for mpv-v0.42.0-x86_64-pc-windows-msvc.zip" value="sha256:8dd69cbab079086765fa5d873c09513b2834b85d146c1301718a757e8c0595ef"></clipboard-copy>
</li>
<li class="Box-row d-flex flex-column flex-md-row">
  <a href="/mpv-player/mpv/releases/download/v0.42.0/mpv-v0.42.0-macos-15-arm.zip" rel="nofollow">
    <span class="text-bold">mpv-v0.42.0-macos-15-arm.zip</span></a>
</li>
<li class="Box-row d-flex flex-column flex-md-row">
  <a href="/mpv-player/mpv/archive/refs/tags/v0.42.0.zip" rel="nofollow">Source code (zip)</a>
</li>
<li class="Box-row"><a href="/mpv-player/mpv/releases/download/v0.42.0/bad name&quot;.zip">x</a> sha256:00</li>
</ul>"#;
        let files = files_in(html, "v0.42.0");
        assert_eq!(files.len(), 2, "{files:?}");
        assert_eq!(files[0].0, "mpv-v0.42.0-x86_64-pc-windows-msvc.zip");
        assert_eq!(
            files[0].1.map(hex::encode).as_deref(),
            Some("8dd69cbab079086765fa5d873c09513b2834b85d146c1301718a757e8c0595ef")
        );
        // No digest shown: none, and the install refuses it.
        assert_eq!(files[1], ("mpv-v0.42.0-macos-15-arm.zip".into(), None));
        assert_eq!(
            asset_name(
                files.iter().map(|(n, _)| n.as_str()),
                Os::Windows,
                Arch::X64
            ),
            Some("mpv-v0.42.0-x86_64-pc-windows-msvc.zip")
        );
        // Another release's files aren't this one's.
        assert!(files_in(html, "v0.41.0").is_empty());
        for page in [LATEST_PAGE, FILES, DOWNLOADS] {
            assert!(
                page.starts_with("https://github.com/mpv-player/mpv/releases"),
                "{page}"
            );
        }
    }

    /// mpv 0.42.0's release files, as its GitHub release lists them.
    const NAMES: &[&str] = &[
        "libmpv-v0.42.0-x86_64-w64-mingw32-gpl.zip",
        "libmpv-v0.42.0-aarch64-w64-mingw32-lgpl.zip",
        "mpv-0.42.0.tar.gz.asc",
        "mpv-v0.42.0-aarch64-pc-windows-msvc-pdb.zip",
        "mpv-v0.42.0-aarch64-pc-windows-msvc.zip",
        "mpv-v0.42.0-aarch64-w64-mingw32-full.zip",
        "mpv-v0.42.0-i686-w64-mingw32.zip",
        "mpv-v0.42.0-macos-15-arm.zip",
        "mpv-v0.42.0-macos-15-intel.zip",
        "mpv-v0.42.0-macos-26-arm.zip",
        "mpv-v0.42.0-macos-27-arm.zip",
        "mpv-v0.42.0-x86_64-pc-windows-msvc-pdb.zip",
        "mpv-v0.42.0-x86_64-pc-windows-msvc.zip",
        "mpv-v0.42.0-x86_64-pc-windows-msvc.zip.asc",
        "mpv-v0.42.0-x86_64-w64-mingw32-full.zip",
    ];

    #[test]
    fn each_system_takes_its_own_build() {
        let pick = |os, arch| asset_name(NAMES.iter().copied(), os, arch);
        assert_eq!(
            pick(Os::Windows, Arch::X64),
            Some("mpv-v0.42.0-x86_64-pc-windows-msvc.zip")
        );
        assert_eq!(
            pick(Os::Windows, Arch::Arm64),
            Some("mpv-v0.42.0-aarch64-pc-windows-msvc.zip")
        );
        assert_eq!(
            pick(Os::Windows, Arch::X86),
            Some("mpv-v0.42.0-i686-w64-mingw32.zip")
        );
        // The oldest macOS the release has a build for: it runs on every newer one.
        assert_eq!(
            pick(Os::Mac, Arch::Arm64),
            Some("mpv-v0.42.0-macos-15-arm.zip")
        );
        assert_eq!(
            pick(Os::Mac, Arch::X64),
            Some("mpv-v0.42.0-macos-15-intel.zip")
        );
        assert_eq!(pick(Os::Linux, Arch::X64), None);
        // 0.41.0 named macOS 14 first.
        let older = [
            "mpv-v0.41.0-macos-15-arm.zip",
            "mpv-v0.41.0-macos-14-arm.zip",
        ];
        assert_eq!(
            asset_name(older, Os::Mac, Arch::Arm64),
            Some("mpv-v0.41.0-macos-14-arm.zip")
        );
        assert_eq!(
            asset_name(["mpv-0.42.0.zip.asc"], Os::Windows, Arch::X64),
            None
        );
    }

    #[test]
    fn versions_and_digests() {
        assert_eq!(version_of_tag("v0.42.0").as_deref(), Some("0.42.0"));
        assert_eq!(version_of_tag("0.41.0").as_deref(), Some("0.41.0"));
        for wrong in ["git-release", "v", "v1..2", "v../x", ""] {
            assert_eq!(version_of_tag(wrong), None, "{wrong}");
        }
        assert!(crate::newer("0.42.0", "0.41.0"));
        assert!(!crate::newer("0.42.0", "0.42.0"));
        let d = "sha256:8dd69cbab079086765fa5d873c09513b2834b85d146c1301718a757e8c0595ef";
        assert_eq!(
            digest_sha256(Some(d)).map(hex::encode).as_deref(),
            Some("8dd69cbab079086765fa5d873c09513b2834b85d146c1301718a757e8c0595ef")
        );
        assert_eq!(digest_sha256(None), None);
        assert_eq!(digest_sha256(Some("sha1:abcd")), None);
        assert_eq!(digest_sha256(Some("sha256:abcd")), None);
    }

    #[test]
    fn the_version_a_player_says() {
        assert_eq!(
            parse_version("mpv v0.42.0 Copyright © 2000-2026 mpv/MPlayer/mplayer2 projects\n"),
            Some((0, 42))
        );
        assert_eq!(parse_version("mpv 0.35.1 Copyright\n"), Some((0, 35)));
        assert_eq!(parse_version("mpv v0.38.0-dirty Copyright"), Some((0, 38)));
        assert_eq!(parse_version("\nmpv 0.34.1-UNKNOWN\n"), Some((0, 34)));
        assert_eq!(parse_version("ffmpeg version 8.0"), None);
        assert_eq!(parse_version(""), None);
    }

    /// A Windows build's files land in the version's folder, the program found, nothing climbing
    /// out; a build without the program is refused and leaves nothing.
    #[test]
    fn a_build_unpacks_into_its_version_folder() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("mpv");
        std::fs::create_dir_all(&root).unwrap();
        let program = if cfg!(windows) {
            "mpv.exe"
        } else {
            "mpv.app/Contents/MacOS/mpv"
        };
        let zip_path = dir.path().join("build.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            for (name, data) in [
                (program, "exe"),
                ("vulkan-1.dll", "dll"),
                ("../escape.txt", "no"),
            ] {
                w.start_file(name, opts).unwrap();
                w.write_all(data.as_bytes()).unwrap();
            }
            w.finish().unwrap();
        }
        let exe = unpack(&zip_path, &root, "0.42.0", "https://x/").unwrap();
        assert_eq!(exe, root.join("0.42.0").join(program));
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "exe");
        assert!(!dir.path().join("escape.txt").exists());
        assert!(
            !root.join(".ddm-0.42.0").exists(),
            "the staging folder goes"
        );
        // Made current, it is what `installed` finds.
        crate::make_current(
            &root,
            Installed {
                version: "0.42.0".into(),
                exe: exe.clone(),
            },
        )
        .unwrap();
        assert_eq!(own(dir.path()).map(|i| i.exe), Some(exe));
        assert!(refreshable(dir.path()));
        // No program in it: refused, nothing left.
        let empty = dir.path().join("empty.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&empty).unwrap());
            w.start_file("readme.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(b"x").unwrap();
            w.finish().unwrap();
        }
        assert!(unpack(&empty, &root, "0.43.0", "https://x/").is_err());
        assert!(!root.join("0.43.0").exists());
        assert!(!root.join(".ddm-0.43.0").exists());
        assert!(unpack(&empty, &root, "../x", "https://x/").is_err());
    }

    /// Wanted until the person says otherwise (the setup unticked, Options), and again when they
    /// say so.
    #[test]
    fn the_choice_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        assert!(wanted(dir.path()), "wanted by default");
        set_wanted(dir.path(), false).unwrap();
        assert!(!wanted(dir.path()));
        set_wanted(dir.path(), true).unwrap();
        assert!(wanted(dir.path()));
    }

    /// The newest release, its file for this system checked against GitHub's digest, unpacked
    /// and made current; a second run downloads nothing. Network: run by hand
    /// (`cargo test -p mdm-tools mpv -- --ignored`).
    #[tokio::test]
    #[ignore = "network: downloads mpv's newest release"]
    async fn the_newest_release_installs_and_runs() {
        if !installs() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let net = crate::net(mdm_engine::Proxy::None);
        let progress = crate::update::Progress::default();
        let got = install_latest(dir.path(), &net, Some(&progress))
            .await
            .unwrap();
        assert!(got.exe.is_file(), "{}", got.exe.display());
        assert_eq!(progress.fraction(), Some(1.0));
        let v = ask_version(&got.exe).expect("it says its version");
        assert!(v >= (0, 40), "{v:?}");
        let again = install_latest(dir.path(), &net, None).await.unwrap();
        assert_eq!(again, got);
    }
}
